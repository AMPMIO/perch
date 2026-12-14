//! Now Playing looks you pick apart from the theme (the player's Style key steps through them):
//!
//!   glass     the cover blurred behind everything, a small sharp cover, frosted pill keys
//!   waveform  the track as a waveform you can tap to seek, the playhead moving through it,
//!             live levels where it plays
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
use crate::np::{active, ell, offers, track, tx, tx_right, wrap, Track};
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
    matches!(style, "glass" | "waveform")
}

/// The looks in the order the Style key goes through them (the module keeps the choice).
pub const ORDER: [&str; 4] = ["modern", "glass", "waveform", "retro"];

fn keys_row(y: f32, h: f32, x0: f32, x1: f32) -> Vec<(&'static str, [f32; 4])> {
    let names = ["library", "shuffle", "prev", "toggle", "next", "repeat", "style"];
    let w = (x1 - x0) / names.len() as f32;
    names.iter().enumerate().map(|(i, n)| (*n, [x0 + i as f32 * w, y, w, h])).collect()
}

/// Tap zones, as the player's own: the keys, and the seek bar (or the waveform).
pub fn zones(w: &Widget) -> Vec<(&'static str, [f32; 4])> {
    let (mut z, seek) = match w.style.as_str() {
        "glass" => (keys_row(360.0, 88.0, 40.0, 760.0), [312.0, 214.0, 400.0, 40.0]),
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
        for style in ["glass", "waveform"] {
            let w = Widget { kind: "nowplaying".into(), style: style.into(), controls: vec!["shuffle".into(), "repeat".into(), "library".into(), "style".into()], max: Some(200.0), ..Default::default() };
            let z = zones(&w);
            assert_eq!(z.len(), 8);
            for (n, r) in z {
                assert!(r[2] >= 64.0 && r[3] >= 40.0, "{style} {n} {r:?}");
            }
        }
    }
}
