//! perchd on the device: display + input + protocol server around a perch_ui::Ui.

mod backlight;
mod display;
mod input;
mod net;
mod talk;

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;
use perch_proto::{Audio, Msg, Patch, Screen, Widget, DEVICE_PORT};
use perch_ui::state::{VoiceUi, SETTINGS};
use perch_ui::{Anim, Key, Renderer, Ui, H, W};
use serde_json::json;
use tiny_skia::Pixmap;

use display::Display;

pub type R<T> = Result<T, Box<dyn Error>>;

pub fn ms(t: Instant) -> f32 {
    t.elapsed().as_secs_f32() * 1000.0
}

pub enum Ev {
    Key(Key),
    /// Back button down (true) / up (false): short press = Back, hold = push-to-talk.
    Back(bool),
    /// A top button down / up: presets 1-4, and 5 (top right, above the knob). A button with a
    /// hold set (`Prefs::holds`; button 5 opens the quick menu at first) acts when it's let go,
    /// or does its hold after half a second; the others act at once.
    Preset(u8, bool),
    /// 100 ms of mono mic audio from the push-to-talk recorder.
    Audio { stream: String, pcm: Vec<u8>, level: f32 },
    Touch(Option<(f32, f32)>),
    Msg { conn: u64, msg: Msg },
    Closed { conn: u64 },
}

pub fn main() {
    let args: Vec<String> = std::env::args().collect();
    let rot = std::env::var("PERCH_ROT").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let port = std::env::var("PERCH_PORT").ok().and_then(|v| v.parse().ok()).unwrap_or(DEVICE_PORT);
    let res = match args.get(1).map(String::as_str) {
        Some("bench") => bench(rot, args.get(2).and_then(|v| v.parse().ok()).unwrap_or(240), args.get(3).map(String::as_str)),
        Some("shot") => display::scanout_png(args.get(2).map(String::as_str).unwrap_or("/tmp/scanout.png")),
        Some("info") => display::info(),
        Some("--version") | Some("version") => {
            println!("perchd {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => run(rot, port),
    };
    if let Err(e) = res {
        eprintln!("perchd: error: {e}");
        std::process::exit(1);
    }
}

// ---------------------------------------------------------------- device stats screen

const DEV: &str = "device/stats";

fn read_num(p: &str) -> Option<f32> {
    std::fs::read_to_string(p).ok()?.trim().parse().ok()
}

struct Stats {
    cpu_prev: (u64, u64),
    frames: Vec<f32>,
}

impl Stats {
    fn screen() -> Screen {
        let w = |id: &str, kind: &str, label: &str| Widget { id: id.into(), kind: kind.into(), label: label.into(), ..Default::default() };
        Screen {
            id: DEV.into(),
            title: "Car Thing".into(),
            cols: 3,
            rows: 2,
            knob: String::new(),
            hidden: false,
            swipe: String::new(),
            voice: false,
            back: String::new(),
            widgets: vec![
                w("cpu", "gauge", "CPU"),
                w("mem", "gauge", "Memory"),
                w("temp", "stat", "SoC"),
                w("light", "stat", "Light"),
                w("up", "stat", "Uptime"),
                w("frame", "spark", "Frame cost"),
            ],
        }
    }

    fn patch(&mut self) -> Msg {
        let mut cpu = 0.0;
        if let Some(l) = std::fs::read_to_string("/proc/stat").ok().and_then(|s| s.lines().next().map(String::from)) {
            let v: Vec<u64> = l.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
            let total: u64 = v.iter().sum();
            let idle = v.get(3).copied().unwrap_or(0) + v.get(4).copied().unwrap_or(0);
            let (pt, pi) = self.cpu_prev;
            if total > pt && idle >= pi {
                cpu = 1.0 - (idle - pi) as f32 / (total - pt) as f32;
            }
            self.cpu_prev = (total, idle);
        }
        let mut mem_total = 1.0;
        let mut mem_avail = 0.0;
        if let Ok(s) = std::fs::read_to_string("/proc/meminfo") {
            for l in s.lines() {
                let kb = |l: &str| l.split_whitespace().nth(1).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
                if l.starts_with("MemTotal:") {
                    mem_total = kb(l);
                } else if l.starts_with("MemAvailable:") {
                    mem_avail = kb(l);
                }
            }
        }
        let used = (mem_total - mem_avail).max(0.0);
        let temp = read_num("/sys/class/thermal/thermal_zone0/temp").map(|v| v / 1000.0).unwrap_or(0.0);
        let lux = read_num("/sys/bus/iio/devices/iio:device0/in_illuminance0_input").unwrap_or(0.0);
        let prox = read_num("/sys/bus/iio/devices/iio:device0/in_proximity0_raw").unwrap_or(0.0);
        let up = std::fs::read_to_string("/proc/uptime").ok().and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok()).unwrap_or(0.0) as u64;
        let rss = std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| s.lines().find(|l| l.starts_with("VmRSS:")).and_then(|l| l.split_whitespace().nth(1)?.parse::<f32>().ok()))
            .unwrap_or(0.0)
            / 1024.0;
        let last = self.frames.last().copied().unwrap_or(0.0);
        let p = json!({
            "screen": DEV,
            "widgets": [
                {"id": "cpu", "value": cpu, "text": format!("{:.0}%", cpu * 100.0), "sub": "4x Cortex-A53"},
                {"id": "mem", "value": used / mem_total, "text": format!("{:.0}", used / 1024.0), "sub": format!("of {:.0} MB · perchd {:.1}", mem_total / 1024.0, rss)},
                {"id": "temp", "text": format!("{temp:.0}°C"), "sub": "thermal zone 0", "tone": if temp > 70.0 { "warn" } else { "" }},
                {"id": "light", "text": format!("{lux:.0} lux"), "sub": format!("proximity {prox:.0}")},
                {"id": "up", "text": format!("{}h {:02}m", up / 3600, (up / 60) % 60), "sub": format!("perchd v{}", env!("CARGO_PKG_VERSION"))},
                {"id": "frame", "text": format!("{last:.1} ms"), "sub": "render + rotate", "values": self.frames, "max": 20.0},
            ]
        });
        Msg::ScreenPatch(serde_json::from_value::<Patch>(p).expect("patch"))
    }
}

