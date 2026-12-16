//! Designed agent screens. Every theme with its own look (all but Second Impact, which has
//! its own) draws the Bots screen as designed, on the whole screen, the way its Now Playing is
//! drawn. Object, Sleeve, the tiles (Daylight, Nightfall, Nocturnal) and Swiss put the agent in
//! Now Playing's places: its face where the cover goes, its name as the title, what it says
//! under it, and the same keys in the same slots (play becomes TALK, the arrows step through
//! your agents, the rest are LOG, NEW, STOP and MUTE).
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
use crate::fx::{rgba, Rgba};
use crate::icons;
use crate::np::{dither, ell, fit, frame, tw, tx, tx_center, tx_right, wrap, zone, Fit};
use crate::state::{Ui, VoiceUi};
use crate::text::{Fonts, BOLD, EXACT, NARROW, SANS, SEMI, STRONG};
use crate::theme::{mix, parse_hex, Rgb, Theme};
use crate::{H, W};

/// Whether the theme has its own agent screen.
pub(crate) fn designed(t: &Theme) -> bool {
    t.mode != "overhaul" && matches!(t.layout.as_str(), "object" | "sleeve" | "tiles" | "radio" | "swiss")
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
/// the mic when a finger comes down on it (and stops it on the next tap).
pub fn talk_zone(ui: &Ui) -> Option<[f32; 4]> {
    key_zone(ui, "talk")
}

/// CANCEL while you're dictating: the device throws the recording away.
pub fn cancel_zone(ui: &Ui) -> Option<[f32; 4]> {
    listening(ui).then(|| key_zone(ui, "cancel")).flatten()
}

fn key_zone(ui: &Ui, name: &str) -> Option<[f32; 4]> {
    if !ui.requests.is_empty() || ui.radial.is_some() || ui.standby.is_some() || ui.game.is_some() {
        return None;
    }
    let w = on_screen(ui)?;
    keys(&ui.theme, w, listening(ui)).into_iter().find(|(n, _)| *n == name).map(|(_, z)| zone(z))
}

/// Is the Car Thing's mic on for the agent (not for a quick note)?
pub(crate) fn listening(ui: &Ui) -> bool {
    matches!(ui.voice, Some(VoiceUi::Listening { .. })) && !ui.noting && ui.talking_to.is_none()
}

/// In a voice call with the agent (Grok Bot's voice chat): the module says so in its controls.
fn calling(w: &Widget) -> bool {
    w.controls.iter().any(|c| c == "calling")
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
    match name {
        "mute" => w.controls.iter().any(|c| c == "mute"),
        _ => true,
    }
}

/// Tap zones, at least a fingertip each. `listening`: the Car Thing's mic is on for the agent.
pub(crate) fn zones(t: &Theme, w: &Widget, listening: bool) -> Vec<(&'static str, [f32; 4])> {
    keys(t, w, listening).into_iter().map(|(n, z)| (n, zone(z))).collect()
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
    if ui.theme.layout == "radio" {
        radio(f, ui, sid, w, pm, now);
    } else {
        layouts(f, ui, sid, w, pm, now);
    }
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
    // fewer than five sit round the middle of the arc; the list runs up the arc, so turning the
    // knob clockwise (the next agent) moves the needle clockwise too
    let mid = SPAN.0 + SPAN.1 * (STATIONS - 1) as f32 / 2.0;
    mid - (k as f32 - (shown - 1) as f32 / 2.0) * SPAN.1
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
    let label = if calling(w) {
        if w.controls.iter().any(|c| c == "mic-muted") { "MIC OFF" } else { "MIC ON" }
    } else {
        match &ui.voice {
            Some(VoiceUi::Listening { .. }) => "TAP TO SEND",
            _ => "TAP TO TALK",
        }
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
            _ => "Tap TALK or hold Back to speak. Turn the knob for another agent.".to_string(),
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
                    tick(pm, deg - SPAN.1 * j as f32 / 6.0, false);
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
    for (name, z) in keys(t, w, listening(ui)).into_iter().skip(1) {
        let live = match name {
            "stop" => busy(st),
            _ => true,
        };
        let on = name == "mute" && muted;
        let c = if on { t.accent } else if live { t.dim } else { t.faint };
        frame(pm, z, 2.0, if on { t.accent } else { t.faint });
        let label = match name {
            "new" => "NEW",
            "stop" => "STOP",
            "log" => "LOG",
            "cancel" if calling(w) => "END CALL",
            "cancel" => "CANCEL",
            "call" => "CALL",
            _ if muted => "MUTED",
            _ => "MUTE",
        };
        tx_center(f, pm, SANS, 28.0, 0.0, label, z[0] + z[2] / 2.0, 410.0, c);
    }
}

// ---------------------------------------------------------------- the other themes

/// Now Playing's key slots, as the agent screen uses them: the same places in each theme, so
/// the big middle key (play there) is TALK here. The knob picks the agent, so the arrows' places
/// hold CANCEL (while you dictate, or to end a call) and CALL (agents you can call); in a call
/// the middle key mutes your mic.
fn agent_key(np: &str, w: &Widget, listening: bool) -> Option<&'static str> {
    let call = calling(w);
    let can_call = w.controls.iter().any(|c| c == "call");
    Some(match np {
        "library" => "log",
        "shuffle" => "new",
        "prev" if listening || call => "cancel",
        "prev" => return None,
        "toggle" if call => "call",
        "toggle" => "talk",
        "next" if can_call && !call && !listening => "call",
        "next" => return None,
        "repeat" => "stop",
        _ => "mute",
    })
}

/// Phosphor's band: TALK (or your mic, in a call), then NEW (CANCEL while you dictate, END CALL
/// in a call), STOP (CALL when there's nothing to stop and the agent takes calls), LOG, MUTE.
fn radio_key(i: usize, w: &Widget, listening: bool) -> &'static str {
    let call = calling(w);
    let can_call = w.controls.iter().any(|c| c == "call");
    match RADIO_KEYS[i].0 {
        "talk" if call => "call",
        "new" if listening || call => "cancel",
        "stop" if can_call && !call && !busy(&w.state) => "call",
        n => n,
    }
}

