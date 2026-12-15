//! Shading tools for the format looks (`formats`): a palette lifted from the cover, noise,
//! gradients, per-pixel passes, discs that spin, LCD type and label-maker tape. Nearly all of it
//! draws once into cached layers; only `spin`, `spin_over`, `over` and the LCD run every frame.

use std::time::Instant;

use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Path, PathBuilder, Pattern, Pixmap,
    PixmapPaint, Point, RadialGradient, Shader, SpreadMode, Stroke, Transform,
};

use crate::draw::*;
use crate::np::{ell, tw, tx};
use crate::text::{Fonts, FILE};
use crate::theme::{mix, Rgb};

// ---------------------------------------------------------------- colour

pub fn lum(c: Rgb) -> f32 {
    (0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32) / 255.0
}

pub fn hsv(h: f32, s: f32, v: f32) -> Rgb {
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

pub fn to_hsv(c: Rgb) -> (f32, f32, f32) {
    let [r, g, b] = c.map(|v| v as f32 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let d = mx - mn;
    let h = if d < 1e-4 {
        0.0
    } else if mx == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if mx == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, if mx <= 0.0 { 0.0 } else { d / mx }, mx)
}

/// Darker (k below 1) or lighter (above 1: towards white).
pub fn tone(c: Rgb, k: f32) -> Rgb {
    if k <= 1.0 {
        c.map(|v| (v as f32 * k.max(0.0)) as u8)
    } else {
        mix(c, [255, 255, 255], (k - 1.0).min(1.0))
    }
}

/// The colours of a cover, most of it first.
#[derive(Clone, Debug)]
pub struct Pal {
    pub cols: Vec<Rgb>,
    pub dom: Rgb,
    /// The liveliest colour that still covers a fair part of it.
    pub accent: Rgb,
    pub dark: Rgb,
    pub light: Rgb,
}

pub fn palette(src: Option<&Pixmap>) -> Pal {
    let fallback = Pal {
        cols: vec![[196, 120, 60], [60, 70, 110], [230, 200, 150]],
        dom: [196, 120, 60],
        accent: [236, 140, 50],
        dark: [40, 44, 70],
        light: [236, 214, 170],
    };
    let Some(src) = src else { return fallback };
    // a coarse grid of averages, then five clusters
    const N: usize = 14;
    let (w, h) = (src.width() as usize, src.height() as usize);
    if w == 0 || h == 0 {
        return fallback;
    }
    let d = src.data();
    let mut bins = vec![[0u32; 4]; N * N];
    let step = (w.max(h) / 168).max(1);
    for y in (0..h).step_by(step) {
        for x in (0..w).step_by(step) {
            let i = (y * w + x) * 4;
            let b = &mut bins[(y * N / h) * N + x * N / w];
            b[0] += d[i] as u32;
            b[1] += d[i + 1] as u32;
            b[2] += d[i + 2] as u32;
            b[3] += 1;
        }
    }
    let px: Vec<[f32; 3]> = bins.iter().filter(|b| b[3] > 0).map(|b| [b[0] as f32 / b[3] as f32, b[1] as f32 / b[3] as f32, b[2] as f32 / b[3] as f32]).collect();
    if px.is_empty() {
        return fallback;
    }
    let dist = |a: &[f32; 3], b: &[f32; 3]| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2);
    const K: usize = 5;
    let mut cen: Vec<[f32; 3]> = vec![px[px.len() / 2]];
    while cen.len() < K {
        let near = |p: &[f32; 3]| cen.iter().map(|c| dist(p, c)).fold(f32::MAX, f32::min);
        let far = px.iter().max_by(|a, b| near(a).total_cmp(&near(b))).copied().unwrap_or(px[0]);
        cen.push(far);
    }
    let mut wts = [0f32; K];
    for _ in 0..7 {
        let mut acc = [[0f32; 4]; K];
        for p in &px {
            let k = (0..K).min_by(|a, b| dist(p, &cen[*a]).total_cmp(&dist(p, &cen[*b]))).unwrap_or(0);
            acc[k][0] += p[0];
            acc[k][1] += p[1];
            acc[k][2] += p[2];
            acc[k][3] += 1.0;
        }
        for k in 0..K {
            if acc[k][3] > 0.0 {
                cen[k] = [acc[k][0] / acc[k][3], acc[k][1] / acc[k][3], acc[k][2] / acc[k][3]];
            }
            wts[k] = acc[k][3];
        }
    }
    let total: f32 = wts.iter().sum();
    let mut list: Vec<(Rgb, f32)> = (0..K).filter(|k| wts[*k] > 0.0).map(|k| ([cen[k][0] as u8, cen[k][1] as u8, cen[k][2] as u8], wts[k] / total)).collect();
    list.sort_by(|a, b| b.1.total_cmp(&a.1));
    let score = |c: &(Rgb, f32)| {
        let (_, s, v) = to_hsv(c.0);
        s * (0.3 + 0.7 * v) * c.1.powf(0.25)
    };
    let accent = list.iter().max_by(|a, b| score(a).total_cmp(&score(b))).map(|c| c.0).unwrap_or(fallback.accent);
    let dark = list.iter().min_by(|a, b| lum(a.0).total_cmp(&lum(b.0))).map(|c| c.0).unwrap_or(fallback.dark);
    let light = list.iter().max_by(|a, b| lum(a.0).total_cmp(&lum(b.0))).map(|c| c.0).unwrap_or(fallback.light);
    Pal { dom: list[0].0, cols: list.iter().map(|c| c.0).collect(), accent, dark, light }
}

