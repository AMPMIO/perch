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
    wx: Vec<u16>,
    wy: Vec<u16>,
    /// scanline x vignette, per pixel, in 1/256ths
    mul: Vec<u16>,
    /// glow added for a blurred level 0..255, per channel (g squared x glow x tint)
    bloom: [[u16; 256]; 3],
    /// the last frame before and after the glass, so unchanged rows are copied, not recomputed
    prev_src: Vec<u8>,
    prev_out: Vec<u8>,
    /// last-but-one frame's buffer, reused for the next
    spare: Vec<u8>,
}

thread_local! {
    static CRT: RefCell<Option<CrtLut>> = const { RefCell::new(None) };
}

/// Box-blur one u8 plane in place (three passes approximate a Gaussian of `sigma`).
/// A Gaussian-ish blur of an opaque picture (three box passes per channel).
pub fn blur_rgb(pm: &mut Pixmap, sigma: f32) {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    let mut planes = [vec![0u8; w * h], vec![0u8; w * h], vec![0u8; w * h]];
    for (i, px) in pm.data().chunks_exact(4).enumerate() {
        for (c, plane) in planes.iter_mut().enumerate() {
            plane[i] = px[c];
        }
    }
    for plane in planes.iter_mut() {
        blur_u8(plane, w, h, sigma);
    }
    for (i, px) in pm.data_mut().chunks_exact_mut(4).enumerate() {
        for (c, plane) in planes.iter().enumerate() {
            px[c] = plane[i];
        }
        px[3] = 255;
    }
}

