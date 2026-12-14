//! Now Playing looks you pick apart from the theme (the player's Style key steps through them):
//!
//!   glass     the cover blurred behind everything, a small sharp cover, frosted pill keys
//!   waveform  the track as a waveform in the cover's colours: tap or drag along it to scrub, the
//!             playhead glowing through it, live levels where it plays
//!   jukebox   the covers in a row: the two that just played on the left, the one playing in
//!             the middle, what's next on the right; swipe (or tap a side card) and the row
//!             slides along to the next or previous song
//!
//! Both set their own type (Figtree) and colours, whatever the theme; the theme's own player is
//! "modern", and "retro" is the Winamp-style one (`retro`, `skin`).

use std::cell::RefCell;
use std::time::Instant;

use perch_proto::Widget;
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

use crate::draw::*;
use crate::fx::{self, rgba};
use crate::icons;
use crate::np::{active, ell, offers, track, tx, tx_center, tx_right, wrap, Track};
use crate::render::fmt_time;
use crate::state::Ui;
use crate::text::{Fonts, FILE};
use crate::theme::{mix, Rgb};
use crate::{H, W};

const MED: usize = FILE | 11;
const XBOLD: usize = FILE | 12;
const SEMI: usize = FILE | 20;
const BOLD: usize = FILE | 21;
const WHITE: Rgb = [255, 255, 255];

/// Whether a Now Playing style is one of these looks.
pub fn is(style: &str) -> bool {
    matches!(style, "glass" | "waveform" | "jukebox") || FORMATS.contains(&style)
}

/// The looks in the order the Style key goes through them (the module keeps the choice).
pub const ORDER: [&str; 10] = ["modern", "glass", "waveform", "jukebox", "vinyl", "cassette", "reel", "cd", "minidisc", "retro"];

fn keys_row(y: f32, h: f32, x0: f32, x1: f32) -> Vec<(&'static str, [f32; 4])> {
    let names = ["library", "shuffle", "prev", "toggle", "next", "repeat", "style"];
    let w = (x1 - x0) / names.len() as f32;
    names.iter().enumerate().map(|(i, n)| (*n, [x0 + i as f32 * w, y, w, h])).collect()
}

/// Tap zones, as the player's own: the keys, and the seek bar (or the waveform).
pub fn zones(w: &Widget) -> Vec<(&'static str, [f32; 4])> {
    let (mut z, seek) = match w.style.as_str() {
        "glass" => (keys_row(360.0, 88.0, 40.0, 760.0), [312.0, 214.0, 400.0, 40.0]),
        "jukebox" => {
            let mut z = keys_row(412.0, 64.0, 120.0, 680.0);
            // a tap on the cards either side goes back or on
            z.push(("prev", [0.0, 60.0, 250.0, 280.0]));
            z.push(("next", [550.0, 60.0, 186.0, 280.0]));
            (z, [CX - CW / 2.0, 24.0 + CH - 40.0, CW, 56.0])
        }
        s if FORMATS.contains(&s) => (keys_row(412.0, 64.0, 120.0, 680.0), [120.0, 368.0, 560.0, 42.0]),
        _ => (keys_row(380.0, 84.0, 24.0, 776.0), WAVE_AREA),
    };
    z.retain(|(n, _)| offers(w, n));
    if w.max.unwrap_or(0.0) > 0.0 {
        z.push(("seek", seek));
    }
    z
}

pub fn draw(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, pm: &mut Pixmap, now: Instant) {
    let d = track(ui, sid, w, now);
    match w.style.as_str() {
        "glass" => glass(f, ui, w, &d, pm),
        "jukebox" => jukebox(f, ui, w, &d, pm, now),
        s if FORMATS.contains(&s) => formats(f, ui, w, &d, pm),
        _ => waveform(f, ui, w, &d, pm, now),
    }
}

fn icon_for(w: &Widget, name: &str, playing: bool) -> &'static str {
    match name {
        "library" => "library-big",
        "shuffle" => "shuffle",
        "prev" => "skip-back",
        "toggle" if playing => "pause",
        "toggle" => "play",
        "next" => "skip-forward",
        "repeat" if w.repeat == "one" => "repeat-1",
        "repeat" => "repeat",
        _ => "sparkles",
    }
}

// ---------------------------------------------------------------- glass

thread_local! {
    static BLUR: RefCell<Option<(u64, Pixmap)>> = const { RefCell::new(None) };
}

/// The cover filling the screen, blurred hard and dimmed: made once per cover.
fn blurred_cover(src: &Pixmap, pm: &mut Pixmap) {
    let id = fx::image_id(src);
    BLUR.with(|b| {
        let mut b = b.borrow_mut();
        if b.as_ref().is_none_or(|(k, _)| *k != id) {
            // small first (the blur is wide, so a fifth of the size loses nothing), then blur
            let (sw, sh) = (160u32, 96u32);
            let Some(mut small) = Pixmap::new(sw, sh) else { return };
            let s = (sw as f32 / src.width() as f32).max(sh as f32 / src.height() as f32);
            let (dw, dh) = (src.width() as f32 * s, src.height() as f32 * s);
            let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
            small.draw_pixmap(0, 0, src.as_ref(), &paint, Transform::from_row(s, 0.0, 0.0, s, (sw as f32 - dw) / 2.0, (sh as f32 - dh) / 2.0), None);
            fx::blur_rgb(&mut small, 5.0);
            let Some(mut big) = Pixmap::new(W, H) else { return };
            let k = W as f32 / sw as f32;
            big.draw_pixmap(0, 0, small.as_ref(), &paint, Transform::from_scale(k, H as f32 / sh as f32), None);
            // dim it so white type reads on any cover
            rect(&mut big, 0.0, 0.0, W as f32, H as f32, [0, 0, 0], 0x70);
            *b = Some((id, big));
        }
        if let Some((_, big)) = b.as_ref() {
            pm.data_mut().copy_from_slice(big.data());
        }
    });
}

