//! `nowplaying` with `"style": "retro"`: a chunky late-90s desktop-player look, drawn on an
//! integer "pixel" grid (no anti-aliasing): bevelled frame, LCD with 7-segment time, stepped
//! spectrum analyser, pixelated cover, marquee, sliders and blocky transport buttons.
//! Original artwork; the palette lives here so a future skin loader can replace it.

use std::time::Instant;

use perch_proto::Widget;
use tiny_skia::{Paint, Pixmap, Rect, Transform};

use crate::state::Ui;
use crate::text::{Fonts, BOLD, MONO};
use crate::theme::Rgb;

const FRAME: Rgb = [44, 48, 70];
const HI: Rgb = [112, 118, 156];
const LO: Rgb = [14, 15, 24];
const FACE: Rgb = [70, 75, 104];
const LCD: Rgb = [0, 0, 0];
const ON: Rgb = [0, 236, 52];
const OFF: Rgb = [0, 46, 10];
const AMBER: Rgb = [236, 196, 40];
const HOT: Rgb = [240, 74, 40];
const INK: Rgb = [210, 214, 232];

/// Pixel grid: every drawing call is in grid units of `u` screen pixels.
struct G<'a> {
    pm: &'a mut Pixmap,
    ox: f32,
    oy: f32,
    u: f32,
}

impl G<'_> {
    fn px(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb) {
        if let Some(r) = Rect::from_xywh(self.ox + x * self.u, self.oy + y * self.u, w * self.u, h * self.u) {
            let mut p = Paint::default();
            p.set_color_rgba8(c[0], c[1], c[2], 255);
            p.anti_alias = false;
            self.pm.fill_rect(r, &p, Transform::identity(), None);
        }
    }

    /// Bevelled box: raised (button/frame) or inset (LCD, groove).
    fn bevel(&mut self, x: f32, y: f32, w: f32, h: f32, face: Rgb, raised: bool) {
        let (a, b) = if raised { (HI, LO) } else { (LO, HI) };
        self.px(x, y, w, h, face);
        self.px(x, y, w, 1.0, a);
        self.px(x, y, 1.0, h, a);
        self.px(x, y + h - 1.0, w, 1.0, b);
        self.px(x + w - 1.0, y, 1.0, h, b);
    }

    /// Classic 7-segment digit, 11x20 units, 2-unit strokes.
    fn digit(&mut self, x: f32, y: f32, d: Option<u8>) {
        const SEGS: [u8; 10] = [0b0111111, 0b0000110, 0b1011011, 0b1001111, 0b1100110, 0b1101101, 0b1111101, 0b0000111, 0b1111111, 0b1101111];
        let on = d.map(|d| SEGS[d as usize % 10]).unwrap_or(0);
        let seg = |i: u8| if on & (1 << i) != 0 { ON } else { OFF };
        let (w, h, t) = (11.0, 20.0, 2.0);
        let half = (h - 3.0 * t) / 2.0;
        self.px(x + t, y, w - 2.0 * t, t, seg(0)); // a
        self.px(x + w - t, y + t, t, half, seg(1)); // b
        self.px(x + w - t, y + 2.0 * t + half, t, half, seg(2)); // c
        self.px(x + t, y + h - t, w - 2.0 * t, t, seg(3)); // d
        self.px(x, y + 2.0 * t + half, t, half, seg(4)); // e
        self.px(x, y + t, t, half, seg(5)); // f
        self.px(x + t, y + t + half, w - 2.0 * t, t, seg(6)); // g
    }

    /// Right-pointing stepped triangle `h` units tall.
    fn tri_right(&mut self, x: f32, y: f32, h: i32, c: Rgb) {
        for k in 0..h {
            let wdt = (k.min(h - 1 - k) + 1) as f32;
            self.px(x, y + k as f32, wdt, 1.0, c);
        }
    }

    fn tri_left(&mut self, x: f32, y: f32, h: i32, c: Rgb) {
        let span = ((h + 1) / 2) as f32;
        for k in 0..h {
            let wdt = (k.min(h - 1 - k) + 1) as f32;
            self.px(x + span - wdt, y + k as f32, wdt, 1.0, c);
        }
    }
}

