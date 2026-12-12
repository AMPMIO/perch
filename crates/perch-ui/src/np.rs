//! Now Playing in each theme family's own layout. The theme's `layout` picks one:
//!
//! - object: raised round controls, and a progress ring that hugs the knob
//! - sleeve: artwork flush to the corner, big condensed title, a full-width strip of controls
//! - tiles:  soft rounded tiles (Daylight and Nightfall)
//! - radio:  a CRT field radio: dithered picture window, blocky readout, the knob as a dial
//! - swiss:  a poster: huge flush-left title, hairline bar, seven equal squares
//!
//! Every tap target is at least `TOUCH` pixels on its short side: the Car Thing's screen is
//! 800 x 480 on about four inches, so 64 px is roughly 7 mm, a comfortable fingertip.
//! Geometry and drawing share `geom`, so what you see is what you can tap.

use std::time::Instant;

use perch_proto::Widget;
use tiny_skia::{Color, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, SpreadMode, Transform};

use crate::draw::*;
use crate::render::{band, fmt_time, repeat_icon, shuffle_icon, tri, NpGeom};
use crate::state::Ui;
use crate::text::{Fonts, BOLD, MONO, NARROW, SANS};
use crate::theme::{mix, Rgb, Theme};
use crate::{H, W};

/// The smallest tap target on the device, in pixels.
pub const TOUCH: f32 = 64.0;

/// Whether the theme has its own Now Playing layout.
pub(crate) fn styled(t: &Theme) -> bool {
    matches!(t.layout.as_str(), "object" | "sleeve" | "tiles" | "radio" | "swiss")
}

/// The controls this widget offers, left to right.
fn controls(w: &Widget) -> Vec<&'static str> {
    let has = |c: &str| w.controls.iter().any(|x| x == c);
    let mut v = Vec::new();
    if has("library") {
        v.push("library");
    }
    if has("shuffle") {
        v.push("shuffle");
    }
    v.extend(["prev", "toggle", "next"]);
    if has("repeat") {
        v.push("repeat");
    }
    if has("style") {
        v.push("style");
    }
    v
}

const NO_SEEK: [f32; 4] = [0.0, 0.0, 0.0, 0.0];

pub(crate) fn geom(t: &Theme, w: &Widget, r: [f32; 4]) -> NpGeom {
    let [x, y, wd, ht] = r;
    let items = controls(w);
    let n = items.len() as f32;
    match t.layout.as_str() {
        "object" => {
            let a = (ht - 138.0).min(wd * 0.36).max(120.0);
            let cy = y + ht - 58.0;
            let size = |c: &str| match c {
                "toggle" => 104.0,
                "prev" | "next" => 80.0,
                _ => TOUCH,
            };
            let cluster: Vec<&str> = items.iter().copied().filter(|c| !matches!(*c, "library" | "style")).collect();
            let gap = 16.0;
            let cw: f32 = cluster.iter().map(|c| size(c)).sum::<f32>() + gap * (cluster.len() as f32 - 1.0);
            let mut bx = x + (wd - cw) / 2.0;
            let mut row = Vec::new();
            if items.contains(&"library") {
                row.push(("library", [x + 18.0, cy - TOUCH / 2.0, TOUCH, TOUCH]));
            }
            for c in cluster {
                let s = size(c);
                row.push((c, [bx, cy - s / 2.0, s, s]));
                bx += s + gap;
            }
            if items.contains(&"style") {
                row.push(("style", [x + wd - 18.0 - TOUCH, cy - TOUCH / 2.0, TOUCH, TOUCH]));
            }
            NpGeom { art: [x + 18.0, y + 12.0, a, a], under: Vec::new(), tx: x + 18.0 + a + 30.0, seek: NO_SEEK, row }
        }
        "sleeve" => {
            let band_h = 104.0;
            let a = ht - band_h;
            let y0 = y + ht - band_h;
            let cw = wd / n;
            let row = items.iter().enumerate().map(|(i, c)| (*c, [x + i as f32 * cw, y0 + 1.0, cw, band_h - 1.0])).collect();
            let tx = x + a + 24.0;
            NpGeom { art: [x, y, a, a], under: Vec::new(), tx, seek: [tx, y0 - 14.0, x + wd - 12.0 - tx, 3.0], row }
        }
        "tiles" => {
            let a = 264.0f32.min(ht - 144.0);
            let tx = x + a + 14.0;
            let rh = 112.0;
            let y0 = y + ht - rh;
            let gap = 12.0;
            let weight = |c: &str| if c == "toggle" { 1.75 } else { 1.0 };
            let total: f32 = items.iter().map(|c| weight(c)).sum();
            let unit = (wd - gap * (n - 1.0)) / total;
            let mut bx = x;
            let mut row = Vec::new();
            for c in &items {
                let bw = unit * weight(c);
                row.push((*c, [bx, y0, bw, rh]));
                bx += bw + gap;
            }
            let right = t.right_limit(y, y + a).min(x + wd);
            NpGeom { art: [x, y, a, a], under: Vec::new(), tx, seek: [tx + 22.0, y + 162.0 + 52.0, right - tx - 44.0, 10.0], row }
        }
        "radio" => {
            let bh = TOUCH + 2.0;
            let y0 = y + ht - bh - 10.0;
            let gap = 10.0;
            let weight = |c: &str| if c == "toggle" { 2.0 } else { 1.0 };
            let total: f32 = items.iter().map(|c| weight(c)).sum();
            let unit = (wd - 28.0 - gap * (n - 1.0)) / total;
            let mut bx = x + 14.0;
            let mut row = Vec::new();
            for c in &items {
                let bw = unit * weight(c);
                row.push((*c, [bx, y0, bw, bh]));
                bx += bw + gap;
            }
            NpGeom { art: [x + 12.0, y + 12.0, 192.0, 192.0], under: Vec::new(), tx: x + 246.0, seek: NO_SEEK, row }
        }
        _ => {
            // swiss
            let th = 92.0;
            let y0 = y + ht - th;
            let gap = 12.0;
            let bw = (wd - gap * (n - 1.0)) / n;
            let row = items.iter().enumerate().map(|(i, c)| (*c, [x + i as f32 * (bw + gap), y0, bw, th])).collect();
            NpGeom { art: [x + 546.0, y + 112.0, 150.0, 150.0], under: Vec::new(), tx: x, seek: [x, y + 236.0, 496.0, 2.0], row }
        }
    }
}