fn glass(f: &mut Fonts, ui: &Ui, w: &Widget, d: &Track, pm: &mut Pixmap) {
    let t = &ui.theme;
    match ui.images.get(&w.image) {
        Some(i) => blurred_cover(&i.pm, pm),
        None => {
            rect(pm, 0.0, 0.0, W as f32, H as f32, [24, 26, 34], 255);
            fx::backdrop(pm, [24, 26, 34], rgba(t.accent, 0x40), 0.3, 0.3, 0.7, 0.8);
        }
    }
    // the cover, small and sharp
    let (cx, cy, cs) = (40.0, 48.0, 240.0);
    fx::shadow(pm, cx, cy, cs, cs, 20.0, 0.0, 18.0, 36.0, 0.0, [0, 0, 0, 0x80]);
    match ui.images.get(&w.image) {
        Some(i) => fx::art(pm, &i.pm, cx, cy, cs, cs, 20.0),
        None => {
            fill_rrect(pm, cx, cy, cs, cs, 20.0, [48, 52, 64], 255);
            icons::centered(pm, "music-2", cx + cs / 2.0, cy + cs / 2.0, 64.0, [140, 146, 160], 255);
        }
    }
    let x = 312.0;
    let src = if d.app.is_empty() { "NOW PLAYING".to_string() } else { format!("NOW PLAYING · {}", d.app.to_uppercase()) };
    let s = ell(f, SEMI, 12.0, 1.2, &src, 380.0);
    tx(f, pm, SEMI, 12.0, 1.2, &s, x, 56.0, mix(WHITE, [0, 0, 0], 0.4));
    let mut y = 74.0;
    let lines = wrap(f, XBOLD, 40.0, -0.8, d.title, 400.0);
    for (i, l) in lines.iter().take(2).enumerate() {
        let l = if i == 1 && lines.len() > 2 { ell(f, XBOLD, 40.0, -0.8, &format!("{l}…"), 400.0) } else { l.clone() };
        tx(f, pm, XBOLD, 40.0, -0.8, &l, x, y, WHITE);
        y += 44.0;
    }
    let s = ell(f, BOLD, 20.0, 0.0, d.artist, 400.0);
    tx(f, pm, BOLD, 20.0, 0.0, &s, x, y + 4.0, mix(WHITE, [0, 0, 0], 0.15));
    let album = if d.year.is_empty() { d.album.to_string() } else { format!("{} · {}", d.album, d.year) };
    let s = ell(f, MED, 15.0, 0.0, &album, 400.0);
    tx(f, pm, MED, 15.0, 0.0, &s, x, y + 32.0, mix(WHITE, [0, 0, 0], 0.35));

    // progress: a frosted track, a white fill
    if d.dur > 0.0 {
        fill_rrect(pm, x, 232.0, 400.0, 6.0, 3.0, WHITE, 0x40);
        fill_rrect(pm, x, 232.0, (400.0 * d.frac).max(6.0), 6.0, 3.0, WHITE, 255);
        circle(pm, x + 400.0 * d.frac, 235.0, 7.0, WHITE, 255);
        tx(f, pm, SEMI, 13.0, 0.0, &fmt_time(d.pos), x, 248.0, mix(WHITE, [0, 0, 0], 0.3));
        tx_right(f, pm, SEMI, 13.0, 0.0, &format!("−{}", fmt_time(d.dur - d.pos)), x + 400.0, 248.0, mix(WHITE, [0, 0, 0], 0.3));
    }

    // the keys on one frosted pill
    fill_rrect(pm, 40.0, 360.0, 720.0, 88.0, 44.0, WHITE, 0x24);
    stroke_rrect(pm, 40.5, 360.5, 719.0, 87.0, 43.5, WHITE, 0x38, 1.0);
    for (name, z) in zones(w).into_iter().filter(|(n, _)| *n != "seek") {
        let (kx, ky) = (z[0] + z[2] / 2.0, z[1] + z[3] / 2.0);
        if name == "toggle" {
            fx::shadow(pm, kx - 34.0, ky - 34.0, 68.0, 68.0, 34.0, 0.0, 6.0, 16.0, 0.0, [0, 0, 0, 0x50]);
            circle(pm, kx, ky, 34.0, WHITE, 255);
            icons::centered(pm, icon_for(w, name, d.playing), kx, ky, 30.0, [20, 22, 28], 255);
            continue;
        }
        let on = active(w, name);
        if on {
            circle(pm, kx, ky, 26.0, WHITE, 0x30);
        }
        icons::centered(pm, icon_for(w, name, d.playing), kx, ky, if matches!(name, "prev" | "next") { 30.0 } else { 24.0 }, WHITE, if on || matches!(name, "prev" | "next") { 255 } else { 0xCC });
    }
}

// ---------------------------------------------------------------- colour

fn hsv(h: f32, s: f32, v: f32) -> Rgb {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [((r + m) * 255.0) as u8, ((g + m) * 255.0) as u8, ((b + m) * 255.0) as u8]
}

fn hue_of(c: Rgb) -> f32 {
    let [r, g, b] = c.map(|v| v as f32 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let d = mx - mn;
    if d < 1e-4 {
        return 20.0;
    }
    let h = if mx == r { ((g - b) / d).rem_euclid(6.0) } else if mx == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    h * 60.0
}

/// The cover's colour, for the room around it: saturated pixels count most.
fn tint(src: &Pixmap) -> Rgb {
    let Some(mut s) = Pixmap::new(8, 8) else { return [120, 80, 40] };
    let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
    s.draw_pixmap(0, 0, src.as_ref(), &paint, Transform::from_row(8.0 / src.width() as f32, 0.0, 0.0, 8.0 / src.height() as f32, 0.0, 0.0), None);
    let (mut acc, mut wsum) = ([0f32; 3], 0f32);
    for px in s.data().chunks_exact(4) {
        let (r, g, b) = (px[0] as f32, px[1] as f32, px[2] as f32);
        let sat = r.max(g).max(b) - r.min(g).min(b);
        let w = 4.0 + sat * sat / 64.0;
        acc[0] += r * w;
        acc[1] += g * w;
        acc[2] += b * w;
        wsum += w;
    }
    let c = acc.map(|v| v / wsum.max(1.0));
    // richer than the average, bright enough to glow, never white
    let m = (c[0] + c[1] + c[2]) / 3.0;
    let c = c.map(|v| m + (v - m) * 2.2);
    let lo = c[0].min(c[1]).min(c[2]);
    let c = if lo < 0.0 { c.map(|v| v - lo) } else { c };
    let top = c[0].max(c[1]).max(c[2]).max(1.0);
    c.map(|v| (v * 200.0 / top).clamp(0.0, 255.0) as u8)
}

thread_local! {
    static TINTS: RefCell<Option<(u64, Rgb)>> = const { RefCell::new(None) };
}

/// `tint`, remembered for the cover on show.
fn cover_tint(src: Option<&Pixmap>) -> Rgb {
    let Some(src) = src else { return [150, 96, 52] };
    let id = fx::image_id(src);
    TINTS.with(|t| {
        let mut t = t.borrow_mut();
        match *t {
            Some((k, c)) if k == id => c,
            _ => {
                let c = tint(src);
                *t = Some((id, c));
                c
            }
        }
    })
}

/// Where a finger came down and where it is now, if it's on `area`.
fn dragging(ui: &Ui, area: [f32; 4]) -> Option<((f32, f32), (f32, f32))> {
    let from = ui.touch_from?;
    let at = ui.touch?;
    let inside = from.0 >= area[0] && from.0 <= area[0] + area[2] && from.1 >= area[1] && from.1 <= area[1] + area[3];
    inside.then_some((from, at))
}

/// Where a finger drags in this look instead of changing screens: the waveform (to scrub) or
/// the row of covers (to change song).
pub fn gesture_area(w: &Widget) -> Option<[f32; 4]> {
    match w.style.as_str() {
        "waveform" => Some(WAVE_AREA),
        "jukebox" => Some([0.0, 0.0, W as f32, 376.0]),
        _ => None,
    }
}

// ---------------------------------------------------------------- waveform

const WAVE_AREA: [f32; 4] = [24.0, 120.0, 752.0, 220.0];

/// A waveform for the track: the same shape every time it plays (seeded by the title), smooth
/// like a real one, louder in the middle.
fn shape(title: &str, n: usize) -> Vec<f32> {
    let mut seed: u64 = 1469598103934665603;
    for b in title.bytes() {
        seed = (seed ^ b as u64).wrapping_mul(1099511628211);
    }
    let mut rnd = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % 10_000) as f32 / 10_000.0
    };
    let raw: Vec<f32> = (0..n).map(|_| rnd()).collect();
    (0..n)
        .map(|i| {
            let a = raw[i.saturating_sub(1)] * 0.25 + raw[i] * 0.5 + raw[(i + 1).min(n - 1)] * 0.25;
            let pos = i as f32 / n as f32;
            let body = 0.55 + 0.45 * (std::f32::consts::PI * pos).sin();
            let fade = (pos * 14.0).min(1.0) * ((1.0 - pos) * 10.0).min(1.0);
            (0.18 + 0.82 * a) * body * fade.max(0.08)
        })
        .collect()
}

thread_local! {
    static WAVE_ROOM: RefCell<Option<(i32, Pixmap)>> = const { RefCell::new(None) };
}

