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
        }
    }
}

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
    }

    /// Colour for a semantic tone; `fallback` when the tone is empty/unknown.
    pub fn tone_or(&self, tone: &str, fallback: Rgb) -> Rgb {
        match tone {
            "ok" | "good" => self.ok,
            "warn" | "warning" => self.warn,
            "err" | "error" | "bad" => self.err,
            "accent" => self.accent,
            "dim" => self.dim,
            _ => fallback,
        }
    }
}
