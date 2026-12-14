//! The soft effects the designs use, done properly: blurred drop shadows (Gaussian, the way Pen
//! and CSS draw them: sigma = blur / 2), inner shadows (the 1 px lit edge on a raised control),
//! gradient fills and an elliptical radial glow.
//!
//! Blurring is the expensive part, so every effect is rendered once into a sprite and cached by
//! its parameters; a frame only composites sprites. The cache lives with the render thread.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use tiny_skia::{
    BlendMode, Color, FillRule, GradientStop, LinearGradient, Mask, Paint, PathBuilder, Pixmap, PixmapPaint, Point, RadialGradient,
    Shader, SpreadMode, Transform,
};

use crate::draw::rrect_path;
use crate::theme::Rgb;

/// An 8-bit RGBA colour (straight alpha), as the designs write them: #RRGGBBAA.
pub type Rgba = [u8; 4];

pub const fn rgba(c: Rgb, a: u8) -> Rgba {
    [c[0], c[1], c[2], a]
}

thread_local! {
    static CACHE: RefCell<HashMap<u64, Pixmap>> = RefCell::new(HashMap::new());
}

/// Most sprites are a few KB; a full-screen background is 1.5 MB. Past this many entries the
/// cache starts over (themes and sizes change rarely, so this almost never happens).
const MAX_SPRITES: usize = 160;

fn key_of(tag: &str, nums: &[f32], cols: &[Rgba]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    tag.hash(&mut h);
    for n in nums {
        ((n * 64.0).round() as i64).hash(&mut h);
    }
    cols.hash(&mut h);
    h.finish()
}

/// Draw the cached sprite for `key`, making it with `make` the first time. `make` gets a
/// transparent pixmap of `w` x `h`; the sprite's top-left lands at (x, y).
fn sprite(pm: &mut Pixmap, key: u64, x: f32, y: f32, w: u32, h: u32, make: impl FnOnce(&mut Pixmap)) {
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if !c.contains_key(&key) {
            if c.len() >= MAX_SPRITES {
                c.clear();
            }
            let Some(mut s) = Pixmap::new(w.max(1), h.max(1)) else { return };
            make(&mut s);
            c.insert(key, s);
        }
        if let Some(s) = c.get(&key) {
            pm.draw_pixmap(x.floor() as i32, y.floor() as i32, s.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
    });
}

/// Box sizes whose three passes approximate a Gaussian of `sigma`.
fn boxes(sigma: f32) -> [usize; 3] {
    let n = 3.0;
    let ideal = (12.0 * sigma * sigma / n + 1.0).sqrt();
    let mut wl = ideal.floor() as i32;
    if wl % 2 == 0 {
        wl -= 1;
    }
    let wu = wl + 2;
    let m = ((12.0 * sigma * sigma - n * (wl * wl) as f32 - 4.0 * n * wl as f32 - 3.0 * n) / (-4.0 * wl as f32 - 4.0)).round() as i32;
    let mut out = [0usize; 3];
    for (i, o) in out.iter_mut().enumerate() {
        *o = (if (i as i32) < m { wl } else { wu }).max(1) as usize;
    }
    out
}

fn box_pass(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize, horizontal: bool) {
    let (len, lines) = if horizontal { (w, h) } else { (h, w) };
    let at = |line: usize, i: usize| if horizontal { line * w + i } else { i * w + line };
    let k = 1.0 / (2 * r + 1) as f32;
    for line in 0..lines {
        let mut acc = 0.0;
        // edges read as zero (transparent)
        for i in 0..=r.min(len - 1) {
            acc += src[at(line, i)];
        }
        for i in 0..len {
            dst[at(line, i)] = acc * k;
            let add = i + r + 1;
            if add < len {
                acc += src[at(line, add)];
            }
            if i >= r {
                acc -= src[at(line, i - r)];
            }
        }
    }
}

/// Gaussian blur of an alpha buffer (0..1), in place.
fn blur(a: &mut [f32], w: usize, h: usize, sigma: f32) {
    if sigma < 0.3 || w == 0 || h == 0 {
        return;
    }
    let mut tmp = vec![0.0; a.len()];
    for b in boxes(sigma) {
        let r = (b - 1) / 2;
        box_pass(a, &mut tmp, w, h, r, true);
        box_pass(&tmp, a, w, h, r, false);
    }
}

