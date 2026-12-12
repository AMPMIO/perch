//! Text: embedded faces, rasterised lazily per (face, char, size, subpixel offset) with ab_glyph
//! and cached as coverage masks. Only glyphs actually drawn are ever parsed.
//!
//! Drawing code asks for a *logical* face (`SANS`, `SEMI`, `STRONG`, `BOLD`, `MONO`, the display
//! widths, `MINCHO`); the theme's type family decides which file that is (`Fonts::set_family`).
//! A glyph the chosen face lacks falls back to DejaVu, then to the Japanese face. All fonts are
//! SIL OFL or the DejaVu licence; see fonts/LICENSE-*.
//!
//! Sizes: by default `px` is ab_glyph's scale (the line height), which is how the older screens
//! were tuned. OR a face with `EXACT` and `px` means what it does in CSS and in the Pen designs:
//! the em size, with no per-family fudge. The design-faithful screens use `EXACT` throughout.

use std::collections::HashMap;

use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use tiny_skia::Pixmap;

use crate::theme::Rgb;

/// Medium (500).
pub const SANS: usize = 0;
/// The family's heaviest cut: ExtraBold (800) where it has one, else Bold.
pub const BOLD: usize = 1;
pub const MONO: usize = 2;
/// Tall, condensed display type (Archivo ExtraBold at 62% width).
pub const CONDENSED: usize = 3;
/// Archivo ExtraBold at 75% width (or Archivo Narrow Bold in the archivo family).
pub const NARROW: usize = 4;
/// Shippori Mincho B1 ExtraBold, cut to the Japanese that Second Impact draws (fonts/jp-chars.txt).
pub const MINCHO: usize = 5;
/// SemiBold (600).
pub const SEMI: usize = 6;
/// Bold (700).
pub const STRONG: usize = 7;
const LOGICAL: usize = 8;
/// OR into a face: `px` is the em size (CSS / Pen), not ab_glyph's line-height scale.
pub const EXACT: usize = 0x100;
/// OR into a file number: that file whatever the family (always `EXACT`). For screens drawn in one
/// fixed face, like Second Impact's Oswald.
pub const FILE: usize = 0x200;
/// Oswald Medium (500), SemiBold (600) and Bold (700), whatever the family.
pub const OSWALD_500: usize = FILE | 22;
pub const OSWALD_600: usize = FILE | 16;
pub const OSWALD_700: usize = FILE | 23;

static FILES: [&[u8]; 24] = [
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
    include_bytes!("../fonts/Manrope-SemiBold.ttf"),
    include_bytes!("../fonts/Manrope-Bold.ttf"),
    include_bytes!("../fonts/Archivo-SemiBold.ttf"),
    include_bytes!("../fonts/Figtree-SemiBold.ttf"),
    include_bytes!("../fonts/Figtree-Bold.ttf"),
    include_bytes!("../fonts/Oswald-Medium.ttf"),
    include_bytes!("../fonts/Oswald-Bold.ttf"),
];
const DJV_SANS: usize = 0;
const DJV_BOLD: usize = 1;
const DJV_MONO: usize = 2;
const JP: usize = 5;

