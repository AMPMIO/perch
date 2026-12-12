//! Text: embedded faces, rasterised lazily per (face, char, size) with ab_glyph and cached as
//! coverage masks. Only glyphs actually drawn are ever parsed.
//!
//! Drawing code asks for a *logical* face (`SANS`, `BOLD`, `MONO`, the display widths, `MINCHO`);
//! the theme's type family decides which file that is (`Fonts::set_family`). A glyph the chosen
//! face lacks falls back to DejaVu, then to the Japanese face. All fonts are SIL OFL or the DejaVu
//! licence; see fonts/LICENSE-*.

use std::collections::HashMap;

use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use tiny_skia::Pixmap;

use crate::theme::Rgb;

pub const SANS: usize = 0;
pub const BOLD: usize = 1;
pub const MONO: usize = 2;
/// Tall, condensed display type (Archivo ExtraBold at 62% width).
pub const CONDENSED: usize = 3;
/// Archivo ExtraBold at 75% width (or Archivo Narrow Bold in the archivo family).
pub const NARROW: usize = 4;
/// Shippori Mincho B1 ExtraBold, cut to the Japanese that Second Impact draws (fonts/jp-chars.txt).
pub const MINCHO: usize = 5;
const LOGICAL: usize = 6;

static FILES: [&[u8]; 17] = [
    include_bytes!("../fonts/DejaVuSans.ttf"),
    include_bytes!("../fonts/DejaVuSans-Bold.ttf"),
    include_bytes!("../fonts/DejaVuSansMono.ttf"),
    include_bytes!("../fonts/Archivo-ExtraCondensed-ExtraBold.ttf"),
    include_bytes!("../fonts/Archivo-Condensed-ExtraBold.ttf"),
    include_bytes!("../fonts/ShipporiMinchoB1-JP.ttf"),
    include_bytes!("../fonts/Manrope-Medium.ttf"),
    include_bytes!("../fonts/Manrope-ExtraBold.ttf"),
    include_bytes!("../fonts/Archivo-Medium.ttf"),
    include_bytes!("../fonts/Archivo-Bold.ttf"),
    include_bytes!("../fonts/ArchivoNarrow-Bold.ttf"),
    include_bytes!("../fonts/Figtree-Medium.ttf"),
    include_bytes!("../fonts/Figtree-ExtraBold.ttf"),
    include_bytes!("../fonts/InterTight-Medium.ttf"),
    include_bytes!("../fonts/InterTight-Bold.ttf"),
    include_bytes!("../fonts/VT323-Regular.ttf"),
    include_bytes!("../fonts/Oswald-SemiBold.ttf"),
];
const DJV_SANS: usize = 0;
const DJV_BOLD: usize = 1;
const DJV_MONO: usize = 2;
const JP: usize = 5;

/// The faces a type family uses for SANS, BOLD, MONO, CONDENSED, NARROW and MINCHO, with a size
/// factor so families with a small x-height (VT323) read at the sizes the screens ask for.
fn family(name: &str) -> [(usize, f32); LOGICAL] {
    let base = [(0, 1.0), (1, 1.0), (2, 1.0), (3, 1.0), (4, 1.0), (5, 1.0)];
    let mut m = base;
    match name {
        "manrope" => {
            m[SANS] = (6, 1.0);
            m[BOLD] = (7, 1.0);
        }
        "archivo" => {
            m[SANS] = (8, 1.0);
            m[BOLD] = (9, 1.0);
            m[NARROW] = (10, 1.08);
        }
        "figtree" => {
            m[SANS] = (11, 1.02);
            m[BOLD] = (12, 1.02);
        }
        "inter" => {
            m[SANS] = (13, 1.0);
            m[BOLD] = (14, 1.0);
        }
        "vt323" => {
            m[SANS] = (15, 1.34);
            m[BOLD] = (15, 1.34);
            m[MONO] = (15, 1.34);
        }
        "oswald" => {
            m[CONDENSED] = (16, 1.0);
        }
        _ => {}
    }
    m
}

struct Glyph {
    off: (i32, i32),
    w: u32,
    h: u32,
    cov: Vec<u8>,
}

pub struct Fonts {
    faces: Vec<FontRef<'static>>,
    map: [(usize, f32); LOGICAL],
    fam: String,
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
        let faces = FILES.iter().map(|b| FontRef::try_from_slice(b).expect("embedded font")).collect();
        Fonts { faces, map: family(""), fam: String::new(), glyphs: HashMap::new(), advances: HashMap::new() }
    }

    /// Switch the type family (cheap; cached glyphs are kept per file).
    pub fn set_family(&mut self, name: &str) {
        if self.fam != name {
            self.fam = name.to_string();
            self.map = family(name);
        }
    }

    fn has(&self, p: usize, c: char) -> bool {
        c.is_control() || self.faces[p].glyph_id(c).0 != 0
    }

    /// The file and pixel size that draw `c` for logical face `f` at `px`.
    fn pick(&self, f: usize, c: char, px: f32) -> (usize, u32) {
        let (p, scale) = self.map[f.min(LOGICAL - 1)];
        let size = |k: f32| (px * k).round().max(1.0) as u32;
        if self.has(p, c) {
            return (p, size(scale));
        }
        let fb = match f {
            MONO => DJV_MONO,
            SANS => DJV_SANS,
            _ => DJV_BOLD,
        };
        if self.has(fb, c) {
            return (fb, size(1.0));
        }
        if self.has(JP, c) {
            return (JP, size(1.0));
        }
        (p, size(scale))
    }

    fn advance(&mut self, p: usize, c: char, px: u32) -> f32 {
        let face = &self.faces[p];
        *self
            .advances
            .entry((p, c, px))
            .or_insert_with(|| face.as_scaled(PxScale::from(px as f32)).h_advance(face.glyph_id(c)))
    }

    fn kern(&self, p: usize, a: char, b: char, px: u32) -> f32 {
        let face = &self.faces[p];
        face.as_scaled(PxScale::from(px as f32)).kern(face.glyph_id(a), face.glyph_id(b))
    }

    fn glyph(&mut self, p: usize, c: char, px: u32) -> Option<&Glyph> {
        let face = &self.faces[p];
        self.glyphs
            .entry((p, c, px))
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
        let mut w = 0.0;
        let mut prev: Option<(char, usize, u32)> = None;
        for c in s.chars() {
            let (p, size) = self.pick(f, c, px);
            if let Some((pc, pp, ps)) = prev {
                if pp == p && ps == size {
                    w += self.kern(p, pc, c, size);
                }
            }
            w += self.advance(p, c, size);
            prev = Some((c, p, size));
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
        let pw = pm.width() as i32;
        let (cx0, cy0) = (clip.0.max(0), clip.1.max(0));
        let (cx1, cy1) = (clip.2.min(pw), clip.3.min(pm.height() as i32));
        let alpha = alpha as u32;
        let by = baseline.round() as i32;
        let mut pen = x;
        let mut prev: Option<(char, usize, u32)> = None;
        for c in s.chars() {
            let (p, size) = self.pick(f, c, px);
            if let Some((pc, pp, ps)) = prev {
                if pp == p && ps == size {
                    pen += self.kern(p, pc, c, size);
                }
            }
            let adv = self.advance(p, c, size);
            let gx = pen.round() as i32;
            if gx > cx1 {
                break;
            }
            if let Some(g) = self.glyph(p, c, size) {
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
            prev = Some((c, p, size));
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