// ---------------------------------------------------------------- noise

#[inline]
pub fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 / 16_777_216.0
}

pub fn vnoise(x: f32, y: f32, seed: u32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (x - xi, y - yi);
    let (ux, uy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (xi, yi) = (xi as i32, yi as i32);
    let (a, b, c, d) = (hash(xi, yi, seed), hash(xi + 1, yi, seed), hash(xi, yi + 1, seed), hash(xi + 1, yi + 1, seed));
    a + (b - a) * ux + (c - a) * uy + (a - b - c + d) * ux * uy
}

pub fn fbm(mut x: f32, mut y: f32, oct: u32, seed: u32) -> f32 {
    let (mut v, mut amp, mut tot) = (0.0, 0.5, 0.0);
    for o in 0..oct {
        v += amp * vnoise(x, y, seed.wrapping_add(o * 101));
        tot += amp;
        x *= 2.03;
        y *= 2.03;
        amp *= 0.5;
    }
    v / tot
}

pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// ---------------------------------------------------------------- gradients and fills

/// (where 0..1, colour, alpha)
pub type Stop = (f32, Rgb, u8);

fn gstops(v: &[Stop]) -> Vec<GradientStop> {
    v.iter().map(|(t, c, a)| GradientStop::new(*t, Color::from_rgba8(c[0], c[1], c[2], *a))).collect()
}

pub fn lin(x0: f32, y0: f32, x1: f32, y1: f32, v: &[Stop]) -> Option<Shader<'static>> {
    LinearGradient::new(Point::from_xy(x0, y0), Point::from_xy(x1, y1), gstops(v), SpreadMode::Pad, Transform::identity())
}

pub fn rad(cx: f32, cy: f32, r: f32, v: &[Stop]) -> Option<Shader<'static>> {
    RadialGradient::new(Point::from_xy(cx, cy), Point::from_xy(cx, cy), r, gstops(v), SpreadMode::Pad, Transform::identity())
}

pub fn shfill(pm: &mut Pixmap, path: &Path, sh: Option<Shader>, mode: BlendMode) {
    let Some(shader) = sh else { return };
    let p = Paint { shader, anti_alias: true, blend_mode: mode, ..Paint::default() };
    pm.fill_path(path, &p, FillRule::Winding, Transform::identity(), None);
}

/// A rounded rect filled top to bottom.
pub fn vg(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, v: &[Stop]) {
    if let Some(p) = rrect_path(x, y, w, h, r) {
        shfill(pm, &p, lin(x, y, x, y + h, v), BlendMode::SourceOver);
    }
}

/// A rounded rect filled left to right.
pub fn hg(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, v: &[Stop]) {
    if let Some(p) = rrect_path(x, y, w, h, r) {
        shfill(pm, &p, lin(x, y, x + w, y, v), BlendMode::SourceOver);
    }
}

/// A circle filled from its centre out.
pub fn rg(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, v: &[Stop]) {
    if let Some(p) = PathBuilder::from_circle(cx, cy, r) {
        shfill(pm, &p, rad(cx, cy, r, v), BlendMode::SourceOver);
    }
}

/// A circle lit like a dome: the light up and to the left.
pub fn ball(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, light: Rgb, body: Rgb, dark: Rgb) {
    if let Some(p) = PathBuilder::from_circle(cx, cy, r) {
        shfill(pm, &p, rad(cx - r * 0.35, cy - r * 0.42, r * 1.55, &[(0.0, light, 255), (0.45, body, 255), (1.0, dark, 255)]), BlendMode::SourceOver);
    }
}

pub fn ring_path(cx: f32, cy: f32, r0: f32, r1: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.push_circle(cx, cy, r1);
    pb.push_circle(cx, cy, r0);
    pb.finish()
}

pub fn ring(pm: &mut Pixmap, cx: f32, cy: f32, r0: f32, r1: f32, c: Rgb, a: u8) {
    if let Some(p) = ring_path(cx, cy, r0, r1) {
        pm.fill_path(&p, &paint(c, a), FillRule::EvenOdd, Transform::identity(), None);
    }
}

pub fn fill_mode(pm: &mut Pixmap, path: &Path, c: Rgb, a: u8, mode: BlendMode) {
    let mut p = paint(c, a);
    p.blend_mode = mode;
    pm.fill_path(path, &p, FillRule::Winding, Transform::identity(), None);
}

pub fn line(pm: &mut Pixmap, pts: &[(f32, f32)], c: Rgb, a: u8, w: f32) {
    if let Some(p) = polyline(pts) {
        let s = Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
        pm.stroke_path(&p, &paint(c, a), &s, Transform::identity(), None);
    }
}

/// The cover, scaled to cover (x, y, w, h), painted through `path` (even-odd, so holes stay open).
#[allow(clippy::too_many_arguments)]
pub fn art_in(pm: &mut Pixmap, src: &Pixmap, path: &Path, x: f32, y: f32, w: f32, h: f32) {
    let (sw, sh) = (src.width() as f32, src.height() as f32);
    let k = (w / sw).max(h / sh);
    let t = Transform::from_scale(k, k).post_translate(x + (w - sw * k) / 2.0, y + (h - sh * k) / 2.0);
    let shader = Pattern::new(src.as_ref(), SpreadMode::Pad, FilterQuality::Bilinear, 1.0, t);
    pm.fill_path(path, &Paint { shader, anti_alias: true, ..Paint::default() }, FillRule::EvenOdd, Transform::identity(), None);
}

