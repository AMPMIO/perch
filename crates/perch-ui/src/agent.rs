//! Designed agent screens. A theme with its own look draws the Bots screen as designed, on the
//! whole screen, the way its Now Playing is drawn.
//!
//! Phosphor's is a call on a field radio: the agent's face in the CRT window, a transmit meter,
//! the call time as the big readout, the answer as subtitles, keys along the bottom, and the
//! roster as stations round the knob with the needle on the one you're talking to.
//!
//! The keys: TALK (hold it and speak, or tap it to talk until you tap it again; Back still works),
//! NEW CALL, STOP, LOG, and MUTE when the bot reads its answers aloud. TALK is handled on the
//! device (it starts the mic); the others reach the module as taps on `<widget>#new`, `#stop`,
//! `#log` and `#mute`.

use std::time::Instant;

use perch_proto::Widget;
use tiny_skia::{Pixmap, PixmapPaint, Transform};

use crate::draw::*;
use crate::fx;
use crate::np::{dither, ell, frame, tw, tx, tx_center, tx_right, wrap, zone};
use crate::state::{Ui, VoiceUi};
use crate::text::{Fonts, SANS};
use crate::theme::{mix, parse_hex, Rgb, Theme};
use crate::{H, W};

/// Whether the theme has its own agent screen.
pub(crate) fn designed(t: &Theme) -> bool {
    t.mode != "overhaul" && t.layout == "radio"
}

/// Whether the design draws this widget: a theme with a design, and the bot has the screen.
pub(crate) fn applies(t: &Theme, r: [f32; 4]) -> bool {
    designed(t) && r[2] >= W as f32 - 1.0 && r[3] >= H as f32 - 1.0
}

/// The bot widget on the current screen, when the design is drawing it.
fn on_screen(ui: &Ui) -> Option<&Widget> {
    let s = ui.current_screen()?;
    let w = s.widgets.first()?;
    (designed(&ui.theme) && s.widgets.len() == 1 && w.kind == "bot").then_some(w)
}

/// The TALK key, while the designed agent screen is up and nothing covers it: the device starts
/// the mic when a finger comes down on it.
pub fn talk_zone(ui: &Ui) -> Option<[f32; 4]> {
    if !ui.requests.is_empty() || ui.radial.is_some() || ui.standby.is_some() || ui.game.is_some() {
        return None;
    }
    on_screen(ui)?;
    Some(zone(RADIO_KEYS[0].1))
}

/// Whether the designed agent screen is showing (its own design shows listening, so the device's
/// listening overlay stays out of its way).
pub(crate) fn showing(ui: &Ui) -> bool {
    ui.requests.is_empty() && ui.standby.is_none() && on_screen(ui).is_some()
}

const RADIO_KEYS: [(&str, [f32; 4]); 5] = [
    ("talk", [28.0, 400.0, 262.0, 56.0]),
    ("new", [300.0, 400.0, 150.0, 56.0]),
    ("stop", [460.0, 400.0, 110.0, 56.0]),
    ("log", [580.0, 400.0, 100.0, 56.0]),
    ("mute", [690.0, 400.0, 100.0, 56.0]),
];

fn offers(w: &Widget, name: &str) -> bool {
    name != "mute" || w.controls.iter().any(|c| c == "mute")
}

/// Tap zones, at least a fingertip each.
pub(crate) fn zones(w: &Widget) -> Vec<(&'static str, [f32; 4])> {
    RADIO_KEYS.iter().filter(|(n, _)| offers(w, n)).map(|(n, z)| (*n, zone(*z))).collect()
}

/// What the bot is doing, as the screen shows it: the device knows first when you're talking.
fn state<'a>(ui: &Ui, w: &'a Widget) -> &'a str {
    match &ui.voice {
        Some(VoiceUi::Listening { .. }) if !ui.noting => "listening",
        Some(VoiceUi::Thinking { .. }) if !ui.noting => "hearing",
        _ => w.state.as_str(),
    }
}

fn busy(state: &str) -> bool {
    matches!(state, "thinking" | "talking")
}

pub(crate) fn draw(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, pm: &mut Pixmap, now: Instant) {
    radio(f, ui, sid, w, pm, now);
}

// ---------------------------------------------------------------- Phosphor

