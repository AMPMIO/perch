//! Second Impact's own screens, drawn to the Pen designs (perch-design, frames "Second Impact ·
//! Now Playing" and "Second Impact · Request"). Positions, sizes, type, colours and shapes are the
//! design's own numbers.
//!
//! The designs carry demo data that real tracks and questions don't have, so some of it is mapped
//! onto what Perch does know:
//!
//! - the big title card is the song title in Oswald: the Japanese face is cut down to the words
//!   this theme draws (fonts/jp-chars.txt), so a song's own title can't be set in it;
//! - "audio analysis" lists track number, year and volume (no tempo, key or bit rate);
//! - a question's three panels are a vote: the agent asking, the link to the hub, and you. Yours
//!   reads 審議中 (deliberating) until the knob points at an answer, then 可決 or 否決;
//! - nothing is denied automatically: the timer counts how long the question has waited.
//!
//! Each screen keeps its still part in `fx::layer` and draws only what moves on top of it.

use std::time::Instant;

use perch_proto::Widget;
use tiny_skia::{Path, PathBuilder, Pixmap};

use crate::draw::*;
use crate::fx;
use crate::icons;
use crate::np::{self, ell, tw, tx, tx_center, wrap, zone};
use crate::render::NpGeom;
use crate::state::{Ui, LOCAL};
use crate::text::{Fonts, EXACT, MINCHO, MONO, OSWALD_500, OSWALD_600, OSWALD_700};
use crate::theme::{mix, Rgb};
use crate::{H, W};

/// The knob's centre: the rings are drawn around it.
const KX: f32 = 912.0;
const KY: f32 = 148.0;
/// Where text stops, clear of the rings.
const RIGHT: f32 = 680.0;
/// The ticker's speed, px per second.
const TICK: f32 = 30.0;

fn secs(ui: &Ui, now: Instant) -> f32 {
    now.saturating_duration_since(ui.started).as_secs_f32()
}

fn blink(t: f32, period: f32, duty: f32) -> bool {
    (t / period).fract() < duty
}

// ---------------------------------------------------------------- shapes

/// A filled rectangle with anti-aliased edges (Pen draws on fractional pixels).
fn arect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, c: Rgb, a: u8) {
    if let Some(r) = tiny_skia::Rect::from_xywh(x, y, w, h) {
        fill(pm, &PathBuilder::from_rect(r), c, a);
    }
}

/// A rectangle outline centred on its edges, as Pen strokes a rectangle.
fn outline(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, c: Rgb, width: f32) {
    if let Some(r) = tiny_skia::Rect::from_xywh(x, y, w, h) {
        stroke(pm, &PathBuilder::from_rect(r), c, 255, width, false);
    }
}