fn np_keys(t: &Theme) -> &'static [(&'static str, [f32; 4])] {
    match t.layout.as_str() {
        "object" => &crate::np::OBJECT_KEYS,
        "sleeve" => &crate::np::SLEEVE_KEYS,
        "tiles" => &crate::np::TILE_KEYS,
        "swiss" => &crate::np::SWISS_KEYS,
        _ => &[],
    }
}

/// The theme's keys for the agent screen, by name, where they're drawn.
fn keys(t: &Theme, w: &Widget, listening: bool) -> Vec<(&'static str, [f32; 4])> {
    if t.layout == "radio" {
        return (0..RADIO_KEYS.len()).map(|i| (radio_key(i, w, listening), RADIO_KEYS[i].1)).filter(|(n, _)| offers(w, n)).collect();
    }
    np_keys(t).iter().filter_map(|(n, z)| agent_key(n, w, listening).map(|k| (k, *z))).filter(|(n, _)| offers(w, n)).collect()
}

fn icon_of(name: &str, w: &Widget) -> &'static str {
    match name {
        "log" => "scroll-text",
        "new" => "message-square-plus",
        "cancel" if calling(w) => "phone-off",
        "cancel" => "circle-x",
        "call" if calling(w) && w.controls.iter().any(|c| c == "mic-muted") => "mic-off",
        "call" if calling(w) => "mic",
        "call" => "phone",
        "talk" => "mic",
        "stop" => "square",
        _ if w.controls.iter().any(|c| c == "muted") => "volume-x",
        _ => "volume-2",
    }
}

fn caption_of(name: &str, w: &Widget, latched: bool) -> &'static str {
    match name {
        "log" => "Log",
        "new" => "New",
        "cancel" if calling(w) => "End",
        "cancel" => "Cancel",
        "call" if calling(w) && w.controls.iter().any(|c| c == "mic-muted") => "Unmute",
        "call" if calling(w) => "Mute",
        "call" => "Call",
        "talk" if latched => "Send",
        "talk" => "Talk",
        "stop" => "Stop",
        _ if w.controls.iter().any(|c| c == "muted") => "Muted",
        _ => "Mute",
    }
}

/// What every layout shows, worked out once.
struct Agent {
    name: String,
    kind: String,
    st: &'static str,
    word: &'static str,
    call: Option<String>,
    answer: String,
    hint: bool,
    n: usize,
    sel: usize,
    tone: Rgb,
    latched: bool,
}

fn agent(ui: &Ui, sid: &str, w: &Widget, now: Instant) -> Agent {
    let st: &'static str = match state(ui, w) {
        "listening" => "listening",
        "hearing" => "hearing",
        "thinking" => "thinking",
        "talking" => "talking",
        "starting" => "starting",
        "error" => "error",
        _ => "idle",
    };
    let word = match st {
        "listening" => "Listening…",
        "hearing" => "Hearing you…",
        "thinking" => "Thinking…",
        "talking" => "Talking",
        "starting" => "Waking up…",
        "error" => "Can’t reach it",
        _ => "Ready",
    };
    let call = (busy(st) || matches!(st, "listening" | "hearing")).then(|| {
        let s = ui.call_secs(sid, &w.id, now).unwrap_or(0.0) as u32;
        if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
    });
    let text = w.text.trim();
    let (answer, hint) = if !text.is_empty() {
        (text.to_string(), false)
    } else if !w.sub.is_empty() {
        (w.sub.clone(), false)
    } else if st == "error" {
        ("It isn’t answering. Press the knob to try again.".to_string(), true)
    } else {
        ("Tap Talk, or hold Back, and speak.".to_string(), true)
    };
    let sel = w.sel.unwrap_or(0) as usize;
    Agent {
        name: if w.label.is_empty() { "Bot".into() } else { w.label.clone() },
        kind: w.items.get(sel).map(|i| i.sub.clone()).unwrap_or_default(),
        st,
        word,
        call,
        answer,
        hint,
        n: w.items.len().max(1),
        sel,
        tone: parse_hex(&w.tone).unwrap_or(ui.theme.accent),
        latched: matches!(ui.voice, Some(VoiceUi::Listening { latched: true, .. })),
    }
}

