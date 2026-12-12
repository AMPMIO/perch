//! Theme tokens: colours, corner radius, and the style choices a theme makes (panels,
//! background layer, gauges, alerts, display font, codes). Hubs and modules can override any
//! subset via a `theme` message; one that names a theme starts from the defaults.

pub type Rgb = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Card,
    Frame,
    Flat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deco {
    None,
    Scanlines,
    Grid,
    Hex,
    Dots,
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub bg: Rgb,
    pub surface: Rgb,
    pub raised: Rgb,
    pub line: Rgb,
    pub text: Rgb,
    pub dim: Rgb,
    pub faint: Rgb,
    pub accent: Rgb,
    pub ok: Rgb,
    pub warn: Rgb,
    pub err: Rgb,
    pub radius: f32,
    /// Hardware keep-out circle [cx, cy, r] (the Car Thing knob overlaps the top-right).
    pub keepout: [f32; 3],
    /// Active classic skin for the retro player ("" = built-in).
    pub skin: String,
    /// The theme's name, when one was picked by name.
    pub name: String,
    pub panel: Panel,
    pub deco: Deco,
    /// Gauges drawn as separate segments instead of a smooth ring.
    pub segments: bool,
    /// Agent questions arrive as a full-screen alarm.
    pub alarm: bool,
    /// Font for titles and big numbers (a `text` face index).
    pub display: usize,
    /// System codes on panel labels and ruler ticks on frames.
    pub codes: bool,
    /// Screen titles in capitals.
    pub caps: bool,
    /// How screens change: "slide" | "fade" | "wipe" | "glitch" | "none".
    pub motion: String,
    /// "" or "overhaul" (Second Impact; see `crate::overhaul`).
    pub mode: String,
    /// Type family ("manrope", "archivo", "figtree", "vt323", "inter"; "" = DejaVu).
    pub font: String,
    /// Layout family for the big screens ("object", "sleeve", "tiles", "radio", "swiss"; "" = classic).
    pub layout: String,
}

impl Default for Theme {
    fn default() -> Self {
        Theme {
            bg: [8, 9, 12],
            surface: [19, 21, 27],
            raised: [31, 34, 43],
            line: [38, 41, 52],
            text: [238, 238, 244],
            dim: [142, 147, 164],
            faint: [84, 88, 104],
            accent: [255, 168, 56],
            ok: [72, 222, 142],
            warn: [255, 202, 72],
            err: [238, 88, 88],
            radius: 16.0,
            keepout: KNOB,
            skin: String::new(),
            name: String::new(),
            panel: Panel::Card,
            deco: Deco::None,
            segments: false,
            alarm: false,
            display: crate::text::BOLD,
            codes: false,
            caps: false,
            motion: "slide".into(),
            mode: String::new(),
            font: String::new(),
            layout: String::new(),
        }
    }
}

/// Measured from photos taken straight on: the knob's edge covers up to ~60 px of the
/// right side between y = 20 and y = 280.
pub const KNOB: [f32; 3] = [912.0, 148.0, 176.0];

/// Clear space kept between content and the keep-out circle.
pub const KEEPOUT_GAP: f32 = 8.0;

pub fn parse_hex(s: &str) -> Option<Rgb> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

impl Theme {
    pub fn apply(&mut self, t: &perch_proto::Theme) {
        if let Some(name) = &t.name {
            // a named theme replaces the whole look; the hardware's keep-out stays
            *self = Theme { keepout: self.keepout, skin: self.skin.clone(), name: name.clone(), ..Theme::default() };
        }
        let set = |slot: &mut Rgb, v: &Option<String>| {
            if let Some(c) = v.as_deref().and_then(parse_hex) {
                *slot = c;
            }
        };
        set(&mut self.bg, &t.bg);
        set(&mut self.surface, &t.surface);
        set(&mut self.raised, &t.raised);
        set(&mut self.line, &t.line);
        set(&mut self.text, &t.text);
        set(&mut self.dim, &t.dim);
        set(&mut self.faint, &t.faint);
        set(&mut self.accent, &t.accent);
        set(&mut self.ok, &t.ok);
        set(&mut self.warn, &t.warn);
        set(&mut self.err, &t.err);
        if let Some(r) = t.radius {
            self.radius = r.clamp(0.0, 40.0);
        }
        if let Some(k) = t.keepout {
            self.keepout = k;
        }
        if let Some(s) = &t.skin {
            self.skin = s.clone();
        }
        if let Some(p) = &t.panel {
            self.panel = match p.as_str() {
                "frame" => Panel::Frame,
                "flat" => Panel::Flat,
                _ => Panel::Card,
            };
        }
        if let Some(d) = &t.deco {
            self.deco = match d.as_str() {
                "scanlines" => Deco::Scanlines,
                "grid" => Deco::Grid,
                "hex" => Deco::Hex,
                "dots" => Deco::Dots,
                _ => Deco::None,
            };
        }
        if let Some(g) = &t.gauge {
            self.segments = g == "segments";
        }
        if let Some(a) = &t.alert {
            self.alarm = a == "alarm";
        }
        if let Some(d) = &t.display {
            self.display = match d.as_str() {
                "condensed" => crate::text::CONDENSED,
                "narrow" => crate::text::NARROW,
                "mono" => crate::text::MONO,
                _ => crate::text::BOLD,
            };
        }
        if let Some(c) = t.codes {
            self.codes = c;
        }
        if let Some(c) = t.caps {
            self.caps = c;
        }
        if let Some(m) = &t.motion {
            self.motion = if ["slide", "fade", "wipe", "glitch", "none"].contains(&m.as_str()) { m.clone() } else { "slide".into() };
        }
        if let Some(m) = &t.mode {
            self.mode = if m == "overhaul" { m.clone() } else { String::new() };
        }
        if let Some(f) = &t.font {
            self.font = f.clone();
        }
        if let Some(l) = &t.layout {
            self.layout = l.clone();
        }
    }