/// The station angles round the knob (degrees, counter-clockwise from 3 o'clock): five fit
/// between 146.7 and 224.7 as designed, more scroll past the needle.
const STATIONS: usize = 5;
const SPAN: (f32, f32) = (146.7, 19.5);

fn visible(n: usize, sel: usize) -> (usize, usize) {
    let shown = n.min(STATIONS);
    let first = sel.saturating_sub(STATIONS / 2).min(n - shown);
    (first, shown)
}

fn station_deg(k: usize, shown: usize) -> f32 {
    // fewer than five sit round the middle of the arc
    let mid = SPAN.0 + SPAN.1 * (STATIONS - 1) as f32 / 2.0;
    mid + (k as f32 - (shown - 1) as f32 / 2.0) * SPAN.1
}

fn channel(ui: &Ui, sid: &str) -> usize {
    ui.nav_list().iter().position(|s| s == sid).map(|i| i + 1).unwrap_or(1)
}

/// Everything the still layer shows: theme, roster, the bot on air, the keys, the channel.
fn still_key(ui: &Ui, w: &Widget, ch: usize, state: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let t = &ui.theme;
    ("agent", t.layout.as_str(), t.font.as_str(), t.bg, t.raised, t.line, t.text, t.dim, t.faint, t.accent, t.warn, t.err).hash(&mut h);
    t.keepout.map(|v| v as i32).hash(&mut h);
    let talking_to_it = matches!(state, "listening" | "hearing");
    (&w.label, &w.controls, w.sel, ch, busy(state), state == "error", talking_to_it).hash(&mut h);
    for it in &w.items {
        (&it.label, &it.sub).hash(&mut h);
    }
    h.finish()
}