fn blur_u8(a: &mut [u8], w: usize, h: usize, sigma: f32) {
    let mut tmp = vec![0u8; a.len()];
    for b in boxes(sigma) {
        let r = (b - 1) / 2;
        let k = (2 * r + 1) as u32;
        let inv = (65536 + k / 2) / k;
        // across into tmp, then down back into a
        for horizontal in [true, false] {
            let (len, lines) = if horizontal { (w, h) } else { (h, w) };
            for line in 0..lines {
                let at = |i: usize| if horizontal { line * w + i } else { i * w + line };
                let (s, d): (&[u8], &mut [u8]) = if horizontal { (&*a, &mut tmp[..]) } else { (&tmp[..], &mut *a) };
                let mut acc: u32 = (0..=r.min(len - 1)).map(|i| s[at(i)] as u32).sum();
                for i in 0..len {
                    d[at(i)] = ((acc * inv + 32768) >> 16).min(255) as u8;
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
                    wx.push(((sx - x0 as f32) * 256.0).round() as u16);
                    wy.push(((sy - y0 as f32) * 256.0).round() as u16);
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
            *c = Some(CrtLut { key, from, wx, wy, mul, bloom, prev_src: Vec::new(), prev_out: Vec::new(), spare: Vec::new() });
        }
        let Some(lut) = c.as_mut() else { return };
        let row = w * 4;
        // this frame, plus a spare row and pixel for the sampler's neighbours (reusing a buffer:
        // the frame is 1.5 MB, and allocating that each frame is slow on the device)
        let mut src = std::mem::take(&mut lut.spare);
        src.clear();
        src.extend_from_slice(pm.data());
        src.resize(src.len() + row + 8, 0);
        // which 8 px blocks changed since the last frame; the glass reaches ~20 px (bloom and
        // bulge), so a change redoes every block within REACH of it
        const B: usize = 8;
        const REACH: usize = 3; // blocks
        let (bw, bh) = (w.div_ceil(B), h.div_ceil(B));
        let fresh = lut.prev_src.len() != src.len();
        let mut changed = vec![fresh; bw * bh];
        if !fresh {
            for y in 0..h {
                let (a, b) = (&src[y * row..(y + 1) * row], &lut.prev_src[y * row..(y + 1) * row]);
                if a == b {
                    continue;
                }
                for bx in 0..bw {
                    let (x0, x1) = (bx * B * 4, ((bx + 1) * B).min(w) * 4);
                    if a[x0..x1] != b[x0..x1] {
                        changed[(y / B) * bw + bx] = true;
                    }
                }
            }
            if !changed.iter().any(|c| *c) {
                pm.data_mut().copy_from_slice(&lut.prev_out);
                lut.spare = src;
                return;
            }
        }
        // grow each change by REACH blocks, across then down
        let mut wide = vec![false; bw * bh];
        for by in 0..bh {
            for bx in (0..bw).filter(|bx| changed[by * bw + bx]) {
                for x in bx.saturating_sub(REACH)..(bx + REACH + 1).min(bw) {
                    wide[by * bw + x] = true;
                }
            }
        }
        let mut need = vec![false; bw * bh];
        for by in 0..bh {
            for bx in (0..bw).filter(|bx| wide[by * bw + bx]) {
                for y in by.saturating_sub(REACH)..(by + REACH + 1).min(bh) {
                    need[y * bw + bx] = true;
                }
            }
        }
        // one patch per connected group of blocks: its bounding box
        let mut seen = vec![false; bw * bh];
        let mut patches = Vec::new();
        for i0 in 0..bw * bh {
            if !need[i0] || seen[i0] {
                continue;
            }
            let (mut x0, mut y0, mut x1, mut y1) = (bw, bh, 0, 0);
            let mut stack = vec![i0];
            seen[i0] = true;
            while let Some(i) = stack.pop() {
                let (bx, by) = (i % bw, i / bw);
                (x0, y0, x1, y1) = (x0.min(bx), y0.min(by), x1.max(bx + 1), y1.max(by + 1));
                let mut go = |j: usize| {
                    if need[j] && !seen[j] {
                        seen[j] = true;
                        stack.push(j);
                    }
                };
                if bx > 0 {
                    go(i - 1);
                }
                if bx + 1 < bw {
                    go(i + 1);
                }
                if by > 0 {
                    go(i - bw);
                }
                if by + 1 < bh {
                    go(i + bw);
                }
            }
            patches.push(((y0 * B, (y1 * B).min(h)), (x0 * B, (x1 * B).min(w))));
        }
        let mut out = if fresh { vec![0u8; w * h * 4] } else { std::mem::take(&mut lut.prev_out) };
        let (hw, hh) = (w / 2, h / 2);
        for (rows, cols) in patches {
            crt_rows(lut, &src, &mut out, w, h, hw, hh, rows, cols);
        }
        pm.data_mut().copy_from_slice(&out);
        lut.prev_out = out;
        lut.spare = std::mem::replace(&mut lut.prev_src, src);
    });
}

/// The glass for output rows `y0..y1`, columns `x0..x1`: a blurred half-size copy of the patch
/// (with room for the blur to reach in), then bulge, bloom, scanlines and vignette per pixel, in
/// integers.
#[allow(clippy::too_many_arguments)]
fn crt_rows(lut: &CrtLut, src: &[u8], out: &mut [u8], w: usize, h: usize, hw: usize, hh: usize, (y0, y1): (usize, usize), (x0, x1): (usize, usize)) {
    const PAD: usize = 12;
    let (ha, hb) = ((y0 / 2).saturating_sub(PAD), ((y1 + 1) / 2 + PAD).min(hh));
    let (hx0, hx1) = ((x0 / 2).saturating_sub(PAD), ((x1 + 1) / 2 + PAD).min(hw));
    let (rows, cols) = (hb - ha, hx1 - hx0);
    let mut half = [vec![0u8; cols * rows], vec![0u8; cols * rows], vec![0u8; cols * rows]];
    for hy in 0..rows {
        let sy = (ha + hy) * 2;
        let (r0, r1) = (sy * w * 4, (sy + 1).min(h - 1) * w * 4);
        for x in hx0..hx1 {
            let (a, b) = (r0 + 8 * x, r1 + 8 * x);
            for (ch, buf) in half.iter_mut().enumerate() {
                let v = src[a + ch] as u32 + src[a + 4 + ch] as u32 + src[b + ch] as u32 + src[b + 4 + ch] as u32;
                buf[hy * cols + x - hx0] = ((v + 2) / 4) as u8;
            }
        }
    }
    // the bloom: a 7 px disc is a Gaussian of about 3.5 px, 1.75 at half size
    for buf in half.iter_mut() {
        blur_u8(buf, cols, rows, 1.75);
    }
    let row = w * 4;
    // `src` has a spare row (and a pixel) past the end, so the right and lower neighbours can
    // always be read: where there is none, its weight is 0
    let px = |p: usize| u32::from_le_bytes(src[p..p + 4].try_into().unwrap_or([0; 4]));
    // red and blue side by side in one word, green on its own: weights in 1/256ths
    let lerp = |a: u32, b: u32, f: u32| {
        let i = 256 - f;
        let rb = (((a & 0x00FF_00FF) * i + (b & 0x00FF_00FF) * f) >> 8) & 0x00FF_00FF;
        let g = (((a >> 8) & 0xFF) * i + ((b >> 8) & 0xFF) * f) >> 8;
        (rb, g)
    };
    for y in y0..y1 {
        let hrow = ((y / 2).clamp(ha, hb - 1) - ha) * cols;
        let (a, b) = (y * w + x0, y * w + x1);
        let lanes = lut.from[a..b].iter().zip(&lut.wx[a..b]).zip(&lut.wy[a..b]).zip(&lut.mul[a..b]);
        for (k, (((&from, &fx), &fy), &m)) in lanes.enumerate() {
            let x = x0 + k;
            let p0 = from as usize * 4;
            let (fx, fy, m) = (fx as u32, fy as u32, m as u32);
            let (t_rb, t_g) = lerp(px(p0), px(p0 + 4), fx);
            let (b_rb, b_g) = lerp(px(p0 + row), px(p0 + row + 4), fx);
            let rb = ((t_rb * (256 - fy) + b_rb * fy) >> 8) & 0x00FF_00FF;
            let g = (t_g * (256 - fy) + b_g * fy) >> 8;
            let hi = hrow + (x / 2).clamp(hx0, hx1 - 1) - hx0;
            let glass = |col: u32, ch: usize| ((col + lut.bloom[ch][half[ch][hi] as usize] as u32) * m >> 8).min(255);
            let v = glass(rb & 0xFF, 0) | glass(g, 1) << 8 | glass(rb >> 16, 2) << 16 | 0xFF00_0000;
            let o = (y * w + x) * 4;
            out[o..o + 4].copy_from_slice(&v.to_le_bytes());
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

#[cfg(test)]
mod tests {
    use super::*;

    fn pattern(seed: u32) -> Pixmap {
        let mut pm = Pixmap::new(800, 480).unwrap();
        let mut s = seed;
        for px in pm.data_mut().chunks_exact_mut(4) {
            s = s.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            px.copy_from_slice(&[(s >> 16) as u8, (s >> 8) as u8, (s >> 24) as u8, 255]);
        }
        pm
    }

    #[test]
    fn the_crt_only_redoes_what_changed_and_gets_the_same_picture() {
        let glass = |pm: &mut Pixmap| crt(pm, [124, 255, 138], 3.0, 0.5, 0.9, 0.45, 0.12);
        let before = pattern(1);
        let mut after = before.clone();
        // a small patch changes, as an animated face in a window would
        let other = pattern(2);
        for y in 52..264 {
            let i = (y * 800 + 30) * 4;
            after.data_mut()[i..i + 212 * 4].copy_from_slice(&other.data()[i..i + 212 * 4]);
        }
        glass(&mut before.clone());
        let mut quick = after.clone();
        glass(&mut quick);
        // forget the last frame, then the whole glass from scratch
        glass(&mut Pixmap::new(8, 8).unwrap());
        let mut whole = after.clone();
        glass(&mut whole);
        assert!(quick.data() == whole.data());
    }
}
