//! Colour tokens. Hubs and modules can override any subset via a `theme` message.

pub type Rgb = [u8; 3];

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