/// The files a type family uses for each logical face, with a size factor so families with a
/// small x-height (VT323) read at the sizes the older screens ask for. `EXACT` ignores it.
fn family(name: &str) -> [(usize, f32); LOGICAL] {
    let mut m = [(0, 1.0), (1, 1.0), (2, 1.0), (3, 1.0), (4, 1.0), (5, 1.0), (1, 1.0), (1, 1.0)];
    match name {
        "manrope" => {
            m[SANS] = (6, 1.0);
            m[SEMI] = (17, 1.0);
            m[STRONG] = (18, 1.0);
            m[BOLD] = (7, 1.0);
        }
        "archivo" => {
            m[SANS] = (8, 1.0);
            m[SEMI] = (19, 1.0);
            m[STRONG] = (9, 1.0);
            m[BOLD] = (9, 1.0);
            m[NARROW] = (10, 1.08);
        }
        "figtree" => {
            m[SANS] = (11, 1.02);
            m[SEMI] = (20, 1.02);
            m[STRONG] = (21, 1.02);
            m[BOLD] = (12, 1.02);
        }
        "inter" => {
            m[SANS] = (13, 1.0);
            m[SEMI] = (14, 1.0);
            m[STRONG] = (14, 1.0);
            m[BOLD] = (14, 1.0);
        }
        "vt323" => {
            for f in [SANS, SEMI, STRONG, BOLD, MONO] {
                m[f] = (15, 1.34);
            }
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

/// Glyph sizes are cached in quarter pixels; x positions in quarter pixels too.
const Q: f32 = 4.0;

pub struct Fonts {
    faces: Vec<FontRef<'static>>,
    /// em size / ab_glyph scale, per file: what `EXACT` multiplies by
    em: Vec<f32>,
    map: [(usize, f32); LOGICAL],
    fam: String,
    glyphs: HashMap<(usize, char, u32, u8), Option<Glyph>>,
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
        let faces: Vec<FontRef<'static>> = FILES.iter().map(|b| FontRef::try_from_slice(b).expect("embedded font")).collect();
        let em = faces.iter().map(|f| f.height_unscaled() / f.units_per_em().unwrap_or(1000.0)).collect();
        Fonts { faces, em, map: family(""), fam: String::new(), glyphs: HashMap::new(), advances: HashMap::new() }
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

    /// The file and size (quarter pixels of ab_glyph scale) that draw `c` for face `f` at `px`.
    fn pick(&self, f: usize, c: char, px: f32) -> (usize, u32) {
        let exact = f & (EXACT | FILE) != 0;
        let (p, scale) = if f & FILE != 0 { ((f & 0xff).min(FILES.len() - 1), 1.0) } else { self.map[(f & 0xff).min(LOGICAL - 1)] };
        let size = |p: usize, k: f32| {
            let k = if exact { self.em[p] } else { k };
            (px * k * Q).round().max(Q) as u32
        };
        if self.has(p, c) {
            return (p, size(p, scale));
        }
        let fb = match if f & FILE != 0 { BOLD } else { f & 0xff } {
            MONO => DJV_MONO,
            SANS => DJV_SANS,
            _ => DJV_BOLD,
        };
        if self.has(fb, c) {
            return (fb, size(fb, 1.0));
        }
        if self.has(JP, c) {
            return (JP, size(JP, 1.0));
        }
        (p, size(p, scale))
    }

    fn advance(&mut self, p: usize, c: char, q: u32) -> f32 {
        let face = &self.faces[p];
        *self
            .advances
            .entry((p, c, q))
            .or_insert_with(|| face.as_scaled(PxScale::from(q as f32 / Q)).h_advance(face.glyph_id(c)))
    }

    fn kern(&self, p: usize, a: char, b: char, q: u32) -> f32 {
        let face = &self.faces[p];
        face.as_scaled(PxScale::from(q as f32 / Q)).kern(face.glyph_id(a), face.glyph_id(b))
    }

    fn glyph(&mut self, p: usize, c: char, q: u32, sub: u8) -> Option<&Glyph> {
        let face = &self.faces[p];
        self.glyphs
            .entry((p, c, q, sub))
            .or_insert_with(|| {
                let pos = point(sub as f32 / Q, 0.0);
                let g = face.glyph_id(c).with_scale_and_position(PxScale::from(q as f32 / Q), pos);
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

    /// The face's ascender at `px`: the distance from the top of a line box to the baseline.
    /// With `EXACT` this is where Pen and CSS put the baseline of a text box at `top`.
    pub fn ascent(&self, f: usize, px: f32) -> f32 {
        let (p, q) = self.pick(f, 'A', px);
        self.faces[p].as_scaled(PxScale::from(q as f32 / Q)).ascent()
    }

    /// The natural line height (ascender + descender) at `px`.
    pub fn line_height(&self, f: usize, px: f32) -> f32 {
        let (p, q) = self.pick(f, 'A', px);
        let s = self.faces[p].as_scaled(PxScale::from(q as f32 / Q));
        s.ascent() - s.descent()
    }

    /// Baseline of line `i` in a text box whose top is `top`, with `lh` (a multiple of the em, as
    /// in Pen's lineHeight) or the natural line height when `lh` is 0. Half-leading, as CSS.
    pub fn baseline(&self, f: usize, px: f32, top: f32, lh: f32, i: usize) -> f32 {
        let nat = self.line_height(f, px);
        let line = if lh > 0.0 { lh * px } else { nat };
        top + (line - nat) / 2.0 + self.ascent(f, px) + line * i as f32
    }

    pub fn width(&mut self, f: usize, px: f32, s: &str) -> f32 {
        self.width_t(f, px, s, 0.0)
    }

    /// Width with `track` pixels of letter spacing after every character (as Pen measures it).
    pub fn width_t(&mut self, f: usize, px: f32, s: &str, track: f32) -> f32 {
        let mut w = 0.0;
        let mut prev: Option<(char, usize, u32)> = None;
        for c in s.chars() {
            let (p, size) = self.pick(f, c, px);
            if let Some((pc, pp, ps)) = prev {
                if pp == p && ps == size {
                    w += self.kern(p, pc, c, size);
                }
            }
            w += self.advance(p, c, size) + track;
            prev = Some((c, p, size));
        }
        w
    }

    /// Draw `s` with its baseline at `baseline`. Returns the advance width.
    pub fn draw(&mut self, pm: &mut Pixmap, f: usize, px: f32, s: &str, x: f32, baseline: f32, rgb: Rgb) -> f32 {
        let clip = (0, 0, pm.width() as i32, pm.height() as i32);
        self.draw_full(pm, f, px, s, x, baseline, rgb, 255, clip, 0.0)
    }

    /// Draw with letter spacing.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_t(&mut self, pm: &mut Pixmap, f: usize, px: f32, s: &str, x: f32, baseline: f32, rgb: Rgb, track: f32) -> f32 {
        let clip = (0, 0, pm.width() as i32, pm.height() as i32);
        self.draw_full(pm, f, px, s, x, baseline, rgb, 255, clip, track)
    }

    /// Draw with alpha and a clip rectangle.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_ex(
        &mut self, pm: &mut Pixmap, f: usize, px: f32, s: &str, x: f32, baseline: f32, rgb: Rgb, alpha: u8, clip: Clip,
    ) -> f32 {
        self.draw_full(pm, f, px, s, x, baseline, rgb, alpha, clip, 0.0)
    }

    /// Everything: alpha, a clip rectangle and letter spacing. Glyphs sit on quarter pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_full(
        &mut self, pm: &mut Pixmap, f: usize, px: f32, s: &str, x: f32, baseline: f32, rgb: Rgb, alpha: u8, clip: Clip,
        track: f32,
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
            let qx = (pen * Q).round();
            let gx = (qx / Q).floor() as i32;
            let sub = (qx - gx as f32 * Q) as u8;
            if gx > cx1 {
                break;
            }
            if let Some(g) = self.glyph(p, c, size, sub) {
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
            pen += adv + track;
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