fn radio(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, pm: &mut Pixmap, now: Instant) {
    let ch = channel(ui, sid);
    let st = state(ui, w);
    fx::layer(pm, still_key(ui, w, ch, st), |pm| radio_still(f, ui, w, pm, ch, st));
    let t = &ui.theme;
    let ph = crate::bot::phase(now);
    let blink = (ph * 2.0) as i32 % 2 == 0;
    let name = if w.label.is_empty() { "BOT".to_string() } else { w.label.to_uppercase() };

    // the lamp and the clock
    let lamp = match st {
        "listening" => t.warn,
        "talking" | "thinking" | "hearing" | "starting" if blink => t.accent,
        "error" if blink => t.err,
        _ => t.raised,
    };
    rect(pm, 20.0, 12.0, 12.0, 12.0, lamp, 255);
    tx(f, pm, SANS, 22.0, 0.0, &crate::np::clock(ui, now, true), 612.0, 4.0, t.dim);

    // the face in the window, through the CRT's dither
    portrait(ui, w, st, pm, ph);

    // the transmit meter: your voice while you talk, its voice while it talks, a scan while it thinks
    let level = match (st, &ui.voice) {
        ("listening", Some(VoiceUi::Listening { level, .. })) => (level * 1.6).clamp(0.08, 1.0),
        // listening on another device (the Mac's mic): a voice-like wobble
        ("listening", _) => 0.62 + 0.2 * ((ph * 6.1).sin() * 0.7 + (ph * 10.7).sin() * 0.3),
        ("talking", _) => 0.55 + 0.3 * ((ph * 7.3).sin() * 0.6 + (ph * 12.1).sin() * 0.4),
        _ => 0.0,
    };
    let lit = (level * 14.0).round() as usize;
    let scan = (st == "thinking" || st == "hearing" || st == "starting").then(|| ((ph * 9.0) as usize) % 14);
    for i in 0..14 {
        let on = i < lit || scan == Some(i);
        let h = if i < lit {
            8.0 + 27.0 * (0.35 + 0.65 * (ph * (5.0 + i as f32 * 1.9) + i as f32 * 2.3).sin().abs()) * level.max(0.4)
        } else if scan == Some(i) {
            22.0
        } else {
            6.6 + 3.3 * (2.0 - (i as f32 - lit as f32)).max(0.0) * if lit > 0 { 1.0 } else { 0.0 }
        };
        let x = 322.0 + i as f32 * 14.0;
        rect(pm, x, 82.0 - h, 9.0, h, if on { t.warn } else { t.raised }, 255);
        frame(pm, [x, 82.0 - h, 9.0, h], 1.0, t.line);
    }

    // the big readout: the call's time on air, or the local time while it stands by
    let (tag, readout) = match st {
        "error" => ("NO SIGNAL", "--:--".to_string()),
        s if busy(s) || matches!(s, "listening" | "hearing") => {
            let secs = ui.call_secs(sid, &w.id, now).unwrap_or(0.0) as u32;
            let s = if secs >= 3600 { format!("{}:{:02}", secs / 3600, secs / 60 % 60) } else { format!("{:02}:{:02}", secs / 60, secs % 60) };
            ("CALL TIME", s)
        }
        _ => ("LOCAL TIME", crate::np::clock(ui, now, false)),
    };
    tx(f, pm, SANS, 20.0, 0.0, &format!("CH-{ch:02} · {tag}"), 286.0, 96.0, t.faint);
    let mut size = 150.0;
    while size > 80.0 && tw(f, SANS, size, 2.0, &readout) > 344.0 {
        size -= 4.0;
    }
    tx(f, pm, SANS, size, 2.0, &readout, 306.0, 100.0 + (150.0 - size) / 2.0, t.accent);

    // what it's doing, and the questions waiting for you
    let (word, col) = match st {
        "listening" => ("● LISTENING TO YOU".to_string(), t.warn),
        "hearing" => ("● HEARING YOU".to_string(), t.warn),
        "thinking" => ("● THINKING".to_string(), t.accent),
        "talking" => (format!("● {name} TALKING"), t.warn),
        "starting" => ("● TUNING IN".to_string(), t.dim),
        "error" => ("● NO SIGNAL".to_string(), t.err),
        _ => ("● STANDING BY".to_string(), t.dim),
    };
    let word = ell(f, SANS, 22.0, 0.0, &word, 236.0);
    tx(f, pm, SANS, 22.0, 0.0, &word, 314.0, 254.0, col);
    let waiting = ui.requests.len() + ui.held.len() + ui.snoozed.len();
    if waiting > 0 {
        tx(f, pm, SANS, 20.0, 0.0, &format!("{waiting} WAITING"), 560.0, 254.0, t.dim);
    }

    // subtitles
    subtitles(f, ui, w, st, &name, blink, pm);

    // TALK, the one key that follows your voice
    let [x, y, bw, bh] = RADIO_KEYS[0].1;
    rect(pm, x, y, bw, bh, t.accent, 255);
    let label = match &ui.voice {
        Some(VoiceUi::Listening { latched: true, .. }) => "TAP TO SEND",
        Some(VoiceUi::Listening { .. }) => "LET GO TO SEND",
        _ => "HOLD TO TALK",
    };
    tx_center(f, pm, SANS, 28.0, 0.0, label, x + bw / 2.0, 410.0, t.bg);
}