/// Fill a circle with a top-to-bottom gradient (raised plastic).
fn grad_circle(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, top: Rgb, bottom: Rgb) {
    let Some(path) = PathBuilder::from_circle(cx, cy, r) else { return };
    let c = |v: Rgb| Color::from_rgba8(v[0], v[1], v[2], 255);
    let Some(shader) = LinearGradient::new(
        Point::from_xy(cx, cy - r),
        Point::from_xy(cx, cy + r),
        vec![GradientStop::new(0.0, c(top)), GradientStop::new(1.0, c(bottom))],
        SpreadMode::Pad,
        Transform::identity(),
    ) else {
        return;
    };
    let p = Paint { shader, anti_alias: true, ..Paint::default() };
    pm.fill_path(&path, &p, tiny_skia::FillRule::Winding, Transform::identity(), None);
}

fn stroke_box(pm: &mut Pixmap, z: [f32; 4], c: Rgb, width: f32) {
    let [x, y, w, h] = z;
    rect(pm, x, y, w, width, c, 255);
    rect(pm, x, y + h - width, w, width, c, 255);
    rect(pm, x, y, width, h, c, 255);
    rect(pm, x + w - width, y, width, h, c, 255);
}

/// The glyph for a control, centred at (cx, cy).
#[allow(clippy::too_many_arguments)]
fn glyph(f: &mut Fonts, pm: &mut Pixmap, w: &Widget, name: &str, cx: f32, cy: f32, c: Rgb, on: Rgb, ink: Rgb) {
    let playing = w.playing == Some(true);
    match name {
        "prev" => {
            rect(pm, cx - 15.0, cy - 13.0, 4.0, 26.0, c, 255);
            tri(pm, [(cx + 14.0, cy - 13.0), (cx + 14.0, cy + 13.0), (cx - 9.0, cy)], c);
        }
        "next" => {
            tri(pm, [(cx - 14.0, cy - 13.0), (cx - 14.0, cy + 13.0), (cx + 9.0, cy)], c);
            rect(pm, cx + 11.0, cy - 13.0, 4.0, 26.0, c, 255);
        }
        "toggle" => {
            if playing {
                rect(pm, cx - 12.0, cy - 16.0, 9.0, 32.0, c, 255);
                rect(pm, cx + 3.0, cy - 16.0, 9.0, 32.0, c, 255);
            } else {
                tri(pm, [(cx - 10.0, cy - 17.0), (cx - 10.0, cy + 17.0), (cx + 17.0, cy)], c);
            }
        }
        "shuffle" => shuffle_icon(pm, cx, cy, &w.shuffle, on, c, false),
        "repeat" => repeat_icon(f, pm, cx, cy, &w.repeat, on, c, ink, false),
        "library" => {
            for k in 0..3 {
                fill_rrect(pm, cx - 12.0, cy - 10.0 + k as f32 * 8.0, 24.0, 4.0, 2.0, c, 255);
            }
        }
        _ => {
            // retro / modern: a small checkerboard
            for i in 0..3 {
                for j in 0..3 {
                    if (i + j) % 2 == 0 {
                        rect(pm, cx - 11.0 + i as f32 * 8.0, cy - 11.0 + j as f32 * 8.0, 6.0, 6.0, c, 255);
                    }
                }
            }
        }
    }
}

