//! Text: embedded faces (DejaVu, plus Archivo in two condensed widths for themes), rasterised
//! lazily per (face, char, size) with ab_glyph and cached as coverage masks. Only glyphs
//! actually drawn are ever parsed.

use std::collections::HashMap;

use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};
use tiny_skia::Pixmap;

use crate::theme::Rgb;

pub const SANS: usize = 0;
pub const BOLD: usize = 1;
pub const MONO: usize = 2;
/// Archivo ExtraBold at 62% width: tall, condensed display type (SIL Open Font License).
pub const CONDENSED: usize = 3;
/// Archivo ExtraBold at 75% width.
pub const NARROW: usize = 4;

static SANS_TTF: &[u8] = include_bytes!("../fonts/DejaVuSans.ttf");
static BOLD_TTF: &[u8] = include_bytes!("../fonts/DejaVuSans-Bold.ttf");
static MONO_TTF: &[u8] = include_bytes!("../fonts/DejaVuSansMono.ttf");
static CONDENSED_TTF: &[u8] = include_bytes!("../fonts/Archivo-ExtraCondensed-ExtraBold.ttf");
static NARROW_TTF: &[u8] = include_bytes!("../fonts/Archivo-Condensed-ExtraBold.ttf");

struct Glyph {
    off: (i32, i32),
    w: u32,
    h: u32,
    cov: Vec<u8>,
}

pub struct Fonts {
    faces: Vec<FontVec>,
    glyphs: HashMap<(usize, char, u32), Option<Glyph>>,
    advances: HashMap<(usize, char, u32), f32>,
}

/// Clip rectangle in pixels: x0, y0, x1, y1 (exclusive).
pub type Clip = (i32, i32, i32, i32);

impl Default for Fonts {
    fn default() -> Self {
        Self::new()
    }
}

impl Fonts {
    pub fn new() -> Self {
        let faces = [SANS_TTF, BOLD_TTF, MONO_TTF, CONDENSED_TTF, NARROW_TTF]
            .iter()
            .map(|b| FontVec::try_from_vec(b.to_vec()).expect("embedded font"))
            .collect();
        Fonts { faces, glyphs: HashMap::new(), advances: HashMap::new() }
    }

    fn advance(&mut self, f: usize, c: char, px: u32) -> f32 {
        let face = &self.faces[f];
        *self
            .advances
            .entry((f, c, px))
            .or_insert_with(|| face.as_scaled(PxScale::from(px as f32)).h_advance(face.glyph_id(c)))
    }

    fn kern(&self, f: usize, a: char, b: char, px: u32) -> f32 {
        let face = &self.faces[f];
        face.as_scaled(PxScale::from(px as f32)).kern(face.glyph_id(a), face.glyph_id(b))
    }

    fn glyph(&mut self, f: usize, c: char, px: u32) -> Option<&Glyph> {
        let face = &self.faces[f];
        self.glyphs
            .entry((f, c, px))
            .or_insert_with(|| {
                let g = face.glyph_id(c).with_scale_and_position(PxScale::from(px as f32), point(0.0, 0.0));
                let og = face.outline_glyph(g)?;
                let b = og.px_bounds();
                let (w, h) = (b.width() as u32, b.height() as u32);
                let mut cov = vec![0u8; (w * h) as usize];
                og.draw(|x, y, c| {
                    let i = (y * w + x) as usize;
                    if i < cov.len() {
                        cov[i] = (c.clamp(0.0, 1.0) * 255.0) as u8;
                    }
                });
                Some(Glyph { off: (b.min.x as i32, b.min.y as i32), w, h, cov })
            })
            .as_ref()
    }

    pub fn width(&mut self, f: usize, px: f32, s: &str) -> f32 {
        let size = px.round().max(1.0) as u32;
        let mut w = 0.0;
        let mut prev: Option<char> = None;
        for c in s.chars() {
            if let Some(p) = prev {
                w += self.kern(f, p, c, size);
            }
            w += self.advance(f, c, size);
            prev = Some(c);
        }
        w
    }

    /// Draw `s` with its baseline at `baseline`. Returns the advance width.
    pub fn draw(&mut self, pm: &mut Pixmap, f: usize, px: f32, s: &str, x: f32, baseline: f32, rgb: Rgb) -> f32 {
        let clip = (0, 0, pm.width() as i32, pm.height() as i32);
        self.draw_ex(pm, f, px, s, x, baseline, rgb, 255, clip)
    }