/// The answer in `max` lines of `maxw`: the newest words while it talks, else the start.
#[allow(clippy::too_many_arguments)]
fn answer_lines(f: &mut Fonts, face: usize, size: f32, a: &Agent, maxw: f32, max: usize) -> Vec<String> {
    let all = wrap(f, face, size, 0.0, &a.answer, maxw);
    if all.len() <= max {
        return all;
    }
    if a.st == "talking" {
        return all[all.len() - max..].to_vec();
    }
    let mut v = all[..max].to_vec();
    v[max - 1] = ell(f, face, size, 0.0, &format!("{}…", v[max - 1].trim_end()), maxw);
    v
}

/// The face, moving, as the layouts place it.
fn face_at(pm: &mut Pixmap, ui: &Ui, w: &Widget, a: &Agent, cx: f32, cy: f32, rad: f32, now: Instant) {
    let mut shown = w.clone();
    shown.state = match a.st {
        "hearing" => "thinking".into(),
        "idle" => String::new(),
        s => s.into(),
    };
    crate::bot::face_only(pm, &ui.theme, &shown, a.tone, cx, cy, rad, crate::bot::phase(now));
}

/// A soft round glow of the bot's colour behind its face.
fn halo(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, c: Rgb, strength: f32) {
    for i in 0..10 {
        let k = 1.0 - i as f32 / 10.0;
        circle(pm, cx, cy, r * k, c, (strength * 255.0 / 10.0) as u8);
    }
}

/// While you talk, the TALK key breathes.
fn talk_pulse(pm: &mut Pixmap, ui: &Ui, ks: &[(&str, [f32; 4])], a: &Agent, r: f32, now: Instant) {
    if a.st != "listening" {
        return;
    }
    let Some((_, z)) = ks.iter().find(|(n, _)| *n == "talk") else { return };
    let k = 0.5 + 0.5 * (crate::bot::phase(now) * 4.0).sin();
    let g = 4.0 + 6.0 * k;
    let [x, y, w, h] = *z;
    let rr = if r >= w / 2.0 - 0.5 { r + g } else { r + g * 0.6 };
    stroke_rrect(pm, x - g, y - g, w + 2.0 * g, h + 2.0 * g, rr, ui.theme.accent, (110.0 + 120.0 * k) as u8, 3.0);
}

fn layouts(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let a = agent(ui, sid, w, now);
    let ks = keys(t, w, listening(ui));
    let key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        ("agent-np", t.name.as_str(), t.layout.as_str(), t.bg, t.surface, t.raised, t.text, t.accent).hash(&mut h);
        (&w.label, &w.controls, w.sel, a.st == "error", a.latched, a.st == "listening", a.tone).hash(&mut h);
        for it in &w.items {
            (&it.label, &it.sub).hash(&mut h);
        }
        h.finish()
    };
    match t.layout.as_str() {
        "object" => {
            fx::layer(pm, key, |pm| object_still(f, ui, w, &a, &ks, pm));
            object_moving(f, ui, w, &a, &ks, pm, now);
        }
        "sleeve" => {
            fx::layer(pm, key, |pm| sleeve_still(f, ui, w, &a, &ks, pm));
            sleeve_moving(f, ui, w, &a, &ks, pm, now);
        }
        "tiles" => {
            fx::layer(pm, key, |pm| tiles_still(f, ui, w, &a, &ks, pm));
            tiles_moving(f, ui, w, &a, &ks, pm, now);
        }
        _ => {
            fx::layer(pm, key, |pm| swiss_still(f, ui, w, &a, &ks, pm));
            swiss_moving(f, ui, w, &a, &ks, pm, now);
        }
    }
}

// ---- Object: raised round keys, the face in the artwork's place, the roster round the knob