fn caption(w: &Widget, name: &str) -> &'static str {
    let playing = w.playing == Some(true);
    match name {
        "library" => "Library",
        "shuffle" => "Shuffle",
        "prev" => "Previous",
        "toggle" if playing => "Pause",
        "toggle" => "Play",
        "next" => "Next",
        "repeat" => "Repeat",
        _ if w.style == "retro" => "Modern",
        _ => "Retro",
    }
}

fn active(w: &Widget, name: &str) -> bool {
    match name {
        "shuffle" => matches!(w.shuffle.as_str(), "on" | "smart"),
        "repeat" => matches!(w.repeat.as_str(), "one" | "all"),
        _ => false,
    }
}

/// Title text, or a gentle stand-in.
fn title(w: &Widget) -> &str {
    if w.text.is_empty() {
        "Nothing playing"
    } else {
        w.text.as_str()
    }
}

/// Wrap into at most `lines` lines at the largest size (down to `min`) that fits.
fn fit_lines(f: &mut Fonts, face: usize, s: &str, max: f32, min: f32, width: f32, lines: usize) -> (f32, Vec<String>) {
    let mut size = max;
    loop {
        let wrapped = f.wrap(face, size, s, width);
        if wrapped.len() <= lines || size <= min {
            let mut out: Vec<String> = wrapped.into_iter().take(lines).collect();
            if let Some(last) = out.last_mut() {
                *last = f.fit(face, size, last, width);
            }
            return (size, out);
        }
        size -= 4.0;
    }
}

/// The track position (seconds), the length, and how far along (0..1).
fn progress(ui: &Ui, sid: &str, w: &Widget, now: Instant) -> (f32, f32, f32) {
    let dur = w.max.unwrap_or(0.0);
    let pos = ui.media_position(sid, w, now);
    let frac = if dur > 0.0 { (pos / dur).clamp(0.0, 1.0) } else { 0.0 };
    (pos, dur, frac)
}

/// Volume ring over the artwork while the level is changing.
#[allow(clippy::too_many_arguments)]
fn volume(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, art: [f32; 4], rad: f32, pm: &mut Pixmap, now: Instant, c: Rgb) {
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
        stroke(pm, &p, c, (k * 255.0) as u8, 10.0, true);
    }
    let s = format!("{:.0}", level.clamp(0.0, 1.0) * 100.0);
    let sw = f.width(BOLD, 34.0, &s);
    f.draw_ex(pm, BOLD, 34.0, &s, cx - sw / 2.0, cy + 12.0, t.text, (k * 255.0) as u8, (0, 0, W as i32, H as i32));
}

fn art_or_blank(ui: &Ui, w: &Widget, pm: &mut Pixmap, f: &mut Fonts, z: [f32; 4], rad: f32) {
    let t = &ui.theme;
    match ui.images.get(&w.image) {
        Some(i) => image_rrect(pm, &i.pm, z[0], z[1], z[2], z[3], rad, 1.0),
        None => {
            fill_rrect(pm, z[0], z[1], z[2], z[3], rad, t.raised, 255);
            f.centered(pm, SANS, z[2] * 0.36, "♪", z[0] + z[2] / 2.0, z[1] + z[3] * 0.62, t.faint);
        }
    }
}

pub(crate) fn draw(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    match ui.theme.layout.as_str() {
        "object" => object(f, ui, sid, w, r, pm, now),
        "sleeve" => sleeve(f, ui, sid, w, r, pm, now),
        "tiles" => tiles(f, ui, sid, w, r, pm, now),
        "radio" => radio(f, ui, sid, w, r, pm, now),
        _ => swiss(f, ui, sid, w, r, pm, now),
    }
}

// ---------------------------------------------------------------- object