/// Coverage of a rounded rectangle (or circle, with r = w / 2) in a buffer of `bw` x `bh`.
fn coverage(bw: u32, bh: u32, x: f32, y: f32, w: f32, h: f32, r: f32) -> Vec<f32> {
    let mut out = vec![0.0; (bw * bh) as usize];
    let Some(mut m) = Mask::new(bw, bh) else { return out };
    if let Some(p) = rrect_path(x, y, w, h, r.min(w / 2.0).min(h / 2.0)) {
        m.fill_path(&p, FillRule::Winding, true, Transform::identity());
    }
    for (o, v) in out.iter_mut().zip(m.data()) {
        *o = *v as f32 / 255.0;
    }
    out
}

fn paint_alpha(s: &mut Pixmap, a: &[f32], c: Rgba) {
    let k = c[3] as f32 / 255.0;
    for (px, v) in s.pixels_mut().iter_mut().zip(a) {
        let al = (v * k).clamp(0.0, 1.0);
        if al > 0.0 {
            let pa = (al * 255.0).round() as u8;
            let pm = |ch: u8| ((ch as f32 * al).round() as u8).min(pa);
            if let Some(p) = tiny_skia::PremultipliedColorU8::from_rgba(pm(c[0]), pm(c[1]), pm(c[2]), pa) {
                *px = p;
            }
        }
    }
}

/// A drop shadow under a rounded rect at (x, y, w, h) with corner radius `r` (use w / 2 for a
/// circle): offset (dx, dy), `blur` as Pen writes it, optional `spread`.
#[allow(clippy::too_many_arguments)]
pub fn shadow(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, dx: f32, dy: f32, blur_px: f32, spread: f32, c: Rgba) {
    if c[3] == 0 {
        return;
    }
    let sigma = blur_px / 2.0;
    let pad = (sigma * 3.0).ceil() + 2.0;
    let (sw, sh) = (w + 2.0 * (spread + pad), h + 2.0 * (spread + pad));
    // keep the fractional position inside the sprite so it lands exactly
    let (ox, oy) = (x - spread - pad + dx, y - spread - pad + dy);
    let (fx, fy) = (ox - ox.floor(), oy - oy.floor());
    let key = key_of("shadow", &[w, h, r, blur_px, spread, fx, fy], &[c]);
    sprite(pm, key, ox, oy, sw.ceil() as u32 + 1, sh.ceil() as u32 + 1, |s| {
        let (bw, bh) = (s.width(), s.height());
        let mut a = coverage(bw, bh, pad + fx, pad + fy, w + 2.0 * spread, h + 2.0 * spread, r + spread);
        blur(&mut a, bw as usize, bh as usize, sigma);
        paint_alpha(s, &a, c);
    });
}

/// An inner shadow inside a rounded rect: the shape's own edge, offset by (dx, dy) and blurred,
/// clipped to the shape. With dy = 1 and no blur it is the lit rim along the top.
#[allow(clippy::too_many_arguments)]
pub fn inner(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, dx: f32, dy: f32, blur_px: f32, c: Rgba) {
    if c[3] == 0 {
        return;
    }
    let sigma = blur_px / 2.0;
    let pad = (sigma * 3.0).ceil() + dx.abs().max(dy.abs()).ceil() + 2.0;
    let (ox, oy) = (x - pad, y - pad);
    let (fx, fy) = (ox - ox.floor(), oy - oy.floor());
    let key = key_of("inner", &[w, h, r, dx, dy, blur_px, fx, fy], &[c]);
    sprite(pm, key, ox, oy, (w + 2.0 * pad).ceil() as u32 + 1, (h + 2.0 * pad).ceil() as u32 + 1, |s| {
        let (bw, bh) = (s.width(), s.height());
        let shape = coverage(bw, bh, pad + fx, pad + fy, w, h, r);
        let moved = coverage(bw, bh, pad + fx + dx, pad + fy + dy, w, h, r);
        let mut out: Vec<f32> = moved.iter().map(|m| 1.0 - m).collect();
        blur(&mut out, bw as usize, bh as usize, sigma);
        for (o, s) in out.iter_mut().zip(&shape) {
            *o *= s;
        }
        paint_alpha(s, &out, c);
    });
}