/// Night, with the cover's colour glowing in from one corner and its neighbour hue from the
/// other. Made once per colour.
fn wave_room(pm: &mut Pixmap, h0: f32) {
    use tiny_skia::{Color, GradientStop, Paint, Point, RadialGradient, Rect, SpreadMode};
    let key = h0 as i32 / 4;
    WAVE_ROOM.with(|r| {
        let mut r = r.borrow_mut();
        if r.as_ref().is_none_or(|(k, _)| *k != key) {
            let Some(mut s) = Pixmap::new(W, H) else { return };
            s.fill(Color::from_rgba8(9, 8, 14, 255));
            let (w, h) = (W as f32, H as f32);
            let Some(rect) = Rect::from_xywh(0.0, 0.0, w, h) else { return };
            for (hue, cx, cy, rx, ry, a) in [(h0, 0.12, 0.05, 0.75, 0.9, 0x70u8), (h0 + 70.0, 0.95, 0.95, 0.7, 0.8, 0x58)] {
                let c = hsv(hue, 0.8, 0.9);
                if let Some(shader) = RadialGradient::new(
                    Point::from_xy(0.0, 0.0),
                    Point::from_xy(0.0, 0.0),
                    1.0,
                    vec![GradientStop::new(0.0, Color::from_rgba8(c[0], c[1], c[2], a)), GradientStop::new(1.0, Color::from_rgba8(c[0], c[1], c[2], 0))],
                    SpreadMode::Pad,
                    Transform::from_row(rx * w, 0.0, 0.0, ry * h, cx * w, cy * h),
                ) {
                    s.fill_rect(rect, &Paint { shader, ..Paint::default() }, Transform::identity(), None);
                }
            }
            *r = Some((key, s));
        }
        if let Some((_, s)) = r.as_ref() {
            pm.data_mut().copy_from_slice(s.data());
        }
    });
}

fn waveform(f: &mut Fonts, ui: &Ui, w: &Widget, d: &Track, pm: &mut Pixmap, now: Instant) {
    let cover = ui.images.get(&w.image).map(|i| &i.pm);
    let h0 = hue_of(cover_tint(cover));
    wave_room(pm, h0);
    let lit = hsv(h0, 0.55, 1.0);

    // the track up top
    let (ax, ay, a) = (24.0, 24.0, 64.0);
    match cover {
        Some(c) => fx::art(pm, c, ax, ay, a, a, 10.0),
        None => fill_rrect(pm, ax, ay, a, a, 10.0, [36, 36, 46], 255),
    }
    let s = ell(f, XBOLD, 24.0, -0.3, d.title, 560.0);
    tx(f, pm, XBOLD, 24.0, -0.3, &s, 104.0, 28.0, WHITE);
    let sub = [d.artist, d.album].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(" · ");
    let s = ell(f, SEMI, 15.0, 0.0, &sub, 560.0);
    tx(f, pm, SEMI, 15.0, 0.0, &s, 104.0, 62.0, mix(lit, WHITE, 0.4));

    // a finger on the waveform scrubs: the playhead follows it, the song jumps where it lifts
    let [x0, top, ww, wh] = WAVE_AREA;
    let x1 = x0 + ww;
    let scrub = dragging(ui, WAVE_AREA).map(|(_, at)| ((at.0 - x0) / ww).clamp(0.0, 1.0));
    let frac = scrub.unwrap_or(d.frac);

    // the waveform: the played part in the cover's colours, running into the next hue; the rest
    // quiet; the whole thing shimmering while it plays and the bars at the playhead alive
    let (mid, half) = (top + wh * 0.5 + 10.0, 92.0);
    let step = 4.0;
    let n = (ww / step) as usize;
    let amp = shape(d.title, n);
    let at = (frac * n as f32) as isize;
    let secs = now.saturating_duration_since(ui.started).as_secs_f32();
    for (i, v) in amp.iter().enumerate() {
        let x = x0 + i as f32 * step;
        let u = i as f32 / n as f32;
        let near = (i as isize - at).unsigned_abs() as f32;
        let shimmer = if d.playing { 1.0 + 0.12 * (secs * 2.4 - i as f32 * 0.16).sin() } else { 1.0 };
        let alive = if d.playing && near < 8.0 {
            let live = if w.values.is_empty() { 0.5 + 0.5 * (secs * 9.0 + i as f32).sin() } else { crate::render::band(&w.values, i % 8, 8) };
            1.0 + 0.45 * live * (1.0 - near / 8.0)
        } else {
            1.0
        };
        let h = (v * half * alive * shimmer).max(2.0);
        let played = (i as isize) < at;
        let col = hsv(h0 + 80.0 * u, 0.72, 1.0);
        let c = if played { col } else { mix(col, [20, 18, 28], 0.72) };
        rect(pm, x, mid - h, step - 1.5, h, c, 255);
        rect(pm, x, mid + 3.0, step - 1.5, h * 0.5, c, if played { 0x70 } else { 0x48 });
    }

    // the playhead: a line, a glow that breathes, and the time riding on it
    let px = x0 + ww * frac;
    let pulse = 0.5 + 0.5 * (secs * 3.0).sin();
    for (r, al) in [(26.0, 0x14u8), (18.0, 0x22), (11.0, 0x40)] {
        circle(pm, px, mid, r + pulse * 4.0, lit, al);
    }
    rect(pm, px - 1.0, mid - half - 18.0, 2.0, half * 1.5 + 34.0, WHITE, 255);
    circle(pm, px, mid, 6.0, WHITE, 255);
    if d.dur > 0.0 {
        let shown = if scrub.is_some() { d.dur * frac } else { d.pos };
        let label = fmt_time(shown);
        let lw = 64.0;
        let bx = (px - lw / 2.0).clamp(x0, x1 - lw);
        let by = mid - half - 46.0;
        fill_rrect(pm, bx, by, lw, 26.0, 13.0, if scrub.is_some() { lit } else { WHITE }, 255);
        tx_center(f, pm, BOLD, 14.0, 0.0, &label, bx + lw / 2.0, by + 4.0, [16, 14, 22]);
        tx_right(f, pm, SEMI, 13.0, 0.0, &fmt_time(d.dur), x1, mid + half * 0.55 + 14.0, mix(lit, WHITE, 0.5));
    }

    // the keys, plain
    for (name, z) in zones(w).into_iter().filter(|(n, _)| *n != "seek") {
        let (kx, ky) = (z[0] + z[2] / 2.0, z[1] + z[3] / 2.0);
        if name == "toggle" {
            circle(pm, kx, ky, 32.0, lit, 255);
            icons::centered(pm, icon_for(w, name, d.playing), kx, ky, 28.0, [16, 14, 22], 255);
            continue;
        }
        let on = active(w, name);
        icons::centered(pm, icon_for(w, name, d.playing), kx, ky, 24.0, if on { lit } else { [210, 208, 222] }, 255);
        if on {
            circle(pm, kx, ky + 22.0, 2.5, lit, 255);
        }
    }
}

// ---------------------------------------------------------------- jukebox

/// One card: the cover with the song under it, on smoky glass. Made at the centre card's size;
/// the side ones are the same picture, smaller and dimmer.
const CW: f32 = 264.0;
const CH: f32 = 336.0;
const PAD: f32 = 24.0;
/// Where the centre card sits.
const CX: f32 = 400.0;
const CY: f32 = 24.0 + CH / 2.0;
/// How far from the middle, how big and how dim a card is, one place apart each.
const SLOTS: [(f32, f32, u8); 4] = [(0.0, 1.0, 0), (192.0, 0.8, 0x58), (334.0, 0.64, 0x98), (450.0, 0.5, 0xe0)];
const SLIDE: f32 = 0.38;

/// The row's movement: `p` is how far it has moved along (+1: one card to the left, the next
/// song in the middle), easing from `from` to `to`.
#[derive(Default)]
struct Row {
    from: f32,
    to: f32,
    at: Option<Instant>,
    /// a swipe or tap asked for the next (+1) or previous (-1) song: waiting for it to come
    wait: i32,
    wait_at: Option<Instant>,
    /// the song in the middle, and the one before it, as last drawn
    title: String,
    before: String,
}

impl Row {
    fn p(&self, now: Instant) -> f32 {
        match self.at {
            Some(at) => {
                let t = (now.saturating_duration_since(at).as_secs_f32() / SLIDE).min(1.0);
                self.from + (self.to - self.from) * (1.0 - (1.0 - t).powi(3))
            }
            None => self.to,
        }
    }

    fn go(&mut self, to: f32, now: Instant) {
        self.from = self.p(now);
        self.to = to;
        self.at = Some(now);
    }
}