fn object(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let g = geom(t, w, r);
    let [x, _, wd, _] = r;
    let playing = w.playing == Some(true);
    let secs = now.saturating_duration_since(ui.started).as_secs_f32();
    let dom = ui.images.get(&w.image).map(|i| i.dominant).unwrap_or(t.accent);

    // a warm glow from the artwork's corner of the room
    let [ax, ay, a, _] = g.art;
    for i in (1..=8).rev() {
        let rr = a * 0.55 + i as f32 * 26.0;
        circle(pm, ax + a / 2.0, ay + a / 2.0, rr, mix(t.bg, dom, 0.5), 7);
    }
    fill_rrect(pm, ax + 2.0, ay + 14.0, a - 4.0, a, 18.0, [0, 0, 0], 90);
    art_or_blank(ui, w, pm, f, g.art, 18.0);

    // text column, every line clear of the knob
    let tx = g.tx;
    let lim = |y0: f32, y1: f32| t.right_limit(y0, y1).min(x + wd - 20.0) - tx;
    let mut ly = ay + 22.0;
    let mut lx = tx;
    if playing {
        for i in 0..4 {
            let h = if w.values.is_empty() { 5.0 + 9.0 * (secs * (5.0 + i as f32 * 1.7) + i as f32 * 1.3).sin().abs() } else { 4.0 + 12.0 * band(&w.values, i, 4) };
            fill_rrect(pm, lx + i as f32 * 6.0, ly - h, 3.5, h, 1.5, t.accent, 255);
        }
        lx += 34.0;
    }
    if !w.label.is_empty() {
        let s = f.fit(BOLD, 13.0, &w.label.to_uppercase(), lim(ly - 12.0, ly) - (lx - tx));
        f.draw(pm, BOLD, 13.0, &s, lx, ly, t.faint);
    } else if !playing && !w.text.is_empty() {
        f.draw(pm, BOLD, 13.0, "PAUSED", lx, ly, t.faint);
    }
    ly += 62.0;
    let tw = lim(ly - 50.0, ly + 8.0);
    let size = f.shrink_to_fit(BOLD, 56.0, 32.0, title(w), tw);
    let s = f.fit(BOLD, size, title(w), tw);
    f.draw(pm, BOLD, size, &s, tx - 2.0, ly, t.text);
    if !w.sub.is_empty() {
        let sy = ly + 38.0;
        let s = f.fit(BOLD, 24.0, &w.sub, lim(sy - 20.0, sy + 6.0));
        f.draw(pm, BOLD, 24.0, &s, tx, sy, t.dim);
    }
    if let Some(it) = w.items.first() {
        let sy = ly + 66.0;
        let s = f.fit(SANS, 16.0, &it.label, lim(sy - 14.0, sy + 4.0));
        f.draw(pm, SANS, 16.0, &s, tx, sy, t.faint);
    }
    let (pos, dur, frac) = progress(ui, sid, w, now);
    if dur > 0.0 {
        let sy = ly + 128.0;
        let el = f.draw(pm, BOLD, 42.0, &fmt_time(pos), tx, sy, t.text);
        f.draw(pm, BOLD, 16.0, &format!("of {}", fmt_time(dur)), tx + el + 12.0, sy - 2.0, t.faint);
    }

    // the ring around the knob: its no-go zone, put to work
    let [kx, ky, kr] = t.keepout;
    if kr > 0.0 {
        let rr = kr + 24.0;
        if let Some(p) = arc_path(kx, ky, rr, 122.0, 108.0) {
            stroke(pm, &p, t.raised, 255, 8.0, false);
        }
        if dur > 0.0 {
            let sweep = 108.0 * frac;
            if let Some(p) = arc_path(kx, ky, rr, 230.0 - sweep, sweep.max(0.5)) {
                stroke(pm, &p, t.accent, 255, 8.0, false);
            }
            let an = (230.0 - sweep).to_radians();
            let (px, py) = (kx + rr * an.cos(), ky + rr * an.sin());
            circle(pm, px, py + 2.0, 10.0, [0, 0, 0], 110);
            circle(pm, px, py, 9.0, t.text, 255);
        }
    }

    // raised round controls
    let live = !w.text.is_empty();
    for (name, z) in &g.row {
        let (cx, cy, rad) = (z[0] + z[2] / 2.0, z[1] + z[3] / 2.0, z[2] / 2.0);
        let main = *name == "toggle" && live;
        circle(pm, cx, cy + 8.0, rad + 2.0, [0, 0, 0], if main { 0 } else { 110 });
        if main {
            circle(pm, cx, cy + 6.0, rad + 10.0, t.accent, 40);
            grad_circle(pm, cx, cy, rad, mix(t.accent, [255, 255, 255], 0.22), mix(t.accent, [0, 0, 0], 0.08));
        } else {
            grad_circle(pm, cx, cy, rad, mix(t.raised, t.text, 0.07), mix(t.raised, t.bg, 0.35));
        }
        // the lit rim along the top
        if let Some(p) = arc_path(cx, cy, rad - 0.5, 200.0, 140.0) {
            stroke(pm, &p, [255, 255, 255], 30, 1.0, false);
        }
        let c = if !live { t.faint } else if main { t.bg } else { t.text };
        glyph(f, pm, w, name, cx, cy, c, t.accent, t.bg);
        if active(w, name) {
            circle(pm, cx, z[1] + z[3] + 10.0, 3.0, t.accent, 255);
        }
    }
    volume(f, ui, sid, w, g.art, 18.0, pm, now, t.accent);
}

// ---------------------------------------------------------------- sleeve