    /// Draw with alpha and a clip rectangle.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_ex(
        &mut self, pm: &mut Pixmap, f: usize, px: f32, s: &str, x: f32, baseline: f32, rgb: Rgb, alpha: u8, clip: Clip,
    ) -> f32 {
        let size = px.round().max(1.0) as u32;
        let pw = pm.width() as i32;
        let (cx0, cy0) = (clip.0.max(0), clip.1.max(0));
        let (cx1, cy1) = (clip.2.min(pw), clip.3.min(pm.height() as i32));
        let alpha = alpha as u32;
        let by = baseline.round() as i32;
        let mut pen = x;
        let mut prev: Option<char> = None;
        for c in s.chars() {
            if let Some(p) = prev {
                pen += self.kern(f, p, c, size);
            }
            let adv = self.advance(f, c, size);
            let gx = pen.round() as i32;
            if gx > cx1 {
                break;
            }
            if let Some(g) = self.glyph(f, c, size) {
                let data = pm.data_mut();
                for row in 0..g.h as i32 {
                    let yy = by + g.off.1 + row;
                    if yy < cy0 || yy >= cy1 {
                        continue;
                    }
                    for col in 0..g.w as i32 {
                        let xx = gx + g.off.0 + col;
                        if xx < cx0 || xx >= cx1 {
                            continue;
                        }
                        let a = g.cov[(row * g.w as i32 + col) as usize] as u32 * alpha / 255;
                        if a == 0 {
                            continue;
                        }
                        let i = ((yy * pw + xx) * 4) as usize;
                        let ia = 255 - a;
                        for k in 0..3 {
                            data[i + k] = ((rgb[k] as u32 * a + data[i + k] as u32 * ia) / 255) as u8;
                        }
                        data[i + 3] = 255;
                    }
                }
            }
            pen += adv;
            prev = Some(c);
        }
        pen - x
    }

    pub fn centered(&mut self, pm: &mut Pixmap, f: usize, px: f32, s: &str, cx: f32, baseline: f32, rgb: Rgb) {
        let w = self.width(f, px, s);
        self.draw(pm, f, px, s, cx - w / 2.0, baseline, rgb);
    }

    pub fn right(&mut self, pm: &mut Pixmap, f: usize, px: f32, s: &str, rx: f32, baseline: f32, rgb: Rgb) {
        let w = self.width(f, px, s);
        self.draw(pm, f, px, s, rx - w, baseline, rgb);
    }

    /// Truncate with an ellipsis to fit `maxw`.
    pub fn fit(&mut self, f: usize, px: f32, s: &str, maxw: f32) -> String {
        if self.width(f, px, s) <= maxw {
            return s.to_string();
        }
        let mut chars: Vec<char> = s.chars().collect();
        while !chars.is_empty() {
            chars.pop();
            let t: String = chars.iter().collect::<String>() + "…";
            if self.width(f, px, &t) <= maxw {
                return t;
            }
        }
        "…".into()
    }

    /// Largest size <= `px` (down to `min`) at which `s` fits `maxw`.
    pub fn shrink_to_fit(&mut self, f: usize, px: f32, min: f32, s: &str, maxw: f32) -> f32 {
        let mut size = px;
        while size > min && self.width(f, size, s) > maxw {
            size -= 2.0;
        }
        size.max(min)
    }

    /// Word-wrap to `maxw` pixels; very long words are broken.
    pub fn wrap(&mut self, f: usize, px: f32, s: &str, maxw: f32) -> Vec<String> {
        let mut out = Vec::new();
        for para in s.split('\n') {
            let mut line = String::new();
            for word in para.split(' ') {
                let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                if self.width(f, px, &candidate) <= maxw {
                    line = candidate;
                    continue;
                }
                if !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                }
                let mut rest = word.to_string();
                while self.width(f, px, &rest) > maxw && rest.chars().count() > 1 {
                    let mut head = String::new();
                    for c in rest.chars() {
                        if self.width(f, px, &format!("{head}{c}")) > maxw {
                            break;
                        }
                        head.push(c);
                    }
                    if head.is_empty() {
                        break;
                    }
                    rest = rest.chars().skip(head.chars().count()).collect();
                    out.push(head);
                }
                line = rest;
            }
            out.push(line);
        }
        out
    }
}