thread_local! {
    static ROW: RefCell<Row> = RefCell::new(Row::default());
    /// The room and the cards either side, while the row stands still.
    static SCENE: RefCell<Option<(u64, Pixmap)>> = const { RefCell::new(None) };
    static ROOM: RefCell<Option<(Rgb, Pixmap)>> = const { RefCell::new(None) };
    /// Cards as made (undimmed), by what's on them.
    static CARDS: RefCell<Vec<(u64, Pixmap)>> = const { RefCell::new(Vec::new()) };
}

/// A swipe or a tap moved the row one card: +1 for the next song, -1 for the previous one.
pub fn shift(dir: i32, now: Instant) {
    ROW.with(|r| {
        let mut r = r.borrow_mut();
        r.go(dir.signum() as f32, now);
        r.wait = dir.signum();
        r.wait_at = Some(now);
    });
}

/// Is the row moving (so frames keep coming even while the music is paused)?
pub fn moving(now: Instant) -> bool {
    ROW.with(|r| {
        let r = r.borrow();
        r.wait != 0 || r.at.is_some_and(|at| now.saturating_duration_since(at).as_secs_f32() < SLIDE + 0.05)
    })
}

fn room(pm: &mut Pixmap, c: Rgb) {
    use tiny_skia::{Color, GradientStop, LinearGradient, Paint, Point, RadialGradient, Rect, SpreadMode};
    ROOM.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.as_ref().is_none_or(|(k, _)| *k != c) {
            let Some(mut s) = Pixmap::new(W, H) else { return };
            let col = |c: Rgb, a: u8| Color::from_rgba8(c[0], c[1], c[2], a);
            let (w, h) = (W as f32, H as f32);
            let Some(r) = Rect::from_xywh(0.0, 0.0, w, h) else { return };
            if let Some(shader) = LinearGradient::new(
                Point::from_xy(0.0, 0.0),
                Point::from_xy(0.0, h),
                vec![GradientStop::new(0.0, col(c, 255)), GradientStop::new(0.55, col(mix(c, [0, 0, 0], 0.25), 255)), GradientStop::new(1.0, col(mix(c, [0, 0, 0], 0.6), 255))],
                SpreadMode::Pad,
                Transform::identity(),
            ) {
                s.fill_rect(r, &Paint { shader, ..Paint::default() }, Transform::identity(), None);
            }
            // a pool of shade under the cards, as if they stood in the light
            if let Some(shader) = RadialGradient::new(
                Point::from_xy(0.0, 0.0),
                Point::from_xy(0.0, 0.0),
                1.0,
                vec![GradientStop::new(0.0, col([0, 0, 0], 0xb0)), GradientStop::new(1.0, col([0, 0, 0], 0))],
                SpreadMode::Pad,
                Transform::from_row(w * 0.42, 0.0, 0.0, h * 0.5, w * 0.5, h * 0.86),
            ) {
                s.fill_rect(r, &Paint { shader, ..Paint::default() }, Transform::identity(), None);
            }
            *cache = Some((c, s));
        }
        if let Some((_, s)) = cache.as_ref() {
            pm.data_mut().copy_from_slice(s.data());
        }
    });
}

fn card(f: &mut Fonts, cover: Option<&Pixmap>, title: &str, artist: &str) -> Option<Pixmap> {
    let mut c = Pixmap::new((CW + PAD * 2.0) as u32, (CH + PAD * 2.0) as u32)?;
    let pm = &mut c;
    fx::shadow(pm, PAD, PAD, CW, CH, 22.0, 0.0, 14.0, 26.0, 0.0, [0, 0, 0, 0x88]);
    fill_rrect(pm, PAD, PAD, CW, CH, 22.0, [34, 26, 22], 0xb8);
    fill_rrect(pm, PAD, PAD, CW, CH, 22.0, WHITE, 0x14);
    stroke_rrect(pm, PAD + 0.5, PAD + 0.5, CW - 1.0, CH - 1.0, 21.5, WHITE, 0x48, 1.0);
    let (ax, ay, a) = (PAD + 12.0, PAD + 12.0, CW - 24.0);
    match cover {
        Some(src) => fx::art(pm, src, ax, ay, a, a, 15.0),
        None => {
            fill_rrect(pm, ax, ay, a, a, 15.0, WHITE, 0x14);
            icons::centered(pm, "music-2", ax + a / 2.0, ay + a / 2.0, 56.0, WHITE, 0x50);
        }
    }
    if !title.is_empty() {
        let t = ell(f, SEMI, 21.0, -0.2, title, CW - 32.0);
        tx_center(f, pm, SEMI, 21.0, -0.2, &t, PAD + CW / 2.0, ay + a + 14.0, WHITE);
        let s = ell(f, MED, 15.0, 0.0, artist, CW - 32.0);
        tx_center(f, pm, MED, 15.0, 0.0, &s, PAD + CW / 2.0, ay + a + 42.0, mix(WHITE, [0, 0, 0], 0.3));
    }
    Some(c)
}

/// The card for a song, made once and kept while it's around.
fn card_for<R>(f: &mut Fonts, cover: Option<&Pixmap>, title: &str, artist: &str, use_it: impl FnOnce(&Pixmap) -> R) -> Option<R> {
    use std::hash::{Hash, Hasher};
    let mut hs = std::collections::hash_map::DefaultHasher::new();
    (cover.map(fx::image_id), title, artist).hash(&mut hs);
    let key = hs.finish();
    CARDS.with(|cards| {
        let mut cards = cards.borrow_mut();
        if let Some(i) = cards.iter().position(|(k, _)| *k == key) {
            return Some(use_it(&cards[i].1));
        }
        let c = card(f, cover, title, artist)?;
        if cards.len() >= 12 {
            cards.remove(0);
        }
        cards.push((key, c));
        cards.last().map(|(_, c)| use_it(c))
    })
}

/// Where a card `pos` places from the middle goes: x offset, scale, dim (between the slots).
fn slot(pos: f32) -> (f32, f32, u8) {
    let a = pos.abs().min(3.0);
    let i = (a.floor() as usize).min(2);
    let t = a - i as f32;
    let (x0, s0, d0) = SLOTS[i];
    let (x1, s1, d1) = SLOTS[i + 1];
    let x = x0 + (x1 - x0) * t;
    (x * pos.signum(), s0 + (s1 - s0) * t, (d0 as f32 + (d1 as f32 - d0 as f32) * t) as u8)
}

/// Put a card down `pos` places from the middle: smaller, dimmer and a little narrower (turned
/// away) the further out it is.
fn place(pm: &mut Pixmap, c: &Pixmap, pos: f32, moving: bool) {
    let (dx, s, dim) = slot(pos);
    let sx = s * (1.0 - 0.08 * pos.abs().min(1.0));
    let (x, y) = (CX + dx, CY);
    // in motion the cards further out go nearest-neighbour: twice as fast, and they're moving
    let quality = if moving && pos.abs() > 0.5 { FilterQuality::Nearest } else { FilterQuality::Bilinear };
    let paint = PixmapPaint { quality, ..PixmapPaint::default() };
    let (hw, hh) = (PAD + CW / 2.0, PAD + CH / 2.0);
    pm.draw_pixmap(0, 0, c.as_ref(), &paint, Transform::from_row(sx, 0.0, 0.0, s, x - sx * hw, y - s * hh), None);
    if dim > 0 {
        fill_rrect(pm, x - sx * CW / 2.0, y - s * CH / 2.0, sx * CW, s * CH, 22.0 * s, [0, 0, 0], dim);
    }
}

/// The image the module sent for a neighbour: "art-p1" beside "art", in the same namespace.
fn sibling<'a>(ui: &'a Ui, image: &str, name: &str) -> Option<&'a Pixmap> {
    let id = match image.rsplit_once('/') {
        Some((ns, _)) => format!("{ns}/{name}"),
        None => name.to_string(),
    };
    ui.images.get(&id).map(|i| &i.pm)
}