fn object_still(f: &mut Fonts, ui: &Ui, w: &Widget, a: &Agent, ks: &[(&str, [f32; 4])], pm: &mut Pixmap) {
    let t = &ui.theme;
    fx::backdrop(pm, t.bg, rgba(t.accent, 0x2E), 0.2, 0.3, 0.65, 0.8);
    fx::shadow(pm, 32.0, 32.0, 280.0, 280.0, 18.0, 0.0, 16.0, 32.0, 0.0, [0, 0, 0, 0x99]);
    fill_rrect(pm, 32.0, 32.0, 280.0, 280.0, 18.0, mix(t.raised, t.bg, 0.3), 255);
    halo(pm, 172.0, 172.0, 150.0, a.tone, 0.25);
    fx::inner(pm, 32.0, 32.0, 280.0, 280.0, 18.0, 0.0, 1.0, 0.0, [255, 255, 255, 0x26]);

    let right = 704.0;
    let s = ell(f, BOLD, 13.0, 1.4, &a.kind.to_uppercase(), right - 375.0);
    tx(f, pm, BOLD, 13.0, 1.4, &s, 375.0, 46.0, t.faint);
    let k = Fit { size: 58.0, one_min: 36.0, multi: 36.0, min: 36.0, lines: 1, tr_em: -1.6 / 58.0 };
    let (size, lines) = fit(f, BOLD, &a.name, right - 14.0 - 342.0, &k);
    let b = f.baseline(BOLD | EXACT, 58.0, 74.0, 0.0, 0);
    if let Some(l) = lines.first() {
        f.draw_t(pm, BOLD | EXACT, size, l, 342.0, b, t.text, size * k.tr_em);
    }

    // the roster as stations on the ring round the knob, the thumb on the one on screen
    let [kx, ky, kr] = t.keepout;
    if kr > 0.0 {
        let rm = kr + 20.0;
        if let Some(p) = arc_path(kx, ky, rm, -132.0, -104.0) {
            stroke(pm, &p, t.raised, 255, 8.0, false);
        }
        // the roster runs up the ring, so the knob turned clockwise moves the thumb clockwise
        let deg = |i: usize| 236.0 - 104.0 * (i as f32 + 0.5) / a.n as f32;
        let sw = 236.0 - deg(a.sel);
        if let Some(p) = arc_path(kx, ky, rm, -236.0, sw) {
            stroke(pm, &p, t.accent, 255, 8.0, false);
        }
        let at = |d: f32| {
            let r = (-d).to_radians();
            (kx + rm * r.cos(), ky + rm * r.sin())
        };
        if a.n <= 12 {
            for i in (0..a.n).filter(|i| *i != a.sel) {
                let (px, py) = at(deg(i));
                circle(pm, px, py, 5.0, t.faint, 255);
            }
        }
        let (px, py) = at(deg(a.sel));
        fx::shadow(pm, px - 9.0, py - 9.0, 18.0, 18.0, 9.0, 0.0, 2.0, 6.0, 0.0, [0, 0, 0, 0x80]);
        circle(pm, px, py, 9.0, t.text, 255);
    }

    let ac = t.accent;
    let (top, bottom) = (mix(t.raised, t.text, 0.045), mix(t.raised, t.bg, 0.3));
    let play_top = mix(ac, [255, 255, 255], 0.24);
    let play_bottom = [(ac[0] as f32 * 0.94) as u8, (ac[1] as f32 * 0.87) as u8, (ac[2] as f32 * 0.5) as u8];
    let ink = mix([0, 0, 0], ac, 0.1);
    for (name, z) in ks {
        let [bx, by, s, _] = *z;
        let r = s / 2.0;
        let main = *name == "talk";
        if main {
            fx::shadow(pm, bx, by, s, s, r, 0.0, 8.0, 18.0, 0.0, rgba(ac, 0x40));
            fx::vgrad_rrect(pm, bx, by, s, s, r, rgba(play_top, 255), rgba(play_bottom, 255));
        } else {
            fx::shadow(pm, bx, by, s, s, r, 0.0, 8.0, 18.0, 0.0, [0, 0, 0, 0x80]);
            fx::vgrad_rrect(pm, bx, by, s, s, r, rgba(top, 255), rgba(bottom, 255));
        }
        fx::inner(pm, bx, by, s, s, r, 0.0, 1.0, 0.0, [255, 255, 255, 0x1F]);
        let size = match *name {
            "talk" => 40.0,
            "prev" | "next" => 30.0,
            "log" | "mute" => 26.0,
            _ => 24.0,
        };
        let muted = *name == "mute" && w.controls.iter().any(|c| c == "muted");
        let c = if main { ink } else if muted { t.accent } else if *name == "cancel" && calling(w) { t.err } else { t.text };
        icons::centered(pm, icon_of(name, w), bx + r, by + r, size, c, 255);
    }
}