// ---------------------------------------------------------------- per-pixel passes

/// Scale what's already there by `1 + n(x, y)` (only where something is drawn).
pub fn modulate(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, mut n: impl FnMut(i32, i32) -> f32) {
    let (pw, ph) = (pm.width() as i32, pm.height() as i32);
    let (x0, y0) = ((x.floor() as i32).max(0), (y.floor() as i32).max(0));
    let (x1, y1) = (((x + w).ceil() as i32).min(pw), ((y + h).ceil() as i32).min(ph));
    let data = pm.data_mut();
    for yy in y0..y1 {
        for xx in x0..x1 {
            let i = ((yy * pw + xx) * 4) as usize;
            let a = data[i + 3] as f32;
            if a == 0.0 {
                continue;
            }
            let k = 1.0 + n(xx, yy);
            for c in 0..3 {
                data[i + c] = (data[i + c] as f32 * k).clamp(0.0, a) as u8;
            }
        }
    }
}

/// Fine speckle, like moulded plastic or paper.
pub fn grain(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, amount: f32, seed: u32) {
    modulate(pm, x, y, w, h, |xx, yy| (hash(xx, yy, seed) - 0.5) * 2.0 * amount);
}

/// Streaks along x (or along y): brushed metal.
pub fn brushed(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, amount: f32, seed: u32, vertical: bool) {
    modulate(pm, x, y, w, h, |xx, yy| {
        let (a, b) = if vertical { (yy, xx) } else { (xx, yy) };
        let long = vnoise(a as f32 * 0.021, b as f32 * 0.93, seed) - 0.5;
        let fine = hash(a / 7, b, seed ^ 0x51) - 0.5;
        (long * 1.4 + fine * 0.6) * amount
    });
}

/// `src` over `dst` with its top-left at (dx, dy). Premultiplied, no scaling: quick.
pub fn over(dst: &mut Pixmap, src: &Pixmap, dx: i32, dy: i32) {
    let (dw, dh) = (dst.width() as i32, dst.height() as i32);
    let (sw, sh) = (src.width() as i32, src.height() as i32);
    let s = src.data();
    let d = dst.data_mut();
    for sy in 0..sh {
        let y = sy + dy;
        if y < 0 || y >= dh {
            continue;
        }
        for sx in 0..sw {
            let x = sx + dx;
            if x < 0 || x >= dw {
                continue;
            }
            let si = ((sy * sw + sx) * 4) as usize;
            let a = s[si + 3] as u32;
            if a == 0 {
                continue;
            }
            let di = ((y * dw + x) * 4) as usize;
            if a == 255 {
                d[di..di + 4].copy_from_slice(&s[si..si + 4]);
                continue;
            }
            let inv = 255 - a;
            for c in 0..3 {
                d[di + c] = (s[si + c] as u32 + ((d[di + c] as u32 * inv + 128) * 257 >> 16)).min(255) as u8;
            }
            d[di + 3] = 255;
        }
    }
}

// ---------------------------------------------------------------- discs that turn

/// What stays put on a turning disc: where it is (alpha), its shading (mul, 128 = as is) and the
/// light lying on it (add), per pixel of a `size` square.
pub struct DiscMap {
    pub size: usize,
    pub alpha: Vec<u8>,
    pub mul: Vec<u8>,
    pub add: Vec<u8>,
    pub rad: Vec<u8>,
}

impl DiscMap {
    /// `shade(r, theta, dx, dy)` gives (alpha 0..1, mul 0..2, add 0..1) at `r` px from the centre.
    pub fn new(size: usize, mut shade: impl FnMut(f32, f32, f32, f32) -> (f32, f32, f32)) -> DiscMap {
        let half = size as f32 / 2.0;
        let n = size * size;
        let mut m = DiscMap { size, alpha: vec![0; n], mul: vec![128; n], add: vec![0; n], rad: vec![0; n] };
        for j in 0..size {
            for i in 0..size {
                let (dx, dy) = (i as f32 + 0.5 - half, j as f32 + 0.5 - half);
                let r = (dx * dx + dy * dy).sqrt();
                let (a, mu, ad) = shade(r, dy.atan2(dx), dx, dy);
                let k = j * size + i;
                m.alpha[k] = (a.clamp(0.0, 1.0) * 255.0) as u8;
                m.mul[k] = (mu.clamp(0.0, 1.99) * 128.0) as u8;
                m.add[k] = (ad.clamp(0.0, 1.0) * 255.0) as u8;
                m.rad[k] = r.min(255.0) as u8;
            }
        }
        m
    }
}