fn jukebox(f: &mut Fonts, ui: &Ui, w: &Widget, d: &Track, pm: &mut Pixmap, now: Instant) {
    use std::hash::{Hash, Hasher};
    let cover = ui.images.get(&w.image).map(|i| &i.pm);
    let played: Vec<&perch_proto::Item> = w.items.iter().skip(1).filter(|i| i.value == "played").take(2).collect();
    let next: Vec<&perch_proto::Item> = w.items.iter().skip(1).filter(|i| i.value == "next").take(2).collect();
    // the row, -2..=2: what played on the left, what's next on the right
    type Slot<'a> = Option<(Option<&'a Pixmap>, String, String)>;
    let at = |k: i32| -> Slot {
        let side = |items: &[&perch_proto::Item], i: usize, pre: &str| {
            items.get(i).map(|it| (sibling(ui, &w.image, &format!("art-{pre}{}", i + 1)), it.label.clone(), it.sub.clone()))
        };
        match k {
            0 => Some((cover, d.title.to_string(), d.artist.to_string())),
            -1 => side(&played, 0, "p"),
            -2 => side(&played, 1, "p"),
            1 => side(&next, 0, "n"),
            2 => side(&next, 1, "n"),
            _ => None,
        }
    };

    // the row's bookkeeping: a new song slides in from the side it came from
    let before = played.first().map(|i| i.label.clone()).unwrap_or_default();
    let drag = dragging(ui, [0.0, 0.0, W as f32, 376.0]).map(|(from, to)| to.0 - from.0).filter(|dx| dx.abs() > 6.0);
    let p = ROW.with(|r| {
        let mut r = r.borrow_mut();
        if r.title != d.title {
            if !r.title.is_empty() {
                let dir = if r.wait != 0 { r.wait } else if d.title == r.before { -1 } else { 1 };
                let p = r.p(now) - dir as f32;
                r.from = p;
                r.to = 0.0;
                r.at = Some(now);
                r.wait = 0;
            }
            r.title = d.title.to_string();
        }
        r.before = before.clone();
        // asked for a song that hasn't come: settle back
        if r.wait != 0 && r.wait_at.is_some_and(|t| now.saturating_duration_since(t).as_secs_f32() > 2.5) {
            r.wait = 0;
            r.go(0.0, now);
        }
        r.p(now) - drag.unwrap_or(0.0) / SLOTS[1].0
    });
    let p = p.clamp(-1.4, 1.4);

    let tint = cover_tint(cover);
    if p.abs() < 0.001 {
        // standing still: the room and the side cards come from the scene, made when they change
        let mut hs = std::collections::hash_map::DefaultHasher::new();
        tint.hash(&mut hs);
        for k in [-2, -1, 1, 2] {
            at(k).map(|(img, t, a)| (img.map(fx::image_id), t, a)).hash(&mut hs);
        }
        let key = hs.finish();
        SCENE.with(|sc| {
            let mut sc = sc.borrow_mut();
            if sc.as_ref().is_none_or(|(k, _)| *k != key) {
                let Some(mut s) = Pixmap::new(W, H) else { return };
                room(&mut s, tint);
                for k in [-2, 2, -1, 1] {
                    let (img, t, a) = at(k).unwrap_or((None, String::new(), String::new()));
                    card_for(f, img, &t, &a, |c| place(&mut s, c, k as f32, false));
                    if at(k).is_none() {
                        // an empty place keeps the shape, faintly
                        let (dx, s2, _) = slot(k as f32);
                        let sx = s2 * 0.92;
                        fill_rrect(&mut s, CX + dx - sx * CW / 2.0, CY - s2 * CH / 2.0, sx * CW, s2 * CH, 22.0 * s2, [0, 0, 0], 0x50);
                    }
                }
                *sc = Some((key, s));
            }
            if let Some((_, s)) = sc.as_ref() {
                pm.data_mut().copy_from_slice(s.data());
            }
        });
        if let Some((img, t, a)) = at(0) {
            card_for(f, img, &t, &a, |c| place(pm, c, 0.0, false));
        }
    } else {
        // moving: every card, furthest first
        room(pm, tint);
        let mut ks: Vec<i32> = (-3..=3).collect();
        ks.sort_by(|a, b| (*b as f32 - p).abs().total_cmp(&(*a as f32 - p).abs()));
        for k in ks {
            let pos = k as f32 - p;
            if pos.abs() > 2.9 {
                continue;
            }
            let (img, t, a) = at(k).unwrap_or((None, String::new(), String::new()));
            card_for(f, img, &t, &a, |c| place(pm, c, pos, true));
        }
    }

    // how far into the song: a hairline along the foot of the card, when it's in the middle
    if d.dur > 0.0 && p.abs() < 0.001 {
        let (x0, x1, y) = (CX - CW / 2.0 + 18.0, CX + CW / 2.0 - 18.0, 24.0 + CH - 12.0);
        rect(pm, x0, y, x1 - x0, 2.0, WHITE, 0x38);
        rect(pm, x0, y, (x1 - x0) * d.frac, 2.0, WHITE, 0xe8);
    }

    // the keys: quiet, out of the way
    for (name, z) in zones(w).into_iter().filter(|(n, z)| !matches!(*n, "seek") && z[1] > 380.0) {
        let (kx, ky) = (z[0] + z[2] / 2.0, z[1] + z[3] / 2.0);
        let on = active(w, name);
        let play = name == "toggle";
        let a = if play || on { 255 } else { 0xa8 };
        icons::centered(pm, icon_for(w, name, d.playing), kx, ky, if play { 30.0 } else { 22.0 }, WHITE, a);
        if on {
            circle(pm, kx, ky + 19.0, 2.0, WHITE, 255);
        }
    }
}

// ---------------------------------------------------------------- formats
//
// The song as the thing it might once have come on: a record, a cassette, a tape on reels, a CD,
// a MiniDisc. Each turns while it plays, at the speed the real one would, wears your cover where
// its label goes and takes its colours from it. Original drawings: no makers, no logos.

pub const FORMATS: [&str; 5] = ["vinyl", "cassette", "reel", "cd", "minidisc"];

thread_local! {
    /// The cover cut to a circle (a record's or a disc's label), by cover and size.
    static LABEL: RefCell<Option<(u64, Pixmap)>> = const { RefCell::new(None) };
    /// The record's grooves and sheen: they don't move, so they're drawn once.
    static GROOVES: RefCell<Option<Pixmap>> = const { RefCell::new(None) };
}

/// How far round it has turned: from where the song is, so it stops when the music does.
fn turn(d: &Track, rpm: f32) -> f32 {
    (d.pos * rpm * 6.0) % 360.0
}

/// The cover cut to a circle `r` round, turned `deg` about (cx, cy).
fn spin_label(pm: &mut Pixmap, src: Option<&Pixmap>, cx: f32, cy: f32, r: f32, deg: f32, fallback: Rgb) {
    let Some(src) = src else {
        circle(pm, cx, cy, r, fallback, 255);
        return;
    };
    let key = fx::image_id(src) ^ (r as u64).wrapping_mul(0x9e37_79b9);
    LABEL.with(|l| {
        let mut l = l.borrow_mut();
        if l.as_ref().is_none_or(|(k, _)| *k != key) {
            let d = (r * 2.0).ceil() as u32;
            let Some(mut lp) = Pixmap::new(d, d) else { return };
            fx::art(&mut lp, src, 0.0, 0.0, d as f32, d as f32, d as f32 / 2.0);
            *l = Some((key, lp));
        }
        if let Some((_, lp)) = l.as_ref() {
            let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
            let t = Transform::from_translate(-r, -r).post_rotate(deg).post_translate(cx, cy);
            pm.draw_pixmap(0, 0, lp.as_ref(), &paint, t, None);
        }
    });
}