fn object_moving(f: &mut Fonts, ui: &Ui, w: &Widget, a: &Agent, ks: &[(&str, [f32; 4])], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let x = 344.0;
    let ph = crate::bot::phase(now);
    let live = matches!(a.st, "talking" | "listening");
    for (i, rest) in [8.0f32, 14.0, 10.0, 12.0].iter().enumerate() {
        let h = if live { 3.0 + 11.0 * (ph * (4.0 + i as f32 * 1.7) + i as f32 * 1.3).sin().abs() } else { *rest };
        fill_rrect(pm, x + i as f32 * 6.0, 62.0 - h, 3.0, h, 1.5, if live { t.accent } else { t.faint }, 255);
    }
    face_at(pm, ui, w, a, 172.0, 172.0, 84.0, now);
    let col = match a.st {
        "listening" | "hearing" | "talking" => t.accent,
        "error" => t.err,
        _ => t.dim,
    };
    tx(f, pm, STRONG, 24.0, 0.0, a.word, x, 150.0, col);
    let lines = answer_lines(f, SEMI, 18.0, a, 360.0, 4);
    for (i, l) in lines.iter().enumerate() {
        tx(f, pm, SEMI, 18.0, 0.0, l, x, 186.0 + i as f32 * 23.4, if a.hint { t.faint } else { t.text });
    }
    if let Some(c) = &a.call {
        tx(f, pm, BOLD, 13.0, 1.2, &format!("ON THE CALL  {c}"), x, 300.0, t.faint);
    }
    talk_pulse(pm, ui, ks, a, 52.0, now);
}

// ---- Sleeve: the face is the cover, the name set big, the keys a labelled spine

fn sleeve_still(f: &mut Fonts, ui: &Ui, w: &Widget, a: &Agent, ks: &[(&str, [f32; 4])], pm: &mut Pixmap) {
    let t = &ui.theme;
    rect(pm, 0.0, 0.0, W as f32, H as f32, t.bg, 255);
    fx::vgrad_rrect(pm, 0.0, 0.0, 368.0, 368.0, 0.0, rgba(mix(a.tone, t.bg, 0.55), 255), rgba(mix(a.tone, t.bg, 0.8), 255));
    let (x, right) = (392.0, 722.0);
    let side = if a.kind.is_empty() { format!("AGENT {:02} / {:02}", a.sel + 1, a.n) } else { format!("AGENT {:02} / {:02} · {}", a.sel + 1, a.n, a.kind.to_uppercase()) };
    let s = ell(f, STRONG, 13.0, 1.6, &side, right - x);
    tx(f, pm, STRONG, 13.0, 1.6, &s, x, 32.0, t.faint);
    rect(pm, x, 56.0, right - x, 1.0, t.line, 255);
    let up = a.name.to_uppercase();
    let tr_em = -1.0 / 104.0;
    let k = Fit { size: 104.0, one_min: 52.0, multi: 52.0, min: 52.0, lines: 1, tr_em };
    let (size, lines) = fit(f, NARROW, &up, right - 390.0, &k);
    if let Some(l) = lines.first() {
        let b = f.baseline(NARROW | EXACT, size, 66.0 + (104.0 - size) * 0.5, 0.88, 0);
        f.draw_t(pm, NARROW | EXACT, size, l, 390.0, b, t.text, size * tr_em);
    }
    // the roster on the time line: one stretch per agent, this one lit
    rect(pm, x, 356.0, 384.0, 1.0, t.line, 255);
    let seg = 384.0 / a.n as f32;
    rect(pm, x + seg * a.sel as f32, 355.0, seg, 3.0, t.accent, 255);

    rect(pm, 0.0, 368.0, W as f32, 1.0, t.line, 255);
    let ink = mix([0, 0, 0], t.accent, 0.11);
    for (i, (name, z)) in ks.iter().enumerate() {
        let main = *name == "talk";
        if i > 0 && !main && ks[i - 1].0 != "talk" {
            rect(pm, z[0], 392.0, 1.0, 64.0, t.line, 255);
        }
        if main {
            rect(pm, z[0], z[1], z[2], z[3], t.accent, 255);
        }
        let size = if main { 38.0 } else { 28.0 };
        let top = z[1] + (z[3] - size - 19.0) / 2.0;
        let cx = z[0] + z[2] / 2.0;
        let muted = *name == "mute" && w.controls.iter().any(|c| c == "muted");
        let c = if main { ink } else if muted { t.accent } else if *name == "cancel" && calling(w) { t.err } else { t.text };
        icons::draw(pm, icon_of(name, w), cx - size / 2.0, top, size, c, 255);
        let cap = match *name {
            "prev" => "PREV".to_string(),
            n => caption_of(n, w, a.latched).to_uppercase(),
        };
        tx_center(f, pm, STRONG, 10.0, 1.4, &cap, cx, top + size + 8.0, if main { ink } else { t.faint });
    }
}

