//! Lucide icons (https://lucide.dev, ISC licence), the set the Pen designs use. The outlines come
//! from the Lucide icon font via scripts/icons.py, so the device draws exactly what the design
//! shows: Retro is a record (`disc-3`), Library is leaning books (`library-big`).

use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};

use crate::icons_data::ICONS;
use crate::theme::Rgb;

fn data(name: &str) -> Option<&'static [i16]> {
    ICONS.iter().find(|(n, _)| *n == name).map(|(_, d)| *d)
}

/// Whether `name` is available.
pub fn has(name: &str) -> bool {
    data(name).is_some()
}

/// Draw icon `name` filling the `size` x `size` box whose top-left is (x, y), as Pen places an
/// icon node of that size.
pub fn draw(pm: &mut Pixmap, name: &str, x: f32, y: f32, size: f32, c: Rgb, alpha: u8) {
    let Some(d) = data(name) else { return };
    let s = size / 1000.0;
    let px = |v: i16| x + v as f32 * s;
    let py = |v: i16| y + (1000.0 - v as f32) * s;
    let mut pb = PathBuilder::new();
    let mut i = 0;
    while i < d.len() {
        match d[i] {
            0 => {
                pb.move_to(px(d[i + 1]), py(d[i + 2]));
                i += 3;
            }
            1 => {
                pb.line_to(px(d[i + 1]), py(d[i + 2]));
                i += 3;
            }
            2 => {
                pb.quad_to(px(d[i + 1]), py(d[i + 2]), px(d[i + 3]), py(d[i + 4]));
                i += 5;
            }
            _ => {
                pb.close();
                i += 1;
            }
        }
    }
    let Some(path) = pb.finish() else { return };
    let mut p = Paint::default();
    p.set_color_rgba8(c[0], c[1], c[2], alpha);
    p.anti_alias = true;
    pm.fill_path(&path, &p, FillRule::Winding, Transform::identity(), None);
}

/// Draw centred on (cx, cy).
pub fn centered(pm: &mut Pixmap, name: &str, cx: f32, cy: f32, size: f32, c: Rgb, alpha: u8) {
    draw(pm, name, cx - size / 2.0, cy - size / 2.0, size, c, alpha);
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_design_icons_are_there() {
        for n in ["play", "pause", "skip-back", "skip-forward", "shuffle", "repeat", "repeat-1", "library-big", "disc-3", "music-2"] {
            assert!(super::has(n), "{n}");
        }
    }
}
