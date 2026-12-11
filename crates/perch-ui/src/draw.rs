//! Shape helpers over tiny-skia.

use tiny_skia::{
    FillRule, FilterQuality, LineCap, Paint, Path, PathBuilder, Pattern, Pixmap, Rect, Shader, SpreadMode, Stroke,
    Transform,
};

use crate::theme::Rgb;

pub fn paint(c: Rgb, a: u8) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c[0], c[1], c[2], a);
    p.anti_alias = true;
    p
}

pub fn fill(pm: &mut Pixmap, path: &Path, c: Rgb, a: u8) {
    pm.fill_path(path, &paint(c, a), FillRule::Winding, Transform::identity(), None);
}

pub fn stroke(pm: &mut Pixmap, path: &Path, c: Rgb, a: u8, width: f32, round: bool) {
    let s = Stroke { width, line_cap: if round { LineCap::Round } else { LineCap::Butt }, ..Stroke::default() };
    pm.stroke_path(path, &paint(c, a), &s, Transform::identity(), None);
}

/// A dashed stroke (segmented gauges): one call instead of one path per segment.
pub fn stroke_dashed(pm: &mut Pixmap, path: &Path, c: Rgb, a: u8, width: f32, dash: f32, gap: f32) {
    let s = Stroke { width, dash: tiny_skia::StrokeDash::new(vec![dash, gap], 0.0), ..Stroke::default() };
    pm.stroke_path(path, &paint(c, a), &s, Transform::identity(), None);
}

pub fn rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, c: Rgb, a: u8) {
    if let Some(r) = Rect::from_xywh(x, y, w.max(0.0), h.max(0.0)) {
        let mut p = paint(c, a);
        p.anti_alias = false;
        pm.fill_rect(r, &p, Transform::identity(), None);
    }
}

pub fn rrect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    // cubic approximation of a quarter circle
    let k = r * 0.5523;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

pub fn fill_rrect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb, a: u8) {
    if let Some(p) = rrect_path(x, y, w, h, r) {
        fill(pm, &p, c, a);
    }
}

pub fn stroke_rrect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb, a: u8, width: f32) {
    if let Some(p) = rrect_path(x, y, w, h, r) {
        stroke(pm, &p, c, a, width, false);
    }
}

pub fn circle(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, c: Rgb, a: u8) {
    if let Some(p) = PathBuilder::from_circle(cx, cy, r.max(0.1)) {
        fill(pm, &p, c, a);
    }
}

/// Polyline arc. Angles in degrees, 0 = 3 o'clock, clockwise (screen coordinates).
pub fn arc_path(cx: f32, cy: f32, r: f32, start: f32, sweep: f32) -> Option<Path> {
    if sweep.abs() < 0.01 {
        return None;
    }
    let steps = ((sweep.abs() / 4.0).ceil() as usize).max(2);
    let mut pb = PathBuilder::new();
    for i in 0..=steps {
        let a = (start + sweep * i as f32 / steps as f32).to_radians();
        let (px, py) = (cx + r * a.cos(), cy + r * a.sin());
        if i == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }
    pb.finish()
}

pub fn polyline(points: &[(f32, f32)]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    for (i, (x, y)) in points.iter().enumerate() {
        if i == 0 {
            pb.move_to(*x, *y);
        } else {
            pb.line_to(*x, *y);
        }
    }
    pb.finish()
}

/// Draw `src` scaled to cover the rounded rect (x, y, w, h).
pub fn image_rrect(pm: &mut Pixmap, src: &Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, opacity: f32) {
    let Some(path) = rrect_path(x, y, w, h, r) else { return };
    let (sw, sh) = (src.width() as f32, src.height() as f32);
    let scale = (w / sw).max(h / sh);
    let (dw, dh) = (sw * scale, sh * scale);
    let tx = x + (w - dw) / 2.0;
    let ty = y + (h - dh) / 2.0;
    let shader: Shader = Pattern::new(
        src.as_ref(),
        SpreadMode::Pad,
        FilterQuality::Bilinear,
        opacity.clamp(0.0, 1.0),
        Transform::from_scale(scale, scale).post_translate(tx, ty),
    );
    let p = Paint { shader, anti_alias: true, ..Paint::default() };
    pm.fill_path(&path, &p, FillRule::Winding, Transform::identity(), None);
}

/// Cheap soft glow: stacked translucent rounded rects.
pub fn glow(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb, strength: f32) {
    for i in (1..=6).rev() {
        let g = i as f32 * 5.0;
        let a = (strength * 22.0 / i as f32).clamp(0.0, 255.0) as u8;
        fill_rrect(pm, x - g, y - g, w + 2.0 * g, h + 2.0 * g, r + g, c, a);
    }
}