fn sleeve_moving(f: &mut Fonts, ui: &Ui, w: &Widget, a: &Agent, ks: &[(&str, [f32; 4])], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let x = 392.0;
    face_at(pm, ui, w, a, 184.0, 184.0, 112.0, now);
    let col = match a.st {
        "listening" | "hearing" | "talking" => t.accent,
        "error" => t.err,
        _ => t.dim,
    };
    tx(f, pm, SEMI, 24.0, 0.0, a.word, x, 170.0, col);
    let lines = answer_lines(f, SANS, 18.0, a, 340.0, 4);
    for (i, l) in lines.iter().enumerate() {
        tx(f, pm, SANS, 18.0, 0.0, l, x, 208.0 + i as f32 * 24.3, if a.hint { t.dim } else { t.text });
    }
    if let Some(c) = &a.call {
        tx(f, pm, STRONG, 16.0, 0.0, c, x, 330.0, t.text);
        tx_right(f, pm, STRONG, 11.0, 1.4, "ON THE CALL", 771.0, 333.0, t.dim);
    }
    talk_pulse(pm, ui, ks, a, 0.0, now);
}

// ---- Daylight, Nightfall, Nocturnal: soft tiles

fn tiles_still(f: &mut Fonts, ui: &Ui, w: &Widget, a: &Agent, ks: &[(&str, [f32; 4])], pm: &mut Pixmap) {
    let t = &ui.theme;
    let light = t.light();
    let (art_sh, tile_sh, play_sh): (Rgba, Rgba, Rgba) = if light {
        ([27, 42, 68, 0x33], [27, 42, 68, 0x14], rgba(t.accent, 0x55))
    } else {
        ([0, 0, 0, 0x80], [0, 0, 0, 0x66], rgba(t.accent, 0x40))
    };
    let tint = if light { 0x1F as f32 / 255.0 } else { 0x24 as f32 / 255.0 };
    let ink = if light { [255, 255, 255] } else { mix([0, 0, 0], t.accent, 0.08) };
    rect(pm, 0.0, 0.0, W as f32, H as f32, t.bg, 255);

    fx::shadow(pm, 28.0, 28.0, 296.0, 296.0, 24.0, 0.0, 10.0, 24.0, 0.0, art_sh);
    fill_rrect(pm, 28.0, 28.0, 296.0, 296.0, 24.0, t.surface, 255);
    halo(pm, 176.0, 176.0, 150.0, a.tone, if t.name == "nocturnal" { 0.12 } else { 0.25 });

    fx::shadow(pm, 340.0, 28.0, 376.0, 168.0, 24.0, 0.0, 4.0, 14.0, 0.0, tile_sh);
    fill_rrect(pm, 340.0, 28.0, 376.0, 168.0, 24.0, t.surface, 255);
    let (x, inner) = (362.0, 332.0);
    let count = format!("{} / {}", a.sel + 1, a.n);
    let cnt_w = tw(f, STRONG, 13.0, 0.0, &count);
    let chip = if a.kind.is_empty() { "Agent".to_string() } else { a.kind.clone() };
    let chip = ell(f, STRONG, 13.0, 0.0, &chip, inner - 56.0 - cnt_w);
    let cw = 40.0 + tw(f, STRONG, 13.0, 0.0, &chip);
    fill_rrect(pm, x, 48.0, cw, 26.0, 13.0, mix(t.surface, t.accent, tint), 255);
    icons::draw(pm, "bot", 372.0, 54.0, 14.0, t.accent, 255);
    tx(f, pm, STRONG, 13.0, 0.0, &chip, 392.0, 53.0, t.accent);
    if a.n > 1 {
        tx_right(f, pm, STRONG, 13.0, 0.0, &count, x + inner, 53.0, t.faint);
    }
    let k = Fit { size: 44.0, one_min: 28.0, multi: 28.0, min: 28.0, lines: 1, tr_em: -1.0 / 44.0 };
    let (size, lines) = fit(f, BOLD, &a.name, inner, &k);
    if let Some(l) = lines.first() {
        let b = f.baseline(BOLD | EXACT, 44.0, 84.0, 0.0, 0);
        f.draw_t(pm, BOLD | EXACT, size, l, x, b, t.text, size * k.tr_em);
    }

    fx::shadow(pm, 340.0, 208.0, 376.0, 116.0, 24.0, 0.0, 4.0, 14.0, 0.0, tile_sh);
    fill_rrect(pm, 340.0, 208.0, 376.0, 116.0, 24.0, t.surface, 255);

    for (name, z) in ks {
        let [bx, by, bw, bh] = *z;
        let main = *name == "talk";
        let muted = *name == "mute" && w.controls.iter().any(|c| c == "muted");
        if main {
            fx::shadow(pm, bx, by, bw, bh, 22.0, 0.0, 8.0, 18.0, 0.0, play_sh);
            fill_rrect(pm, bx, by, bw, bh, 22.0, t.accent, 255);
        } else {
            fx::shadow(pm, bx, by, bw, bh, 22.0, 0.0, 4.0, 14.0, 0.0, tile_sh);
            fill_rrect(pm, bx, by, bw, bh, 22.0, if muted { mix(t.bg, t.accent, tint) } else { t.surface }, 255);
        }
        let c = if main { ink } else if muted { t.accent } else if *name == "cancel" && calling(w) { t.err } else { t.text };
        let cx = bx + bw / 2.0;
        if matches!(*name, "log" | "new" | "stop" | "mute") {
            icons::draw(pm, icon_of(name, w), cx - 14.0, by + 29.0, 28.0, c, 255);
            tx_center(f, pm, STRONG, 13.0, 0.0, caption_of(name, w, a.latched), cx, by + 63.0, t.dim);
        } else {
            let size = if main { 40.0 } else { 28.0 };
            icons::centered(pm, icon_of(name, w), cx, by + bh / 2.0, size, c, 255);
        }
    }
}