fn sleeve(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let g = geom(t, w, r);
    let [x, y, wd, ht] = r;
    let dom = ui.images.get(&w.image).map(|i| i.dominant).unwrap_or(t.surface);
    // the ground takes its colour from the record
    rect(pm, x, y, wd, ht, mix(t.bg, dom, 0.22), 255);
    art_or_blank(ui, w, pm, f, g.art, 0.0);

    let tx = g.tx;
    let lim = |y0: f32, y1: f32| t.right_limit(y0, y1).min(x + wd - 14.0) - tx;
    let side = if w.label.is_empty() { "NOW PLAYING".to_string() } else { w.label.to_uppercase() };
    let s = f.fit(BOLD, 13.0, &side, lim(y, y + 24.0));
    f.draw(pm, BOLD, 13.0, &s, tx, y + 22.0, t.faint);
    rect(pm, tx, y + 34.0, lim(y + 34.0, y + 35.0), 1.0, t.line, 255);

    let (size, lines) = fit_lines(f, NARROW, &title(w).to_uppercase(), 96.0, 44.0, lim(y + 40.0, y + 210.0), 2);
    let mut by = y + 40.0 + size * 0.86;
    for l in &lines {
        f.draw(pm, NARROW, size, l, tx - 2.0, by, t.text);
        by += size * 0.88;
    }
    let ay = by - size * 0.88 + 34.0;
    if !w.sub.is_empty() {
        let s = f.fit(BOLD, 22.0, &w.sub, lim(ay - 18.0, ay));
        f.draw(pm, BOLD, 22.0, &s, tx, ay, t.text);
    }
    if let Some(it) = w.items.first() {
        let s = f.fit(SANS, 15.0, &it.label, lim(ay + 8.0, ay + 24.0));
        f.draw(pm, SANS, 15.0, &s, tx, ay + 24.0, t.dim);
    }
    let (pos, dur, frac) = progress(ui, sid, w, now);
    if dur > 0.0 {
        let [px, py, pw, _] = g.seek;
        f.draw(pm, BOLD, 14.0, &fmt_time(pos), px, py - 10.0, t.text);
        f.right(pm, BOLD, 14.0, &format!("−{}", fmt_time(dur - pos)), px + pw, py - 10.0, t.dim);
        rect(pm, px, py + 1.0, pw, 1.0, t.line, 255);
        rect(pm, px, py, pw * frac, 3.0, t.accent, 255);
        rect(pm, px + pw * frac - 1.5, py - 7.0, 3.0, 17.0, t.accent, 255);
    }

    // the spine: one strip of controls, each a full cell
    let y0 = g.row.first().map(|z| z.1[1] - 1.0).unwrap_or(y + ht);
    rect(pm, x, y0, wd, 1.0, t.line, 255);
    let live = !w.text.is_empty();
    for (i, (name, z)) in g.row.iter().enumerate() {
        let main = *name == "toggle" && live;
        if main {
            rect(pm, z[0], z[1], z[2], z[3], t.accent, 255);
        } else if i > 0 && g.row[i - 1].0 != "toggle" {
            rect(pm, z[0], z[1] + 22.0, 1.0, z[3] - 44.0, t.line, 255);
        }
        let (cx, cy) = (z[0] + z[2] / 2.0, z[1] + z[3] / 2.0 - 10.0);
        let c = if !live { t.faint } else if main { t.bg } else if active(w, name) { t.accent } else { t.text };
        glyph(f, pm, w, name, cx, cy, c, t.accent, t.bg);
        let cap = caption(w, name).to_uppercase();
        let cc = if main { t.bg } else { t.faint };
        f.centered(pm, BOLD, 10.0, &cap, cx, z[1] + z[3] - 18.0, cc);
    }
    volume(f, ui, sid, w, g.art, 0.0, pm, now, t.accent);
}

// ---------------------------------------------------------------- tiles