/// Fill a rounded rect with a vertical gradient from `top` to `bottom` (Pen's rotation 180).
#[allow(clippy::too_many_arguments)]
pub fn vgrad_rrect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, top: Rgba, bottom: Rgba) {
    let Some(path) = rrect_path(x, y, w, h, r.min(w / 2.0).min(h / 2.0)) else { return };
    let c = |v: Rgba| Color::from_rgba8(v[0], v[1], v[2], v[3]);
    let Some(shader) = LinearGradient::new(
        Point::from_xy(x, y),
        Point::from_xy(x, y + h),
        vec![GradientStop::new(0.0, c(top)), GradientStop::new(1.0, c(bottom))],
        SpreadMode::Pad,
        Transform::identity(),
    ) else {
        return;
    };
    let p = Paint { shader, anti_alias: true, ..Paint::default() };
    pm.fill_path(&path, &p, FillRule::Winding, Transform::identity(), None);
}

/// Fill a rounded rect with a flat colour that may be translucent.
pub fn fill_rrect_a(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgba) {
    let Some(path) = rrect_path(x, y, w, h, r.min(w / 2.0).min(h / 2.0)) else { return };
    let mut p = Paint::default();
    p.set_color_rgba8(c[0], c[1], c[2], c[3]);
    p.anti_alias = true;
    pm.fill_path(&path, &p, FillRule::Winding, Transform::identity(), None);
}

/// A full-screen background: `bg` with an elliptical radial glow of `glow` centred at (cx, cy)
/// (fractions of the screen) with radii (rx, ry) (fractions of the width and height), fading to
/// nothing. Cached; copied each frame.
#[allow(clippy::too_many_arguments)]
pub fn backdrop(pm: &mut Pixmap, bg: Rgb, glow: Rgba, cx: f32, cy: f32, rx: f32, ry: f32) {
    let (w, h) = (pm.width(), pm.height());
    let key = key_of("backdrop", &[w as f32, h as f32, cx, cy, rx, ry], &[rgba(bg, 255), glow]);
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if !c.contains_key(&key) {
            if c.len() >= MAX_SPRITES {
                c.clear();
            }
            let Some(mut s) = Pixmap::new(w, h) else { return };
            s.fill(Color::from_rgba8(bg[0], bg[1], bg[2], 255));
            let (fw, fh) = (w as f32, h as f32);
            let shader: Shader = match RadialGradient::new(
                Point::from_xy(0.0, 0.0),
                Point::from_xy(0.0, 0.0),
                1.0,
                vec![
                    GradientStop::new(0.0, Color::from_rgba8(glow[0], glow[1], glow[2], glow[3])),
                    GradientStop::new(1.0, Color::from_rgba8(glow[0], glow[1], glow[2], 0)),
                ],
                SpreadMode::Pad,
                Transform::from_row(rx * fw, 0.0, 0.0, ry * fh, cx * fw, cy * fh),
            ) {
                Some(s) => s,
                None => return,
            };
            let p = Paint { shader, anti_alias: false, ..Paint::default() };
            if let Some(r) = tiny_skia::Rect::from_xywh(0.0, 0.0, fw, fh) {
                s.fill_rect(r, &p, Transform::identity(), None);
            }
            c.insert(key, s);
        }
        if let Some(s) = c.get(&key) {
            let paint = PixmapPaint { blend_mode: BlendMode::Source, ..PixmapPaint::default() };
            pm.draw_pixmap(0, 0, s.as_ref(), &paint, Transform::identity(), None);
        }
    });
}

thread_local! {
    static BASE: RefCell<Option<(u64, Pixmap)>> = const { RefCell::new(None) };
}

/// The still part of a screen, cached: on a new `key` it is drawn by `make` over a copy of
/// what `pm` already holds, kept, and from then on just copied in (one memcpy). Draw only what
/// moves (time, progress, meters) after it. One slot: the screen on show.
pub fn layer(pm: &mut Pixmap, key: u64, make: impl FnOnce(&mut Pixmap)) {
    // a transition draws onto a transparent layer; don't let that ground be reused later
    let key = key ^ (pm.data().get(3).copied().unwrap_or(0) as u64) << 56;
    BASE.with(|b| {
        let mut b = b.borrow_mut();
        let fresh = b.as_ref().is_some_and(|(k, p)| *k == key && p.width() == pm.width() && p.height() == pm.height());
        if !fresh {
            let mut base = pm.clone();
            make(&mut base);
            *b = Some((key, base));
        }
        if let Some((_, base)) = b.as_ref() {
            pm.data_mut().copy_from_slice(base.data());
        }
    });
}