/// `tex` (an opaque square, `map.size` a side) turned by `angle` about its centre and put down
/// with that centre at (cx, cy), shaded by `map`. `blur` is (a colour per radius, 0..1): how far
/// the picture has smeared into rings, as a disc does at speed.
pub fn spin(pm: &mut Pixmap, tex: &Pixmap, map: &DiscMap, cx: i32, cy: i32, angle: f32, blur: Option<(&[[u8; 3]], f32)>) {
    let size = map.size as i32;
    if tex.width() as i32 != size || tex.height() as i32 != size || size < 4 {
        return;
    }
    let half = size / 2;
    let (pw, ph) = (pm.width() as i32, pm.height() as i32);
    let (s, c) = angle.sin_cos();
    let (cf, sf) = ((c * 65536.0) as i32, (s * 65536.0) as i32);
    let t = tex.data();
    let d = pm.data_mut();
    let hf = size as f32 / 2.0;
    let (lut, b) = match blur {
        Some((l, b)) if !l.is_empty() => (l, (b.clamp(0.0, 1.0) * 256.0) as i32),
        _ => (&[][..], 0),
    };
    let max = ((size - 1) << 16) - 1;
    let stride = size as usize * 4;
    for j in 0..size {
        let y = cy - half + j;
        if y < 0 || y >= ph {
            continue;
        }
        let dyf = j as f32 + 0.5 - hf;
        let dx0 = 0.5 - hf;
        let mut u = ((dx0 * c + dyf * s + hf - 0.5) * 65536.0) as i32;
        let mut v = ((-dx0 * s + dyf * c + hf - 0.5) * 65536.0) as i32;
        let row = (j * size) as usize;
        for i in 0..size {
            let k = row + i as usize;
            let a = map.alpha[k] as i32;
            let x = cx - half + i;
            if a != 0 && x >= 0 && x < pw {
                let (mut r, mut g, mut bl);
                if b >= 256 {
                    let q = lut[(map.rad[k] as usize).min(lut.len() - 1)];
                    r = q[0] as i32;
                    g = q[1] as i32;
                    bl = q[2] as i32;
                } else {
                    let (uu, vv) = (u.clamp(0, max), v.clamp(0, max));
                    let (fu, fv) = ((uu >> 8) & 255, (vv >> 8) & 255);
                    let p = (vv >> 16) as usize * stride + (uu >> 16) as usize * 4;
                    let q = p + stride;
                    let lerp = |o: usize| {
                        let top = t[p + o] as i32 * (256 - fu) + t[p + 4 + o] as i32 * fu;
                        let bot = t[q + o] as i32 * (256 - fu) + t[q + 4 + o] as i32 * fu;
                        (top * (256 - fv) + bot * fv) >> 16
                    };
                    r = lerp(0);
                    g = lerp(1);
                    bl = lerp(2);
                    if b > 0 {
                        let q = lut[(map.rad[k] as usize).min(lut.len() - 1)];
                        r += ((q[0] as i32 - r) * b) >> 8;
                        g += ((q[1] as i32 - g) * b) >> 8;
                        bl += ((q[2] as i32 - bl) * b) >> 8;
                    }
                }
                let (m, ad) = (map.mul[k] as i32, map.add[k] as i32);
                r = (((r * m) >> 7) + ad).min(255);
                g = (((g * m) >> 7) + ad).min(255);
                bl = (((bl * m) >> 7) + ad).min(255);
                let di = ((y * pw + x) * 4) as usize;
                if a == 255 {
                    d[di] = r as u8;
                    d[di + 1] = g as u8;
                    d[di + 2] = bl as u8;
                } else {
                    let inv = 255 - a;
                    d[di] = ((r * a + d[di] as i32 * inv) / 255) as u8;
                    d[di + 1] = ((g * a + d[di + 1] as i32 * inv) / 255) as u8;
                    d[di + 2] = ((bl * a + d[di + 2] as i32 * inv) / 255) as u8;
                }
                d[di + 3] = 255;
            }
            u += cf;
            v -= sf;
        }
    }
}

/// `tex` (a square with holes: premultiplied) turned by `angle` and laid over what's there, its
/// centre at (cx, cy). For reels: the flange turns, the deck shows through its windows.
pub fn spin_over(pm: &mut Pixmap, tex: &Pixmap, cx: i32, cy: i32, angle: f32) {
    let size = tex.width() as i32;
    if tex.height() as i32 != size || size < 4 {
        return;
    }
    let half = size / 2;
    let (pw, ph) = (pm.width() as i32, pm.height() as i32);
    let (s, c) = angle.sin_cos();
    let (cf, sf) = ((c * 65536.0) as i32, (s * 65536.0) as i32);
    let t = tex.data();
    let d = pm.data_mut();
    let hf = size as f32 / 2.0;
    let max = ((size - 1) << 16) - 1;
    let stride = size as usize * 4;
    let r2 = (hf - 1.0) * (hf - 1.0);
    for j in 0..size {
        let y = cy - half + j;
        if y < 0 || y >= ph {
            continue;
        }
        let dyf = j as f32 + 0.5 - hf;
        let dx0 = 0.5 - hf;
        let mut u = ((dx0 * c + dyf * s + hf - 0.5) * 65536.0) as i32;
        let mut v = ((-dx0 * s + dyf * c + hf - 0.5) * 65536.0) as i32;
        // the part of this row inside the circle
        let span = (r2 - dyf * dyf).max(0.0).sqrt();
        let (i0, i1) = (((hf - span).floor() as i32).max(0), ((hf + span).ceil() as i32).min(size));
        u += cf * i0;
        v -= sf * i0;
        for i in i0..i1 {
            let x = cx - half + i;
            if x >= 0 && x < pw {
                let (uu, vv) = (u.clamp(0, max), v.clamp(0, max));
                let (fu, fv) = ((uu >> 8) & 255, (vv >> 8) & 255);
                let p = (vv >> 16) as usize * stride + (uu >> 16) as usize * 4;
                let q = p + stride;
                let lerp = |o: usize| {
                    let top = t[p + o] as i32 * (256 - fu) + t[p + 4 + o] as i32 * fu;
                    let bot = t[q + o] as i32 * (256 - fu) + t[q + 4 + o] as i32 * fu;
                    (top * (256 - fv) + bot * fv) >> 16
                };
                let a = lerp(3);
                if a > 0 {
                    let di = ((y * pw + x) * 4) as usize;
                    let inv = 255 - a.min(255);
                    d[di] = (lerp(0) + ((d[di] as i32 * inv) >> 8)).min(255) as u8;
                    d[di + 1] = (lerp(1) + ((d[di + 1] as i32 * inv) >> 8)).min(255) as u8;
                    d[di + 2] = (lerp(2) + ((d[di + 2] as i32 * inv) >> 8)).min(255) as u8;
                    d[di + 3] = 255;
                }
            }
            u += cf;
            v -= sf;
        }
    }
}