/// The face (or the bot's picture, when it has one), dithered like the radio's other pictures.
fn portrait(ui: &Ui, w: &Widget, st: &str, pm: &mut Pixmap, ph: f32) {
    let t = &ui.theme;
    let z = [30.0, 52.0, 212.0, 212.0];
    match ui.images.get(&w.image) {
        Some(i) => fx::art(pm, &i.pm, z[0], z[1], z[2], z[3], 0.0),
        None => {
            let c = parse_hex(&w.tone).unwrap_or(t.accent);
            let (cx, cy, rad) = (z[2] / 2.0, z[3] / 2.0 + 4.0, 70.0);
            let bg = mix(t.bg, t.surface, 0.5);
            thread_local! {
                static GROUND: std::cell::RefCell<Option<((Rgb, Rgb), Pixmap)>> = const { std::cell::RefCell::new(None) };
            }
            let Some(mut win) = GROUND.with(|g| {
                let mut g = g.borrow_mut();
                if g.as_ref().is_none_or(|(k, _)| *k != (c, bg)) {
                    let mut p = Pixmap::new(z[2] as u32, z[3] as u32)?;
                    p.fill(tiny_skia::Color::from_rgba8(bg[0], bg[1], bg[2], 255));
                    glow(&mut p, cx - rad - 10.0, cy - rad - 10.0, rad * 2.0 + 20.0, rad * 2.0 + 20.0, rad + 10.0, c, 0.35);
                    *g = Some(((c, bg), p));
                }
                g.as_ref().map(|(_, p)| p.clone())
            }) else {
                return;
            };
            let mut shown = w.clone();
            shown.state = match st {
                "hearing" => "thinking".into(),
                s => s.into(),
            };
            crate::bot::face_only(&mut win, t, &shown, c, cx, cy, rad, ph);
            pm.draw_pixmap(z[0] as i32, z[1] as i32, win.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
    }
    dither(pm, z, mix(t.bg, t.surface, 0.5), mix(t.accent, [255, 255, 255], 0.25));
}

/// Two lines across the band: the answer as it comes in (newest words while it talks), what it's
/// working on, or what to do.
#[allow(clippy::too_many_arguments)]
fn subtitles(f: &mut Fonts, ui: &Ui, w: &Widget, st: &str, name: &str, blink: bool, pm: &mut Pixmap) {
    let t = &ui.theme;
    let maxw = 728.0;
    let reply = w.text.trim();
    let (lines, col): (Vec<String>, _) = if !reply.is_empty() && st != "error" {
        let all = wrap(f, SANS, 30.0, 0.0, &format!("{name}: {reply}"), maxw - 14.0);
        if all.len() <= 2 {
            (all, t.text)
        } else if st == "talking" {
            (all[all.len() - 2..].to_vec(), t.text)
        } else {
            let mut v = all[..2].to_vec();
            v[1] = ell(f, SANS, 30.0, 0.0, &format!("{}…", v[1].trim_end()), maxw);
            (v, t.text)
        }
    } else {
        let s = match st {
            "listening" => "Go ahead.".to_string(),
            "hearing" => "…".to_string(),
            "error" => format!("{name} isn't answering. Press the knob to try again."),
            "starting" => format!("Tuning in to {name}…"),
            _ if !w.sub.is_empty() => w.sub.clone(),
            _ => "Hold TALK or Back and speak. Turn the knob for another agent.".to_string(),
        };
        let mut v = wrap(f, SANS, 30.0, 0.0, &s, maxw);
        v.truncate(2);
        (v, if st == "thinking" || w.sub.is_empty() { t.dim } else { t.text })
    };
    for (i, l) in lines.iter().enumerate() {
        tx(f, pm, SANS, 30.0, 0.0, l, 36.0, 322.0 + i as f32 * 32.0, col);
    }
    // the cursor while words are still arriving
    if blink && matches!(st, "talking" | "thinking" | "listening") {
        let (i, last) = lines.iter().enumerate().last().map(|(i, l)| (i, l.as_str())).unwrap_or((0, ""));
        let x = 36.0 + tw(f, SANS, 30.0, 0.0, last);
        tx(f, pm, SANS, 30.0, 0.0, "_", x, 322.0 + i as f32 * 32.0, t.text);
    }
}

fn radio_still(f: &mut Fonts, ui: &Ui, w: &Widget, pm: &mut Pixmap, ch: usize, st: &str) {
    let t = &ui.theme;
    rect(pm, 0.0, 0.0, W as f32, H as f32, t.bg, 255);
    let sel = w.sel.unwrap_or(0) as usize;
    let name = if w.label.is_empty() { "BOT".to_string() } else { w.label.to_uppercase() };
    let about = w.items.get(sel).map(|i| i.sub.to_uppercase()).unwrap_or_default();

    // the status line: transmitting while you talk, receiving otherwise
    let dir = match st {
        "listening" | "hearing" => "TX",
        "error" => "--",
        _ => "RX",
    };
    let line = if about.is_empty() { format!("{dir}   CH-{ch:02} AGENTS   {name}") } else { format!("{dir}   CH-{ch:02} AGENTS   {name} · {about}") };
    let line = ell(f, SANS, 22.0, 0.0, &line, 560.0);
    tx(f, pm, SANS, 22.0, 0.0, &line, 40.0, 4.0, t.accent);
    rect(pm, 20.0, 32.0, 708.0, 1.0, t.line, 255);

    // the picture window
    frame(pm, [18.0, 40.0, 236.0, 236.0], 2.0, t.faint);
    frame(pm, [26.0, 48.0, 220.0, 220.0], 1.0, t.line);
    for (cx, cy) in [(18.0, 40.0), (246.0, 40.0), (18.0, 268.0), (246.0, 268.0)] {
        rect(pm, cx, cy, 8.0, 8.0, t.accent, 255);
    }
    let kind = about.split(" · ").next().unwrap_or("").to_string();
    let caption = if kind.is_empty() { name.clone() } else { format!("{name} / {kind}") };
    let caption = ell(f, SANS, 18.0, 0.0, &caption, 236.0);
    tx(f, pm, SANS, 18.0, 0.0, &caption, 20.0, 280.0, t.faint);
    tx(f, pm, SANS, 20.0, 0.0, if dir == "TX" { "TX" } else { "RX" }, 286.0, 56.0, t.faint);

    // the stations round the knob, the needle on the one on air
    let [kx, ky, kr] = t.keepout;
    let n = w.items.len();
    if kr > 0.0 && n > 0 {
        let at = |deg: f32, r: f32| {
            let a = deg.to_radians();
            (kx + r * a.cos(), ky - r * a.sin())
        };
        let (first, shown) = visible(n, sel.min(n - 1));
        let tick = |pm: &mut Pixmap, deg: f32, long: bool| {
            if let Some(p) = polyline(&[at(deg, kr + 10.0), at(deg, kr + if long { 30.0 } else { 18.0 })]) {
                stroke(pm, &p, t.faint, 255, 2.0, false);
            }
        };
        for k in 0..shown {
            let deg = station_deg(k, shown);
            tick(pm, deg, true);
            if k + 1 < shown {
                for j in 1..6 {
                    tick(pm, deg + SPAN.1 * j as f32 / 6.0, false);
                }
            }
            let i = first + k;
            let (lx, ly) = at(deg, kr + 44.0);
            let label = ell(f, SANS, 18.0, 0.0, &w.items[i].label.to_uppercase(), 120.0);
            tx_right(f, pm, SANS, 18.0, 0.0, &label, lx, ly - 9.0, if i == sel { t.accent } else { t.faint });
            if i == sel {
                if let Some(p) = polyline(&[at(deg, kr), at(deg, kr + 36.0)]) {
                    stroke(pm, &p, t.accent, 255, 4.0, false);
                }
            }
        }
    }

    // the band and its keys
    frame(pm, [18.0, 312.0, 764.0, 156.0], 2.0, t.faint);
    let muted = w.controls.iter().any(|c| c == "muted");
    for (name, z) in RADIO_KEYS.iter().skip(1) {
        if !offers(w, name) {
            continue;
        }
        let live = match *name {
            "stop" => busy(st),
            _ => true,
        };
        let on = *name == "mute" && muted;
        let c = if on { t.accent } else if live { t.dim } else { t.faint };
        frame(pm, *z, 2.0, if on { t.accent } else { t.faint });
        let label = match *name {
            "new" => "NEW CALL",
            "stop" => "STOP",
            "log" => "LOG",
            _ if muted => "MUTED",
            _ => "MUTE",
        };
        tx_center(f, pm, SANS, 28.0, 0.0, label, z[0] + z[2] / 2.0, 410.0, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stations_stay_on_the_arc_and_follow_the_needle() {
        assert_eq!(visible(3, 1), (0, 3));
        assert_eq!(visible(8, 0), (0, 5));
        assert_eq!(visible(8, 4), (2, 5));
        assert_eq!(visible(8, 7), (3, 5));
        // five stations span the designed arc
        assert!((station_deg(0, 5) - 146.7).abs() < 0.01);
        assert!((station_deg(4, 5) - 224.7).abs() < 0.01);
        // one sits in the middle
        assert!((station_deg(0, 1) - 185.7).abs() < 0.01);
    }

    #[test]
    fn the_keys_are_a_fingertip_and_clear_the_knob() {
        let mut w = Widget { kind: "bot".into(), ..Default::default() };
        assert_eq!(zones(&w).len(), 4);
        w.controls = vec!["mute".into()];
        let z = zones(&w);
        assert_eq!(z.len(), 5);
        for (_, r) in z {
            assert!(r[2] >= 64.0 && r[3] >= 64.0);
            // the knob's keep-out circle: [912, 148] radius 176
            let (cx, cy) = (r[0] + r[2], r[1]);
            assert!(((cx - 912.0).powi(2) + (cy - 148.0).powi(2)).sqrt() > 176.0);
        }
    }
}