/// A cheap identity for a picture: its size and a sparse sample of its pixels.
pub fn image_id(src: &Pixmap) -> u64 {
    let mut hs = std::collections::hash_map::DefaultHasher::new();
    (src.width(), src.height()).hash(&mut hs);
    let d = src.data();
    let step = (d.len() / 97).max(1);
    for i in (0..d.len()).step_by(step) {
        d[i].hash(&mut hs);
    }
    hs.finish()
}

/// Halve a pixmap by averaging 2x2 blocks (one mip level).
fn halve(src: &Pixmap) -> Option<Pixmap> {
    let (w, h) = (src.width() / 2, src.height() / 2);
    let mut out = Pixmap::new(w.max(1), h.max(1))?;
    let sw = src.width() as usize;
    let s = src.data();
    let o = out.data_mut();
    for y in 0..h as usize {
        for x in 0..w as usize {
            for k in 0..4 {
                let at = |xx: usize, yy: usize| s[(yy * sw + xx) * 4 + k] as u32;
                let v = at(2 * x, 2 * y) + at(2 * x + 1, 2 * y) + at(2 * x, 2 * y + 1) + at(2 * x + 1, 2 * y + 1);
                o[(y * w as usize + x) * 4 + k] = ((v + 2) / 4) as u8;
            }
        }
    }
    Some(out)
}

/// Album art drawn the way a browser would: mip-mapped down to the size it is shown at, then
/// filtered, with anti-aliased rounded corners. Made once per picture and size, then cached.
pub fn art(pm: &mut Pixmap, src: &Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let id = image_id(src);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let key = key_of("art", &[w, h, r, fx, fy, (id & 0xffff) as f32, (id >> 16 & 0xffff) as f32, (id >> 32 & 0xffff) as f32], &[]);
    sprite(pm, key, x, y, w.ceil() as u32 + 1, h.ceil() as u32 + 1, |s| {
        let mut img: Option<Pixmap> = None;
        let cover = |p: &Pixmap| (w / p.width() as f32).max(h / p.height() as f32);
        while cover(img.as_ref().unwrap_or(src)) < 0.5 {
            match halve(img.as_ref().unwrap_or(src)) {
                Some(p) => img = Some(p),
                None => break,
            }
        }
        let src = img.as_ref().unwrap_or(src);
        crate::draw::image_rrect(s, src, fx, fy, w, h, r, 1.0);
    });
}

struct CrtLut {
    key: u64,
    /// per output pixel: the top-left source pixel it reads (the bulge) and the bilinear weights
    from: Vec<u32>,
    wx: Vec<u8>,
    wy: Vec<u8>,
    /// scanline x vignette, per pixel, in 1/256ths
    mul: Vec<u16>,
    /// glow added for a blurred level 0..255, per channel (g squared x glow x tint)
    bloom: [[u16; 256]; 3],
    /// the last frame before and after the glass, so unchanged rows are copied, not recomputed
    prev_src: Vec<u8>,
    prev_out: Vec<u8>,
}

thread_local! {
    static CRT: RefCell<Option<CrtLut>> = const { RefCell::new(None) };
}

/// Box-blur one u8 plane in place (three passes approximate a Gaussian of `sigma`).
fn blur_u8(a: &mut [u8], w: usize, h: usize, sigma: f32) {
    let mut tmp = vec![0u8; a.len()];
    for b in boxes(sigma) {
        let r = (b - 1) / 2;
        let k = (2 * r + 1) as u32;
        // across into tmp, then down back into a
        for horizontal in [true, false] {
            let (len, lines) = if horizontal { (w, h) } else { (h, w) };
            for line in 0..lines {
                let at = |i: usize| if horizontal { line * w + i } else { i * w + line };
                let (s, d): (&[u8], &mut [u8]) = if horizontal { (&*a, &mut tmp[..]) } else { (&tmp[..], &mut *a) };
                let mut acc: u32 = (0..=r.min(len - 1)).map(|i| s[at(i)] as u32).sum();
                for i in 0..len {
                    d[at(i)] = (acc / k) as u8;
                    if i + r + 1 < len {
                        acc += s[at(i + r + 1)] as u32;
                    }
                    if i >= r {
                        acc -= s[at(i - r)] as u32;
                    }
                }
            }
        }
    }
}