fn fmt_time(s: f32) -> (Option<u8>, u8, u8, u8) {
    let s = s.max(0.0) as u32;
    let (m, sec) = ((s / 60).min(99), s % 60);
    (if m >= 10 { Some((m / 10) as u8) } else { None }, (m % 10) as u8, (sec / 10) as u8, (sec % 10) as u8)
}

pub fn draw(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let [x, y, wd, ht] = r;
    let u = (wd / 256.0).min(ht / 106.0).floor().max(1.0);
    let ox = (x + (wd - 256.0 * u) / 2.0).floor();
    let oy = (y + (ht - 104.0 * u) / 2.0).floor();
    let secs = now.saturating_duration_since(ui.started).as_secs_f32();
    let playing = w.playing == Some(true);
    let pos = ui.media_position(sid, w, now);
    let dur = w.max.unwrap_or(0.0);
    let level = w.level.unwrap_or(0.5).clamp(0.0, 1.0);

    // backdrop behind the window
    let mut p = Paint::default();
    p.set_color_rgba8(10, 10, 16, 255);
    if let Some(rr) = Rect::from_xywh(x, y, wd, ht) {
        pm.fill_rect(rr, &p, Transform::identity(), None);
    }

    let mut g = G { pm, ox, oy, u };
    // window + title bar
    g.bevel(0.0, 0.0, 256.0, 104.0, FRAME, true);
    for k in 0..8 {
        g.px(3.0, 3.0 + k as f32, 250.0, 1.0, if k % 2 == 0 { HI } else { LO });
    }
    g.px(96.0, 2.0, 64.0, 10.0, FRAME);

    // left LCD: state, time, spectrum
    g.bevel(4.0, 15.0, 92.0, 52.0, LCD, false);
    if playing {
        g.tri_right(8.0, 20.0, 7, ON);
    } else if w.text.is_empty() {
        g.px(8.0, 21.0, 5.0, 5.0, ON);
    } else {
        g.px(8.0, 20.0, 2.0, 7.0, ON);
        g.px(11.0, 20.0, 2.0, 7.0, ON);
    }
    let blink = !playing && (secs * 2.0) as i32 % 2 == 1 && !w.text.is_empty();
    let (m1, m2, s1, s2) = fmt_time(pos);
    if !blink {
        g.digit(20.0, 19.0, m1);
        g.digit(33.0, 19.0, Some(m2));
        g.px(46.0, 24.0, 2.0, 2.0, ON);
        g.px(46.0, 32.0, 2.0, 2.0, ON);
        g.digit(50.0, 19.0, Some(s1));
        g.digit(63.0, 19.0, Some(s2));
    }
    for i in 0..19 {
        let fi = i as f32;
        let e = if playing {
            let a = 0.5 + 0.5 * (secs * (4.0 + fi * 0.41) + fi * 1.7).sin();
            let b = 0.6 + 0.4 * (secs * 1.3 + fi * 0.9).sin();
            (a * b * (1.0 - fi / 40.0) * 18.0) as i32 + 1
        } else {
            1
        };
        for j in 0..e.min(18) {
            let c = if j >= 14 { HOT } else if j >= 10 { AMBER } else { ON };
            g.px(8.0 + fi * 4.5, 63.0 - j as f32, 3.0, 1.0, c);
        }
        if playing {
            g.px(8.0 + fi * 4.5, 63.0 - (e + 1).min(19) as f32, 3.0, 1.0, INK);
        }
    }

    // right LCD: marquee, readouts, pixel cover
    g.bevel(100.0, 15.0, 152.0, 52.0, LCD, false);
    let cover = (206.0, 19.0, 42.0, 42.0);
    if let Some(img) = ui.images.get(&w.image) {
        let n = 14;
        let cell = cover.2 / n as f32;
        let (iw, ih) = (img.pm.width() as usize, img.pm.height() as usize);
        let data = img.pm.data();
        for by in 0..n {
            for bx in 0..n {
                let sx = ((bx as f32 + 0.5) / n as f32 * iw as f32) as usize;
                let sy = ((by as f32 + 0.5) / n as f32 * ih as f32) as usize;
                let i = (sy.min(ih - 1) * iw + sx.min(iw - 1)) * 4;
                // quantise to a 3-bit-per-channel palette for that dithered-era look
                let q = |v: u8| ((v as u16 / 43) * 43 + 21).min(255) as u8;
                g.px(cover.0 + bx as f32 * cell, cover.1 + by as f32 * cell, cell, cell, [q(data[i]), q(data[i + 1]), q(data[i + 2])]);
            }
        }
    } else {
        g.px(cover.0, cover.1, cover.2, cover.3, OFF);
    }

    // done with the pixel grid for a moment: text needs the pixmap directly
    let pm = g.pm;
    let lx = ox + 104.0 * u;
    let lw = 98.0 * u;
    let clip = (lx as i32, (oy + 18.0 * u) as i32, (lx + lw) as i32, (oy + 40.0 * u) as i32);
    let track = if w.text.is_empty() {
        "PERCH  ***  NOTHING PLAYING  ***  ".to_string()
    } else {
        format!("{} - {}  ***  ", w.sub.to_uppercase(), w.text.to_uppercase())
    };
    let size = (8.0 * u).round();
    let tw = f.width(MONO, size, &track).max(1.0);
    let off = if playing { (secs * 9.0 * u) % tw } else { 0.0 };
    for k in 0..3 {
        f.draw_ex(pm, MONO, size, &track, lx - off + k as f32 * tw, oy + 33.0 * u, ON, 255, clip);
    }
    let small = (5.0 * u).round();
    let src = if w.label.is_empty() { "PERCH".to_string() } else { w.label.to_uppercase() };
    let src = f.fit(MONO, small, &src, 62.0 * u);
    f.draw(pm, MONO, small, &src, lx, oy + 50.0 * u, ON);
    f.draw(pm, MONO, small, &format!("VOL {:>3}", (level * 100.0).round() as i32), lx, oy + 60.0 * u, ON);
    f.draw(pm, MONO, small, "STEREO", lx + 66.0 * u, oy + 50.0 * u, ON);
    f.draw(pm, MONO, small, "MONO", lx + 66.0 * u, oy + 60.0 * u, OFF);
    let label = "PERCH PLAYER";
    let lw2 = f.width(BOLD, (5.0 * u).round(), label);
    f.draw(pm, BOLD, (5.0 * u).round(), label, ox + 128.0 * u - lw2 / 2.0, oy + 9.5 * u, INK);

    let mut g = G { pm, ox, oy, u };
    // seek bar
    g.bevel(4.0, 71.0, 248.0, 6.0, LO, false);
    if dur > 0.0 {
        let fx = 5.0 + (238.0 * (pos / dur).clamp(0.0, 1.0)).floor();
        g.bevel(fx, 70.0, 10.0, 8.0, FACE, true);
    }

    // transport buttons: prev, play, pause, stop, next
    for i in 0..5 {
        let bx = 4.0 + i as f32 * 20.0;
        let pressed = (i == 1 && playing) || (i == 2 && !playing && !w.text.is_empty());
        g.bevel(bx, 84.0, 18.0, 15.0, if pressed { FRAME } else { FACE }, !pressed);
        let (cx, cy) = (bx + 6.0, 88.0);
        match i {
            0 => {
                g.px(cx - 1.0, cy, 1.0, 7.0, INK);
                g.tri_left(cx + 1.0, cy, 7, INK);
            }
            1 => g.tri_right(cx + 1.0, cy, 7, INK),
            2 => {
                g.px(cx, cy, 2.0, 7.0, INK);
                g.px(cx + 4.0, cy, 2.0, 7.0, INK);
            }
            3 => g.px(cx, cy + 1.0, 6.0, 6.0, INK),
            _ => {
                g.tri_right(cx - 1.0, cy, 7, INK);
                g.px(cx + 4.0, cy, 1.0, 7.0, INK);
            }
        }
    }

    // volume slider with a green -> red ramp
    g.bevel(110.0, 88.0, 90.0, 7.0, LO, false);
    let filled = (88.0 * level).floor() as i32;
    for k in 0..filled {
        let t = k as f32 / 88.0;
        let c = if t > 0.8 { HOT } else if t > 0.55 { AMBER } else { ON };
        g.px(111.0 + k as f32, 89.0, 1.0, 5.0, c);
    }
    g.bevel(109.0 + filled as f32, 86.0, 7.0, 11.0, FACE, true);

    // pixel badge
    for (i, c) in [ON, AMBER, HOT, HI].iter().enumerate() {
        g.px(210.0 + i as f32 * 10.0, 86.0, 8.0, 11.0, *c);
    }
}