fn tiles_moving(f: &mut Fonts, ui: &Ui, w: &Widget, a: &Agent, ks: &[(&str, [f32; 4])], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    face_at(pm, ui, w, a, 176.0, 176.0, 92.0, now);
    if t.name == "nocturnal" {
        // at night the face would be the brightest thing in the room: take it down, as the cover is
        fill_rrect(pm, 28.0, 28.0, 296.0, 296.0, 24.0, t.bg, 0x6e);
    }
    let col = match a.st {
        "listening" | "hearing" | "talking" => t.accent,
        "error" => t.err,
        _ => t.dim,
    };
    let line = match &a.call {
        Some(c) => format!("{}  ·  {c} on the call", a.word),
        None => a.word.to_string(),
    };
    let s = ell(f, SEMI, 18.0, 0.0, &line, 332.0);
    tx(f, pm, SEMI, 18.0, 0.0, &s, 362.0, 147.0, col);
    let lines = answer_lines(f, SEMI, 16.0, a, 332.0, 3);
    for (i, l) in lines.iter().enumerate() {
        tx(f, pm, SEMI, 16.0, 0.0, l, 362.0, 226.0 + i as f32 * 20.8, if a.hint { t.faint } else { t.text });
    }
    talk_pulse(pm, ui, ks, a, 22.0, now);
}

// ---- Swiss: the name set huge on the grid, the face a small square, seven equal keys

fn swiss_still(f: &mut Fonts, ui: &Ui, w: &Widget, a: &Agent, ks: &[(&str, [f32; 4])], pm: &mut Pixmap) {
    let t = &ui.theme;
    tx(f, pm, STRONG, 14.0, 0.0, "Agents", 28.0, 16.0, t.text);
    let s = ell(f, SANS, 14.0, 0.0, &a.kind.replace(" · ", ", "), 240.0);
    tx(f, pm, SANS, 14.0, 0.0, &s, 154.0, 16.0, t.dim);
    tx(f, pm, SANS, 14.0, 0.0, &format!("{:02} / {:02}", a.sel + 1, a.n), 406.0, 16.0, t.dim);
    rect(pm, 28.0, 44.0, 712.0, 2.0, t.line, 255);
    let k = Fit { size: 118.0, one_min: 60.0, multi: 60.0, min: 60.0, lines: 1, tr_em: -6.0 / 118.0 };
    let (size, lines) = fit(f, STRONG, &a.name, 698.0, &k);
    if let Some(l) = lines.first() {
        let b = f.baseline(STRONG | EXACT, 118.0, 48.0, 0.0, 0);
        f.draw_t(pm, STRONG | EXACT, size, l, 22.0, b, t.text, size * k.tr_em);
    }
    rect(pm, 560.0, 180.0, 160.0, 160.0, t.surface, 255);
    rect(pm, 28.0, 328.0, 496.0, 2.0, t.line, 255);
    let seg = 496.0 / a.n as f32;
    rect(pm, 28.0 + seg * a.sel as f32, 326.0, seg, 6.0, t.accent, 255);
    for (name, z) in ks {
        let (cx, cy) = (z[0] + z[2] / 2.0, z[1] + z[3] / 2.0);
        if *name == "talk" {
            rect(pm, z[0], z[1], z[2], z[3], t.accent, 255);
            icons::centered(pm, "mic", cx, cy, 34.0, [255, 255, 255], 255);
            continue;
        }
        frame(pm, *z, 2.0, t.line);
        let label = caption_of(name, w, a.latched);
        let kc = if *name == "cancel" && calling(w) { t.err } else { t.text };
        icons::draw(pm, icon_of(name, w), cx - 14.0, z[1] + 19.5, 28.0, kc, 255);
        tx_center(f, pm, STRONG, 14.0, 0.0, label, cx, z[1] + 55.5, kc);
        if *name == "mute" && w.controls.iter().any(|c| c == "muted") {
            rect(pm, z[0] + z[2] - 16.0, z[1] + 6.0, 10.0, 10.0, t.accent, 255);
        }
    }
}