/// The Settings screen's About line.
fn about(hub: bool) -> String {
    let temp = read_num("/sys/class/thermal/thermal_zone0/temp").map(|v| v / 1000.0).unwrap_or(0.0);
    let up = std::fs::read_to_string("/proc/uptime").ok().and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok()).unwrap_or(0.0) as u64;
    let lux = read_num("/sys/bus/iio/devices/iio:device0/in_illuminance0_input").unwrap_or(0.0);
    format!("SoC {temp:.0}°C · up {}h {:02}m · {lux:.0} lux · hub {}", up / 3600, (up / 60) % 60, if hub { "connected" } else { "not connected" })
}

// ---------------------------------------------------------------- main loop

fn run(rot: u32, port: u16) -> R<()> {
    let mut disp = Display::open(rot)?;
    let mut renderer = Renderer::new();
    let mut pm = Pixmap::new(W, H).ok_or("pixmap")?;
    let mut ui = Ui::new();
    let (tx, rx) = mpsc::channel::<Ev>();
    input::spawn_all(tx.clone(), rot);
    let peers = net::Peers::default();
    net::serve(port, tx.clone(), peers.clone());

    let mut stats = Stats { cpu_prev: (0, 0), frames: Vec::new() };
    ui.apply(Msg::ScreenSet(Stats::screen()), 0, Instant::now());
    ui.install_local(Instant::now());
    // saved preferences; the first time, start from what the panel shows now
    match backlight::load() {
        Some(s) => ui.set_prefs(&s, Instant::now()),
        None => {
            if let Some(r) = backlight::read_raw() {
                ui.prefs.brightness = backlight::pct_from_raw(r);
                ui.refresh_settings();
            }
        }
    }
    ui.prefs_dirty = false;
    ui.last_active = Instant::now();
    let mut bl = backlight::Backlight::new();
    let mut save_due: Option<Instant> = None;
    // after waking the screen, swallow the touch / press that woke it
    let mut wake_guard: Option<Instant> = None;
    // a top button with a hold, down: when, whether the hold already happened, which button
    let mut held: Option<(Instant, bool, u8)> = None;
    // "Screen off" from the quick menu: dark until the next touch or button
    let mut force_off = false;
    // video frames that arrived this turn: only the newest per stream gets decoded
    let mut frames: HashMap<String, String> = HashMap::new();
    let mut hubs: HashSet<u64> = HashSet::new();
    let mut last_stats = Instant::now().checked_sub(Duration::from_secs(5)).unwrap_or_else(Instant::now);
    let mut last_draw = Instant::now().checked_sub(Duration::from_secs(5)).unwrap_or_else(Instant::now);
    let mut ptt = talk::Ptt::default();

    loop {
        let now = Instant::now();
        let mode = ui.anim(now);
        let anim = mode == Anim::Active;
        let interval = match mode {
            Anim::Active => Duration::ZERO,
            Anim::Ambient => Duration::from_millis(33),
            Anim::Idle => Duration::from_secs(1),
        };
        let since = now.saturating_duration_since(last_draw);
        let mut wait = interval.saturating_sub(since).min(Duration::from_millis(250));
        if ptt.pending() || held.is_some_and(|(_, fired, _)| !fired) {
            wait = wait.min(Duration::from_millis(25));
        }
        // Back does what the Buttons page says
        ptt.hold = !ui.prefs.back_hold.is_empty();
        ptt.double = perch_ui::buttons::records(&ui.prefs.back_hold);
        let mut dirty = false;
        let screen_off = bl.level == backlight::Level::Off;
        let mut handle = |ev: Ev, ui: &mut Ui, dirty: &mut bool| {
            let now = Instant::now();
            if matches!(ev, Ev::Key(_) | Ev::Touch(_) | Ev::Back(_) | Ev::Preset(..)) {
                force_off = false;
                if screen_off && wake_guard.is_none() {
                    wake_guard = Some(now + Duration::from_millis(600));
                }
                ui.last_active = now;
                if wake_guard.is_some_and(|g| now < g) {
                    ui.touch = None;
                    *dirty = true;
                    return;
                }
                wake_guard = None;
            }
            let outs = match ev {
                Ev::Key(k) => {
                    eprintln!("perchd: input {k:?} on {}", ui.current.as_deref().unwrap_or("-"));
                    ui.key(k, now)
                }
                Ev::Touch(t) => {
                    let was = ui.touch;
                    ui.touch = t;
                    if was.is_none() && t.is_some() {
                        ui.touch_from = t;
                    }
                    if t.is_some() {
                        ui.touch_last = t;
                    }
                    match (was, t) {
                        (None, Some((x, y))) => {
                            let inside = |z: [f32; 4]| x >= z[0] && x <= z[0] + z[2] && y >= z[1] && y <= z[1] + z[3];
                            // TALK on the agent screen: a tap starts the mic, the next one sends;
                            // CANCEL while it's on throws the recording away
                            if perch_ui::agent::cancel_zone(ui).is_some_and(inside) && ptt.talk.is_some() {
                                *dirty = true;
                                run_act(talk::Act::Cancel, &mut ptt, ui, &hubs, &peers, &tx, now)
                            } else if !perch_ui::agent::talk_zone(ui).is_some_and(inside) {
                                Vec::new()
                            } else if ptt.talk.is_some() {
                                run_act(talk::Act::Stop, &mut ptt, ui, &hubs, &peers, &tx, now)
                            } else {
                                run_act(talk::Act::Start { latch: true }, &mut ptt, ui, &hubs, &peers, &tx, now)
                            }
                        }
                        _ => Vec::new(),
                    }
                }
                Ev::Back(down) => {
                    let a = if down { ptt.down(now) } else { ptt.up(now) };
                    back_gesture(a, &mut ptt, ui, &hubs, &peers, &tx, now)
                }
                // pressed while the mic is latched on: that's the press that stops it
                Ev::Preset(n, true) if ptt.talk.as_ref().is_some_and(|t| t.latched) => {
                    held = Some((now, true, n));
                    run_act(talk::Act::Stop, &mut ptt, ui, &hubs, &peers, &tx, now)
                }
                Ev::Preset(n, true) if !hold_of(ui, n).is_empty() => {
                    held = Some((now, false, n));
                    Vec::new()
                }
                Ev::Preset(n, true) => {
                    eprintln!("perchd: input Preset({n}) on {}", ui.current.as_deref().unwrap_or("-"));
                    ui.key(perch_ui::Key::Preset(n), now)
                }
                Ev::Preset(n, false) => match held {
                    Some((_, fired, m)) if m == n => {
                        held = None;
                        if !fired {
                            eprintln!("perchd: input Preset({n}) on {}", ui.current.as_deref().unwrap_or("-"));
                            ui.key(perch_ui::Key::Preset(n), now)
                        } else if perch_ui::buttons::records(&hold_of(ui, n)) && ptt.talk.as_ref().is_some_and(|t| !t.latched) {
                            // let go of a hold that records: send it
                            run_act(talk::Act::Stop, &mut ptt, ui, &hubs, &peers, &tx, now)
                        } else {
                            Vec::new()
                        }
                    }
                    _ => Vec::new(),
                },
                Ev::Audio { stream, pcm, level } => {
                    if let Some(t) = ptt.talk.as_mut().filter(|t| t.stream == stream) {
                        t.hear(level, now);
                        t.seq += 1;
                        let a = Audio {
                            stream,
                            seq: t.seq,
                            rate: talk::RATE,
                            pcm: base64::engine::general_purpose::STANDARD.encode(&pcm),
                            end: false,
                            screen: t.screen.clone(),
                            request: t.request.clone(),
                            mode: if t.latched { "latch".into() } else { "hold".into() },
                            to: ui.talking_to.clone().unwrap_or_default(),
                        };
                        for h in hubs.iter() {
                            peers.send(Some(*h), &Msg::Audio(a.clone()));
                        }
                        if let Some(VoiceUi::Listening { level: l, .. }) = &mut ui.voice {
                            *l = *l * 0.4 + level * 0.6;
                        }
                    }
                    Vec::new()
                }
                Ev::Msg { msg: Msg::Frame { id, jpg }, .. } => {
                    frames.insert(id, jpg);
                    Vec::new()
                }
                Ev::Msg { conn, msg } => {
                    let hub_hello = matches!(&msg, Msg::Hello(h) if h.role == "hub");
                    if hub_hello {
                        hubs.insert(conn);
                    }
                    let mut outs = ui.apply(msg, conn, now);
                    if hub_hello {
                        // the hub keeps the device's preferences for the Mac app
                        outs.push(perch_ui::Out { to: Some(conn), msg: Msg::Settings(ui.prefs.to_settings()) });
                    }
                    outs
                }
                Ev::Closed { conn } => {
                    ui.peer_closed(conn);
                    if hubs.remove(&conn) && hubs.is_empty() {
                        ui.hub = false;
                    }
                    Vec::new()
                }
            };
            for o in outs {
                peers.send(o.to, &o.msg);
            }
            *dirty = true;
        };
        match rx.recv_timeout(wait) {
            Ok(ev) => {
                handle(ev, &mut ui, &mut dirty);
                while let Ok(ev) = rx.try_recv() {
                    handle(ev, &mut ui, &mut dirty);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        let now = Instant::now();
        for (id, jpg) in frames.drain() {
            if let Err(e) = ui.put_frame(&id, &jpg, now) {
                eprintln!("perchd: frame {id}: {e}");
            }
            dirty = true;
        }
        if let Some((at, false, n)) = held {
            if now.saturating_duration_since(at) >= Duration::from_millis(450) {
                held = Some((at, true, n));
                let h = hold_of(&ui, n);
                eprintln!("perchd: hold {n}: {h}");
                let outs = if perch_ui::buttons::records(&h) {
                    ui.aim(&h);
                    run_act(talk::Act::Start { latch: false }, &mut ptt, &mut ui, &hubs, &peers, &tx, now)
                } else {
                    ui.act(&h, now)
                };
                for o in outs {
                    peers.send(o.to, &o.msg);
                }
                dirty = true;
            }
        }
        // a call that ended while its mic was open
        if std::mem::take(&mut ui.listen_stop) && ptt.talk.as_ref().is_some_and(|t| t.auto) {
            for o in run_act(talk::Act::Cancel, &mut ptt, &mut ui, &hubs, &peers, &tx, now) {
                peers.send(o.to, &o.msg);
            }
            dirty = true;
        }
        // a call asking for your next turn
        if let Some((screen, auto)) = ui.want_listen.take() {
            if ptt.talk.is_none() {
                ui.listen_screen = Some(screen);
                for o in run_act(talk::Act::Start { latch: true }, &mut ptt, &mut ui, &hubs, &peers, &tx, now) {
                    peers.send(o.to, &o.msg);
                }
                if let Some(t) = ptt.talk.as_mut() {
                    t.auto = auto;
                }
                dirty = true;
            }
        }
        if let Some(to) = ui.want_talk.take() {
            ui.talk_to = Some(to);
            for o in run_act(talk::Act::Start { latch: true }, &mut ptt, &mut ui, &hubs, &peers, &tx, now) {
                peers.send(o.to, &o.msg);
            }
            dirty = true;
        }
        if std::mem::take(&mut ui.want_note) {
            ui.note_next = true;
            for o in run_act(talk::Act::Start { latch: true }, &mut ptt, &mut ui, &hubs, &peers, &tx, now) {
                peers.send(o.to, &o.msg);
            }
            dirty = true;
        }
        if std::mem::take(&mut ui.want_dictate) {
            for o in run_act(talk::Act::Start { latch: true }, &mut ptt, &mut ui, &hubs, &peers, &tx, now) {
                peers.send(o.to, &o.msg);
            }
            dirty = true;
        }
        if std::mem::take(&mut ui.want_sleep) {
            force_off = true;
        }
        let a = ptt.poll(now);
        if !matches!(a, talk::Act::Nothing) {
            for o in back_gesture(a, &mut ptt, &mut ui, &hubs, &peers, &tx, now) {
                peers.send(o.to, &o.msg);
            }
            dirty = true;
        }
        if now.duration_since(last_stats) >= Duration::from_secs(2) {
            last_stats = now;
            let p = stats.patch();
            ui.apply(p, 0, now);
            if ui.current.as_deref() == Some(DEV) {
                dirty = true;
            }
            ui.about = about(ui.hub);
            if ui.current.as_deref() == Some(SETTINGS) {
                ui.refresh_settings();
                dirty = true;
            }
        }
        for o in ui.tick(now) {
            peers.send(o.to, &o.msg);
        }

        // preferences: report to the hub now, save a moment later (the knob makes many changes)
        if ui.prefs_dirty {
            ui.prefs_dirty = false;
            save_due = Some(now + Duration::from_millis(1500));
            let m = Msg::Settings(ui.prefs.to_settings());
            for h in hubs.iter() {
                peers.send(Some(*h), &m);
            }
            dirty = true;
        }
        if save_due.is_some_and(|t| now >= t) {
            save_due = None;
            backlight::save(&ui.prefs.to_settings());
        }
        let was_off = bl.level == backlight::Level::Off;
        let level = if force_off {
            backlight::Level::Off
        } else if ui.dial_dark() {
            backlight::Level::Dark
        } else {
            backlight::level_for(&ui.prefs, now.saturating_duration_since(ui.last_active))
        };
        bl.apply(&ui.prefs, level, now);
        if was_off && bl.level != backlight::Level::Off {
            dirty = true;
        }
        if bl.level == backlight::Level::Off && !ui.want_restart {
            // nothing to look at: skip drawing until something wakes the screen
            continue;
        }
        if dirty || anim || now.saturating_duration_since(last_draw) >= interval {
            last_draw = now;
            let t0 = Instant::now();
            renderer.render(&ui, &mut pm, now);
            let cost = ms(t0) + disp.blit(&pm);
            disp.flip()?;
            stats.frames.push(cost);
            if stats.frames.len() > 40 {
                stats.frames.remove(0);
            }
            if ui.want_restart {
                // the "Restarting" frame is up; supervisord starts us again
                if let Some(t) = save_due {
                    let _ = t;
                    backlight::save(&ui.prefs.to_settings());
                }
                thread::sleep(Duration::from_millis(400));
                eprintln!("perchd: restart requested from Settings");
                std::process::exit(0);
            }
            if ui.want_screenshot {
                ui.want_screenshot = false;
                if let Err(e) = pm.save_png("/tmp/perch-shot.png") {
                    eprintln!("perchd: screenshot failed: {e}");
                }
            }
            if !disp.use_flip && anim {
                let spent = ms(t0);
                if spent < 16.6 {
                    thread::sleep(Duration::from_secs_f32((16.6 - spent) / 1000.0));
                }
            }
        }
    }
    let _ = peers.count();
    Ok(())
}

/// The Bots screen: where a button held for an agent sends your words.
const BOTS: &str = "bots/main";

/// What holding top button `n` does.
fn hold_of(ui: &Ui, n: u8) -> String {
    ui.prefs.holds.get((n as usize).wrapping_sub(1)).cloned().unwrap_or_default()
}

/// A Back gesture, as the Buttons page set Back up: `Act::Back` is a press, `Act::Start` a hold
/// (or a double-press, which keeps the mic on).
fn back_gesture(a: talk::Act, ptt: &mut talk::Ptt, ui: &mut Ui, hubs: &HashSet<u64>, peers: &net::Peers, tx: &mpsc::Sender<Ev>, now: Instant) -> Vec<perch_ui::Out> {
    match a {
        talk::Act::Back if ui.back_is_back() || ui.prefs.back_press == "back" => run_act(a, ptt, ui, hubs, peers, tx, now),
        talk::Act::Back => {
            let p = ui.prefs.back_press.clone();
            eprintln!("perchd: input Back ({p}) on {}", ui.current.as_deref().unwrap_or("-"));
            ui.act(&p, now)
        }
        talk::Act::Start { latch } => {
            let h = ui.prefs.back_hold.clone();
            if perch_ui::buttons::records(&h) {
                ui.aim(&h);
                run_act(talk::Act::Start { latch }, ptt, ui, hubs, peers, tx, now)
            } else {
                eprintln!("perchd: hold Back: {h}");
                ui.act(&h, now)
            }
        }
        other => run_act(other, ptt, ui, hubs, peers, tx, now),
    }
}

/// Carry out a Back-button gesture.
fn run_act(a: talk::Act, ptt: &mut talk::Ptt, ui: &mut Ui, hubs: &HashSet<u64>, peers: &net::Peers, tx: &mpsc::Sender<Ev>, now: Instant) -> Vec<perch_ui::Out> {
    match a {
        talk::Act::Nothing => Vec::new(),
        talk::Act::Back => {
            eprintln!("perchd: input Back on {}", ui.current.as_deref().unwrap_or("-"));
            ui.key(Key::Back, now)
        }
        talk::Act::Start { latch } => {
            if hubs.is_empty() {
                ui.voice = Some(VoiceUi::Heard { text: "perch-hub isn't connected".into(), error: true, at: now });
                return Vec::new();
            }
            ptt.count += 1;
            let note = std::mem::take(&mut ui.note_next);
            ui.noting = note;
            // a button held for an agent: its words go to that agent, whatever's on screen
            let to = ui.talk_to.take().filter(|_| !note);
            ui.talking_to = to.clone();
            let asked = ui.listen_screen.take();
            let screen = if note {
                perch_ui::state::NOTE.to_string()
            } else if to.is_some() {
                BOTS.to_string()
            } else if let Some(s) = asked {
                s
            } else {
                ui.current.clone().unwrap_or_default()
            };
            let request = if note || to.is_some() { String::new() } else { ui.requests.front().filter(|p| !p.req.no_voice).map(|p| p.req.id.clone()).unwrap_or_default() };
            ui.reply = None;
            match talk::Talk::start(format!("t{}", ptt.count), screen, request, latch, tx.clone()) {
                Ok(t) => {
                    eprintln!("perchd: push-to-talk {} ({}) on {}", t.stream, if latch { "latched" } else { "hold" }, t.screen);
                    // tell the hub right away (it may press a dictation app's shortcut, pause music)
                    let start = Audio {
                        stream: t.stream.clone(),
                        rate: talk::RATE,
                        screen: t.screen.clone(),
                        request: t.request.clone(),
                        mode: if latch { "latch".into() } else { "hold".into() },
                        to: to.clone().unwrap_or_default(),
                        ..Default::default()
                    };
                    for h in hubs.iter() {
                        peers.send(Some(*h), &Msg::Audio(start.clone()));
                    }
                    ptt.talk = Some(t);
                    ui.voice = Some(VoiceUi::Listening { at: now, level: 0.0, latched: latch });
                }
                Err(e) => ui.voice = Some(VoiceUi::Heard { text: format!("Mic error: {e}"), error: true, at: now }),
            }
            Vec::new()
        }
        talk::Act::Stop => {
            if let Some(t) = ptt.talk.take() {
                let end = Audio {
                    stream: t.stream.clone(),
                    seq: t.seq + 1,
                    rate: talk::RATE,
                    end: true,
                    screen: t.screen.clone(),
                    request: t.request.clone(),
                    ..Default::default()
                };
                drop(t);
                for h in hubs.iter() {
                    peers.send(Some(*h), &Msg::Audio(end.clone()));
                }
                ui.voice = Some(VoiceUi::Thinking { at: now });
            }
            Vec::new()
        }
        talk::Act::Cancel => {
            if let Some(t) = ptt.talk.take() {
                let end = Audio {
                    stream: t.stream.clone(),
                    seq: t.seq + 1,
                    rate: talk::RATE,
                    end: true,
                    mode: "cancel".into(),
                    screen: t.screen.clone(),
                    request: t.request.clone(),
                    ..Default::default()
                };
                drop(t);
                for h in hubs.iter() {
                    peers.send(Some(*h), &Msg::Audio(end.clone()));
                }
                eprintln!("perchd: push-to-talk cancelled");
            }
            ui.voice = None;
            ui.noting = false;
            Vec::new()
        }
    }
}

/// `perchd bench [frames] [theme]`: full redraws of a busy screen with a question on top.
fn bench(rot: u32, frames: usize, theme: Option<&str>) -> R<()> {
    let mut disp = Display::open(rot)?;
    let mut renderer = Renderer::new();
    let mut pm = Pixmap::new(W, H).ok_or("pixmap")?;
    let mut ui = Ui::new();
    let now = Instant::now();
    ui.apply(Msg::ScreenSet(Stats::screen()), 0, now);
    let mut stats = Stats { cpu_prev: (0, 0), frames: vec![8.0; 30] };
    ui.apply(stats.patch(), 0, now);
    if let Some(t) = theme.and_then(perch_proto::themes::builtin) {
        ui.apply(Msg::Theme(t), 0, now);
    }
    ui.apply(
        Msg::Request(perch_proto::Request {
            id: "bench".into(),
            source: "perchd bench".into(),
            title: "Benchmark frame".into(),
            detail: "Full-screen redraw: widgets, modal, text, rotation and vsync page flip.".into(),
            options: vec!["Approve".into(), "Deny".into(), "Always".into()],
            ..Default::default()
        }),
        0,
        now,
    );
    let (mut r, mut b, mut f) = (Vec::new(), Vec::new(), Vec::new());
    let t_all = Instant::now();
    for _ in 0..frames {
        let t0 = Instant::now();
        renderer.render(&ui, &mut pm, Instant::now());
        r.push(ms(t0));
        b.push(disp.blit(&pm));
        f.push(disp.flip()?);
    }
    let secs = t_all.elapsed().as_secs_f32();
    let stat = |v: &mut Vec<f32>| {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        (v.iter().sum::<f32>() / v.len() as f32, v[v.len() * 95 / 100])
    };
    println!("{frames} frames in {secs:.2}s = {:.1} fps (vsync {})", frames as f32 / secs, disp.use_flip);
    for (name, v) in [("render", &mut r), ("rotate+blit", &mut b), ("flip wait", &mut f)] {
        let (a, p95) = stat(v);
        println!("  {name:12} avg {a:6.2} ms  p95 {p95:6.2}");
    }
    Ok(())
}
