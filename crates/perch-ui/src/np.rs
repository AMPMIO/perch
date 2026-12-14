//! Now Playing in each theme family's own layout, drawn to the Pen designs (perch-design,
//! page "Directions"). Positions, sizes, weights, letter spacing, colours, shadows and icons are
//! the design's own numbers. The theme's `layout` picks one:
//!
//! - object: raised round controls, and a progress ring that hugs the knob
//! - sleeve: artwork flush to the corner, big condensed title, a spine of labelled controls
//! - tiles:  soft rounded tiles (Daylight and Nightfall)
//! - radio:  a CRT field radio: dithered picture window, big readout, the knob as a tuning dial
//! - swiss:  a poster: huge flush-left title, hairline bar, seven equal squares
//!
//! The layouts own the whole 800 x 480 screen (no header, see `render::fullbleed`). Real tracks
//! are messier than the design's, so each layout fits long titles (smaller, then two lines, then
//! an ellipsis) and keeps every line clear of the knob. Every tap zone is at least `TOUCH` px on
//! its short side, even where the drawn key is smaller (Phosphor's 56 px keys).

use std::time::Instant;

use perch_proto::Widget;
use tiny_skia::Pixmap;

use crate::draw::*;
use crate::fx::{self, rgba, Rgba};
use crate::icons;
use crate::render::{band, fmt_time, NpGeom};
use crate::state::Ui;
use crate::text::{Fonts, BOLD, EXACT, NARROW, SANS, SEMI, STRONG};
use crate::theme::{mix, Rgb, Theme};
use crate::{H, W};

/// The smallest tap target on the device, in pixels: the screen is 800 x 480 on about four
/// inches, so 64 px is roughly 7 mm, a comfortable fingertip.
pub const TOUCH: f32 = 64.0;

/// Whether the theme has its own Now Playing layout (Second Impact's is in `si`).
pub(crate) fn styled(t: &Theme) -> bool {
    t.mode == "overhaul" || matches!(t.layout.as_str(), "object" | "sleeve" | "tiles" | "radio" | "swiss")
}

/// Whether the design layout draws this widget: a styled theme, and the widget has the screen.
pub(crate) fn applies(t: &Theme, r: [f32; 4]) -> bool {
    styled(t) && r[2] >= W as f32 - 1.0 && r[3] >= H as f32 - 1.0
}

// ---------------------------------------------------------------- data

/// What the layouts show, pulled out of the widget once. Album, year, track number and up next
/// ride in `items` (see the SDK's `nowplaying`): items[0] is the album (`sub` the year, `value`
/// "3/9"), items[1] what plays next.
pub(crate) struct Track<'a> {
    pub(crate) title: &'a str,
    pub(crate) artist: &'a str,
    pub(crate) album: &'a str,
    pub(crate) year: &'a str,
    pub(crate) num: Option<(u32, u32)>,
    pub(crate) next: &'a str,
    /// "Spotify" and "Studio Mac" from the label "Spotify · Studio Mac"
    pub(crate) app: &'a str,
    pub(crate) host: &'a str,
    pub(crate) playing: bool,
    pub(crate) live: bool,
    pub(crate) pos: f32,
    pub(crate) dur: f32,
    pub(crate) frac: f32,
}

pub(crate) fn track<'a>(ui: &Ui, sid: &str, w: &'a Widget, now: Instant) -> Track<'a> {
    let live = !w.text.is_empty();
    let first = w.items.first();
    let num = first.and_then(|i| {
        let (a, b) = i.value.split_once('/').unwrap_or((i.value.as_str(), "0"));
        Some((a.trim().parse().ok()?, b.trim().parse().unwrap_or(0)))
    });
    let (app, host) = w.label.split_once(" · ").unwrap_or((w.label.as_str(), ""));
    let dur = w.max.unwrap_or(0.0);
    let pos = ui.media_position(sid, w, now);
    Track {
        title: if live { w.text.as_str() } else { "Nothing playing" },
        artist: w.sub.as_str(),
        album: first.map(|i| i.label.as_str()).unwrap_or(""),
        year: first.map(|i| i.sub.as_str()).unwrap_or(""),
        num,
        next: w.items.iter().skip(1).find(|i| i.value == "next").map(|i| i.label.as_str()).unwrap_or(""),
        app,
        host,
        playing: w.playing == Some(true),
        live,
        pos,
        dur,
        frac: if dur > 0.0 { (pos / dur).clamp(0.0, 1.0) } else { 0.0 },
    }
}

pub(crate) fn active(w: &Widget, name: &str) -> bool {
    match name {
        "shuffle" => matches!(w.shuffle.as_str(), "on" | "smart"),
        "repeat" => matches!(w.repeat.as_str(), "one" | "all"),
        _ => false,
    }
}

/// The controls this widget offers.
pub(crate) fn offers(w: &Widget, name: &str) -> bool {
    matches!(name, "prev" | "toggle" | "next") || w.controls.iter().any(|c| c == name)
}

/// The Lucide icon for a control.
fn icon_for(w: &Widget, name: &str) -> &'static str {
    match name {
        "library" => "library-big",
        "shuffle" => "shuffle",
        "prev" => "skip-back",
        "toggle" if w.playing == Some(true) => "pause",
        "toggle" => "play",
        "next" => "skip-forward",
        "repeat" if w.repeat == "one" => "repeat-1",
        "repeat" => "repeat",
        _ => "disc-3",
    }
}

fn caption(w: &Widget, name: &str) -> &'static str {
    match name {
        "library" => "Library",
        "shuffle" => "Shuffle",
        "prev" => "Previous",
        "toggle" if w.playing == Some(true) => "Pause",
        "toggle" => "Play",
        "next" => "Next",
        "repeat" => "Repeat",
        _ => "Style",
    }
}

/// A tap zone at least TOUCH on each side, centred on the drawn control.
pub(crate) fn zone(z: [f32; 4]) -> [f32; 4] {
    let (w, h) = (z[2].max(TOUCH), z[3].max(TOUCH));
    [z[0] + z[2] / 2.0 - w / 2.0, z[1] + z[3] / 2.0 - h / 2.0, w, h]
}

// ---------------------------------------------------------------- type, as Pen sets it

/// Draw `s` in a text box whose top is `top` (em sizes, letter spacing `tr`). Returns the width.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tx(f: &mut Fonts, pm: &mut Pixmap, face: usize, px: f32, tr: f32, s: &str, x: f32, top: f32, c: Rgb) -> f32 {
    let face = face | EXACT;
    let b = f.baseline(face, px, top, 0.0, 0);
    f.draw_t(pm, face, px, s, x, b, c, tr)
}

pub(crate) fn tw(f: &mut Fonts, face: usize, px: f32, tr: f32, s: &str) -> f32 {
    f.width_t(face | EXACT, px, s, tr)
}