fn shape(pts: &[(f32, f32)]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    for (i, &(x, y)) in pts.iter().enumerate() {
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    pb.close();
    pb.finish()
}

fn poly(pm: &mut Pixmap, pts: &[(f32, f32)], c: Rgb, a: u8) {
    if let Some(p) = shape(pts) {
        fill(pm, &p, c, a);
    }
}

fn poly_stroke(pm: &mut Pixmap, pts: &[(f32, f32)], c: Rgb, width: f32) {
    if let Some(p) = shape(pts) {
        stroke(pm, &p, c, 255, width, false);
    }
}

fn line(pm: &mut Pixmap, pts: &[(f32, f32)], c: Rgb, a: u8, width: f32) {
    if let Some(p) = polyline(pts) {
        stroke(pm, &p, c, a, width, false);
    }
}

/// The design's tags and panels: a box with its top-left and bottom-right corners cut.
fn tag(x: f32, y: f32, w: f32, h: f32, cut: f32) -> [(f32, f32); 6] {
    [(x + cut, y), (x + w, y), (x + w, y + h - cut), (x + w - cut, y + h), (x, y + h), (x, y + cut)]
}

/// A regular hexagon, point up, in a circle of radius `r` (Pen's six-sided polygon).
fn hex(cx: f32, cy: f32, r: f32) -> Vec<(f32, f32)> {
    (0..6)
        .map(|k| {
            let a = (-90.0 + 60.0 * k as f32).to_radians();
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// A ring segment round the knob, as Pen's ellipse with an inner radius and an arc: `start` and
/// `sweep` in Pen's degrees (counter-clockwise from three o'clock).
fn sector(pm: &mut Pixmap, r: f32, inner: f32, start: f32, sweep: f32, c: Rgb, a: u8) {
    let n = (sweep.abs().ceil() as usize).max(2);
    let at = |rad: f32, i: usize| {
        let t = (-(start + sweep * i as f32 / n as f32)).to_radians();
        (KX + rad * t.cos(), KY + rad * t.sin())
    };
    let mut pts: Vec<(f32, f32)> = (0..=n).map(|i| at(r, i)).collect();
    pts.extend((0..=n).rev().map(|i| at(r * inner, i)));
    poly(pm, &pts, c, a);
}

/// The background shader (geo-pattern: outlined hexagons of almost no size on a staggered 34 px
/// grid) comes out as one small soft dot per cell. The same maths, dot by dot.
fn ground(pm: &mut Pixmap, bg: Rgb, dot: Rgb) {
    pm.fill(tiny_skia::Color::from_rgba8(bg[0], bg[1], bg[2], 255));
    const CELL: f32 = 34.0;
    let (w, h) = (pm.width() as i32, pm.height() as i32);
    let r = CELL * 0.5 * 0.01 * (1.0 - 0.08);
    let hexd = |x: f32, y: f32| {
        let (qx, qy) = (x.abs(), y.abs());
        (qx * 0.5 + qy * 0.866_025_4).max(qx) - r
    };
    let smooth = |e0: f32, e1: f32, x: f32| {
        let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let data = pm.data_mut();
    for k in 0..=(h as f32 / CELL) as i32 + 1 {
        // the shader's y runs up from the bottom; odd rows shift half a cell
        let gy = (k as f32 + 0.5) * CELL;
        let shift = if k % 2 == 1 { 0.5 } else { 0.0 };
        for i in -1..=(w as f32 / CELL) as i32 + 1 {
            let gx = (i as f32 + 0.5 + shift) * CELL;
            let sy = h as f32 - gy;
            for py in (sy - 3.0) as i32..=(sy + 3.0) as i32 {
                for px in (gx - 3.0) as i32..=(gx + 3.0) as i32 {
                    if px < 0 || py < 0 || px >= w || py >= h {
                        continue;
                    }
                    let d = hexd(px as f32 + 0.5 - gx, (h - py) as f32 - 0.5 - gy);
                    let cov = 1.0 - smooth(-0.5, 1.5, d.abs());
                    if cov > 0.004 {
                        let c = mix(bg, dot, cov);
                        let o = ((py * w + px) * 4) as usize;
                        data[o..o + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
                    }
                }
            }
        }
    }
}

/// The cover through the design's duotone shader: luminance, contrast 1.35, from `dark` to
/// `light`, with a fixed grain.
#[allow(clippy::too_many_arguments)]
fn duotone(pm: &mut Pixmap, src: &Pixmap, x: f32, y: f32, w: f32, h: f32, dark: Rgb, light: Rgb) {
    let (iw, ih) = (w as u32, h as u32);
    let Some(mut tmp) = Pixmap::new(iw, ih) else { return };
    fx::art(&mut tmp, src, 0.0, 0.0, w, h, 0.0);
    let hash = |px: f32, py: f32| {
        let v = (px * 127.1 + py * 311.7).sin() * 43758.547;
        v - v.floor()
    };
    for (i, p) in tmp.data_mut().chunks_exact_mut(4).enumerate() {
        let a = p[3] as f32 / 255.0;
        if a <= 0.0 {
            continue;
        }
        let (px, py) = ((i as u32 % iw) as f32 + 0.5, (ih - i as u32 / iw) as f32 - 0.5);
        let l = (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) / 255.0 / a;
        let l = ((l - 0.5) * 1.35 + 0.5).clamp(0.0, 1.0);
        let g = (hash(px, py) - 0.5) * 0.08 * 255.0;
        for k in 0..3 {
            let v = dark[k] as f32 + (light[k] as f32 - dark[k] as f32) * l + g;
            p[k] = (v.clamp(0.0, 255.0) * a) as u8;
        }
    }
    pm.draw_pixmap(x as i32, y as i32, tmp.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::identity(), None);
}

// ---------------------------------------------------------------- type

/// Text in a box whose top is `top`, with an alpha (the watermarks).
#[allow(clippy::too_many_arguments)]
fn txa(f: &mut Fonts, pm: &mut Pixmap, face: usize, px: f32, s: &str, x: f32, top: f32, c: Rgb, a: u8) {
    let b = f.baseline(face | EXACT, px, top, 0.0, 0);
    f.draw_full(pm, face | EXACT, px, s, x, b, c, a, (0, 0, W as i32, H as i32), 0.0);
}

/// Text on a baseline, clipped.
#[allow(clippy::too_many_arguments)]
fn txb(f: &mut Fonts, pm: &mut Pixmap, face: usize, px: f32, tr: f32, s: &str, x: f32, base: f32, c: Rgb, clip: (i32, i32, i32, i32)) -> f32 {
    f.draw_full(pm, face | EXACT, px, s, x, base, c, 255, clip, tr)
}

fn base(f: &Fonts, face: usize, px: f32, top: f32) -> f32 {
    f.baseline(face | EXACT, px, top, 0.0, 0)
}

/// Spaced capitals made to fit `maxw` on the design's baseline: the spacing closes up first,
/// then the size comes down to `min`, then an ellipsis.
#[allow(clippy::too_many_arguments)]
fn spaced(f: &mut Fonts, pm: &mut Pixmap, face: usize, px: f32, tr: f32, min: f32, s: &str, x: f32, top: f32, maxw: f32, c: Rgb) {
    let b = base(f, face, px, top);
    let mut track = tr;
    while track > 1.0 && tw(f, face, px, track, s) > maxw {
        track -= 1.0;
    }
    let mut size = px;
    while size > min && tw(f, face, size, track, s) > maxw {
        size -= 1.0;
    }
    let s = ell(f, face, size, track, s, maxw);
    txb(f, pm, face, size, track, &s, x, b, c, (0, 0, W as i32, H as i32));
}

/// A running ticker in the strip from `y0` to `y1`, text top at `top`.
#[allow(clippy::too_many_arguments)]
fn ticker(f: &mut Fonts, pm: &mut Pixmap, text: &str, y0: f32, y1: f32, top: f32, t: f32, c: Rgb) {
    let s = format!("{text}  ·  ");
    let w = tw(f, OSWALD_700, 11.0, 2.0, &s).max(1.0);
    let off = (t * TICK) % w;
    let b = base(f, OSWALD_700, 11.0, top);
    let clip = (0, y0 as i32, W as i32, y1 as i32);
    let mut x = 10.0 - off;
    while x < W as f32 {
        txb(f, pm, OSWALD_700, 11.0, 2.0, &s, x, b, c, clip);
        x += w;
    }
}

/// The local time `at` (now, or when something arrived) as hours, minutes, seconds.
fn hms(ui: &Ui, at: Instant) -> Option<(i64, i64, i64)> {
    let s = ui.local_secs(at)?;
    Some(((s / 3600).rem_euclid(24), (s / 60).rem_euclid(60), s.rem_euclid(60)))
}

// ---------------------------------------------------------------- Now Playing

const NP_PREV: [f32; 4] = [300.0, 368.0, 84.0, 84.0];
const NP_TOGGLE: [f32; 4] = [392.0, 356.0, 108.0, 108.0];
const NP_NEXT: [f32; 4] = [508.0, 368.0, 84.0, 84.0];
const NP_SHUFFLE: [f32; 4] = [604.0, 380.0, 60.0, 60.0];
const NP_REPEAT: [f32; 4] = [670.0, 380.0, 60.0, 60.0];
const NP_LIBRARY: [f32; 4] = [20.0, 378.0, 124.0, 74.0];
const NP_RETRO: [f32; 4] = [152.0, 378.0, 124.0, 74.0];
/// The segmented progress bar: 36 segments of 9 x 14 every 11.4 px.
const SEG: (f32, f32, f32, usize) = (294.0, 334.0, 11.4, 36);

/// Tap zones, in the design's places (each at least `np::TOUCH`).
pub(crate) fn geom(w: &Widget) -> NpGeom {
    let keys = [
        ("library", NP_LIBRARY),
        ("style", NP_RETRO),
        ("prev", NP_PREV),
        ("toggle", NP_TOGGLE),
        ("next", NP_NEXT),
        ("shuffle", NP_SHUFFLE),
        ("repeat", NP_REPEAT),
    ];
    let row = keys.iter().filter(|(n, _)| np::offers(w, n)).map(|(n, z)| (*n, zone(*z))).collect();
    let seek = [SEG.0, SEG.1, SEG.2 * (SEG.3 - 1) as f32 + 9.0, 14.0];
    NpGeom { art: [0.0; 4], under: Vec::new(), tx: 0.0, seek, row }
}

pub(crate) fn player(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, pm: &mut Pixmap, now: Instant) {
    let hub = if ui.hub { "hub" } else { "nohub" };
    fx::layer(pm, np::still_key(ui, w, &["si", hub]), |pm| player_still(f, ui, sid, w, pm, now));
    player_moving(f, ui, sid, w, pm, now);
}

fn player_still(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let k = np::track(ui, sid, w, now);
    let (orange, black) = (t.accent, [0, 0, 0]);
    ground(pm, t.bg, [0x2b, 0x12, 0x05]);
    txa(f, pm, MINCHO, 440.0, "音", 330.0, -70.0, orange, 0x0f);

    // header: the tab, hazard tape, lamps, the ruler
    poly(pm, &[(0.0, 0.0), (312.0, 0.0), (284.0, 58.0), (0.0, 58.0)], orange, 255);
    tx(f, pm, OSWALD_600, 11.0, 2.0, "SEC-04 // 音声系統 // AUDIO", 16.0, 6.0, black);
    let (word, jp) = if k.playing {
        ("NOW PLAYING", "再生中")
    } else if k.live {
        ("PAUSED", "待機中")
    } else {
        ("STANDBY", "待機中")
    };
    let ww = tx(f, pm, OSWALD_700, 30.0, 1.0, word, 14.0, 18.0, black);
    tx(f, pm, MINCHO, 22.0, 0.0, jp, 14.0 + ww + 8.0, 24.0, black);
    for i in 0..14 {
        let x = 300.0 + 20.0 * i as f32;
        poly(pm, &[(x, 10.0), (x + 10.0, 10.0), (x + 2.0, 28.0), (x - 8.0, 28.0)], t.warn, 255);
    }
    let link = if ui.hub { t.ok } else { t.err };
    for (x, word, c) in [(300.0, "LINK", link), (362.0, "SYNC", t.ok), (424.0, "AUX", t.faint)] {
        outline(pm, x, 36.0, 56.0, 18.0, c, 1.0);
        tx(f, pm, OSWALD_600, 11.0, 2.0, word, x + 12.0, 38.0, c);
    }
    let rule = [0xff, 0x6a, 0x00];
    arect(pm, 0.0, 61.5, 736.0, 1.0, rule, 255);
    for i in 0..=46 {
        let long = i % 4 == 0;
        arect(pm, i as f32 * 16.0 - 0.5, 62.0, 1.0, if long { 8.0 } else { 4.0 }, rule, 255);
    }

    // the cover
    arect(pm, 20.0, 78.0, 248.0, 16.0, orange, 255);
    let src = if k.host.is_empty() { k.app.to_uppercase() } else { format!("{} · {}", k.app, k.host).to_uppercase() };
    let src = if src.trim().is_empty() { "NONE".to_string() } else { src };
    let label = ell(f, OSWALD_600, 9.5, 1.5, &format!("SIGNAL ORIGIN // {src}"), 236.0);
    tx(f, pm, OSWALD_600, 9.5, 1.5, &label, 26.0, 79.0, black);
    let (dark, light) = ([0x12, 0x03, 0x00], [0xff, 0x7a, 0x2e]);
    match ui.images.get(&w.image) {
        Some(i) => duotone(pm, &i.pm, 20.0, 96.0, 248.0, 228.0, dark, light),
        None => {
            arect(pm, 20.0, 96.0, 248.0, 228.0, dark, 255);
            tx_center(f, pm, OSWALD_600, 14.0, 3.0, "NO IMAGE", 144.0, 250.0, t.faint);
        }
    }
    let cross = t.warn;
    for (x, y, ww, hh) in [(20.0, 209.5, 248.0, 1.0), (143.5, 96.0, 1.0, 228.0), (124.0, 209.5, 40.0, 1.0), (143.5, 190.0, 1.0, 40.0)] {
        arect(pm, x, y, ww, hh, cross, 0x99);
    }
    for pts in [
        [(20.0, 110.0), (20.0, 96.0), (34.0, 96.0)],
        [(254.0, 96.0), (268.0, 96.0), (268.0, 110.0)],
        [(20.0, 310.0), (20.0, 324.0), (34.0, 324.0)],
        [(254.0, 324.0), (268.0, 324.0), (268.0, 310.0)],
    ] {
        line(pm, &pts, t.text, 255, 2.0);
    }
    if let Some((n, _)) = k.num {
        poly(pm, &hex(244.0, 300.0, 18.0), t.err, 255);
        tx_center(f, pm, OSWALD_700, 14.0, 0.0, &format!("{n:02}"), 243.5, 290.0, black);
    }

    // the title card: the song, who, and from where
    let title = k.title.to_uppercase();
    let maxw = RIGHT - 292.0;
    let mut size = 84.0;
    while size > 56.0 && tw(f, OSWALD_700, size, 0.0, &title) > maxw {
        size -= 2.0;
    }
    if tw(f, OSWALD_700, size, 0.0, &title) <= maxw {
        txb(f, pm, OSWALD_700, size, 0.0, &title, 292.0, 170.0, t.text, (0, 0, W as i32, H as i32));
    } else {
        let mut size = 52.0;
        let lines = loop {
            let lines = wrap(f, OSWALD_700, size, 0.0, &title, maxw);
            if (lines.len() <= 2 && lines.iter().all(|l| tw(f, OSWALD_700, size, 0.0, l) <= maxw)) || size <= 36.0 {
                break lines;
            }
            size -= 2.0;
        };
        let lines: Vec<String> = if lines.len() > 2 { vec![lines[0].clone(), lines[1..].join(" ")] } else { lines };
        let n = lines.len();
        for (i, l) in lines.iter().enumerate() {
            let l = ell(f, OSWALD_700, size, 0.0, l, maxw);
            let b = 170.0 - (n - 1 - i) as f32 * size;
            txb(f, pm, OSWALD_700, size, 0.0, &l, 292.0, b, t.text, (0, 0, W as i32, H as i32));
        }
    }
    if !k.artist.is_empty() {
        spaced(f, pm, OSWALD_500, 30.0, 12.0, 20.0, &k.artist.to_uppercase(), 294.0, 170.0, RIGHT - 294.0, t.text);
    }
    let from = match (k.album.is_empty(), k.year.is_empty()) {
        (false, false) => format!("{}  /  {}", k.album, k.year),
        (false, true) => k.album.to_string(),
        (true, false) => k.year.to_string(),
        _ => String::new(),
    };
    if !from.is_empty() {
        spaced(f, pm, OSWALD_600, 15.0, 3.0, 12.0, &from.to_uppercase(), 294.0, 212.0, RIGHT - 294.0, t.dim);
    }

    // readouts
    tx(f, pm, OSWALD_600, 11.0, 2.0, "残り時間 // TIME REMAINING", 294.0, 244.0, orange);
    outline(pm, 500.0, 256.0, 200.0, 66.0, t.ok, 1.0);
    tx(f, pm, OSWALD_600, 11.0, 2.0, "進行率 // PROGRESS", 510.0, 260.0, t.ok);
    for (x, s) in [(294.0, "0"), (389.5, "25"), (491.0, "50"), (592.5, "75"), (686.0, "100")] {
        tx(f, pm, OSWALD_600, 9.0, 0.0, s, x, 350.0, t.faint);
    }
    tx(f, pm, OSWALD_600, 11.0, 2.0, "AUDIO ANALYSIS // 解析", 20.0, 336.0, orange);

    // the rings round the knob
    sector(pm, 192.0, 0.979_166_7, 132.0, 104.0, orange, 255);
    for i in 0..26 {
        let (c, a) = if i >= 20 { (t.err, 255) } else { (orange, 0x66) };
        sector(pm, 206.0, 0.961_165, 134.0 + 4.0 * i as f32, 2.4, c, a);
    }
    sector(pm, 222.0, 0.993_243_2, 128.0, 112.0, t.text, 0x4d);
    tx(f, pm, OSWALD_700, 11.0, 3.0, "DANGER", 712.0, 262.0, t.err);
    tx(f, pm, OSWALD_600, 10.0, 2.0, "LIMIT ▸", 726.0, 20.0, t.faint);

    // controls
    let live = k.live;
    for (z, d) in [(NP_PREV, -1.0f32), (NP_NEXT, 1.0)] {
        if !np::offers(w, if d < 0.0 { "prev" } else { "next" }) {
            continue;
        }
        let (cx, cy, r) = (z[0] + z[2] / 2.0, z[1] + z[3] / 2.0, z[2] / 2.0);
        let hx = hex(cx, cy, r);
        poly(pm, &hx, t.surface, 255);
        poly_stroke(pm, &hx, orange, 2.0);
        let ink = if live { t.text } else { t.faint };
        // the design's icon: a triangle and a bar, filled and stroked 3 px
        let tri = [(cx - 14.0 * d, cy - 16.0), (cx + 14.0 * d, cy), (cx - 14.0 * d, cy + 16.0)];
        poly(pm, &tri, ink, 255);
        poly_stroke(pm, &tri, ink, 3.0);
        line(pm, &[(cx + 12.0 * d, cy - 16.0), (cx + 12.0 * d, cy + 16.0)], ink, 255, 3.0);
    }
    let (cx, cy) = (NP_TOGGLE[0] + 54.0, NP_TOGGLE[1] + 54.0);
    poly(pm, &hex(cx, cy, 54.0), if live { orange } else { t.raised }, 255);
    let ink = if live { black } else { t.faint };
    if k.playing {
        rect(pm, 432.0, 392.0, 10.0, 36.0, ink, 255);
        rect(pm, 450.0, 392.0, 10.0, 36.0, ink, 255);
    } else {
        poly(pm, &[(cx - 12.0, cy - 19.0), (cx + 20.0, cy), (cx - 12.0, cy + 19.0)], ink, 255);
    }
    for (z, name) in [(NP_SHUFFLE, "shuffle"), (NP_REPEAT, "repeat")] {
        if !np::offers(w, name) {
            continue;
        }
        let c = if np::active(w, name) { t.ok } else { t.faint };
        let hx = hex(z[0] + 30.0, z[1] + 30.0, 30.0);
        poly(pm, &hx, t.surface, 255);
        poly_stroke(pm, &hx, c, 2.0);
        let icon = match name {
            "shuffle" => "shuffle",
            _ if w.repeat == "one" => "repeat-1",
            _ => "repeat",
        };
        icons::draw(pm, icon, z[0] + 18.0, z[1] + 18.0, 24.0, c, 255);
    }
    for (z, name, jp, en) in [(NP_LIBRARY, "library", "書庫", "LIBRARY"), (NP_RETRO, "style", "旧式", "RETRO")] {
        if !np::offers(w, name) {
            continue;
        }
        let p = tag(z[0], z[1], z[2], z[3], 12.0);
        poly(pm, &p, t.surface, 255);
        poly_stroke(pm, &p, orange, 1.5);
        tx(f, pm, MINCHO, 20.0, 0.0, jp, z[0] + 14.0, 388.0, orange);
        tx(f, pm, OSWALD_600, 15.0, 2.0, en, z[0] + 14.0, 418.0, t.text);
    }
    arect(pm, 0.0, 458.0, W as f32, 22.0, orange, 255);
}

fn player_moving(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let s = secs(ui, now);
    let k = np::track(ui, sid, w, now);

    // the clock
    if let Some((h, m, x)) = hms(ui, now) {
        let cw = tx(f, pm, OSWALD_700, 46.0, 0.0, &format!("{h:02}:{m:02}"), 592.0, 2.0, t.text);
        tx(f, pm, OSWALD_700, 20.0, 0.0, &format!(":{x:02}"), 592.0 + cw - 2.0, 24.0, t.accent);
    }

    // time remaining, to the hundredth, and how far in
    if k.dur > 0.0 {
        let left = (k.dur - k.pos).max(0.0);
        let whole = left as u32;
        let rw = tx(f, pm, OSWALD_700, 64.0, 1.0, &format!("{:02}:{:02}", whole / 60, whole % 60), 290.0, 252.0, t.err);
        let cs = ((left - whole as f32) * 100.0) as u32;
        tx(f, pm, OSWALD_700, 24.0, 0.0, &format!(".{cs:02}"), 290.0 + rw + 7.0, 286.0, t.err);
        tx(f, pm, OSWALD_700, 40.0, 0.0, &format!("{:.1}%", k.frac * 100.0), 510.0, 272.0, t.ok);
    } else {
        tx(f, pm, OSWALD_700, 64.0, 1.0, "--:--", 290.0, 252.0, t.err);
        tx(f, pm, OSWALD_700, 40.0, 0.0, "--.-%", 510.0, 272.0, t.ok);
    }
    let (x0, y0, step, n) = SEG;
    let lit = (k.frac * n as f32).round() as usize;
    for i in 0..n {
        let c = if i < lit {
            t.accent
        } else if i == lit && k.dur > 0.0 && (!k.playing || blink(s, 1.0, 0.7)) {
            t.text
        } else {
            [0x3a, 0x1a, 0x08]
        };
        arect(pm, x0 + step * i as f32, y0, 9.0, 14.0, c, 255);
    }
    // the marker on the inner ring: where in the song we are
    let a = (-(132.0 + 104.0 * k.frac)).to_radians();
    let (dx, dy) = (a.cos(), a.sin());
    let (nx, ny) = (-dy, dx);
    let p = |r: f32, side: f32| (KX + dx * r + nx * side, KY + dy * r + ny * side);
    poly(pm, &[p(184.0, 0.0), p(198.0, 8.0), p(198.0, -8.0)], t.ok, 255);

    // what we know about the audio
    let mut data = Vec::new();
    if let Some((n, of)) = k.num {
        data.push(if of > 0 { format!("TRK {n:02}/{of:02}") } else { format!("TRK {n:02}") });
    }
    if !k.year.is_empty() {
        data.push(format!("YR {}", k.year));
    }
    if let Some(l) = w.level {
        data.push(format!("VOL {:.0}", l.clamp(0.0, 1.0) * 100.0));
    }
    let data = if data.is_empty() { "NO DATA".to_string() } else { data.join("   ") };
    let data = ell(f, OSWALD_600, 13.0, 1.0, &data, 260.0);
    tx(f, pm, OSWALD_600, 13.0, 1.0, &data, 20.0, 354.0, t.text);

    // the ticker
    let mut tape = vec![if ui.hub { "AUDIO LINK ESTABLISHED  ·  音声接続確立".to_string() } else { "HUB LINK LOST".to_string() }];
    let code = k.title.bytes().fold(0x811c9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
    tape.push(format!("CODE {:04}-{}", code % 10000, (b'A' + (code >> 16) as u8 % 26) as char));
    tape.push("ALL CHANNELS NOMINAL  ·  全系統正常".into());
    if !k.next.is_empty() {
        tape.push(format!("NEXT: {}  ·  次曲待機", k.next.to_uppercase()));
    }
    ticker(f, pm, &tape.join("  ·  "), 458.0, 480.0, 462.0, s, [0, 0, 0]);

    // volume, over the cover while it changes
    if let (Some(level), Some(age)) = (w.level, ui.level_age(sid, &w.id, now)) {
        if age < 1.5 {
            let a = ((1.5 - age) / 0.3).clamp(0.0, 1.0);
            let al = |v: f32| (a * v) as u8;
            arect(pm, 20.0, 164.0, 248.0, 92.0, t.bg, al(225.0));
            let v = format!("VOL {:.0}", level.clamp(0.0, 1.0) * 100.0);
            let vw = tw(f, OSWALD_700, 34.0, 2.0, &v);
            let b = base(f, OSWALD_700, 34.0, 168.0);
            f.draw_full(pm, OSWALD_700 | EXACT, 34.0, &v, 144.0 - vw / 2.0, b, t.text, al(255.0), (0, 0, W as i32, H as i32), 2.0);
            for i in 0..20 {
                let on = (i as f32) < level * 20.0;
                arect(pm, 34.0 + i as f32 * 11.0, 228.0, 9.0, 14.0, if on { t.accent } else { [0x3a, 0x1a, 0x08] }, al(255.0));
            }
        }
    }
}

// ---------------------------------------------------------------- a question

/// Where the answers sit (taps land on these).
pub fn answers(n: usize) -> Vec<[f32; 4]> {
    let n = n.clamp(1, 4);
    if n == 2 {
        return vec![[24.0, 366.0, 320.0, 70.0], [360.0, 366.0, 236.0, 70.0]];
    }
    let gap = 16.0;
    let bw = (572.0 - gap * (n as f32 - 1.0)) / n as f32;
    (0..n).map(|i| [24.0 + i as f32 * (bw + gap), 366.0, bw, 70.0]).collect()
}

/// A question, full screen, while one is waiting (`render` draws nothing else under it).
pub fn request(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let Some(p) = ui.requests.front() else { return };
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (&p.req.id, &p.req.title, &p.req.source, &p.req.detail, p.req.options_or_default(), ui.requests.len(), ui.hub, ui.reply.is_some()).hash(&mut h);
    p.origin.hash(&mut h);
    "si-request".hash(&mut h);
    fx::layer(pm, h.finish(), |pm| request_still(f, ui, pm));
    request_moving(f, ui, pm, now);
}

fn source(ui: &Ui) -> String {
    let src = ui.requests.front().map(|p| p.req.source.trim().to_string()).unwrap_or_default();
    if src.is_empty() { "AGENT".into() } else { src.to_uppercase() }
}

fn approval(opts: &[String]) -> bool {
    opts.iter().any(|o| Ui::is_negative(o)) && opts.iter().any(|o| !Ui::is_negative(o))
}

fn request_still(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap) {
    let t = &ui.theme;
    let Some(p) = ui.requests.front() else { return };
    let black = [0, 0, 0];
    let opts = p.req.options_or_default();
    ground(pm, t.bg, [0x2e, 0x06, 0x06]);
    txa(f, pm, MINCHO, 300.0, "警告", 150.0, 90.0, t.err, 0x14);

    // header
    // a notification opened from the inbox is a report, not a vote
    let note = p.origin == LOCAL;
    poly(pm, &[(0.0, 0.0), (352.0, 0.0), (322.0, 50.0), (0.0, 50.0)], t.err, 255);
    tx(f, pm, MINCHO, 30.0, 0.0, if note { "報告" } else { "警告" }, 14.0, 6.0, black);
    let head = if note {
        "NOTICE"
    } else if approval(&opts) {
        "APPROVAL REQUIRED"
    } else {
        "DECISION REQUIRED"
    };
    tx(f, pm, OSWALD_700, 22.0, 1.0, head, 88.0, 4.0, black);
    let of = if ui.requests.len() > 1 { format!("1 OF {}", ui.requests.len()) } else if note { "INBOX".into() } else { "PRIORITY A".into() };
    let code = if note { "端末状況報告" } else { "決議要求" };
    tx(f, pm, OSWALD_600, 10.0, 2.0, &format!("SEC-00 // {code} // {of}"), 90.0, 32.0, black);
    for i in 0..16 {
        let x = 344.0 + 22.0 * i as f32;
        poly(pm, &[(x, 12.0), (x + 11.0, 12.0), (x + 2.0, 34.0), (x - 9.0, 34.0)], t.warn, 255);
    }

    // who asks, what
    let mut from = source(ui).replace(" · ", "  //  ");
    if let Some((h, m, s)) = hms(ui, p.at) {
        from = format!("{from}  //  {h:02}:{m:02}:{s:02}");
    }
    let from = ell(f, OSWALD_600, 13.0, 2.0, &from, RIGHT - 24.0);
    tx(f, pm, OSWALD_600, 13.0, 2.0, &from, 24.0, 66.0, t.accent);
    let big = if note {
        "報告"
    } else if approval(&opts) {
        "承認を求む"
    } else {
        "決議を求む"
    };
    tx(f, pm, MINCHO, 40.0, 0.0, big, 22.0, 84.0, t.text);
    let title = if p.req.title.trim().is_empty() { "DECISION PENDING".to_string() } else { p.req.title.to_uppercase() };
    spaced(f, pm, OSWALD_500, 22.0, 7.0, 15.0, &title, 24.0, 138.0, RIGHT - 24.0, t.text);

    // the vote: panels one and two (yours moves)
    let ok = t.ok;
    let agent = source(ui).split(" · ").next().unwrap_or("").to_string();
    vote(f, pm, 0, "AGENT · 代理", "可決", ok, &agent);
    let (v, c, d) = if ui.hub { ("可決", ok, "HUB LINKED") } else { ("否決", t.err, "HUB LINK LOST") };
    vote(f, pm, 1, "LINK · 端末", v, c, d);

    tx(f, pm, OSWALD_600, 11.0, 2.0, "決議待機 // WAITING", 492.0, 238.0, t.err);
    tx(f, pm, OSWALD_600, 10.0, 2.0, "NO AUTO-DENY · TAKE YOUR TIME", 492.0, 330.0, t.faint);
    let hint: &[&str] = if ui.reply.is_some() { &["PRESS  =  SEND NOW", "BACK  =  CANCEL"] } else { &["TURN  ◂ ▸  CHOOSE", "PRESS  =  CONFIRM", "BACK  =  DISMISS"] };
    for (i, l) in hint.iter().enumerate() {
        let b = f.baseline(OSWALD_600 | EXACT, 12.0, 378.0, 1.6, i);
        txb(f, pm, OSWALD_600, 12.0, 2.0, l, 616.0, b, t.faint, (0, 0, W as i32, H as i32));
    }

    sector(pm, 190.0, 0.984_210_5, 132.0, 104.0, t.err, 255);
    sector(pm, 222.0, 0.993_243_2, 128.0, 112.0, t.text, 0x4d);
    arect(pm, 0.0, 456.0, W as f32, 24.0, t.err, 255);
}

/// One of the three vote panels.
fn vote(f: &mut Fonts, pm: &mut Pixmap, i: usize, label: &str, verdict: &str, c: Rgb, detail: &str) {
    let x = 38.0 + 152.0 * i as f32;
    let p = tag(x - 14.0, 236.0, 140.0, 112.0, 14.0);
    poly(pm, &p, [0x0b, 0x0b, 0x0b], 255);
    poly_stroke(pm, &p, c, 1.5);
    arect(pm, x, 236.0, 126.0, 20.0, c, 255);
    tx(f, pm, OSWALD_700, 11.0, 1.5, label, x + 6.0, 238.0, [0, 0, 0]);
    let size = if verdict.chars().count() > 2 { 30.0 } else { 38.0 };
    tx(f, pm, MINCHO, size, 0.0, verdict, x, 264.0, c);
    let d = ell(f, OSWALD_600, 11.0, 1.0, &detail.to_uppercase(), 118.0);
    tx(f, pm, OSWALD_600, 11.0, 1.0, &d, x, 324.0, [0xff, 0x9a, 0x3d]);
}

fn request_moving(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let Some(p) = ui.requests.front() else { return };
    let s = secs(ui, now);
    let opts = p.req.options_or_default();
    let full = (0, 0, W as i32, H as i32);

    // the detail, a line at a time in the command box (the knob scrolls it)
    let lines: Vec<String> = p.req.detail.lines().filter(|l| !l.trim().is_empty()).flat_map(|l| f.wrap(MONO | EXACT, 17.0, l.trim(), 600.0)).collect();
    ui.rmax.set((lines.len().max(1) - 1) as f32 * 26.0);
    let at = ((ui.rscroll / 26.0).round() as usize).min(lines.len().saturating_sub(1));
    let text = lines.get(at).cloned().unwrap_or_default();
    let more = lines.len() > 1;
    let tw_ = f.width(MONO | EXACT, 17.0, &text);
    let bw = (tw_ + 40.0 + if more { 56.0 } else { 0.0 }).clamp(420.0, 650.0);
    let p_ = tag(24.0, 178.0, bw, 40.0, 10.0);
    poly(pm, &p_, [0, 0, 0], 255);
    poly_stroke(pm, &p_, t.accent, 1.5);
    if !text.is_empty() {
        let room = bw - 26.0 - if more { 56.0 } else { 0.0 };
        let shown = ell(f, MONO, 17.0, 0.0, &text, room);
        let b = base(f, MONO, 17.0, 187.0);
        txb(f, pm, MONO, 17.0, 0.0, &shown, 40.0, b, t.ok, full);
    }
    if more {
        let m = format!("{}/{} ▾", at + 1, lines.len());
        np::tx_right(f, pm, OSWALD_600, 10.0, 1.0, &m, 24.0 + bw - 12.0, 192.0, t.faint);
    }

    // your vote: what the knob points at
    let chosen = ui.sel_on.then(|| opts.get(ui.sel)).flatten();
    if let Some((text, _)) = &ui.reply {
        // a spoken reply about to go out
        let k = ui.reply.as_ref().map(|(_, at)| (now.saturating_duration_since(*at).as_secs_f32() / crate::state::REPLY_SECS).clamp(0.0, 1.0)).unwrap_or(0.0);
        let x = 342.0;
        let pp = tag(x - 14.0, 236.0, 140.0, 112.0, 14.0);
        poly(pm, &pp, [0x0b, 0x0b, 0x0b], 255);
        poly_stroke(pm, &pp, t.ok, 1.5);
        arect(pm, x, 236.0, 126.0, 20.0, t.ok, 255);
        tx(f, pm, OSWALD_700, 11.0, 1.5, "YOU · 音声", x + 6.0, 238.0, [0, 0, 0]);
        let lines = wrap(f, OSWALD_500, 14.0, 0.5, &format!("“{}”", text.to_uppercase()), 118.0);
        for (i, l) in lines.iter().take(4).enumerate() {
            tx(f, pm, OSWALD_500, 14.0, 0.5, l, x, 262.0 + 15.0 * i as f32, t.text);
        }
        for i in 0..12 {
            let on = (i as f32) < (1.0 - k) * 12.0;
            arect(pm, x + i as f32 * 10.5, 328.0, 8.0, 10.0, if on { t.ok } else { [0x0a, 0x3a, 0x14] }, 255);
        }
    } else {
        let (v, c, d) = match chosen {
            Some(o) if Ui::is_negative(o) => ("否決", t.err, format!("PRESS: {o}")),
            Some(o) => ("可決", t.ok, format!("PRESS: {o}")),
            None => ("審議中", t.warn, "TURN TO CHOOSE".to_string()),
        };
        vote(f, pm, 2, "YOU · 決議", v, c, &d);
    }

    // how long it has waited, and the ring filling once a minute
    let waited = now.saturating_duration_since(p.at).as_secs();
    tx(f, pm, OSWALD_700, 64.0, 0.0, &format!("{:02}:{:02}", waited / 60 % 100, waited % 60), 490.0, 250.0, t.err);
    let lit = (waited % 60) as usize / 2 + 1;
    for i in 0..30 {
        let c = if i < lit { t.err } else { [0x3a, 0x0a, 0x0a] };
        sector(pm, 206.0, 0.951_456_3, 134.0 + 3.33 * i as f32, 2.0, c, 255);
    }

    // the answers
    let first_yes = opts.iter().position(|o| !Ui::is_negative(o));
    // the Japanese words only where there is room: approve or deny, two answers
    let appr = approval(&opts) && p.origin != LOCAL && opts.len() == 2;
    for (i, (r, label)) in answers(opts.len()).iter().zip(opts.iter()).enumerate() {
        let neg = Ui::is_negative(label);
        let c = if neg { t.err } else { t.ok };
        let primary = Some(i) == first_yes;
        let selected = ui.sel_on && ui.sel == i;
        let pts = tag(r[0], r[1], r[2], r[3], 14.0);
        // the main answer is lit until the knob picks one; then only the pick is
        let filled = selected || (primary && !ui.sel_on);
        if selected {
            let g = tag(r[0] - 5.0, r[1] - 5.0, r[2] + 10.0, r[3] + 10.0, 17.0);
            poly_stroke(pm, &g, t.text, if blink(s, 0.8, 0.5) { 2.0 } else { 1.0 });
        }
        if filled {
            poly(pm, &pts, c, 255);
        } else {
            poly_stroke(pm, &pts, c, 2.0);
        }
        let ink = if filled { [0, 0, 0] } else { c };
        let jp = match (appr, neg, primary) {
            (false, _, _) => None,
            (true, true, _) => Some("拒否"),
            (true, false, true) => Some("承認"),
            _ => None,
        };
        let mut x = r[0] + 24.0;
        if let Some(jp) = jp {
            x += tx(f, pm, MINCHO, 30.0, 0.0, jp, x, 382.0, ink) + 16.0;
        }
        let room = r[0] + r[2] - 14.0 - x;
        spaced(f, pm, OSWALD_700, 28.0, 3.0, 16.0, &label.to_uppercase(), x, 384.0, room, ink);
    }

    // the ticker
    let n = ui.requests.len();
    let mut tape = vec!["EMERGENCY  ·  緊急".to_string(), "DECISION PENDING  ·  決議待機".into(), format!("SOURCE {}", source(ui))];
    if n > 1 {
        tape.push(format!("{n} WAITING"));
    }
    if p.origin == LOCAL {
        tape.push("LOCAL".into());
    }
    ticker(f, pm, &tape.join("  ·  "), 456.0, 480.0, 461.0, s, [0, 0, 0]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_match_the_design_and_clear_the_knob() {
        let a = answers(2);
        assert_eq!(a[0], [24.0, 366.0, 320.0, 70.0]);
        for n in 1..=4 {
            for r in answers(n) {
                assert!(r[2] >= np::TOUCH && r[3] >= np::TOUCH);
                assert!(r[0] + r[2] <= 600.0);
            }
        }
    }
}