/// Something that turns: where it is and how fast, eased towards a target speed.
#[derive(Clone, Copy, Default)]
pub struct Spin {
    pub angle: f32,
    pub omega: f32,
    last: Option<Instant>,
}

impl Spin {
    /// Move on to `now`, heading for `target` rad/s at `accel` rad/s².
    pub fn step(&mut self, now: Instant, target: f32, accel: f32) {
        let dt = self.last.map_or(0.0, |l| now.saturating_duration_since(l).as_secs_f32()).min(0.1);
        self.last = Some(now);
        let dv = accel * dt;
        self.omega = if self.omega < target { (self.omega + dv).min(target) } else { (self.omega - dv).max(target) };
        self.angle = (self.angle + self.omega * dt) % std::f32::consts::TAU;
    }
}

// ---------------------------------------------------------------- LCD type

/// The classic 5x7 dot-matrix set, ASCII 32..=126: five columns a character, bit 0 at the top.
#[rustfmt::skip]
pub const FONT5X7: [u8; 95 * 5] = [
    0x00,0x00,0x00,0x00,0x00, 0x00,0x00,0x5F,0x00,0x00, 0x00,0x07,0x00,0x07,0x00, 0x14,0x7F,0x14,0x7F,0x14,
    0x24,0x2A,0x7F,0x2A,0x12, 0x23,0x13,0x08,0x64,0x62, 0x36,0x49,0x55,0x22,0x50, 0x00,0x05,0x03,0x00,0x00,
    0x00,0x1C,0x22,0x41,0x00, 0x00,0x41,0x22,0x1C,0x00, 0x08,0x2A,0x1C,0x2A,0x08, 0x08,0x08,0x3E,0x08,0x08,
    0x00,0x50,0x30,0x00,0x00, 0x08,0x08,0x08,0x08,0x08, 0x00,0x60,0x60,0x00,0x00, 0x20,0x10,0x08,0x04,0x02,
    0x3E,0x51,0x49,0x45,0x3E, 0x00,0x42,0x7F,0x40,0x00, 0x42,0x61,0x51,0x49,0x46, 0x21,0x41,0x45,0x4B,0x31,
    0x18,0x14,0x12,0x7F,0x10, 0x27,0x45,0x45,0x45,0x39, 0x3C,0x4A,0x49,0x49,0x30, 0x01,0x71,0x09,0x05,0x03,
    0x36,0x49,0x49,0x49,0x36, 0x06,0x49,0x49,0x29,0x1E, 0x00,0x36,0x36,0x00,0x00, 0x00,0x56,0x36,0x00,0x00,
    0x00,0x08,0x14,0x22,0x41, 0x14,0x14,0x14,0x14,0x14, 0x41,0x22,0x14,0x08,0x00, 0x02,0x01,0x51,0x09,0x06,
    0x32,0x49,0x79,0x41,0x3E, 0x7E,0x11,0x11,0x11,0x7E, 0x7F,0x49,0x49,0x49,0x36, 0x3E,0x41,0x41,0x41,0x22,
    0x7F,0x41,0x41,0x22,0x1C, 0x7F,0x49,0x49,0x49,0x41, 0x7F,0x09,0x09,0x01,0x01, 0x3E,0x41,0x41,0x51,0x32,
    0x7F,0x08,0x08,0x08,0x7F, 0x00,0x41,0x7F,0x41,0x00, 0x20,0x40,0x41,0x3F,0x01, 0x7F,0x08,0x14,0x22,0x41,
    0x7F,0x40,0x40,0x40,0x40, 0x7F,0x02,0x04,0x02,0x7F, 0x7F,0x04,0x08,0x10,0x7F, 0x3E,0x41,0x41,0x41,0x3E,
    0x7F,0x09,0x09,0x09,0x06, 0x3E,0x41,0x51,0x21,0x5E, 0x7F,0x09,0x19,0x29,0x46, 0x46,0x49,0x49,0x49,0x31,
    0x01,0x01,0x7F,0x01,0x01, 0x3F,0x40,0x40,0x40,0x3F, 0x1F,0x20,0x40,0x20,0x1F, 0x7F,0x20,0x18,0x20,0x7F,
    0x63,0x14,0x08,0x14,0x63, 0x03,0x04,0x78,0x04,0x03, 0x61,0x51,0x49,0x45,0x43, 0x00,0x00,0x7F,0x41,0x41,
    0x02,0x04,0x08,0x10,0x20, 0x41,0x41,0x7F,0x00,0x00, 0x04,0x02,0x01,0x02,0x04, 0x40,0x40,0x40,0x40,0x40,
    0x00,0x01,0x02,0x04,0x00, 0x20,0x54,0x54,0x54,0x78, 0x7F,0x48,0x44,0x44,0x38, 0x38,0x44,0x44,0x44,0x20,
    0x38,0x44,0x44,0x48,0x7F, 0x38,0x54,0x54,0x54,0x18, 0x08,0x7E,0x09,0x01,0x02, 0x08,0x14,0x54,0x54,0x3C,
    0x7F,0x08,0x04,0x04,0x78, 0x00,0x44,0x7D,0x40,0x00, 0x20,0x40,0x44,0x3D,0x00, 0x00,0x7F,0x10,0x28,0x44,
    0x00,0x41,0x7F,0x40,0x00, 0x7C,0x04,0x18,0x04,0x78, 0x7C,0x08,0x04,0x04,0x78, 0x38,0x44,0x44,0x44,0x38,
    0x7C,0x14,0x14,0x14,0x08, 0x08,0x14,0x14,0x18,0x7C, 0x7C,0x08,0x04,0x04,0x08, 0x48,0x54,0x54,0x54,0x20,
    0x04,0x3F,0x44,0x40,0x20, 0x3C,0x40,0x40,0x20,0x7C, 0x1C,0x20,0x40,0x20,0x1C, 0x3C,0x40,0x30,0x40,0x3C,
    0x44,0x28,0x10,0x28,0x44, 0x0C,0x50,0x50,0x50,0x3C, 0x44,0x64,0x54,0x4C,0x44, 0x00,0x08,0x36,0x41,0x00,
    0x00,0x00,0x7F,0x00,0x00, 0x00,0x41,0x36,0x08,0x00, 0x08,0x08,0x2A,0x1C,0x08,
];