/// The CRT glass over a whole frame, as Pen's shaders/scanlines.glsl draws it: the picture bulges
/// slightly (`curve`), bright things bloom in the tube's colour (`glow`, `tint`), scanlines every
/// `pitch` px darken by `depth`, and the corners fall off (`vig`). Integer maths throughout and
/// every per-pixel constant precomputed: this runs on every frame of the Phosphor theme.
pub fn crt(pm: &mut Pixmap, tint: Rgb, pitch: f32, depth: f32, glow: f32, vig: f32, curve: f32) {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    let key = key_of("crt", &[w as f32, h as f32, pitch, depth, glow, vig, curve], &[rgba(tint, 255)]);
    CRT.with(|c| {
        let mut c = c.borrow_mut();
        if c.as_ref().map(|l| l.key != key).unwrap_or(true) {
            let n = w * h;
            let (mut from, mut wx, mut wy, mut mul) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
            for y in 0..h {
                // GL counts rows from the bottom, at pixel centres
                let gy = (h - 1 - y) as f32 + 0.5;
                let l = 0.5 + 0.5 * (std::f32::consts::TAU * gy / pitch.max(2.0)).cos();
                let scan = 1.0 - depth * (1.0 - l);
                for x in 0..w {
                    let (u, v) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
                    let (cu, cv) = (u - 0.5, v - 0.5);
                    let k = 1.0 - 0.08 * curve * (cu * cu + cv * cv) * 4.0;
                    let sx = ((0.5 + cu * k) * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
                    let sy = ((0.5 + cv * k) * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
                    let (x0, y0) = (sx.floor() as usize, sy.floor() as usize);
                    from.push((y0 * w + x0) as u32);
                    wx.push(((sx - x0 as f32) * 255.0).round() as u8);
                    wy.push(((sy - y0 as f32) * 255.0).round() as u8);
                    mul.push((scan * (1.0 - vig * (cu * cu + cv * cv) * 2.4).max(0.0) * 256.0).round() as u16);
                }
            }
            let mut bloom = [[0u16; 256]; 3];
            for (ch, row) in bloom.iter_mut().enumerate() {
                for (g, v) in row.iter_mut().enumerate() {
                    let gf = g as f32 / 255.0;
                    *v = (gf * gf * glow * tint[ch] as f32).round() as u16;
                }
            }
            *c = Some(CrtLut { key, from, wx, wy, mul, bloom, prev_src: Vec::new(), prev_out: Vec::new() });
        }
        let Some(lut) = c.as_mut() else { return };
        let src = pm.data().to_vec();
        let row = w * 4;
        // which rows changed since the last frame; the glass reaches ~20 px (bloom and bulge)
        let fresh = lut.prev_src.len() != src.len();
        let mut need = vec![fresh; h];
        if !fresh {
            const REACH: usize = 24;
            for y in 0..h {
                if src[y * row..(y + 1) * row] != lut.prev_src[y * row..(y + 1) * row] {
                    for n in need.iter_mut().take((y + REACH + 1).min(h)).skip(y.saturating_sub(REACH)) {
                        *n = true;
                    }
                }
            }
            if !need.iter().any(|n| *n) {
                pm.data_mut().copy_from_slice(&lut.prev_out);
                return;
            }
        }
        let mut out = if fresh { vec![0u8; src.len()] } else { std::mem::take(&mut lut.prev_out) };
        let (hw, hh) = (w / 2, h / 2);
        let mut y = 0;
        while y < h {
            if !need[y] {
                y += 1;
                continue;
            }
            let start = y;
            while y < h && need[y] {
                y += 1;
            }
            crt_rows(lut, &src, &mut out, w, h, hw, hh, start, y);
        }
        pm.data_mut().copy_from_slice(&out);
        lut.prev_out = out;
        lut.prev_src = src;
    });
}

/// The glass for output rows `y0..y1`: a blurred half-size copy of the band (with room for the
/// blur to reach in), then bulge, bloom, scanlines and vignette per pixel, in integers.
#[allow(clippy::too_many_arguments)]
fn crt_rows(lut: &CrtLut, src: &[u8], out: &mut [u8], w: usize, h: usize, hw: usize, hh: usize, y0: usize, y1: usize) {
    const PAD: usize = 12;
    let (ha, hb) = ((y0 / 2).saturating_sub(PAD), ((y1 + 1) / 2 + PAD).min(hh));
    let rows = hb - ha;
    let mut half = [vec![0u8; hw * rows], vec![0u8; hw * rows], vec![0u8; hw * rows]];
    for hy in 0..rows {
        let sy = (ha + hy) * 2;
        let (r0, r1) = (sy * w * 4, (sy + 1).min(h - 1) * w * 4);
        for x in 0..hw {
            let (a, b) = (r0 + 8 * x, r1 + 8 * x);
            for (ch, buf) in half.iter_mut().enumerate() {
                let v = src[a + ch] as u32 + src[a + 4 + ch] as u32 + src[b + ch] as u32 + src[b + 4 + ch] as u32;
                buf[hy * hw + x] = ((v + 2) / 4) as u8;
            }
        }
    }
    // the bloom: a 7 px disc is a Gaussian of about 3.5 px, 1.75 at half size
    for buf in half.iter_mut() {
        blur_u8(buf, hw, rows, 1.75);
    }
    let row = w * 4;
    for y in y0..y1 {
        let hrow = ((y / 2).clamp(ha, hb - 1) - ha) * hw;
        for x in 0..w {
            let i = y * w + x;
            let p0 = lut.from[i] as usize * 4;
            let sx0 = lut.from[i] as usize % w;
            let p1 = if sx0 + 1 < w { p0 + 4 } else { p0 };
            let p2 = if p0 + row < src.len() { p0 + row } else { p0 };
            let p3 = if sx0 + 1 < w { p2 + 4 } else { p2 };
            let (fx, fy) = (lut.wx[i] as u32, lut.wy[i] as u32);
            let (ix, iy) = (255 - fx, 255 - fy);
            let hi = hrow + (x / 2).min(hw - 1);
            let m = lut.mul[i] as u32;
            for ch in 0..3 {
                let top = src[p0 + ch] as u32 * ix + src[p1 + ch] as u32 * fx;
                let bot = src[p2 + ch] as u32 * ix + src[p3 + ch] as u32 * fx;
                let col = (top * iy + bot * fy) / (255 * 255);
                let v = (col + lut.bloom[ch][half[ch][hi] as usize] as u32) * m >> 8;
                out[i * 4 + ch] = v.min(255) as u8;
            }
            out[i * 4 + 3] = 255;
        }
    }
}

/// A circle path helper for callers that only have a centre.
pub fn circle_path(cx: f32, cy: f32, r: f32) -> Option<tiny_skia::Path> {
    PathBuilder::from_circle(cx, cy, r)
}

/// The warm filter: less green and a lot less blue (roughly a 3400 K lamp), whites a little
/// lower and blacks a little lifted, so there is less light, less blue and softer contrast.
/// One table lookup per channel; a few milliseconds a frame on the Car Thing.
pub fn warm(pm: &mut Pixmap) {
    static LUT: std::sync::OnceLock<[[u8; 256]; 3]> = std::sync::OnceLock::new();
    let lut = LUT.get_or_init(|| {
        let mut t = [[0u8; 256]; 3];
        // (lift, gain) per channel
        for (c, (lift, gain)) in [(8.0f32, 0.90f32), (6.0, 0.78), (3.0, 0.60)].into_iter().enumerate() {
            for v in 0..256 {
                t[c][v] = (lift + v as f32 * gain).round().min(255.0) as u8;
            }
        }
        t
    });
    for px in pm.data_mut().chunks_exact_mut(4) {
        if px[3] == 255 {
            px[0] = lut[0][px[0] as usize];
            px[1] = lut[1][px[1] as usize];
            px[2] = lut[2][px[2] as usize];
        }
    }
}