/// Right-aligned at `right`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tx_right(f: &mut Fonts, pm: &mut Pixmap, face: usize, px: f32, tr: f32, s: &str, right: f32, top: f32, c: Rgb) {
    let w = tw(f, face, px, tr, s);
    tx(f, pm, face, px, tr, s, right - w, top, c);
}

/// Centred on `cx`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tx_center(f: &mut Fonts, pm: &mut Pixmap, face: usize, px: f32, tr: f32, s: &str, cx: f32, top: f32, c: Rgb) {
    let w = tw(f, face, px, tr, s);
    tx(f, pm, face, px, tr, s, cx - w / 2.0, top, c);
}

/// Truncate with an ellipsis to fit `maxw`.
pub(crate) fn ell(f: &mut Fonts, face: usize, px: f32, tr: f32, s: &str, maxw: f32) -> String {
    if tw(f, face, px, tr, s) <= maxw {
        return s.to_string();
    }
    let mut chars: Vec<char> = s.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let t: String = chars.iter().collect::<String>().trim_end().to_string() + "…";
        if tw(f, face, px, tr, &t) <= maxw {
            return t;
        }
    }
    "…".into()
}

/// Word-wrap at letter spacing `tr`.
pub(crate) fn wrap(f: &mut Fonts, face: usize, px: f32, tr: f32, s: &str, maxw: f32) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in s.split_whitespace() {
        let cand = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if line.is_empty() || tw(f, face, px, tr, &cand) <= maxw {
            line = cand;
        } else {
            out.push(std::mem::replace(&mut line, word.to_string()));
        }
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

/// How a title may shrink: one line from `size` down to `one_min`; then up to `lines` lines from
/// `multi` down to `min`, the last line cut with an ellipsis if it still does not fit. Letter
/// spacing scales with the size (`tr_em` per pixel of size).
pub(crate) struct Fit {
    pub(crate) size: f32,
    pub(crate) one_min: f32,
    pub(crate) multi: f32,
    pub(crate) min: f32,
    pub(crate) lines: usize,
    pub(crate) tr_em: f32,
}

pub(crate) fn fit(f: &mut Fonts, face: usize, s: &str, maxw: f32, k: &Fit) -> (f32, Vec<String>) {
    let mut size = k.size;
    while size >= k.one_min {
        if tw(f, face, size, size * k.tr_em, s) <= maxw {
            return (size, vec![s.to_string()]);
        }
        size -= 2.0;
    }
    let mut size = k.multi;
    loop {
        let tr = size * k.tr_em;
        let mut lines = wrap(f, face, size, tr, s, maxw);
        let words_fit = lines.iter().all(|l| tw(f, face, size, tr, l) <= maxw);
        if (lines.len() <= k.lines && words_fit) || size - 2.0 < k.min {
            if lines.len() > k.lines {
                let rest = lines[k.lines - 1..].join(" ");
                lines.truncate(k.lines - 1);
                lines.push(rest);
            }
            for l in lines.iter_mut() {
                *l = ell(f, face, size, tr, l, maxw);
            }
            return (size, lines);
        }
        size -= 2.0;
    }
}

// ---------------------------------------------------------------- shared pieces

/// The artwork, or a quiet stand-in with a note when there is none.
fn artwork(ui: &Ui, w: &Widget, pm: &mut Pixmap, z: [f32; 4], rad: f32) {
    let t = &ui.theme;
    match ui.images.get(&w.image) {
        Some(i) => fx::art(pm, &i.pm, z[0], z[1], z[2], z[3], rad),
        None => {
            fill_rrect(pm, z[0], z[1], z[2], z[3], rad, t.raised, 255);
            icons::centered(pm, "music-2", z[0] + z[2] / 2.0, z[1] + z[3] / 2.0, z[2] * 0.3, t.faint, 255);
        }
    }
}

/// Volume ring over the artwork while the level is changing.
#[allow(clippy::too_many_arguments)]
fn volume(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, art: [f32; 4], rad: f32, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let (Some(level), Some(age)) = (w.level, ui.level_age(sid, &w.id, now)) else { return };
    if age >= 1.5 {
        return;
    }
    let [ax, ay, a, _] = art;
    let k = ((1.5 - age) / 0.3).clamp(0.0, 1.0);
    fill_rrect(pm, ax, ay, a, a, rad, t.bg, (k * 170.0) as u8);
    let (cx, cy, rr) = (ax + a / 2.0, ay + a / 2.0, a * 0.3);
    if let Some(p) = arc_path(cx, cy, rr, 135.0, 270.0) {
        stroke(pm, &p, t.raised, (k * 255.0) as u8, 10.0, true);
    }
    if let Some(p) = arc_path(cx, cy, rr, 135.0, 270.0 * level.clamp(0.004, 1.0)) {
        stroke(pm, &p, t.accent, (k * 255.0) as u8, 10.0, true);
    }
    let s = format!("{:.0}", level.clamp(0.0, 1.0) * 100.0);
    let face = BOLD | EXACT;
    let sw = f.width(face, 34.0, &s);
    let b = f.baseline(face, 34.0, cy - f.line_height(face, 34.0) / 2.0, 0.0, 0);
    f.draw_ex(pm, face, 34.0, &s, cx - sw / 2.0, b, t.text, (k * 255.0) as u8, (0, 0, W as i32, H as i32));
}

/// Height of equaliser bar `i`: live levels when the module sends them, a gentle wobble when it
/// doesn't, `rest` when paused.
fn eq(ui: &Ui, w: &Widget, now: Instant, i: usize, rest: f32, max: f32) -> f32 {
    if w.playing != Some(true) {
        return rest;
    }
    if !w.values.is_empty() {
        return (max * (0.25 + 0.75 * band(&w.values, i, 4))).max(3.0);
    }
    let s = now.saturating_duration_since(ui.started).as_secs_f32();
    3.0 + (max - 3.0) * (s * (4.0 + i as f32 * 1.7) + i as f32 * 1.3).sin().abs()
}

/// Local time as "14:16" or "14:16:07".
pub(crate) fn clock(ui: &Ui, now: Instant, secs: bool) -> String {
    let Some(s) = ui.local_secs(now) else { return String::new() };
    let (h, m, x) = ((s / 3600).rem_euclid(24), (s / 60).rem_euclid(60), s.rem_euclid(60));
    if secs {
        format!("{h:02}:{m:02}:{x:02}")
    } else {
        format!("{h:02}:{m:02}")
    }
}

pub(crate) fn geom(t: &Theme, w: &Widget, _r: [f32; 4]) -> NpGeom {
    if t.mode == "overhaul" {
        return crate::si::geom(w);
    }
    let keys: &[(&'static str, [f32; 4])] = match t.layout.as_str() {
        "object" => &OBJECT_KEYS,
        "sleeve" => &SLEEVE_KEYS,
        "tiles" => &TILE_KEYS,
        "radio" => &RADIO_KEYS,
        _ => &SWISS_KEYS,
    };
    let row = keys.iter().filter(|(n, _)| offers(w, n)).map(|(n, z)| (*n, zone(*z))).collect();
    let seek = match t.layout.as_str() {
        "sleeve" => [392.0, 356.0, 384.0, 1.0],
        "tiles" => [362.0, 276.0, 332.0, 10.0],
        "swiss" => [28.0, 328.0, 496.0, 2.0],
        _ => [0.0; 4],
    };
    NpGeom { art: [0.0; 4], under: Vec::new(), tx: 0.0, seek, row }
}

pub(crate) fn draw(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, pm: &mut Pixmap, now: Instant) {
    if ui.theme.mode == "overhaul" {
        return crate::si::player(f, ui, sid, w, pm, now);
    }
    match ui.theme.layout.as_str() {
        "object" => object(f, ui, sid, w, pm, now),
        "sleeve" => sleeve(f, ui, sid, w, pm, now),
        "tiles" => tiles(f, ui, sid, w, pm, now),
        "radio" => radio(f, ui, sid, w, pm, now),
        _ => swiss(f, ui, sid, w, pm, now),
    }
}

/// Everything the still part of a layout depends on: the theme, the track, the controls and the
/// picture, but not the position, level or meters (those are drawn every frame on top).
pub(crate) fn still_key(ui: &Ui, w: &Widget, extra: &[&str]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let t = &ui.theme;
    (t.layout.as_str(), t.font.as_str(), t.bg, t.surface, t.raised, t.line, t.text, t.dim, t.faint, t.accent).hash(&mut h);
    t.keepout.map(|v| v as i32).hash(&mut h);
    (&w.text, &w.sub, &w.label, w.playing, &w.shuffle, &w.repeat, &w.controls, &w.style).hash(&mut h);
    w.max.map(|m| m as i64).hash(&mut h);
    for it in &w.items {
        (&it.label, &it.sub, &it.value).hash(&mut h);
    }
    if let Some(i) = ui.images.get(&w.image) {
        fx::image_id(&i.pm).hash(&mut h);
    }
    extra.hash(&mut h);
    h.finish()
}

/// A rectangle outline drawn inside its box, `wd` px thick.
pub(crate) fn frame(pm: &mut Pixmap, z: [f32; 4], wd: f32, c: Rgb) {
    let [x, y, w, h] = z;
    rect(pm, x, y, w, wd, c, 255);
    rect(pm, x, y + h - wd, w, wd, c, 255);
    rect(pm, x, y, wd, h, c, 255);
    rect(pm, x + w - wd, y, wd, h, c, 255);
}

// ---------------------------------------------------------------- object

pub(crate) const OBJECT_KEYS: [(&str, [f32; 4]); 7] = [
    ("library", [32.0, 376.0, 64.0, 64.0]),
    ("shuffle", [196.0, 376.0, 64.0, 64.0]),
    ("prev", [280.0, 368.0, 80.0, 80.0]),
    ("toggle", [376.0, 356.0, 104.0, 104.0]),
    ("next", [496.0, 368.0, 80.0, 80.0]),
    ("repeat", [592.0, 376.0, 64.0, 64.0]),
    ("style", [704.0, 376.0, 64.0, 64.0]),
];

fn object(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, pm: &mut Pixmap, now: Instant) {
    fx::layer(pm, still_key(ui, w, &[]), |pm| object_pass(f, ui, sid, w, pm, now, true));
    object_pass(f, ui, sid, w, pm, now, false);
}

/// `still`: the part that only changes with the track; otherwise what moves every frame.
#[allow(clippy::too_many_arguments)]
fn object_pass(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, pm: &mut Pixmap, now: Instant, still: bool) {
    let t = &ui.theme;
    let d = track(ui, sid, w, now);
    let art = [32.0, 32.0, 280.0, 280.0];
    if still {
        fx::backdrop(pm, t.bg, rgba(t.accent, 0x2E), 0.2, 0.3, 0.65, 0.8);
        fx::shadow(pm, 32.0, 32.0, 280.0, 280.0, 18.0, 0.0, 16.0, 32.0, 0.0, [0, 0, 0, 0x99]);
        artwork(ui, w, pm, art, 18.0);
        fx::inner(pm, 32.0, 32.0, 280.0, 280.0, 18.0, 0.0, 1.0, 0.0, [255, 255, 255, 0x26]);
    }

    // the text column stops short of the ring around the knob
    let (x, right) = (344.0, 704.0);
    if still {
        let s = ell(f, BOLD, 13.0, 1.4, &w.label.to_uppercase(), right - 375.0);
        tx(f, pm, BOLD, 13.0, 1.4, &s, 375.0, 46.0, t.faint);
    } else {
        let rest = [8.0, 14.0, 10.0, 12.0];
        for (i, r) in rest.iter().enumerate() {
            let h = eq(ui, w, now, i, *r, 14.0);
            fill_rrect(pm, x + i as f32 * 6.0, 62.0 - h, 3.0, h, 1.5, t.accent, 255);
        }
    }

    // the title sits on the design's baseline; two lines push the rest down
    let k = Fit { size: 58.0, one_min: 44.0, multi: 40.0, min: 32.0, lines: 2, tr_em: -1.6 / 58.0 };
    // a little more air between the title and the ring than the other lines need
    let (size, lines) = fit(f, BOLD, d.title, right - 14.0 - 342.0, &k);
    let face = BOLD | EXACT;
    let base = f.baseline(face, 58.0, 74.0, 0.0, 0);
    let b0 = 74.0 + f.ascent(face, size);
    let dy = if lines.len() == 1 { 0.0 } else { (b0 + (lines.len() - 1) as f32 * size * 1.04 - base).max(0.0) };
    if still {
        if lines.len() == 1 {
            f.draw_t(pm, face, size, &lines[0], 342.0, base, t.text, size * k.tr_em);
        } else {
            for (i, l) in lines.iter().enumerate() {
                f.draw_t(pm, face, size, l, 342.0, b0 + i as f32 * size * 1.04, t.text, size * k.tr_em);
            }
        }
        if !d.artist.is_empty() {
            let s = ell(f, STRONG, 24.0, 0.0, d.artist, right - x);
            tx(f, pm, STRONG, 24.0, 0.0, &s, x, 150.0 + dy, t.dim);
        }
        let album = if d.year.is_empty() { d.album.to_string() } else { format!("{} · {}", d.album, d.year) };
        if !d.album.is_empty() {
            let s = ell(f, SEMI, 16.0, 0.0, &album, right - x);
            tx(f, pm, SEMI, 16.0, 0.0, &s, x, 184.0 + dy, t.faint);
        }
        if !d.next.is_empty() && 308.0 + dy < 350.0 {
            let s = ell(f, BOLD, 13.0, 1.2, &format!("UP NEXT   {}", d.next), right - x);
            tx(f, pm, BOLD, 13.0, 1.2, &s, x, 290.0 + dy, t.faint);
        }
    } else if d.live {
        let ew = tx(f, pm, BOLD, 40.0, -0.5, &fmt_time(d.pos), x, 226.0 + dy, t.text);
        if d.dur > 0.0 {
            tx(f, pm, STRONG, 16.0, 0.0, &format!("of {}", fmt_time(d.dur)), x + ew + 10.0, 248.0 + dy, t.faint);
        }
    }

    // the ring around the knob: its no-go zone, put to work. Pen's angles run anticlockwise from
    // three o'clock; on screen (y down) that is the negative angle.
    let [kx, ky, kr] = t.keepout;
    if kr > 0.0 {
        let rm = kr + 20.0;
        if still {
            if let Some(p) = arc_path(kx, ky, rm, -132.0, -104.0) {
                stroke(pm, &p, t.raised, 255, 8.0, false);
            }
        } else if d.dur > 0.0 {
            let sw = 104.0 * d.frac;
            if let Some(p) = arc_path(kx, ky, rm, -132.0, -sw) {
                stroke(pm, &p, t.accent, 255, 8.0, false);
            }
            let a = (-(132.0 + sw)).to_radians();
            let (px, py) = (kx + rm * a.cos(), ky + rm * a.sin());
            fx::shadow(pm, px - 9.0, py - 9.0, 18.0, 18.0, 9.0, 0.0, 2.0, 6.0, 0.0, [0, 0, 0, 0x80]);
            circle(pm, px, py, 9.0, t.text, 255);
        }
    }
    if !still {
        volume(f, ui, sid, w, art, 18.0, pm, now);
        return;
    }

    // raised round controls: a lit top, a soft shadow underneath
    let a = t.accent;
    let (top, bottom) = (mix(t.raised, t.text, 0.045), mix(t.raised, t.bg, 0.3));
    let play_top = mix(a, [255, 255, 255], 0.24);
    let play_bottom = [(a[0] as f32 * 0.94) as u8, (a[1] as f32 * 0.87) as u8, (a[2] as f32 * 0.5) as u8];
    let ink = mix([0, 0, 0], a, 0.1);
    for (name, z) in OBJECT_KEYS {
        if !offers(w, name) {
            continue;
        }
        let [bx, by, s, _] = z;
        let r = s / 2.0;
        let main = name == "toggle" && d.live;
        if main {
            fx::shadow(pm, bx, by, s, s, r, 0.0, 8.0, 18.0, 0.0, rgba(a, 0x40));
            fx::vgrad_rrect(pm, bx, by, s, s, r, rgba(play_top, 255), rgba(play_bottom, 255));
        } else {
            fx::shadow(pm, bx, by, s, s, r, 0.0, 8.0, 18.0, 0.0, [0, 0, 0, 0x80]);
            fx::vgrad_rrect(pm, bx, by, s, s, r, rgba(top, 255), rgba(bottom, 255));
        }
        fx::inner(pm, bx, by, s, s, r, 0.0, 1.0, 0.0, [255, 255, 255, 0x1F]);
        let size = match name {
            "toggle" => 40.0,
            "prev" | "next" => 30.0,
            "library" | "style" => 26.0,
            _ => 24.0,
        };
        let on = active(w, name);
        let c = if !d.live { t.faint } else if main { ink } else if on { t.accent } else { t.text };
        icons::centered(pm, icon_for(w, name), bx + r, by + r, size, c, 255);
        if on {
            circle(pm, bx + r, 449.0, 3.0, t.accent, 255);
        }
    }
}

// ---------------------------------------------------------------- sleeve

pub(crate) const SLEEVE_KEYS: [(&str, [f32; 4]); 7] = [
    ("library", [0.0, 369.0, 114.0, 111.0]),
    ("shuffle", [114.0, 369.0, 115.0, 111.0]),
    ("prev", [229.0, 369.0, 114.0, 111.0]),
    ("toggle", [343.0, 369.0, 114.0, 111.0]),
    ("next", [457.0, 369.0, 114.0, 111.0]),
    ("repeat", [571.0, 369.0, 115.0, 111.0]),
    ("style", [686.0, 369.0, 114.0, 111.0]),
];

fn sleeve(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, pm: &mut Pixmap, now: Instant) {
    fx::layer(pm, still_key(ui, w, &[]), |pm| sleeve_still(f, ui, sid, w, pm, now));
    let t = &ui.theme;
    let d = track(ui, sid, w, now);
    let x = 392.0;
    if d.dur > 0.0 {
        tx(f, pm, STRONG, 16.0, 0.0, &fmt_time(d.pos), x, 330.0, t.text);
        tx_right(f, pm, STRONG, 16.0, 0.0, &format!("−{}", fmt_time(d.dur - d.pos)), 771.0, 330.0, t.dim);
        rect(pm, x, 355.0, 384.0 * d.frac, 3.0, t.accent, 255);
        rect(pm, x + 384.0 * d.frac - 1.0, 348.0, 3.0, 17.0, t.accent, 255);
    }
    volume(f, ui, sid, w, [0.0, 0.0, 368.0, 368.0], 0.0, pm, now);
}

fn sleeve_still(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let d = track(ui, sid, w, now);
    rect(pm, 0.0, 0.0, W as f32, H as f32, t.bg, 255);
    artwork(ui, w, pm, [0.0, 0.0, 368.0, 368.0], 0.0);

    let (x, right) = (392.0, 722.0);
    let side = match d.num {
        Some((n, of)) if of > 0 => format!("SIDE {} · {:02} / {:02}", if n * 2 > of { 'B' } else { 'A' }, n, of),
        Some((n, _)) => format!("TRACK {n:02}"),
        None => w.label.to_uppercase(),
    };
    let s = ell(f, STRONG, 13.0, 1.6, &side, right - x);
    tx(f, pm, STRONG, 13.0, 1.6, &s, x, 32.0, t.faint);
    rect(pm, x, 56.0, right - x, 1.0, t.line, 255);

    // the title stands on the line above the artist, up to three lines when it must
    let up = d.title.to_uppercase();
    let tr_em = -1.0 / 104.0;
    let k2 = Fit { size: 104.0, one_min: 104.0, multi: 104.0, min: 70.0, lines: 2, tr_em };
    let (mut size, mut lines) = fit(f, NARROW, &up, right - 390.0, &k2);
    if lines.iter().any(|l| l.ends_with('…')) {
        let k3 = Fit { size: 0.0, one_min: 1.0, multi: 66.0, min: 44.0, lines: 3, tr_em };
        (size, lines) = fit(f, NARROW, &up, right - 390.0, &k3);
    }
    let lh = 0.88;
    let top = 250.0 - lines.len() as f32 * lh * size;
    for (i, l) in lines.iter().enumerate() {
        let b = f.baseline(NARROW | EXACT, size, top, lh, i);
        f.draw_t(pm, NARROW | EXACT, size, l, 390.0, b, t.text, size * tr_em);
    }
    if !d.artist.is_empty() {
        let s = ell(f, SEMI, 24.0, 0.0, d.artist, right - x);
        tx(f, pm, SEMI, 24.0, 0.0, &s, x, 262.0, t.text);
    }
    if !d.album.is_empty() {
        let s = ell(f, SANS, 16.0, 0.0, d.album, right - x);
        tx(f, pm, SANS, 16.0, 0.0, &s, x, 294.0, t.dim);
    }
    if d.dur > 0.0 {
        rect(pm, x, 356.0, 384.0, 1.0, t.line, 255);
    }

    // the spine: one strip of labelled keys
    rect(pm, 0.0, 368.0, W as f32, 1.0, t.line, 255);
    let ink = mix([0, 0, 0], t.accent, 0.11);
    for (i, (name, z)) in SLEEVE_KEYS.iter().enumerate() {
        let main = *name == "toggle" && d.live;
        if i > 0 && *name != "toggle" && SLEEVE_KEYS[i - 1].0 != "toggle" && offers(w, name) && offers(w, SLEEVE_KEYS[i - 1].0) {
            rect(pm, z[0], 392.0, 1.0, 64.0, t.line, 255);
        }
        if !offers(w, name) {
            continue;
        }
        if main {
            rect(pm, z[0], z[1], z[2], z[3], t.accent, 255);
        }
        let size = if *name == "toggle" { 38.0 } else { 28.0 };
        let top = z[1] + (z[3] - size - 19.0) / 2.0;
        let cx = z[0] + z[2] / 2.0;
        let c = if !d.live { t.faint } else if main { ink } else if active(w, name) { t.accent } else { t.text };
        icons::draw(pm, icon_for(w, name), cx - size / 2.0, top, size, c, 255);
        let cap = caption(w, name).to_uppercase();
        tx_center(f, pm, STRONG, 10.0, 1.4, &cap, cx, top + size + 8.0, if main { ink } else { t.faint });
    }
}

// ---------------------------------------------------------------- tiles (Daylight, Nightfall)

pub(crate) const TILE_KEYS: [(&str, [f32; 4]); 7] = [
    ("library", [28.0, 344.0, 86.0, 108.0]),
    ("shuffle", [126.0, 344.0, 86.0, 108.0]),
    ("prev", [224.0, 344.0, 86.0, 108.0]),
    ("toggle", [322.0, 344.0, 152.0, 108.0]),
    ("next", [486.0, 344.0, 86.0, 108.0]),
    ("repeat", [584.0, 344.0, 86.0, 108.0]),
    ("style", [682.0, 344.0, 86.0, 108.0]),
];

fn tiles(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, pm: &mut Pixmap, now: Instant) {
    fx::layer(pm, still_key(ui, w, &[]), |pm| tiles_still(f, ui, sid, w, pm, now));
    let t = &ui.theme;
    let d = track(ui, sid, w, now);
    if d.live {
        tx(f, pm, BOLD, 32.0, -0.5, &fmt_time(d.pos), 362.0, 226.0, t.text);
    }
    if d.dur > 0.0 {
        fill_rrect(pm, 362.0, 276.0, (332.0 * d.frac).max(10.0), 10.0, 5.0, t.accent, 255);
    }
    volume(f, ui, sid, w, [28.0, 28.0, 296.0, 296.0], 24.0, pm, now);
}

fn tiles_still(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let d = track(ui, sid, w, now);
    let light = t.light();
    // Daylight casts cool blue-grey shadows; Nightfall plain dark ones
    let (art_sh, tile_sh, play_sh): (Rgba, Rgba, Rgba) = if light {
        ([27, 42, 68, 0x33], [27, 42, 68, 0x14], rgba(t.accent, 0x55))
    } else {
        ([0, 0, 0, 0x80], [0, 0, 0, 0x66], rgba(t.accent, 0x40))
    };
    let tint = if light { 0x1F as f32 / 255.0 } else { 0x24 as f32 / 255.0 };
    let ink = if light { [255, 255, 255] } else { mix([0, 0, 0], t.accent, 0.08) };
    rect(pm, 0.0, 0.0, W as f32, H as f32, t.bg, 255);

    fx::shadow(pm, 28.0, 28.0, 296.0, 296.0, 24.0, 0.0, 10.0, 24.0, 0.0, art_sh);
    artwork(ui, w, pm, [28.0, 28.0, 296.0, 296.0], 24.0);
    if t.name == "nocturnal" {
        // at night the cover would be the brightest thing in the room: take it down
        fill_rrect(pm, 28.0, 28.0, 296.0, 296.0, 24.0, t.bg, 0x6e);
    }

    // what's playing
    fx::shadow(pm, 340.0, 28.0, 376.0, 168.0, 24.0, 0.0, 4.0, 14.0, 0.0, tile_sh);
    fill_rrect(pm, 340.0, 28.0, 376.0, 168.0, 24.0, t.surface, 255);
    let x = 362.0;
    let inner = 332.0;
    let chip = format!("Music · {}", if d.app.is_empty() { "Now Playing" } else { d.app });
    let chip = ell(f, STRONG, 13.0, 0.0, &chip, inner - 40.0);
    let cw = 40.0 + tw(f, STRONG, 13.0, 0.0, &chip);
    fill_rrect(pm, x, 48.0, cw, 26.0, 13.0, mix(t.surface, t.accent, tint), 255);
    icons::draw(pm, "music-2", 372.0, 54.0, 14.0, t.accent, 255);
    tx(f, pm, STRONG, 13.0, 0.0, &chip, 392.0, 53.0, t.accent);
    let k = Fit { size: 44.0, one_min: 34.0, multi: 28.0, min: 24.0, lines: 2, tr_em: -1.0 / 44.0 };
    let (size, lines) = fit(f, BOLD, d.title, inner, &k);
    let face = BOLD | EXACT;
    let mut dy = 0.0;
    if lines.len() == 1 {
        let b = f.baseline(face, 44.0, 84.0, 0.0, 0);
        f.draw_t(pm, face, size, &lines[0], x, b, t.text, size * k.tr_em);
    } else {
        for (i, l) in lines.iter().enumerate() {
            let b = f.baseline(face, size, 84.0, 1.05, i);
            f.draw_t(pm, face, size, l, x, b, t.text, size * k.tr_em);
        }
        dy = (lines.len() as f32 * size * 1.05 - 52.8).max(0.0);
    }
    let meta = match (d.artist.is_empty(), d.album.is_empty()) {
        (false, false) => format!("{} · {}", d.artist, d.album),
        (false, true) => d.artist.to_string(),
        _ => d.album.to_string(),
    };
    let s = ell(f, SEMI, 18.0, 0.0, &meta, inner);
    tx(f, pm, SEMI, 18.0, 0.0, &s, x, 147.0 + dy, t.dim);

    // where it is
    fx::shadow(pm, 340.0, 208.0, 376.0, 116.0, 24.0, 0.0, 4.0, 14.0, 0.0, tile_sh);
    fill_rrect(pm, 340.0, 208.0, 376.0, 116.0, 24.0, t.surface, 255);
    if d.dur > 0.0 {
        tx_right(f, pm, STRONG, 16.0, 0.0, &fmt_time(d.dur), 694.0, 245.0, t.faint);
    }
    fill_rrect(pm, x, 276.0, inner, 10.0, 5.0, t.raised, 255);
    let foot = if !d.next.is_empty() {
        format!("Up next: {}", d.next)
    } else if !d.host.is_empty() {
        format!("{} on {}", if d.playing { "Playing" } else { "Paused" }, d.host)
    } else {
        String::new()
    };
    let s = ell(f, SEMI, 14.0, 0.0, &foot, inner);
    tx(f, pm, SEMI, 14.0, 0.0, &s, x, 298.0, t.faint);

    for (name, z) in TILE_KEYS {
        if !offers(w, name) {
            continue;
        }
        let [bx, by, bw, bh] = z;
        let main = name == "toggle" && d.live;
        let on = active(w, name);
        if main {
            fx::shadow(pm, bx, by, bw, bh, 22.0, 0.0, 8.0, 18.0, 0.0, play_sh);
            fill_rrect(pm, bx, by, bw, bh, 22.0, t.accent, 255);
        } else {
            fx::shadow(pm, bx, by, bw, bh, 22.0, 0.0, 4.0, 14.0, 0.0, tile_sh);
            // an active key is the accent washed over the ground, as the design composites it
            let bg = if on { mix(t.bg, t.accent, tint) } else { t.surface };
            fill_rrect(pm, bx, by, bw, bh, 22.0, bg, 255);
        }
        let c = if !d.live { t.faint } else if main { ink } else if on { t.accent } else { t.text };
        let cx = bx + bw / 2.0;
        if matches!(name, "library" | "style") {
            icons::draw(pm, icon_for(w, name), cx - 14.0, by + 29.0, 28.0, c, 255);
            tx_center(f, pm, STRONG, 13.0, 0.0, caption(w, name), cx, by + 63.0, t.dim);
        } else {
            let size = if name == "toggle" { 40.0 } else { 28.0 };
            icons::centered(pm, icon_for(w, name), cx, by + bh / 2.0, size, c, 255);
        }
    }
}

// ---------------------------------------------------------------- radio (Phosphor)

const RADIO_KEYS: [(&str, [f32; 4]); 7] = [
    ("library", [28.0, 400.0, 86.0, 56.0]),
    ("shuffle", [124.0, 400.0, 86.0, 56.0]),
    ("prev", [220.0, 400.0, 86.0, 56.0]),
    ("toggle", [316.0, 400.0, 168.0, 56.0]),
    ("next", [494.0, 400.0, 86.0, 56.0]),
    ("repeat", [590.0, 400.0, 86.0, 56.0]),
    ("style", [686.0, 400.0, 86.0, 56.0]),
];

/// Pen's ordered dither (shaders/dither.glsl): 2 px cells, four shades between `dark` and `light`
/// picked by a 4x4 Bayer threshold, so the record cover reads like a picture on a radio's CRT.
pub(crate) fn dither(pm: &mut Pixmap, z: [f32; 4], dark: Rgb, light: Rgb) {
    // the shader's tone(): brightness 1.3 (a gamma), contrast 1.15, for each level
    static TONE_LUT: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    let tone_lut = TONE_LUT.get_or_init(|| std::array::from_fn(|v| (((v as f32 / 255.0).powf(1.0 / 1.3) - 0.5) * 1.15 + 0.5).clamp(0.0, 1.0)));
    let bayer2 = |x: f32, y: f32| ((x.floor() * 0.5 + y.floor() * y.floor() * 0.75) % 1.0 + 1.0) % 1.0;
    let bayer4 = |x: f32, y: f32| bayer2(x * 0.5, y * 0.5) * 0.25 + bayer2(x, y);
    let (x0, y0) = (z[0].max(0.0) as usize, z[1].max(0.0) as usize);
    let (x1, y1) = (((z[0] + z[2]) as usize).min(W as usize), ((z[1] + z[3]) as usize).min(H as usize));
    let pw = W as usize;
    let data = pm.data_mut();
    let levels = 3.0;
    let mut cy = y0;
    while cy < y1 {
        let mut cx = x0;
        while cx < x1 {
            let mut rgb = [0.0f32; 3];
            let mut n = 0.0;
            for yy in cy..(cy + 2).min(y1) {
                for xx in cx..(cx + 2).min(x1) {
                    let i = (yy * pw + xx) * 4;
                    for (k, v) in rgb.iter_mut().enumerate() {
                        *v += data[i + k] as f32;
                    }
                    n += 1.0;
                }
            }
            let tone = |v: f32| tone_lut[((v / n) as usize).min(255)];
            let lum = 0.299 * tone(rgb[0]) + 0.587 * tone(rgb[1]) + 0.114 * tone(rgb[2]);
            let v = lum * levels;
            let th = bayer4(((cx - x0) / 2) as f32, ((y1 - cy) / 2) as f32);
            let shade = ((v.floor() + if v.fract() > th { 1.0 } else { 0.0 }) / levels).clamp(0.0, 1.0);
            let c = mix(dark, light, shade);
            for yy in cy..(cy + 2).min(y1) {
                for xx in cx..(cx + 2).min(x1) {
                    let i = (yy * pw + xx) * 4;
                    data[i] = c[0];
                    data[i + 1] = c[1];
                    data[i + 2] = c[2];
                }
            }
            cx += 2;
        }
        cy += 2;
    }
}

pub(crate) fn tri_fill(pm: &mut Pixmap, pts: [(f32, f32); 3], c: Rgb) {
    if let Some(p) = polyline(&[pts[0], pts[1], pts[2], pts[0]]) {
        fill(pm, &p, c, 255);
    }
}

/// The second subtitle line: "from <album>. Up next: <title>".
fn radio_line2(d: &Track) -> String {
    let mut line = String::new();
    if !d.album.is_empty() {
        line = format!("from {}.", d.album);
    }
    if !d.next.is_empty() {
        line = format!("{line} Up next: {}", d.next).trim().to_string();
    }
    line.trim_end_matches('.').to_string()
}

fn radio(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, pm: &mut Pixmap, now: Instant) {
    let ch = ui.nav_list().iter().position(|s| s == sid).map(|i| i + 1).unwrap_or(1);
    fx::layer(pm, still_key(ui, w, &[&ch.to_string()]), |pm| radio_still(f, ui, sid, w, pm, now, ch));
    let t = &ui.theme;
    let d = track(ui, sid, w, now);
    let secs = now.saturating_duration_since(ui.started).as_secs_f32();
    let blink = (secs * 2.0) as i32 % 2 == 0;

    rect(pm, 20.0, 12.0, 12.0, 12.0, if d.playing || blink { t.accent } else { t.raised }, 255);
    tx(f, pm, SANS, 22.0, 0.0, &clock(ui, now, true), 612.0, 4.0, t.dim);

    // level meter
    let level = if !d.playing {
        0.0
    } else if !w.values.is_empty() {
        (0..4).map(|i| band(&w.values, i, 4)).sum::<f32>() / 4.0 * 1.2
    } else {
        0.6 + 0.15 * (secs * 3.1).sin()
    };
    let lit = (level.clamp(0.0, 1.0) * 14.0).round() as usize;
    for i in 0..14 {
        let h = 6.6 + 2.2 * i as f32;
        rect(pm, 322.0 + i as f32 * 14.0, 82.0 - h, 9.0, h, if i < lit { t.accent } else { t.raised }, 255);
    }

    // the big readout between the seek arrows
    let readout = if d.live { format!("{:02}:{:02}", d.pos as u32 / 60, d.pos as u32 % 60) } else { "--:--".into() };
    let mut size = 150.0;
    while size > 80.0 && tw(f, SANS, size, 2.0, &readout) > 344.0 {
        size -= 4.0;
    }
    tx(f, pm, SANS, size, 2.0, &readout, 306.0, 100.0 + (150.0 - size) / 2.0, t.accent);

    // the dial's needle at the playhead
    let [kx, ky, kr] = t.keepout;
    if kr > 0.0 && d.dur > 0.0 {
        let a = (134.0 + 94.0 * d.frac).to_radians();
        let at = |r: f32| (kx + r * a.cos(), ky - r * a.sin());
        if let Some(p) = polyline(&[at(kr), at(kr + 38.0)]) {
            stroke(pm, &p, t.accent, 255, 4.0, false);
        }
    }
    if blink {
        let line2 = radio_line2(&d);
        let s = ell(f, SANS, 26.0, 0.0, &line2, 700.0);
        let lw = tw(f, SANS, 26.0, 0.0, &s);
        tx(f, pm, SANS, 26.0, 0.0, "_", 36.0 + lw, 354.0, t.dim);
    }
    volume(f, ui, sid, w, [30.0, 52.0, 212.0, 212.0], 0.0, pm, now);
}

#[allow(clippy::too_many_arguments)]
fn radio_still(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, pm: &mut Pixmap, now: Instant, ch: usize) {
    let t = &ui.theme;
    let d = track(ui, sid, w, now);
    rect(pm, 0.0, 0.0, W as f32, H as f32, t.bg, 255);

    // the radio's status line
    tx(f, pm, SANS, 22.0, 0.0, &format!("RX   CH-{ch:02} MEDIA   LINK STABLE"), 40.0, 4.0, t.accent);
    rect(pm, 20.0, 32.0, 708.0, 1.0, t.line, 255);

    // the picture window
    frame(pm, [18.0, 40.0, 236.0, 236.0], 2.0, t.faint);
    let art = [30.0, 52.0, 212.0, 212.0];
    artwork(ui, w, pm, art, 0.0);
    dither(pm, art, mix(t.bg, t.surface, 0.5), mix(t.accent, [255, 255, 255], 0.25));
    frame(pm, [26.0, 48.0, 220.0, 220.0], 1.0, t.line);
    for (cx, cy) in [(18.0, 40.0), (246.0, 40.0), (18.0, 268.0), (246.0, 268.0)] {
        rect(pm, cx, cy, 8.0, 8.0, t.accent, 255);
    }
    let src = if w.label.is_empty() { "SRC: --".to_string() } else { format!("SRC: {}", w.label.to_uppercase().replace(" · ", " / ")) };
    let s = ell(f, SANS, 18.0, 0.0, &src, 236.0);
    tx(f, pm, SANS, 18.0, 0.0, &s, 20.0, 280.0, t.faint);

    tx(f, pm, SANS, 20.0, 0.0, "LVL", 286.0, 56.0, t.faint);
    if let Some((n, of)) = d.num {
        let s = if of > 0 { format!("TRK {n:02}/{of:02}") } else { format!("TRK {n:02}") };
        tx(f, pm, SANS, 20.0, 0.0, &s, 286.0, 96.0, t.faint);
    }
    tri_fill(pm, [(296.0, 166.0), (270.0, 186.0), (296.0, 206.0)], t.dim);
    tri_fill(pm, [(660.0, 166.0), (686.0, 186.0), (660.0, 206.0)], t.dim);
    tx(f, pm, SANS, 20.0, 0.0, if d.playing || !d.live { "ELAPSED" } else { "HOLD" }, 314.0, 254.0, t.faint);
    if d.dur > 0.0 {
        let s = format!("TOTAL {:02}:{:02}", d.dur as u32 / 60, d.dur as u32 % 60);
        tx(f, pm, SANS, 20.0, 0.0, &s, 540.0, 254.0, t.dim);
    }

    // the knob is the tuning dial: 0 to 100 down its left side
    let [kx, ky, kr] = t.keepout;
    if kr > 0.0 {
        let at = |deg: f32, r: f32| {
            let a = deg.to_radians();
            (kx + r * a.cos(), ky - r * a.sin())
        };
        for i in 0..=20 {
            let deg = 134.0 + 4.7 * i as f32;
            let major = i % 4 == 0;
            if let Some(p) = polyline(&[at(deg, kr + 10.0), at(deg, kr + if major { 28.0 } else { 20.0 })]) {
                stroke(pm, &p, t.faint, 255, 2.0, false);
            }
            if major {
                let (lx, ly) = at(deg, kr + 50.0);
                tx_center(f, pm, SANS, 18.0, 0.0, &(i * 5).to_string(), lx, ly - 9.0, t.faint);
            }
        }
    }

    // subtitles and the keys
    frame(pm, [18.0, 312.0, 764.0, 156.0], 2.0, t.faint);
    let line1 = if d.artist.is_empty() { d.title.to_string() } else { format!("{}: {}", d.artist.to_uppercase(), d.title) };
    let s = ell(f, SANS, 34.0, 0.0, &line1, 728.0);
    tx(f, pm, SANS, 34.0, 0.0, &s, 36.0, 320.0, t.text);
    let s = ell(f, SANS, 26.0, 0.0, &radio_line2(&d), 700.0);
    tx(f, pm, SANS, 26.0, 0.0, &s, 36.0, 354.0, t.dim);
    let ink = t.bg;
    for (name, z) in RADIO_KEYS {
        if !offers(w, name) {
            continue;
        }
        let main = name == "toggle" && d.live;
        let on = active(w, name);
        let c = if !d.live { t.faint } else if main { ink } else if on { t.accent } else { t.dim };
        if main {
            rect(pm, z[0], z[1], z[2], z[3], t.accent, 255);
        } else {
            frame(pm, z, 2.0, if on { t.accent } else { t.faint });
        }
        let cx = z[0] + z[2] / 2.0;
        match name {
            "prev" => {
                for x in [240.0, 262.0] {
                    tri_fill(pm, [(x + 22.0, 418.0), (x, 428.0), (x + 22.0, 438.0)], c);
                }
            }
            "next" => {
                for x in [516.0, 538.0] {
                    tri_fill(pm, [(x, 418.0), (x + 22.0, 428.0), (x, 438.0)], c);
                }
            }
            "toggle" => {
                let word = if d.playing { "PAUSE" } else { "PLAY" };
                let ww = 34.0 + tw(f, SANS, 30.0, 0.0, word);
                let sx = cx - ww / 2.0;
                if d.playing {
                    rect(pm, sx, 416.0, 8.0, 24.0, c, 255);
                    rect(pm, sx + 14.0, 416.0, 8.0, 24.0, c, 255);
                } else {
                    tri_fill(pm, [(sx, 416.0), (sx + 22.0, 428.0), (sx, 440.0)], c);
                }
                tx(f, pm, SANS, 30.0, 0.0, word, sx + 34.0, 410.0, c);
            }
            _ => {
                let label = match name {
                    "library" => "LIB",
                    "shuffle" => "SHFL",
                    "repeat" if w.repeat == "one" => "RPT 1",
                    "repeat" => "RPT",
                    _ => "RETRO",
                };
                tx_center(f, pm, SANS, 28.0, 0.0, label, cx, 410.0, c);
            }
        }
    }
}

// ---------------------------------------------------------------- swiss

pub(crate) const SWISS_KEYS: [(&str, [f32; 4]); 7] = [
    ("prev", [28.0, 360.0, 93.0, 92.0]),
    ("toggle", [133.0, 360.0, 93.0, 92.0]),
    ("next", [237.0, 360.0, 93.0, 92.0]),
    ("shuffle", [342.0, 360.0, 93.0, 92.0]),
    ("repeat", [447.0, 360.0, 93.0, 92.0]),
    ("library", [551.0, 360.0, 93.0, 92.0]),
    ("style", [656.0, 360.0, 93.0, 92.0]),
];

fn swiss(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, pm: &mut Pixmap, now: Instant) {
    fx::layer(pm, still_key(ui, w, &[]), |pm| swiss_still(f, ui, sid, w, pm, now));
    let t = &ui.theme;
    let d = track(ui, sid, w, now);
    tx(f, pm, STRONG, 14.0, 0.0, &clock(ui, now, false), 532.0, 16.0, t.text);
    if d.live {
        tx(f, pm, STRONG, 40.0, -1.0, &fmt_time(d.pos), 28.0, 268.0, t.text);
    }
    if d.dur > 0.0 {
        rect(pm, 28.0, 326.0, 496.0 * d.frac, 6.0, t.accent, 255);
    }
    volume(f, ui, sid, w, [560.0, 180.0, 160.0, 160.0], 0.0, pm, now);
}

fn swiss_still(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let d = track(ui, sid, w, now);
    // the ground and its six-column grid come from the theme's backdrop (render::draw_deco)

    // a running head, set on the grid
    tx(f, pm, STRONG, 14.0, 0.0, "Now Playing", 28.0, 16.0, t.text);
    let src = w.label.replace(" · ", ", ");
    let s = ell(f, SANS, 14.0, 0.0, &src, 240.0);
    tx(f, pm, SANS, 14.0, 0.0, &s, 154.0, 16.0, t.dim);
    if let Some((n, of)) = d.num {
        let s = if of > 0 { format!("{n:02} / {of:02}") } else { format!("{n:02}") };
        tx(f, pm, SANS, 14.0, 0.0, &s, 406.0, 16.0, t.dim);
    }
    rect(pm, 28.0, 44.0, 712.0, 2.0, t.line, 255);

    // the title, as big as it will go before the knob
    let k = Fit { size: 118.0, one_min: 76.0, multi: 60.0, min: 44.0, lines: 2, tr_em: -6.0 / 118.0 };
    let (size, lines) = fit(f, STRONG, d.title, 698.0, &k);
    let face = STRONG | EXACT;
    if lines.len() == 1 {
        let b = f.baseline(face, 118.0, 48.0, 0.0, 0);
        f.draw_t(pm, face, size, &lines[0], 22.0, b, t.text, size * k.tr_em);
    } else {
        let b0 = 52.0 + f.ascent(face, size);
        for (i, l) in lines.iter().enumerate() {
            f.draw_t(pm, face, size, l, 22.0, b0 + i as f32 * size * 0.96, t.text, size * k.tr_em);
        }
    }
    if !d.artist.is_empty() {
        let s = ell(f, STRONG, 26.0, 0.0, d.artist, 516.0);
        tx(f, pm, STRONG, 26.0, 0.0, &s, 28.0, 196.0, t.text);
    }
    let mut line = d.album.to_string();
    if !d.year.is_empty() && !line.is_empty() {
        line = format!("{line}, {}", d.year);
    }
    if !d.next.is_empty() {
        line = if line.is_empty() { format!("Up next: {}", d.next) } else { format!("{line}. Up next: {}", d.next) };
    }
    let s = ell(f, SANS, 18.0, 0.0, &line, 516.0);
    tx(f, pm, SANS, 18.0, 0.0, &s, 28.0, 230.0, t.dim);
    artwork(ui, w, pm, [560.0, 180.0, 160.0, 160.0], 0.0);
    if d.dur > 0.0 {
        tx_right(f, pm, SANS, 18.0, 0.0, &fmt_time(d.dur), 515.0, 288.0, t.dim);
    }
    rect(pm, 28.0, 328.0, 496.0, 2.0, t.line, 255);

    // seven equal squares
    for (name, z) in SWISS_KEYS {
        if !offers(w, name) {
            continue;
        }
        let main = name == "toggle" && d.live;
        let (cx, cy) = (z[0] + z[2] / 2.0, z[1] + z[3] / 2.0);
        if main {
            rect(pm, z[0], z[1], z[2], z[3], t.accent, 255);
            if d.playing {
                rect(pm, cx - 13.0, cy - 17.0, 9.0, 34.0, [255, 255, 255], 255);
                rect(pm, cx + 4.0, cy - 17.0, 9.0, 34.0, [255, 255, 255], 255);
            } else {
                tri_fill(pm, [(cx - 11.0, cy - 18.0), (cx + 17.0, cy), (cx - 11.0, cy + 18.0)], [255, 255, 255]);
            }
            continue;
        }
        frame(pm, z, 2.0, t.line);
        let c = if d.live { t.text } else { t.faint };
        let label = match name {
            "shuffle" if active(w, name) => "On",
            "shuffle" => "Shuffle",
            "repeat" if w.repeat == "one" => "One",
            "repeat" if w.repeat == "all" => "All",
            "repeat" => "Repeat",
            "library" => "Library",
            "style" => "Style",
            _ => "",
        };
        if label.is_empty() {
            icons::centered(pm, icon_for(w, name), cx, cy, 28.0, c, 255);
        } else {
            icons::draw(pm, icon_for(w, name), cx - 14.0, z[1] + 19.5, 28.0, c, 255);
            tx_center(f, pm, STRONG, 14.0, 0.0, label, cx, z[1] + 55.5, c);
        }
        if active(w, name) {
            rect(pm, z[0] + z[2] - 16.0, z[1] + 6.0, 10.0, 10.0, t.accent, 255);
        }
    }
}