fn swiss_moving(f: &mut Fonts, ui: &Ui, w: &Widget, a: &Agent, ks: &[(&str, [f32; 4])], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    tx(f, pm, STRONG, 14.0, 0.0, &crate::np::clock(ui, now, false), 532.0, 16.0, t.text);
    let line = match &a.call {
        Some(c) => format!("{} — {c}", a.word.trim_end_matches('…')),
        None => a.word.to_string(),
    };
    let col = if a.st == "error" { t.accent } else { t.text };
    let s = ell(f, STRONG, 26.0, 0.0, &line, 516.0);
    tx(f, pm, STRONG, 26.0, 0.0, &s, 28.0, 196.0, col);
    let lines = answer_lines(f, SANS, 18.0, a, 500.0, 3);
    for (i, l) in lines.iter().enumerate() {
        tx(f, pm, SANS, 18.0, 0.0, l, 28.0, 230.0 + i as f32 * 24.3, t.dim);
    }
    // the face stays inside its small square: rings and all
    if let Some(mut sq) = Pixmap::new(160, 160) {
        let g = t.surface;
        sq.fill(tiny_skia::Color::from_rgba8(g[0], g[1], g[2], 255));
        face_at(&mut sq, ui, w, a, 80.0, 80.0, 58.0, now);
        pm.draw_pixmap(560, 180, sq.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    talk_pulse(pm, ui, ks, a, 0.0, now);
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
        assert!((station_deg(0, 5) - 224.7).abs() < 0.01);
        assert!((station_deg(4, 5) - 146.7).abs() < 0.01);
        // one sits in the middle
        assert!((station_deg(0, 1) - 185.7).abs() < 0.01);
    }

    #[test]
    fn every_layout_puts_talk_where_play_is() {
        let mut w = Widget { kind: "bot".into(), ..Default::default() };
        w.items = vec![Default::default(), Default::default()];
        w.controls = vec!["mute".into()];
        for layout in ["object", "sleeve", "tiles", "swiss"] {
            let t = Theme { layout: layout.into(), ..Theme::default() };
            let ks = keys(&t, &w, false);
            // the knob picks the agent: no arrows
            assert_eq!(ks.len(), 5, "{layout}");
            assert!(!ks.iter().any(|(n, _)| matches!(*n, "prev" | "next")), "{layout}");
            let play = np_keys(&t).iter().find(|(n, _)| *n == "toggle").unwrap().1;
            assert_eq!(ks.iter().find(|(n, _)| *n == "talk").unwrap().1, play, "{layout}");
        }
    }

    #[test]
    fn cancel_while_dictating_and_call_keys_for_agents_that_take_calls() {
        let t = Theme { layout: "object".into(), ..Theme::default() };
        let mut w = Widget { kind: "bot".into(), ..Default::default() };
        let names = |w: &Widget, l: bool| keys(&t, w, l).into_iter().map(|(n, _)| n).collect::<Vec<_>>();
        assert!(!names(&w, false).contains(&"cancel"));
        assert!(names(&w, true).contains(&"cancel"));
        assert!(!names(&w, false).contains(&"call"));
        w.controls = vec!["call".into()];
        assert!(names(&w, false).contains(&"call"));
        // in a call: the middle key is your mic, CANCEL ends it, no TALK
        w.controls = vec!["call".into(), "calling".into()];
        let n = names(&w, false);
        assert!(n.contains(&"cancel") && n.contains(&"call") && !n.contains(&"talk"));
        let radio = Theme { layout: "radio".into(), ..Theme::default() };
        let n: Vec<_> = keys(&radio, &w, false).into_iter().map(|(n, _)| n).collect();
        assert_eq!(n[0], "call");
        assert!(n.contains(&"cancel"));
    }

    #[test]
    fn the_keys_are_a_fingertip_and_clear_the_knob() {
        let radio = Theme { layout: "radio".into(), ..Theme::default() };
        let mut w = Widget { kind: "bot".into(), ..Default::default() };
        assert_eq!(zones(&radio, &w, false).len(), 4);
        w.controls = vec!["mute".into()];
        let z = zones(&radio, &w, false);
        assert_eq!(z.len(), 5);
        for (_, r) in z {
            assert!(r[2] >= 64.0 && r[3] >= 64.0);
            // the knob's keep-out circle: [912, 148] radius 176
            let (cx, cy) = (r[0] + r[2], r[1]);
            assert!(((cx - 912.0).powi(2) + (cy - 148.0).powi(2)).sqrt() > 176.0);
        }
    }
}