/// An annular slice between radii r0..r1 and angles a0..a1 (degrees, screen: clockwise).
fn slice(cx: f32, cy: f32, r0: f32, r1: f32, a0: f32, a1: f32) -> Option<tiny_skia::Path> {
    let n = (((a1 - a0).abs() / 6.0).ceil() as usize).max(2);
    let at = |r: f32, a: f32| {
        let t = a.to_radians();
        (cx + r * t.cos(), cy + r * t.sin())
    };
    let mut pts: Vec<(f32, f32)> = (0..=n).map(|i| at(r1, a0 + (a1 - a0) * i as f32 / n as f32)).collect();
    pts.extend((0..=n).rev().map(|i| at(r0, a0 + (a1 - a0) * i as f32 / n as f32)));
    polyline(&pts)
}

/// Title, artist and album on the right, in white on the room.
fn info(f: &mut Fonts, pm: &mut Pixmap, d: &Track, x: f32, y: f32, maxw: f32) {
    let src = if d.app.is_empty() { "NOW PLAYING".to_string() } else { d.app.to_uppercase() };
    let s = ell(f, SEMI, 12.0, 1.4, &src, maxw);
    tx(f, pm, SEMI, 12.0, 1.4, &s, x, y, mix(WHITE, [0, 0, 0], 0.18));
    let mut yy = y + 20.0;
    let lines = wrap(f, XBOLD, 30.0, -0.6, d.title, maxw);
    for (i, l) in lines.iter().take(3).enumerate() {
        let l = if i == 2 && lines.len() > 3 { ell(f, XBOLD, 30.0, -0.6, &format!("{l}…"), maxw) } else { l.clone() };
        tx(f, pm, XBOLD, 30.0, -0.6, &l, x, yy, WHITE);
        yy += 34.0;
    }
    let s = ell(f, BOLD, 18.0, 0.0, d.artist, maxw);
    tx(f, pm, BOLD, 18.0, 0.0, &s, x, yy + 6.0, mix(WHITE, [0, 0, 0], 0.15));
    let album = if d.year.is_empty() { d.album.to_string() } else { format!("{} · {}", d.album, d.year) };
    let s = ell(f, MED, 15.0, 0.0, &album, maxw);
    tx(f, pm, MED, 15.0, 0.0, &s, x, yy + 32.0, mix(WHITE, [0, 0, 0], 0.22));
}

/// The song's progress as a hairline over the keys, with its times; and the quiet keys.
fn format_foot(f: &mut Fonts, pm: &mut Pixmap, w: &Widget, d: &Track) {
    if d.dur > 0.0 {
        let (x0, x1, y) = (128.0, 672.0, 392.0);
        rect(pm, x0, y, x1 - x0, 2.0, WHITE, 0x38);
        rect(pm, x0, y, (x1 - x0) * d.frac, 2.0, WHITE, 0xe8);
        circle(pm, x0 + (x1 - x0) * d.frac, y + 1.0, 4.0, WHITE, 255);
        tx_right(f, pm, SEMI, 12.0, 0.0, &fmt_time(d.pos), x0 - 10.0, y - 7.0, mix(WHITE, [0, 0, 0], 0.35));
        tx(f, pm, SEMI, 12.0, 0.0, &fmt_time(d.dur), x1 + 10.0, y - 7.0, mix(WHITE, [0, 0, 0], 0.35));
    }
    quiet_keys(pm, w, d);
}

fn quiet_keys(pm: &mut Pixmap, w: &Widget, d: &Track) {
    for (name, z) in zones(w).into_iter().filter(|(n, z)| !matches!(*n, "seek") && z[1] > 400.0) {
        let (kx, ky) = (z[0] + z[2] / 2.0, z[1] + z[3] / 2.0);
        let on = active(w, name);
        let play = name == "toggle";
        let a = if play || on { 255 } else { 0xa8 };
        icons::centered(pm, icon_for(w, name, d.playing), kx, ky, if play { 30.0 } else { 22.0 }, WHITE, a);
        if on {
            circle(pm, kx, ky + 19.0, 2.0, WHITE, 255);
        }
    }
}

fn formats(f: &mut Fonts, ui: &Ui, w: &Widget, d: &Track, pm: &mut Pixmap) {
    let cover = ui.images.get(&w.image).map(|i| &i.pm);
    let tint = cover_tint(cover);
    room(pm, tint);
    match w.style.as_str() {
        "vinyl" => vinyl(pm, cover, d, tint),
        "cassette" => cassette(f, pm, cover, d, tint),
        "reel" => reel(pm, cover, d, tint, w),
        "cd" => cd(pm, cover, d),
        _ => minidisc(f, pm, cover, d, tint),
    }
    info(f, pm, d, 500.0, 92.0, 220.0);
    format_foot(f, pm, w, d);
}