fn tiles(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let g = geom(t, w, r);
    let [x, y, wd, _] = r;
    let light = t.light();
    let shadow = |pm: &mut Pixmap, z: [f32; 4], rad: f32| {
        let k = if light { 22 } else { 70 };
        fill_rrect(pm, z[0] + 1.0, z[1] + 5.0, z[2] - 2.0, z[3], rad, [10, 20, 40], k);
    };
    let [ax, ay, a, _] = g.art;
    fill_rrect(pm, ax + 4.0, ay + 12.0, a - 8.0, a, 24.0, [10, 20, 40], if light { 50 } else { 110 });
    art_or_blank(ui, w, pm, f, g.art, 24.0);

    let tx = g.tx;
    let right = t.right_limit(y, y + a).min(x + wd);
    let info = [tx, y, right - tx, 150.0];
    shadow(pm, info, 24.0);
    fill_rrect(pm, info[0], info[1], info[2], info[3], 24.0, t.surface, 255);
    let inner = info[2] - 44.0;
    // the module chip: what's playing it
    let chip = if w.label.is_empty() { "Music".to_string() } else { format!("Music · {}", w.label) };
    let chip = f.fit(BOLD, 13.0, &chip, inner - 40.0);
    let cw = f.width(BOLD, 13.0, &chip) + 40.0;
    fill_rrect(pm, tx + 22.0, y + 20.0, cw, 26.0, 13.0, mix(t.surface, t.accent, 0.14), 255);
    for k in 0..2 {
        fill_rrect(pm, tx + 33.0 + k as f32 * 6.0, y + 26.0, 3.0, 12.0, 1.5, t.accent, 255);
    }
    f.draw(pm, BOLD, 13.0, &chip, tx + 52.0, y + 38.0, t.accent);
    let size = f.shrink_to_fit(BOLD, 42.0, 26.0, title(w), inner);
    let s = f.fit(BOLD, size, title(w), inner);
    f.draw(pm, BOLD, size, &s, tx + 22.0, y + 94.0, t.text);
    let mut meta = w.sub.clone();
    if let Some(it) = w.items.first() {
        if !meta.is_empty() {
            meta.push_str(" · ");
        }
        meta.push_str(&it.label);
    }
    let s = f.fit(SANS, 17.0, &meta, inner);
    f.draw(pm, SANS, 17.0, &s, tx + 22.0, y + 128.0, t.dim);

    let prog = [tx, y + 162.0, right - tx, a - 162.0];
    shadow(pm, prog, 24.0);
    fill_rrect(pm, prog[0], prog[1], prog[2], prog[3], 24.0, t.surface, 255);
    let (pos, dur, frac) = progress(ui, sid, w, now);
    let [px, py, pw, _] = g.seek;
    f.draw(pm, BOLD, 30.0, &fmt_time(pos), px, prog[1] + 40.0, t.text);
    if dur > 0.0 {
        f.right(pm, BOLD, 15.0, &fmt_time(dur), px + pw, prog[1] + 40.0, t.faint);
    }
    fill_rrect(pm, px, py, pw, 10.0, 5.0, t.raised, 255);
    if dur > 0.0 {
        fill_rrect(pm, px, py, (pw * frac).max(10.0), 10.0, 5.0, t.accent, 255);
    }

    let live = !w.text.is_empty();
    let ink = if light { [255, 255, 255] } else { t.bg };
    for (name, z) in &g.row {
        let main = *name == "toggle" && live;
        let on = active(w, name);
        if main {
            fill_rrect(pm, z[0], z[1] + 8.0, z[2], z[3], 22.0, t.accent, 70);
        } else {
            shadow(pm, *z, 22.0);
        }
        let bg = if main { t.accent } else if on { mix(t.surface, t.accent, 0.14) } else { t.surface };
        fill_rrect(pm, z[0], z[1], z[2], z[3], 22.0, bg, 255);
        let labelled = matches!(*name, "library" | "style");
        let (cx, cy) = (z[0] + z[2] / 2.0, z[1] + z[3] / 2.0 - if labelled { 10.0 } else { 0.0 });
        let c = if !live { t.faint } else if main { ink } else if on { t.accent } else { t.text };
        glyph(f, pm, w, name, cx, cy, c, t.accent, ink);
        if labelled {
            f.centered(pm, BOLD, 13.0, caption(w, name), cx, z[1] + z[3] - 22.0, t.dim);
        }
    }
    volume(f, ui, sid, w, g.art, 24.0, pm, now, t.accent);
}

// ---------------------------------------------------------------- radio

/// Draw the artwork as a 1-bit-ish CRT picture: four phosphor levels, ordered dither.
fn dither_art(pm: &mut Pixmap, z: [f32; 4], dark: Rgb, light: Rgb) {
    const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    let (x0, y0) = (z[0].max(0.0) as usize, z[1].max(0.0) as usize);
    let (x1, y1) = (((z[0] + z[2]) as usize).min(W as usize), ((z[1] + z[3]) as usize).min(H as usize));
    let pw = W as usize;
    let data = pm.data_mut();
    let levels = 4.0;
    for yy in y0..y1 {
        for xx in x0..x1 {
            let i = (yy * pw + xx) * 4;
            let l = (0.299 * data[i] as f32 + 0.587 * data[i + 1] as f32 + 0.114 * data[i + 2] as f32) / 255.0;
            let l = (l * 1.25 - 0.08).clamp(0.0, 1.0);
            let th = (BAYER[(yy / 2) % 4][(xx / 2) % 4] as f32 + 0.5) / 16.0;
            let q = ((l * (levels - 1.0)) + th - 0.5).round().clamp(0.0, levels - 1.0) / (levels - 1.0);
            let c = mix(dark, light, q);
            data[i] = c[0];
            data[i + 1] = c[1];
            data[i + 2] = c[2];
        }
    }
}