/// Text an old LCD can show: accents folded away, anything else unknown as '?'.
pub fn ascii(s: &str) -> Vec<u8> {
    s.chars()
        .map(|ch| match ch {
            ' '..='~' => ch as u8,
            'à'..='å' => b'a',
            'À'..='Å' => b'A',
            'ç' => b'c',
            'Ç' => b'C',
            'è'..='ë' => b'e',
            'È'..='Ë' => b'E',
            'ì'..='ï' => b'i',
            'Ì'..='Ï' => b'I',
            'ñ' => b'n',
            'Ñ' => b'N',
            'ò'..='ö' | 'ø' => b'o',
            'Ò'..='Ö' | 'Ø' => b'O',
            'ù'..='ü' => b'u',
            'Ù'..='Ü' => b'U',
            'ý' | 'ÿ' => b'y',
            'ß' => b's',
            '‘' | '’' => b'\'',
            '“' | '”' => b'"',
            '–' | '—' => b'-',
            '…' => b'.',
            '·' | '•' => b'*',
            _ => b'?',
        })
        .collect()
}

/// A row of dot-matrix characters: `cells` of them from (x, y), dots `dot` px on a `pitch` px
/// grid. Unlit dots show faintly (`ghost`), as they do on a real panel.
#[allow(clippy::too_many_arguments)]
pub fn lcd_row(pm: &mut Pixmap, x: i32, y: i32, text: &[u8], cells: usize, pitch: i32, dot: i32, on: Rgb, ghost: Rgb) {
    let (pw, ph) = (pm.width() as i32, pm.height() as i32);
    let d = pm.data_mut();
    for cell in 0..cells {
        let ch = text.get(cell).copied().unwrap_or(b' ');
        let gi = if (32..127).contains(&ch) { (ch - 32) as usize * 5 } else { (b'?' - 32) as usize * 5 };
        for col in 0..5 {
            let bits = FONT5X7[gi + col];
            for row in 0..7 {
                let c = if (bits >> row) & 1 == 1 { on } else { ghost };
                let (px, py) = (x + (cell as i32 * 6 + col as i32) * pitch, y + row * pitch);
                for yy in py..py + dot {
                    if yy < 0 || yy >= ph {
                        continue;
                    }
                    for xx in px..px + dot {
                        if xx < 0 || xx >= pw {
                            continue;
                        }
                        let i = ((yy * pw + xx) * 4) as usize;
                        d[i] = c[0];
                        d[i + 1] = c[1];
                        d[i + 2] = c[2];
                        d[i + 3] = 255;
                    }
                }
            }
        }
    }
}

/// One seven-segment digit in (x, y, w, h), segments `t` thick. `None` shows only the ghost.
#[allow(clippy::too_many_arguments)]
pub fn seg7(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, t: f32, digit: Option<u8>, on: Rgb, ghost: Rgb) {
    const MASK: [u8; 10] = [0x3F, 0x06, 0x5B, 0x4F, 0x66, 0x6D, 0x7D, 0x07, 0x7F, 0x6F];
    let m = digit.map(|d| MASK[(d % 10) as usize]).unwrap_or(0);
    let hh = (h - 3.0 * t) / 2.0;
    let segs = [
        (x + t, y, w - 2.0 * t, t),                       // a
        (x + w - t, y + t, t, hh),                        // b
        (x + w - t, y + 2.0 * t + hh, t, hh),             // c
        (x + t, y + h - t, w - 2.0 * t, t),               // d
        (x, y + 2.0 * t + hh, t, hh),                     // e
        (x, y + t, t, hh),                                // f
        (x + t, y + t + hh, w - 2.0 * t, t),              // g
    ];
    for (i, (sx, sy, sw, sh)) in segs.iter().enumerate() {
        let c = if (m >> i) & 1 == 1 { on } else { ghost };
        rect(pm, sx.round(), sy.round(), sw.round().max(1.0), sh.round().max(1.0), c, 255);
    }
}