// A record on a platter, the tonearm riding in as the song goes on.
fn vinyl(pm: &mut Pixmap, cover: Option<&Pixmap>, d: &Track, tint: Rgb) {
    let (cx, cy, r) = (250.0, 196.0, 172.0);
    fx::shadow(pm, cx - r, cy - r, r * 2.0, r * 2.0, r, 0.0, 14.0, 30.0, 0.0, [0, 0, 0, 0xa0]);
    GROOVES.with(|g| {
        let mut g = g.borrow_mut();
        if g.is_none() {
            let d2 = (r * 2.0) as u32 + 2;
            let Some(mut s) = Pixmap::new(d2, d2) else { return };
            let c = r + 1.0;
            circle(&mut s, c, c, r, [14, 14, 16], 255);
            for i in 0..44 {
                let rr = 66.0 + i as f32 * 2.3;
                if let Some(p) = arc_path(c, c, rr, 0.0, 360.0) {
                    stroke(&mut s, &p, if i % 2 == 0 { [34, 34, 38] } else { [22, 22, 25] }, 255, 1.0, false);
                }
            }
            // the gap between tracks
            for rr in [110.0, 142.0] {
                if let Some(p) = arc_path(c, c, rr, 0.0, 360.0) {
                    stroke(&mut s, &p, [8, 8, 9], 255, 2.0, false);
                }
            }
            // the light lying across it: it doesn't turn with the record
            for (a0, a1) in [(-60.0, -30.0), (120.0, 150.0)] {
                if let Some(p) = slice(c, c, 62.0, r - 2.0, a0, a1) {
                    fill(&mut s, &p, WHITE, 0x12);
                }
            }
            *g = Some(s);
        }
        if let Some(s) = g.as_ref() {
            pm.draw_pixmap((cx - r - 1.0) as i32, (cy - r - 1.0) as i32, s.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
    });
    spin_label(pm, cover, cx, cy, 60.0, turn(d, 33.3), mix(tint, [0, 0, 0], 0.3));
    circle(pm, cx, cy, 5.0, [200, 200, 206], 255);
    // the tonearm: from its pivot at the top right onto the record, riding inward as the song
    // plays; at rest beside the record when nothing is
    let (px, py) = (456.0, 40.0);
    let (sx, sy) = if d.live {
        let rad = 160.0 - 92.0 * d.frac;
        let th = (-38.0f32).to_radians();
        (cx + rad * th.cos(), cy + rad * th.sin())
    } else {
        (px - 8.0, py + 210.0)
    };
    let (ex, ey) = (sx + (px - sx) * 0.18, sy + (py - sy) * 0.18);
    circle(pm, px, py, 22.0, [60, 60, 66], 255);
    circle(pm, px, py, 13.0, [150, 150, 158], 255);
    if let Some(p) = polyline(&[(px, py), (ex, ey)]) {
        stroke(pm, &p, [196, 196, 204], 255, 6.0, true);
    }
    if let Some(p) = polyline(&[(ex, ey), (sx, sy)]) {
        stroke(pm, &p, [92, 92, 98], 255, 14.0, true);
    }
    circle(pm, px - 30.0, py - 18.0, 12.0, [110, 110, 118], 255);
}

// A cassette: your cover on the label, the tape winding from one reel to the other.
fn cassette(f: &mut Fonts, pm: &mut Pixmap, cover: Option<&Pixmap>, d: &Track, tint: Rgb) {
    let (x, y, w, h) = (36.0, 56.0, 430.0, 272.0);
    let body = mix(tint, [24, 22, 24], 0.6);
    fx::shadow(pm, x, y, w, h, 16.0, 0.0, 12.0, 26.0, 0.0, [0, 0, 0, 0x99]);
    fill_rrect(pm, x, y, w, h, 16.0, body, 255);
    stroke_rrect(pm, x + 0.5, y + 0.5, w - 1.0, h - 1.0, 15.5, WHITE, 0x22, 1.0);
    for (sx, sy) in [(x + 16.0, y + 16.0), (x + w - 16.0, y + 16.0), (x + 16.0, y + h - 16.0), (x + w - 16.0, y + h - 16.0)] {
        circle(pm, sx, sy, 5.0, mix(body, [0, 0, 0], 0.4), 255);
        circle(pm, sx, sy, 2.0, mix(body, WHITE, 0.3), 255);
    }
    // the label: paper, a coloured band, your cover at the left, ruled lines with the song
    let (lx, ly, lw, lh) = (x + 26.0, y + 22.0, w - 52.0, 150.0);
    fill_rrect(pm, lx, ly, lw, lh, 6.0, [240, 232, 214], 255);
    rect(pm, lx, ly + lh - 40.0, lw, 14.0, mix(tint, WHITE, 0.15), 255);
    match cover {
        Some(c) => fx::art(pm, c, lx + 10.0, ly + 10.0, 100.0, 100.0, 4.0),
        None => fill_rrect(pm, lx + 10.0, ly + 10.0, 100.0, 100.0, 4.0, mix(tint, WHITE, 0.3), 255),
    }
    for i in 0..3 {
        rect(pm, lx + 124.0, ly + 38.0 + i as f32 * 26.0, lw - 136.0, 1.0, [190, 178, 160], 255);
    }
    let t = ell(f, BOLD, 16.0, 0.0, d.title, lw - 140.0);
    tx(f, pm, BOLD, 16.0, 0.0, &t, lx + 126.0, ly + 18.0, [40, 32, 28]);
    let a = ell(f, MED, 14.0, 0.0, d.artist, lw - 140.0);
    tx(f, pm, MED, 14.0, 0.0, &a, lx + 126.0, ly + 46.0, [96, 84, 74]);
    tx(f, pm, XBOLD, 22.0, 0.0, "A", lx + lw - 26.0, ly + 72.0, [150, 136, 120]);
    // the window and the reels: the tape leaves one and gathers on the other
    let (wx, wy, ww, wh) = (x + 120.0, y + 186.0, 190.0, 58.0);
    fill_rrect(pm, wx, wy, ww, wh, 8.0, [18, 16, 18], 255);
    let spin = turn(d, 60.0);
    for (i, cxr) in [wx + 44.0, wx + ww - 44.0].into_iter().enumerate() {
        let left = if i == 0 { 1.0 - d.frac } else { d.frac };
        let pack = 15.0 + 22.0 * left;
        circle(pm, cxr, wy + wh / 2.0, pack.min(wh / 2.0 + 6.0), [128, 80, 48], 255);
        circle(pm, cxr, wy + wh / 2.0, 14.0, [236, 232, 224], 255);
        for k in 0..6 {
            let t = (spin + k as f32 * 60.0).to_radians();
            let c0 = (cxr + 6.0 * t.cos(), wy + wh / 2.0 + 6.0 * t.sin());
            let c1 = (cxr + 12.0 * t.cos(), wy + wh / 2.0 + 12.0 * t.sin());
            if let Some(p) = polyline(&[c0, c1]) {
                stroke(pm, &p, [120, 116, 110], 255, 2.5, true);
            }
        }
        circle(pm, cxr, wy + wh / 2.0, 4.0, [60, 56, 52], 255);
    }
    stroke_rrect(pm, wx + 0.5, wy + 0.5, ww - 1.0, wh - 1.0, 7.5, WHITE, 0x30, 1.0);
    // the bottom edge where the heads go in
    if let Some(p) = polyline(&[(x + 96.0, y + h), (x + 120.0, y + h - 22.0), (x + w - 120.0, y + h - 22.0), (x + w - 96.0, y + h)]) {
        fill(pm, &p, mix(body, [0, 0, 0], 0.25), 255);
    }
    for hx in [x + 150.0, x + w / 2.0, x + w - 150.0] {
        circle(pm, hx, y + h - 11.0, 4.0, [10, 10, 12], 255);
    }
}

// A tape on reels: two big reels on a brushed deck, the tape running past the heads.
fn reel(pm: &mut Pixmap, cover: Option<&Pixmap>, d: &Track, tint: Rgb, w: &Widget) {
    let (x, y, dw, dh) = (24.0, 24.0, 456.0, 336.0);
    fx::shadow(pm, x, y, dw, dh, 14.0, 0.0, 10.0, 24.0, 0.0, [0, 0, 0, 0x90]);
    fill_rrect(pm, x, y, dw, dh, 14.0, [58, 58, 62], 255);
    for i in 0..((dh / 3.0) as usize) {
        rect(pm, x + 6.0, y + 4.0 + i as f32 * 3.0, dw - 12.0, 1.0, if i % 2 == 0 { [66, 66, 70] } else { [54, 54, 58] }, 255);
    }
    stroke_rrect(pm, x + 0.5, y + 0.5, dw - 1.0, dh - 1.0, 13.5, WHITE, 0x22, 1.0);
    let spin = turn(d, 40.0);
    let (ry, rr) = (y + 118.0, 98.0);
    let heads = (x + dw / 2.0, y + 262.0);
    for (i, rx) in [x + 120.0, x + dw - 120.0].into_iter().enumerate() {
        let left = if i == 0 { 1.0 - d.frac } else { d.frac };
        let pack = 34.0 + 56.0 * left;
        // the tape to the heads
        if let Some(p) = polyline(&[(rx + if i == 0 { -pack * 0.2 } else { pack * 0.2 }, ry + pack), (heads.0 + if i == 0 { -40.0 } else { 40.0 }, heads.1)]) {
            stroke(pm, &p, [70, 44, 30], 255, 3.0, false);
        }
        fx::shadow(pm, rx - rr, ry - rr, rr * 2.0, rr * 2.0, rr, 0.0, 6.0, 14.0, 0.0, [0, 0, 0, 0x80]);
        circle(pm, rx, ry, rr, [196, 198, 204], 255);
        circle(pm, rx, ry, rr - 4.0, [178, 180, 188], 255);
        // three windows in the flange, the tape pack showing through
        for k in 0..3 {
            let a0 = spin + k as f32 * 120.0 + 18.0;
            if let Some(p) = slice(rx, ry, 26.0, rr - 12.0, a0, a0 + 78.0) {
                fill(pm, &p, [26, 24, 26], 255);
            }
            if let Some(p) = slice(rx, ry, 26.0, pack.min(rr - 12.0), a0, a0 + 78.0) {
                fill(pm, &p, [86, 56, 38], 255);
            }
        }
        circle(pm, rx, ry, 18.0, [140, 142, 150], 255);
        circle(pm, rx, ry, 6.0, [40, 40, 44], 255);
    }
    // the heads block, and your cover on the deck's lid
    fill_rrect(pm, heads.0 - 52.0, heads.1 - 10.0, 104.0, 40.0, 6.0, [34, 34, 38], 255);
    for k in 0..3 {
        fill_rrect(pm, heads.0 - 38.0 + k as f32 * 30.0, heads.1 - 16.0, 16.0, 14.0, 3.0, [150, 150, 158], 255);
    }
    match cover {
        Some(c) => fx::art(pm, c, x + 18.0, y + dh - 74.0, 56.0, 56.0, 4.0),
        None => fill_rrect(pm, x + 18.0, y + dh - 74.0, 56.0, 56.0, 4.0, tint, 255),
    }
    // two level meters, their needles on the music
    for (k, mx) in [x + dw - 150.0, x + dw - 76.0].into_iter().enumerate() {
        let my = y + dh - 76.0;
        fill_rrect(pm, mx, my, 62.0, 52.0, 6.0, [236, 220, 180], 255);
        let lv = if w.values.is_empty() { 0.3 } else { crate::render::band(&w.values, k * 4 + 2, 8) };
        let lv = if d.playing { lv } else { 0.0 };
        let a = (-150.0f32 + 120.0 * lv).to_radians();
        if let Some(p) = polyline(&[(mx + 31.0, my + 46.0), (mx + 31.0 + 34.0 * a.cos(), my + 46.0 + 34.0 * a.sin())]) {
            stroke(pm, &p, [40, 30, 26], 255, 2.0, true);
        }
        rect(pm, mx + 8.0, my + 12.0, 46.0, 1.0, [180, 60, 40], 255);
    }
}

// A CD, half out of its case: your cover in the case, the disc turning beside it.
fn cd(pm: &mut Pixmap, cover: Option<&Pixmap>, d: &Track) {
    let (dx, dy, r) = (330.0, 196.0, 140.0);
    let spin = turn(d, 200.0);
    fx::shadow(pm, dx - r, dy - r, r * 2.0, r * 2.0, r, 0.0, 10.0, 24.0, 0.0, [0, 0, 0, 0x90]);
    circle(pm, dx, dy, r, [200, 202, 210], 255);
    // the rainbow in the data side, turning with it
    for k in 0..36 {
        let a0 = k as f32 * 10.0;
        let hue = (a0 * 2.0 + spin) % 360.0;
        if let Some(p) = slice(dx, dy, 46.0, r - 4.0, a0 + spin, a0 + spin + 10.3) {
            fill(pm, &p, hsv(hue, 0.45, 1.0), 0x58);
        }
    }
    for (a0, a1) in [(-70.0, -40.0), (110.0, 140.0)] {
        if let Some(p) = slice(dx, dy, 46.0, r - 4.0, a0, a1) {
            fill(pm, &p, WHITE, 0x40);
        }
    }
    circle(pm, dx, dy, 44.0, [220, 224, 230], 200);
    circle(pm, dx, dy, 34.0, [170, 174, 182], 255);
    circle(pm, dx, dy, 11.0, [24, 22, 26], 255);
    // the case
    let (cx, cy, cs) = (36.0, 66.0, 260.0);
    fx::shadow(pm, cx, cy, cs, cs, 6.0, 0.0, 12.0, 26.0, 0.0, [0, 0, 0, 0xa0]);
    fill_rrect(pm, cx, cy, cs, cs, 6.0, [30, 30, 34], 255);
    match cover {
        Some(c) => fx::art(pm, c, cx + 16.0, cy + 8.0, cs - 24.0, cs - 16.0, 2.0),
        None => fill_rrect(pm, cx + 16.0, cy + 8.0, cs - 24.0, cs - 16.0, 2.0, [80, 80, 90], 255),
    }
    rect(pm, cx + 4.0, cy + 4.0, 8.0, cs - 8.0, [60, 60, 66], 255);
    // the plastic's gloss
    if let Some(p) = polyline(&[(cx + 16.0, cy + 8.0), (cx + 120.0, cy + 8.0), (cx + 16.0, cy + 140.0)]) {
        fill(pm, &p, WHITE, 0x18);
    }
    stroke_rrect(pm, cx + 0.5, cy + 0.5, cs - 1.0, cs - 1.0, 5.5, WHITE, 0x40, 1.0);
}

// A MiniDisc: the cartridge in the cover's colour, your cover on its label, the disc turning
// behind the window.
fn minidisc(f: &mut Fonts, pm: &mut Pixmap, cover: Option<&Pixmap>, d: &Track, tint: Rgb) {
    let (x, y, w, h) = (70.0, 34.0, 330.0, 344.0);
    let body = mix(tint, [20, 20, 24], 0.45);
    let shape = polyline(&[(x, y), (x + w - 34.0, y), (x + w, y + 34.0), (x + w, y + h), (x, y + h)]);
    fx::shadow(pm, x, y, w, h, 10.0, 0.0, 12.0, 26.0, 0.0, [0, 0, 0, 0xa0]);
    if let Some(p) = &shape {
        fill(pm, p, body, 255);
        stroke(pm, p, mix(body, WHITE, 0.25), 255, 1.0, false);
    }
    // the label
    let (lx, ly, lw, lh) = (x + 22.0, y + 22.0, w - 66.0, 178.0);
    fill_rrect(pm, lx, ly, lw, lh, 4.0, [244, 240, 232], 255);
    match cover {
        Some(c) => fx::art(pm, c, lx + 10.0, ly + 10.0, 120.0, 120.0, 3.0),
        None => fill_rrect(pm, lx + 10.0, ly + 10.0, 120.0, 120.0, 3.0, tint, 255),
    }
    // the song in your hand on the right of the label, the disc's colour along the bottom
    let tw = lw - 150.0;
    let mut ty = ly + 14.0;
    for l in wrap(f, BOLD, 15.0, 0.0, d.title, tw).iter().take(3) {
        tx(f, pm, BOLD, 15.0, 0.0, l, lx + 142.0, ty, [36, 32, 30]);
        ty += 19.0;
    }
    let a = ell(f, MED, 13.0, 0.0, d.artist, tw);
    tx(f, pm, MED, 13.0, 0.0, &a, lx + 142.0, ty + 4.0, [110, 100, 92]);
    rect(pm, lx, ly + lh - 30.0, lw, 18.0, mix(tint, WHITE, 0.1), 255);
    for i in 0..2 {
        rect(pm, lx + 142.0, ly + 96.0 + i as f32 * 20.0, tw, 1.0, [200, 190, 176], 255);
    }
    // the shutter, and through the slot beside it the disc going round
    let (sx, sy, sw, sh) = (x + 22.0, y + 222.0, w - 44.0, 100.0);
    let (wx, wy, ww, wh) = (sx + 20.0, sy + 18.0, sw - 120.0, 64.0);
    fill_rrect(pm, sx, sy, sw, sh, 6.0, [176, 180, 188], 255);
    for i in 0..6 {
        rect(pm, sx + sw - 90.0 + i as f32 * 12.0, sy + 14.0, 2.0, sh - 28.0, [150, 154, 162], 255);
    }
    fill_rrect(pm, wx, wy, ww, wh, 4.0, [30, 30, 36], 255);
    let spin = turn(d, 400.0);
    for k in 0..7 {
        let off = (spin * 0.6 + k as f32 * 37.0) % ww;
        rect(pm, wx + off, wy + 4.0, 3.0, wh - 8.0, hsv(200.0 + k as f32 * 20.0, 0.25, 1.0), 0x50);
    }
    stroke_rrect(pm, wx + 0.5, wy + 0.5, ww - 1.0, wh - 1.0, 3.5, WHITE, 0x30, 1.0);
    // the write-protect tab
    fill_rrect(pm, x + w - 40.0, y + h - 30.0, 18.0, 12.0, 2.0, mix(body, [0, 0, 0], 0.4), 255);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_waveform_is_the_same_each_time_and_in_range() {
        let a = shape("Low Tide", 188);
        assert_eq!(a, shape("Low Tide", 188));
        assert_ne!(a, shape("Salt Lines", 188));
        assert!(a.iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn keys_are_fingertip_sized() {
        for style in ["glass", "waveform", "jukebox", "vinyl", "cassette", "reel", "cd", "minidisc"] {
            let w = Widget { kind: "nowplaying".into(), style: style.into(), controls: vec!["shuffle".into(), "repeat".into(), "library".into(), "style".into()], max: Some(200.0), ..Default::default() };
            let z = zones(&w);
            assert!(z.len() >= 8);
            for (n, r) in z {
                assert!(r[2] >= 64.0 && r[3] >= 40.0, "{style} {n} {r:?}");
            }
        }
    }
}
