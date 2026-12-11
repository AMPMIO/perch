//! perchd on the device: display + input + protocol server around a perch_ui::Ui.

mod display;
mod input;
mod net;
mod talk;

use std::collections::HashSet;
use std::error::Error;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;
use perch_proto::{Audio, Msg, Patch, Screen, Widget, DEVICE_PORT};
use perch_ui::state::VoiceUi;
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
        Some("bench") => bench(rot, args.get(2).and_then(|v| v.parse().ok()).unwrap_or(240)),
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
        if ptt.pending() {
            wait = wait.min(Duration::from_millis(25));
        }
        let mut dirty = false;
        let mut handle = |ev: Ev, ui: &mut Ui, dirty: &mut bool| {
            let now = Instant::now();
            let outs = match ev {
                Ev::Key(k) => {
                    eprintln!("perchd: input {k:?} on {}", ui.current.as_deref().unwrap_or("-"));
                    ui.key(k, now)
                }
                Ev::Touch(t) => {
                    ui.touch = t;
                    Vec::new()
                }
                Ev::Back(down) => {
                    let a = if down { ptt.down(now) } else { ptt.up(now) };
                    run_act(a, &mut ptt, ui, &hubs, &peers, &tx, now)
                }
                Ev::Audio { stream, pcm, level } => {
                    if let Some(t) = ptt.talk.as_mut().filter(|t| t.stream == stream) {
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
                Ev::Msg { conn, msg } => {
                    if let Msg::Hello(h) = &msg {
                        if h.role == "hub" {
                            hubs.insert(conn);
                        }
                    }
                    ui.apply(msg, conn, now)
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
        let a = ptt.poll(now);
        if !matches!(a, talk::Act::Nothing) {
            for o in run_act(a, &mut ptt, &mut ui, &hubs, &peers, &tx, now) {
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
        }
        for o in ui.tick(now) {
            peers.send(o.to, &o.msg);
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
            let screen = ui.current.clone().unwrap_or_default();
            let request = ui.requests.front().filter(|p| !p.req.no_voice).map(|p| p.req.id.clone()).unwrap_or_default();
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
    }
}

fn bench(rot: u32, frames: usize) -> R<()> {
    let mut disp = Display::open(rot)?;
    let mut renderer = Renderer::new();
    let mut pm = Pixmap::new(W, H).ok_or("pixmap")?;
    let mut ui = Ui::new();
    let now = Instant::now();
    ui.apply(Msg::ScreenSet(Stats::screen()), 0, now);
    let mut stats = Stats { cpu_prev: (0, 0), frames: vec![8.0; 30] };
    ui.apply(stats.patch(), 0, now);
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