// ---------------------------------------------------------------- labels and small hardware

/// A strip of embossed label-maker tape, `h` px tall: capitals pressed up through glossy tape so
/// the plastic whitens. Its own pixmap, so it can be stuck on at a slight angle (`stick`).
pub fn dymo(f: &mut Fonts, text: &str, h: f32, tape: Rgb, maxw: f32) -> Option<Pixmap> {
    let face = FILE | 1;
    let pad = h * 0.42;
    let chars: Vec<char> = text.to_uppercase().chars().collect();
    if chars.is_empty() {
        return None;
    }
    let mut px = h * 0.54;
    let mut cell = px * 0.80;
    let room = maxw - 2.0 * pad;
    let k = (room / (chars.len() as f32 * cell)).min(1.0).max(0.74);
    px *= k;
    cell *= k;
    let n = chars.len().min((room / cell).floor().max(1.0) as usize);
    let w = (n as f32 * cell + 2.0 * pad).ceil();
    let mut s = Pixmap::new(w as u32 + 4, h as u32 + 4)?;
    vg(&mut s, 2.0, 2.0, w, h, 1.5, &[(0.0, tone(tape, 1.28), 255), (0.16, tone(tape, 1.08), 255), (0.5, tape, 255), (1.0, tone(tape, 0.7), 255)]);
    // the gloss of vinyl tape: a soft band of light near the top edge
    vg(&mut s, 2.0, 2.0 + h * 0.08, w, h * 0.22, 1.0, &[(0.0, [255, 255, 255], 0x38), (1.0, [255, 255, 255], 0x00)]);
    rect(&mut s, 2.0, 2.0 + h - 1.0, w, 1.0, [0, 0, 0], 0x48);
    let top = 2.0 + (h - px) / 2.0 - px * 0.06;
    for (i, ch) in chars.iter().take(n).enumerate() {
        let st = ch.to_string();
        let cw = tw(f, face, px, 0.0, &st);
        let x = 2.0 + pad + i as f32 * cell + (cell - cw) / 2.0;
        tx(f, &mut s, face, px, 0.0, &st, x + 1.0, top + 1.3, tone(tape, 0.42));
        tx(f, &mut s, face, px, 0.0, &st, x - 0.7, top - 0.7, mix(tape, [255, 255, 255], 0.55));
        tx(f, &mut s, face, px, 0.0, &st, x, top, [246, 246, 240]);
    }
    grain(&mut s, 0.0, 0.0, w + 4.0, h + 4.0, 0.03, 91);
    Some(s)
}

/// A printed label-maker strip: black type on white laminated tape.
pub fn ptouch(f: &mut Fonts, text: &str, h: f32, maxw: f32) -> Option<Pixmap> {
    let face = FILE | 14;
    let pad = h * 0.36;
    let mut px = h * 0.58;
    let need = tw(f, face, px, 0.2, text);
    if need > maxw - 2.0 * pad {
        px = (px * (maxw - 2.0 * pad) / need).max(h * 0.42);
    }
    let shown = ell(f, face, px, 0.2, text, maxw - 2.0 * pad);
    let w = (tw(f, face, px, 0.2, &shown) + 2.0 * pad).ceil();
    let mut s = Pixmap::new(w as u32 + 4, h as u32 + 4)?;
    vg(&mut s, 2.0, 2.0, w, h, 2.0, &[(0.0, [252, 252, 250], 255), (0.6, [240, 240, 236], 255), (1.0, [222, 222, 218], 255)]);
    stroke_rrect(&mut s, 2.5, 2.5, w - 1.0, h - 1.0, 1.5, [120, 120, 116], 0x60, 1.0);
    tx(f, &mut s, face, px, 0.2, &shown, 2.0 + pad, 2.0 + (h - px) / 2.0 - px * 0.07, [22, 22, 24]);
    // the laminate catching light
    vg(&mut s, 2.0, 2.0 + h * 0.1, w, h * 0.25, 1.0, &[(0.0, [255, 255, 255], 0x40), (1.0, [255, 255, 255], 0x00)]);
    Some(s)
}

/// Put a strip down with its centre at (cx, cy), turned `deg`, with the thin shadow of something
/// stuck on.
pub fn stick(pm: &mut Pixmap, s: &Pixmap, cx: f32, cy: f32, deg: f32) {
    let (w, h) = (s.width() as f32, s.height() as f32);
    let t = Transform::from_translate(-w / 2.0, -h / 2.0).post_rotate(deg).post_translate(cx, cy);
    if let Some(p) = rrect_path(2.0, 2.0, w - 4.0, h - 4.0, 2.0) {
        pm.fill_path(&p, &paint([0, 0, 0], 0x58), FillRule::Winding, t.post_translate(0.8, 1.8), None);
    }
    let q = PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
    pm.draw_pixmap(0, 0, s.as_ref(), &q, t, None);
}

