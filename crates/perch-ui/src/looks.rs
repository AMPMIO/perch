//! Now Playing looks you pick apart from the theme (the player's Style key steps through them):
//!
//!   glass     the cover blurred behind everything, a small sharp cover, frosted pill keys
//!   waveform  the track as a waveform you can tap to seek, the playhead moving through it,
//!             live levels where it plays
//!   jukebox   the covers in a row: the two that just played on the left, the one playing in
//!             the middle (it slides in when the song changes), what's next on the right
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
    matches!(style, "glass" | "waveform" | "jukebox")
}

/// The looks in the order the Style key goes through them (the module keeps the choice).
pub const ORDER: [&str; 5] = ["modern", "glass", "waveform", "jukebox", "retro"];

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
        _ => (keys_row(380.0, 84.0, 24.0, 776.0), [24.0, 120.0, 752.0, 220.0]),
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

// ---------------------------------------------------------------- waveform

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

fn waveform(f: &mut Fonts, ui: &Ui, w: &Widget, d: &Track, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let bg: Rgb = [11, 11, 16];
    let lit = mix(t.accent, WHITE, 0.1);
    rect(pm, 0.0, 0.0, W as f32, H as f32, bg, 255);

    // the track up top
    let (ax, ay, a) = (24.0, 24.0, 64.0);
    match ui.images.get(&w.image) {
        Some(i) => fx::art(pm, &i.pm, ax, ay, a, a, 10.0),
        None => fill_rrect(pm, ax, ay, a, a, 10.0, [36, 36, 46], 255),
    }
    let s = ell(f, XBOLD, 24.0, -0.3, d.title, 560.0);
    tx(f, pm, XBOLD, 24.0, -0.3, &s, 104.0, 28.0, WHITE);
    let sub = [d.artist, d.album].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(" · ");
    let s = ell(f, SEMI, 15.0, 0.0, &sub, 560.0);
    tx(f, pm, SEMI, 15.0, 0.0, &s, 104.0, 62.0, [150, 152, 166]);

    // the waveform: played in colour, the rest quiet, the bars at the playhead alive
    let (x0, x1, mid, half) = (24.0, 776.0, 230.0, 96.0);
    let step = 4.0;
    let n = ((x1 - x0) / step) as usize;
    let amp = shape(d.title, n);
    let at = (d.frac * n as f32) as isize;
    let secs = now.saturating_duration_since(ui.started).as_secs_f32();
    for (i, v) in amp.iter().enumerate() {
        let x = x0 + i as f32 * step;
        let near = (i as isize - at).unsigned_abs() as f32;
        let alive = if d.playing && near < 6.0 {
            let live = if w.values.is_empty() { 0.5 + 0.5 * (secs * 9.0 + i as f32).sin() } else { crate::render::band(&w.values, i % 8, 8) };
            1.0 + 0.35 * live * (1.0 - near / 6.0)
        } else {
            1.0
        };
        let h = (v * half * alive).max(2.0);
        let played = (i as isize) < at;
        let c = if played { lit } else { [70, 72, 86] };
        rect(pm, x, mid - h, step - 1.5, h, c, 255);
        rect(pm, x, mid + 2.0, step - 1.5, h * 0.55, c, if played { 0x90 } else { 0x70 });
    }
    if d.dur > 0.0 {
        let px = x0 + (x1 - x0) * d.frac;
        rect(pm, px - 1.0, mid - half - 12.0, 2.0, half * 1.55 + 24.0, WHITE, 255);
        tx(f, pm, BOLD, 15.0, 0.0, &fmt_time(d.pos), x0, 348.0, WHITE);
        tx_right(f, pm, BOLD, 15.0, 0.0, &fmt_time(d.dur), x1, 348.0, [150, 152, 166]);
    }

    // the keys, plain
    for (name, z) in zones(w).into_iter().filter(|(n, _)| *n != "seek") {
        let (kx, ky) = (z[0] + z[2] / 2.0, z[1] + z[3] / 2.0);
        if name == "toggle" {
            circle(pm, kx, ky, 32.0, lit, 255);
            icons::centered(pm, icon_for(w, name, d.playing), kx, ky, 28.0, bg, 255);
            continue;
        }
        let on = active(w, name);
        icons::centered(pm, icon_for(w, name, d.playing), kx, ky, 24.0, if on { lit } else { [200, 202, 214] }, 255);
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
/// Slots either side: (x offset, scale, dim).
const SIDES: [(f32, f32, u8); 2] = [(192.0, 0.8, 0x58), (334.0, 0.64, 0x98)];

thread_local! {
    /// The background and the cards either side, made when any of them changes.
    static SCENE: RefCell<Option<(u64, Pixmap)>> = const { RefCell::new(None) };
    /// The centre card.
    static CARD: RefCell<Option<(u64, Pixmap)>> = const { RefCell::new(None) };
    /// The song on show and when it arrived, for the slide.
    static SHOWN: RefCell<(String, Option<Instant>)> = const { RefCell::new((String::new(), None)) };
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

fn room(pm: &mut Pixmap, c: Rgb) {
    use tiny_skia::{Color, GradientStop, LinearGradient, Paint, Point, RadialGradient, Rect, SpreadMode};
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
        pm.fill_rect(r, &Paint { shader, ..Paint::default() }, Transform::identity(), None);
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
        pm.fill_rect(r, &Paint { shader, ..Paint::default() }, Transform::identity(), None);
    }
}

fn card(f: &mut Fonts, cover: Option<&Pixmap>, title: &str, artist: &str, dim: u8) -> Option<Pixmap> {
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
    if dim > 0 {
        fill_rrect(pm, PAD, PAD, CW, CH, 22.0, [0, 0, 0], dim);
    }
    Some(c)
}

/// Put a card down with its centre at (x, y), scaled; side cards are a little narrower, as if
/// turned away.
fn place(pm: &mut Pixmap, c: &Pixmap, x: f32, y: f32, s: f32, turned: bool) {
    let sx = if turned { s * 0.92 } else { s };
    let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
    let (hw, hh) = (PAD + CW / 2.0, PAD + CH / 2.0);
    pm.draw_pixmap(0, 0, c.as_ref(), &paint, Transform::from_row(sx, 0.0, 0.0, s, x - sx * hw, y - s * hh), None);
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
    // left of centre what just played, right what's next; (item, image) per slot
    let slot = |items: &[&perch_proto::Item], k: usize, pre: &str| -> (Option<(String, String)>, Option<&Pixmap>) {
        match items.get(k) {
            Some(it) => (Some((it.label.clone(), it.sub.clone())), sibling(ui, &w.image, &format!("art-{pre}{}", k + 1))),
            None => (None, None),
        }
    };
    let left = [slot(&played, 0, "p"), slot(&played, 1, "p")];
    let right = [slot(&next, 0, "n"), slot(&next, 1, "n")];

    // the room and the side cards: remade only when one of them changes
    let mut hs = std::collections::hash_map::DefaultHasher::new();
    cover.map(fx::image_id).hash(&mut hs);
    for (it, img) in left.iter().chain(right.iter()) {
        it.hash(&mut hs);
        img.map(fx::image_id).hash(&mut hs);
    }
    let key = hs.finish();
    SCENE.with(|sc| {
        let mut sc = sc.borrow_mut();
        if sc.as_ref().is_none_or(|(k, _)| *k != key) {
            let Some(mut s) = Pixmap::new(W, H) else { return };
            room(&mut s, cover.map(tint).unwrap_or([150, 96, 52]));
            for i in [1usize, 0] {
                let (off, scale, dim) = SIDES[i];
                for (side, sign) in [(&left, -1.0f32), (&right, 1.0)] {
                    let (it, img) = &side[i];
                    let (t, a) = it.clone().unwrap_or_default();
                    // an empty slot keeps the shape, faintly
                    let dim = if it.is_some() { dim } else { dim.saturating_add(0x40) };
                    if let Some(c) = card(f, *img, &t, &a, dim) {
                        place(&mut s, &c, CX + sign * off, CY, scale, true);
                    }
                }
            }
            *sc = Some((key, s));
        }
        if let Some((_, s)) = sc.as_ref() {
            pm.data_mut().copy_from_slice(s.data());
        }
    });

    // the song playing: it slides in from the right when it changes (frames come while playing)
    let since = SHOWN.with(|s| {
        let mut s = s.borrow_mut();
        if s.0 != d.title {
            let first = s.0.is_empty();
            *s = (d.title.to_string(), if first { None } else { Some(now) });
        }
        s.1.map(|at| now.saturating_duration_since(at).as_secs_f32())
    });
    let t = if d.playing { since.map_or(1.0, |s| (s / 0.42).min(1.0)) } else { 1.0 };
    let e = 1.0 - (1.0 - t).powi(3);
    let mut ch = std::collections::hash_map::DefaultHasher::new();
    (cover.map(fx::image_id), d.title, d.artist).hash(&mut ch);
    let ckey = ch.finish();
    CARD.with(|cc| {
        let mut cc = cc.borrow_mut();
        if cc.as_ref().is_none_or(|(k, _)| *k != ckey) {
            if let Some(c) = card(f, cover, d.title, d.artist, 0) {
                *cc = Some((ckey, c));
            }
        }
        if let Some((_, c)) = cc.as_ref() {
            let (off, scale, _) = SIDES[0];
            place(pm, c, CX + off * (1.0 - e), CY, scale + (1.0 - scale) * e, e < 0.999);
        }
    });

    // how far into the song: a hairline along the foot of the card
    if d.dur > 0.0 && e >= 0.999 {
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
        for style in ["glass", "waveform", "jukebox"] {
            let w = Widget { kind: "nowplaying".into(), style: style.into(), controls: vec!["shuffle".into(), "repeat".into(), "library".into(), "style".into()], max: Some(200.0), ..Default::default() };
            let z = zones(&w);
            assert!(z.len() >= 8);
            for (n, r) in z {
                assert!(r[2] >= 64.0 && r[3] >= 40.0, "{style} {n} {r:?}");
            }
        }
    }
}