fn radio(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let g = geom(t, w, r);
    let [x, y, wd, ht] = r;
    let playing = w.playing == Some(true);
    let secs = now.saturating_duration_since(ui.started).as_secs_f32();
    let blink = (secs * 2.0) as i32 % 2 == 0;

    // the picture window
    let [ax, ay, a, _] = g.art;
    stroke_box(pm, [ax - 12.0, ay - 12.0, a + 24.0, a + 24.0], t.faint, 2.0);
    stroke_box(pm, [ax - 4.0, ay - 4.0, a + 8.0, a + 8.0], t.line, 1.0);
    for (cx, cy) in [(ax - 12.0, ay - 12.0), (ax + a + 4.0, ay - 12.0), (ax - 12.0, ay + a + 4.0), (ax + a + 4.0, ay + a + 4.0)] {
        rect(pm, cx, cy, 8.0, 8.0, t.accent, 255);
    }
    art_or_blank(ui, w, pm, f, g.art, 0.0);
    dither_art(pm, g.art, mix(t.bg, t.surface, 0.5), mix(t.accent, [255, 255, 255], 0.3));
    let src = if w.label.is_empty() { "SRC: --".to_string() } else { format!("SRC: {}", w.label.to_uppercase()) };
    let s = f.fit(MONO, 15.0, &src, a + 24.0);
    f.draw(pm, MONO, 15.0, &s, ax - 12.0, ay + a + 30.0, t.faint);

    // level meter and the big readout
    let tx = g.tx;
    let right = t.right_limit(y, y + 220.0).min(x + wd) - 12.0;
    f.draw(pm, MONO, 15.0, "LVL", tx, y + 30.0, t.faint);
    for i in 0..14 {
        let lit = if !w.values.is_empty() && playing {
            band(&w.values, i, 14) * 14.0 > i as f32 * 0.7
        } else if playing {
            (i as f32) < 8.0 + 4.0 * (secs * 3.1).sin().abs()
        } else {
            false
        };
        let h = 4.0 + i as f32 * 2.0;
        rect(pm, tx + 36.0 + i as f32 * 13.0, y + 32.0 - h, 8.0, h, if lit { t.accent } else { t.raised }, 255);
    }
    let (pos, dur, frac) = progress(ui, sid, w, now);
    let readout = if dur > 0.0 { format!("{:02}:{:02}", pos as u32 / 60, pos as u32 % 60) } else { "--:--".into() };
    let size = f.shrink_to_fit(BOLD, 116.0, 60.0, &readout, right - tx - 20.0);
    f.draw(pm, BOLD, size, &readout, tx + 6.0, y + 150.0, t.accent);
    f.draw(pm, MONO, 15.0, if playing { "ELAPSED" } else { "HOLD" }, tx + 10.0, y + 184.0, t.faint);
    if dur > 0.0 {
        f.right(pm, MONO, 15.0, &format!("TOTAL {}", fmt_time(dur)), right, y + 184.0, t.dim);
    }

    // the knob is the tuning dial: progress on a scale around it
    let [kx, ky, kr] = t.keepout;
    if kr > 0.0 {
        let (a0, a1) = (226.0f32, 132.0f32);
        for i in 0..=20 {
            let an = (a0 + (a1 - a0) * i as f32 / 20.0).to_radians();
            let maj = i % 4 == 0;
            let (r1, r2) = (kr + 10.0, kr + if maj { 28.0 } else { 20.0 });
            if let Some(p) = polyline(&[(kx + r1 * an.cos(), ky + r1 * an.sin()), (kx + r2 * an.cos(), ky + r2 * an.sin())]) {
                stroke(pm, &p, t.faint, 255, 2.0, false);
            }
            if maj {
                let lr = kr + 46.0;
                let lab = (i * 5).to_string();
                f.centered(pm, MONO, 14.0, &lab, kx + lr * an.cos(), ky + lr * an.sin() + 5.0, t.faint);
            }
        }
        if dur > 0.0 {
            let an = (a0 + (a1 - a0) * frac).to_radians();
            if let Some(p) = polyline(&[(kx + kr * an.cos(), ky + kr * an.sin()), (kx + (kr + 38.0) * an.cos(), ky + (kr + 38.0) * an.sin())]) {
                stroke(pm, &p, t.accent, 255, 4.0, false);
            }
        }
    }

    // subtitles and the button row
    let band_top = y + 248.0;
    stroke_box(pm, [x, band_top, wd, ht - 248.0], t.faint, 2.0);
    let mut line1 = title(w).to_string();
    if !w.sub.is_empty() {
        line1 = format!("{}: {}", w.sub.to_uppercase(), title(w));
    }
    let s = f.fit(BOLD, 24.0, &line1, wd - 40.0);
    f.draw(pm, BOLD, 24.0, &s, x + 18.0, band_top + 34.0, t.text);
    if let Some(it) = w.items.first() {
        let s = f.fit(SANS, 19.0, &format!("from {}{}", it.label, if blink { "_" } else { "" }), wd - 40.0);
        f.draw(pm, SANS, 19.0, &s, x + 18.0, band_top + 60.0, t.dim);
    }
    let live = !w.text.is_empty();
    for (name, z) in &g.row {
        let main = *name == "toggle" && live;
        let on = active(w, name);
        if main {
            rect(pm, z[0], z[1], z[2], z[3], t.accent, 255);
        } else {
            stroke_box(pm, *z, if on { t.accent } else { t.faint }, 2.0);
        }
        let c = if !live { t.faint } else if main { t.bg } else if on { t.accent } else { t.dim };
        let (cx, cy) = (z[0] + z[2] / 2.0, z[1] + z[3] / 2.0);
        let label = match *name {
            "library" => "LIB",
            "shuffle" => "SHFL",
            "repeat" if w.repeat == "one" => "RPT 1",
            "repeat" => "RPT",
            "style" if w.style == "retro" => "MODERN",
            "style" => "RETRO",
            _ => "",
        };
        if label.is_empty() {
            match *name {
                "prev" => {
                    tri(pm, [(cx - 2.0, cy - 10.0), (cx - 2.0, cy + 10.0), (cx - 20.0, cy)], c);
                    tri(pm, [(cx + 16.0, cy - 10.0), (cx + 16.0, cy + 10.0), (cx - 2.0, cy)], c);
                }
                "next" => {
                    tri(pm, [(cx - 16.0, cy - 10.0), (cx - 16.0, cy + 10.0), (cx + 2.0, cy)], c);
                    tri(pm, [(cx + 2.0, cy - 10.0), (cx + 2.0, cy + 10.0), (cx + 20.0, cy)], c);
                }
                _ => {
                    let word = if playing { "PAUSE" } else { "PLAY" };
                    let ww = f.width(BOLD, 26.0, word) + 34.0;
                    let sx = cx - ww / 2.0;
                    if playing {
                        rect(pm, sx, cy - 11.0, 7.0, 22.0, c, 255);
                        rect(pm, sx + 12.0, cy - 11.0, 7.0, 22.0, c, 255);
                    } else {
                        tri(pm, [(sx, cy - 11.0), (sx, cy + 11.0), (sx + 18.0, cy)], c);
                    }
                    f.draw(pm, BOLD, 26.0, word, sx + 34.0, cy + 9.0, c);
                }
            }
        } else {
            f.centered(pm, BOLD, 24.0, label, cx, cy + 8.0, c);
        }
    }
    volume(f, ui, sid, w, g.art, 0.0, pm, now, t.accent);
}