/// A cross-head screw, sunk a little.
pub fn screw(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, deg: f32, metal: Rgb) {
    circle(pm, cx, cy + 0.7, r + 1.5, [0, 0, 0], 0x78);
    ball(pm, cx, cy, r, tone(metal, 1.6), metal, tone(metal, 0.45));
    let a = deg.to_radians();
    for k in 0..2 {
        let t = a + k as f32 * std::f32::consts::FRAC_PI_2;
        let (dx, dy) = (t.cos() * r * 0.62, t.sin() * r * 0.62);
        line(pm, &[(cx - dx, cy - dy), (cx + dx, cy + dy)], [16, 16, 18], 0xE0, (r * 0.3).max(1.2));
    }
    circle(pm, cx, cy, r * 0.2, [10, 10, 12], 255);
}

/// A small indicator lamp.
pub fn led(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, c: Rgb, on: bool) {
    circle(pm, cx, cy, r + 1.2, [8, 8, 10], 0xD0);
    if on {
        circle(pm, cx, cy, r * 3.4, c, 0x16);
        circle(pm, cx, cy, r * 2.2, c, 0x2C);
        ball(pm, cx, cy, r, [255, 255, 255], tone(c, 1.25), tone(c, 0.8));
    } else {
        ball(pm, cx, cy, r, tone(c, 0.7), tone(c, 0.3), tone(c, 0.14));
    }
}

/// Paint per pixel: `f(x, y)` (pixel centres) gives a colour and how much of it (0..1) to lay
/// over what's there.
pub fn shade_px(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, mut f: impl FnMut(f32, f32) -> Option<(Rgb, f32)>) {
    let (pw, ph) = (pm.width() as i32, pm.height() as i32);
    let (x0, y0) = ((x.floor() as i32).max(0), (y.floor() as i32).max(0));
    let (x1, y1) = (((x + w).ceil() as i32).min(pw), ((y + h).ceil() as i32).min(ph));
    let data = pm.data_mut();
    for yy in y0..y1 {
        for xx in x0..x1 {
            let Some((c, a)) = f(xx as f32 + 0.5, yy as f32 + 0.5) else { continue };
            let a = a.clamp(0.0, 1.0);
            if a <= 0.0 {
                continue;
            }
            let i = ((yy * pw + xx) * 4) as usize;
            let da = data[i + 3] as f32 / 255.0;
            for k in 0..3 {
                data[i + k] = (c[k] as f32 * a + data[i + k] as f32 * (1.0 - a)).min(255.0) as u8;
            }
            data[i + 3] = ((a + da * (1.0 - a)) * 255.0).min(255.0) as u8;
        }
    }
}

/// Lay light over what's there: `n(x, y)` is how far (0..1) to take each pixel towards white.
pub fn lighten(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, mut n: impl FnMut(f32, f32) -> f32) {
    shade_px(pm, x, y, w, h, |px, py| {
        let v = n(px, py);
        (v > 0.003).then_some(([255, 255, 255], v))
    });
}

/// A filled shape from points.
pub fn poly(pm: &mut Pixmap, pts: &[(f32, f32)], c: Rgb, a: u8) {
    if let Some(p) = polyline(pts) {
        fill(pm, &p, c, a);
    }
}

/// The marks on transport keys, solid like the real ones: play, pause, toggle (play and pause),
/// prev, next, stop, eject, rec.
pub fn glyph(pm: &mut Pixmap, kind: &str, cx: f32, cy: f32, s: f32, c: Rgb, a: u8) {
    let tri = |pm: &mut Pixmap, x: f32, dir: f32, k: f32| {
        poly(pm, &[(x - dir * s * 0.3 * k, cy - s * 0.5 * k), (x + dir * s * 0.42 * k, cy), (x - dir * s * 0.3 * k, cy + s * 0.5 * k)], c, a);
    };
    let bar = |pm: &mut Pixmap, x: f32, w: f32| rect(pm, (x - w / 2.0).round(), (cy - s * 0.5).round(), w.round().max(1.0), s.round(), c, a);
    match kind {
        "play" => tri(pm, cx, 1.0, 1.1),
        "pause" => {
            bar(pm, cx - s * 0.24, s * 0.26);
            bar(pm, cx + s * 0.24, s * 0.26);
        }
        "toggle" => {
            tri(pm, cx - s * 0.5, 1.0, 1.0);
            bar(pm, cx + s * 0.3, s * 0.2);
            bar(pm, cx + s * 0.66, s * 0.2);
        }
        "prev" => {
            bar(pm, cx - s * 0.74, s * 0.16);
            tri(pm, cx - s * 0.24, -1.0, 1.0);
            tri(pm, cx + s * 0.44, -1.0, 1.0);
        }
        "next" => {
            tri(pm, cx - s * 0.44, 1.0, 1.0);
            tri(pm, cx + s * 0.24, 1.0, 1.0);
            bar(pm, cx + s * 0.74, s * 0.16);
        }
        "stop" => rect(pm, (cx - s * 0.45).round(), (cy - s * 0.45).round(), (s * 0.9).round(), (s * 0.9).round(), c, a),
        "eject" => {
            poly(pm, &[(cx - s * 0.5, cy + s * 0.12), (cx, cy - s * 0.5), (cx + s * 0.5, cy + s * 0.12)], c, a);
            rect(pm, (cx - s * 0.5).round(), (cy + s * 0.28).round(), s.round(), (s * 0.2).round().max(2.0), c, a);
        }
        "rec" => circle(pm, cx, cy, s * 0.42, c, a),
        _ => {}
    }
}