    /// True when the background is light (paper-like themes): shadows and glows tone down.
    pub fn light(&self) -> bool {
        let [r, g, b] = self.bg;
        (r as u32 * 299 + g as u32 * 587 + b as u32 * 114) / 1000 > 140
    }

    /// Rightmost x that content spanning rows `y0..y1` may reach without going under the
    /// keep-out circle (includes `KEEPOUT_GAP`). `crate::W` when the band is clear.
    pub fn right_limit(&self, y0: f32, y1: f32) -> f32 {
        let [cx, cy, r] = self.keepout;
        let dy = if cy < y0 { y0 - cy } else if cy > y1 { cy - y1 } else { 0.0 };
        if r <= 0.0 || dy >= r {
            return crate::W as f32;
        }
        (cx - (r * r - dy * dy).sqrt() - KEEPOUT_GAP).min(crate::W as f32)
    }

    /// Colour for a semantic tone; `fallback` when the tone is empty/unknown.
    pub fn tone_or(&self, tone: &str, fallback: Rgb) -> Rgb {
        match tone {
            "ok" | "good" => self.ok,
            "warn" | "warning" => self.warn,
            "err" | "error" | "bad" => self.err,
            "accent" => self.accent,
            "dim" => self.dim,
            _ => parse_hex(tone).unwrap_or(fallback),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keepout_limits() {
        let t = Theme::default();
        // clear below the knob
        assert_eq!(t.right_limit(330.0, 460.0), crate::W as f32);
        // the knob's deepest point is level with its centre
        let deep = t.right_limit(140.0, 160.0);
        assert!(deep > 720.0 && deep < 740.0, "{deep}");
        // the header band is only clipped a little
        assert!(t.right_limit(10.0, 38.0) > 760.0);
    }

    #[test]
    fn menu_scrolls_to_keep_selection_visible() {
        use crate::render::menu_top;
        assert_eq!(menu_top(0, 0, 5, 20), 0);
        assert_eq!(menu_top(7, 0, 5, 20), 3);
        assert_eq!(menu_top(2, 3, 5, 20), 2);
        assert_eq!(menu_top(19, 0, 5, 20), 15);
    }
}

#[cfg(test)]
mod builtin_tests {
    use perch_proto::themes::{builtin, BUILTIN};

    #[test]
    fn every_builtin_is_complete_and_resets() {
        for b in BUILTIN {
            let t = (b.theme)();
            assert_eq!(t.name.as_deref(), Some(b.id));
            for c in [&t.bg, &t.surface, &t.raised, &t.line, &t.text, &t.dim, &t.faint, &t.accent, &t.ok, &t.warn, &t.err] {
                assert!(c.as_deref().and_then(super::parse_hex).is_some(), "{}: bad colour", b.id);
            }
            let mut th = super::Theme::default();
            th.apply(&builtin("secondimpact").unwrap());
            th.apply(&t);
            assert_eq!(th.name, b.id);
        }
        let mut th = super::Theme::default();
        th.apply(&builtin("secondimpact").unwrap());
        assert!(th.alarm && th.codes && th.display == crate::text::CONDENSED && th.mode == "overhaul");
        th.apply(&builtin("object").unwrap());
        assert!(!th.alarm && !th.codes && th.display == crate::text::BOLD && th.mode.is_empty());
        assert_eq!((th.font.as_str(), th.layout.as_str()), ("manrope", "object"));
    }
}