// ---------------------------------------------------------------- swiss

fn swiss(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let g = geom(t, w, r);
    let [x, y, wd, _] = r;
    let lim = |y0: f32, y1: f32| t.right_limit(y0, y1).min(x + wd) - x - 8.0;
    let tw = lim(y, y + 100.0);
    let size = f.shrink_to_fit(BOLD, 104.0, 48.0, title(w), tw);
    let s = f.fit(BOLD, size, title(w), tw);
    f.draw(pm, BOLD, size, &s, x - 4.0, y + 90.0, t.text);
    if !w.sub.is_empty() {
        let s = f.fit(BOLD, 24.0, &w.sub, 520.0);
        f.draw(pm, BOLD, 24.0, &s, x, y + 134.0, t.text);
    }
    if let Some(it) = w.items.first() {
        let s = f.fit(SANS, 17.0, &it.label, 520.0);
        f.draw(pm, SANS, 17.0, &s, x, y + 162.0, t.dim);
    }
    art_or_blank(ui, w, pm, f, g.art, 0.0);
    let (pos, dur, frac) = progress(ui, sid, w, now);
    let [px, py, pw, _] = g.seek;
    f.draw(pm, BOLD, 38.0, &fmt_time(pos), px, py - 16.0, t.text);
    if dur > 0.0 {
        f.right(pm, SANS, 18.0, &fmt_time(dur), px + pw, py - 18.0, t.dim);
    }
    rect(pm, px, py, pw, 2.0, t.line, 255);
    rect(pm, px, py - 2.0, pw * frac, 6.0, t.accent, 255);

    let live = !w.text.is_empty();
    for (name, z) in &g.row {
        let main = *name == "toggle" && live;
        if main {
            rect(pm, z[0], z[1], z[2], z[3], t.accent, 255);
        } else {
            stroke_box(pm, *z, t.line, 2.0);
        }
        let labelled = matches!(*name, "library" | "style" | "shuffle" | "repeat");
        let (cx, cy) = (z[0] + z[2] / 2.0, z[1] + z[3] / 2.0 - if labelled { 10.0 } else { 0.0 });
        let c = if !live { t.faint } else if main { [255, 255, 255] } else { t.text };
        glyph(f, pm, w, name, cx, cy, c, t.text, t.bg);
        if labelled {
            let cap = match *name {
                "shuffle" if active(w, name) => "On",
                "shuffle" => "Shuffle",
                "repeat" if w.repeat == "one" => "One",
                "repeat" if w.repeat == "all" => "All",
                "repeat" => "Repeat",
                other => caption(w, other),
            };
            f.centered(pm, BOLD, 14.0, cap, cx, z[1] + z[3] - 16.0, t.text);
        }
        if active(w, name) {
            rect(pm, z[0] + z[2] - 16.0, z[1] + 6.0, 10.0, 10.0, t.accent, 255);
        }
    }
    volume(f, ui, sid, w, g.art, 0.0, pm, now, t.accent);
}
