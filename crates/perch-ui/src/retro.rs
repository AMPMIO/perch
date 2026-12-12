//! `nowplaying` with `"style": "retro"`: a chunky late-90s desktop-player look, drawn on an
//! integer "pixel" grid (no anti-aliasing): bevelled frame, LCD with 7-segment time, stepped
//! spectrum analyser, pixelated cover, marquee, sliders and blocky transport buttons.
//! Original artwork; the palette lives here so a future skin loader can replace it.
//! The top-right corner sits under the Car Thing's knob, so only decoration goes there.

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

/// The window is a 256 x 136 unit grid, scaled by a whole number `u` to fill the cell.
const GW: f32 = 256.0;
const GH: f32 = 136.0;

fn grid(r: [f32; 4]) -> (f32, f32, f32) {
    let [x, y, wd, ht] = r;
    let u = (wd / GW).min(ht / GH).floor().max(1.0);
    ((x + (wd - GW * u) / 2.0).floor(), (y + (ht - GH * u) / 2.0).floor(), u)
}

const TRANSPORT: [&str; 5] = ["prev", "play", "pause", "stop", "next"];
const TOGGLES: [&str; 4] = ["shuffle", "repeat", "library", "style"];

/// Tap zones (screen pixels). "seek" and "vol" report the tapped fraction (0..1000).
pub fn zones(_w: &Widget, r: [f32; 4]) -> Vec<(&'static str, [f32; 4])> {
    let (ox, oy, u) = grid(r);
    let z = |x: f32, y: f32, w: f32, h: f32| [ox + x * u, oy + y * u, w * u, h * u];
    let mut out = Vec::new();
    for (i, n) in TRANSPORT.iter().enumerate() {
        out.push((*n, z(4.0 + i as f32 * 26.0, 88.0, 25.0, 26.0)));
    }
    for (i, n) in TOGGLES.iter().enumerate() {
        out.push((*n, z(4.0 + i as f32 * 62.0, 117.0, 61.0, 16.0)));
    }
    out.push(("seek", z(4.0, 72.0, 248.0, 14.0)));
    out.push(("vol", z(140.0, 88.0, 112.0, 26.0)));
    out
}

pub fn draw(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let [x, y, wd, ht] = r;
    let (ox, oy, u) = grid(r);
    let secs = now.saturating_duration_since(ui.started).as_secs_f32();
    let playing = w.playing == Some(true);
    let pos = ui.media_position(sid, w, now);
    let dur = w.max.unwrap_or(0.0);
    let level = w.level.unwrap_or(0.5).clamp(0.0, 1.0);
    let shuffle = w.shuffle.as_str();
    let repeat = w.repeat.as_str();

    // backdrop behind the window
    let mut p = Paint::default();
    p.set_color_rgba8(10, 10, 16, 255);
    if let Some(rr) = Rect::from_xywh(x, y, wd, ht) {
        pm.fill_rect(rr, &p, Transform::identity(), None);
    }

    let mut g = G { pm, ox, oy, u };
    // window + title bar
    g.bevel(0.0, 0.0, GW, GH, FRAME, true);
    for k in 0..8 {
        g.px(3.0, 3.0 + k as f32, 250.0, 1.0, if k % 2 == 0 { HI } else { LO });
    }
    g.px(80.0, 2.0, 76.0, 10.0, FRAME);
    // grip ridges in the corner the knob covers: nothing in there needs reading
    for k in 0..6 {
        g.px(240.0 + k as f32 * 2.0, 16.0, 1.0, 54.0, if k % 2 == 0 { HI } else { LO });
    }

    // left LCD: state, time, spectrum
    g.bevel(4.0, 14.0, 96.0, 58.0, LCD, false);
    if playing {
        g.tri_right(8.0, 19.0, 7, ON);
    } else if w.text.is_empty() {
        g.px(8.0, 20.0, 5.0, 5.0, ON);
    } else {
        g.px(8.0, 19.0, 2.0, 7.0, ON);
        g.px(11.0, 19.0, 2.0, 7.0, ON);
    }
    let blink = !playing && (secs * 2.0) as i32 % 2 == 1 && !w.text.is_empty();
    let (m1, m2, s1, s2) = fmt_time(pos);
    if !blink {
        g.digit(20.0, 18.0, m1);
        g.digit(33.0, 18.0, Some(m2));
        g.px(46.0, 23.0, 2.0, 2.0, ON);
        g.px(46.0, 31.0, 2.0, 2.0, ON);
        g.digit(50.0, 18.0, Some(s1));
        g.digit(63.0, 18.0, Some(s2));
    }
    for i in 0..19 {
        let fi = i as f32;
        let e = if playing && !w.values.is_empty() {
            // the real spectrum, when the Mac's visualiser hears something
            (crate::render::band(&w.values, i, 19) * 22.0) as i32 + 1
        } else if playing {
            let a = 0.5 + 0.5 * (secs * (4.0 + fi * 0.41) + fi * 1.7).sin();
            let b = 0.6 + 0.4 * (secs * 1.3 + fi * 0.9).sin();
            (a * b * (1.0 - fi / 40.0) * 22.0) as i32 + 1
        } else {
            1
        };
        for j in 0..e.min(22) {
            let c = if j >= 18 { HOT } else if j >= 13 { AMBER } else { ON };
            g.px(8.0 + fi * 4.5, 68.0 - j as f32, 3.0, 1.0, c);
        }
        if playing {
            g.px(8.0 + fi * 4.5, 68.0 - (e + 1).min(23) as f32, 3.0, 1.0, INK);
        }
    }

    // right LCD: marquee, pixel cover, readouts
    g.bevel(104.0, 14.0, 132.0, 58.0, LCD, false);
    let cover = (108.0, 37.0, 32.0, 32.0);
    if let Some(img) = ui.images.get(&w.image) {
        let n = 16;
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

    // seek bar
    g.bevel(4.0, 76.0, 248.0, 7.0, LO, false);
    if dur > 0.0 {
        let fx = 5.0 + (234.0 * (pos / dur).clamp(0.0, 1.0)).floor();
        g.bevel(fx, 74.0, 12.0, 11.0, FACE, true);
    }

    // transport: prev, play, pause, stop, next
    for i in 0..5 {
        let bx = 4.0 + i as f32 * 26.0;
        let pressed = (i == 1 && playing) || (i == 2 && !playing && !w.text.is_empty());
        g.bevel(bx, 88.0, 25.0, 26.0, if pressed { FRAME } else { FACE }, !pressed);
        let (cx, cy) = (bx + 12.0, 96.0);
        match i {
            0 => {
                g.px(cx - 5.0, cy, 2.0, 11.0, INK);
                g.tri_left(cx - 2.0, cy, 11, INK);
            }
            1 => g.tri_right(cx - 2.0, cy, 11, INK),
            2 => {
                g.px(cx - 4.0, cy, 3.0, 11.0, INK);
                g.px(cx + 2.0, cy, 3.0, 11.0, INK);
            }
            3 => g.px(cx - 4.0, cy + 1.0, 9.0, 9.0, INK),
            _ => {
                g.tri_right(cx - 4.0, cy, 11, INK);
                g.px(cx + 3.0, cy, 2.0, 11.0, INK);
            }
        }
    }

    // volume slider with a green -> red ramp
    g.bevel(140.0, 96.0, 112.0, 10.0, LO, false);
    let span = 108.0;
    let filled = (span * level).floor() as i32;
    for k in 0..filled {
        let t = k as f32 / span;
        let c = if t > 0.8 { HOT } else if t > 0.55 { AMBER } else { ON };
        g.px(142.0 + k as f32, 98.0, 1.0, 6.0, c);
    }
    g.bevel(139.0 + filled as f32, 91.0, 8.0, 20.0, FACE, true);

    // toggle row: shuffle, repeat, library, skin
    let leds = [
        match shuffle {
            "smart" => Some(AMBER),
            "on" => Some(ON),
            _ => None,
        },
        match repeat {
            "one" => Some(AMBER),
            "all" => Some(ON),
            _ => None,
        },
        None,
        None,
    ];
    for (i, led) in leds.iter().enumerate() {
        let bx = 4.0 + i as f32 * 62.0;
        let pressed = led.is_some();
        g.bevel(bx, 117.0, 61.0, 16.0, if pressed { FRAME } else { FACE }, !pressed);
        if i < 2 {
            g.bevel(bx + 5.0, 122.0, 6.0, 6.0, led.unwrap_or(OFF), false);
        }
    }

    // text needs the pixmap directly
    let pm = g.pm;
    let lx = ox + 108.0 * u;
    let lw = 124.0 * u;
    let clip = (lx as i32, (oy + 17.0 * u) as i32, (lx + lw) as i32, (oy + 36.0 * u) as i32);
    let track = if w.text.is_empty() {
        "PERCH  ***  NOTHING PLAYING  ***  ".to_string()
    } else {
        format!("{} - {}  ***  ", w.sub.to_uppercase(), w.text.to_uppercase())
    };
    let size = (8.0 * u).round();
    let tw = f.width(MONO, size, &track).max(1.0);
    let off = if playing { (secs * 9.0 * u) % tw } else { 0.0 };
    for k in 0..3 {
        f.draw_ex(pm, MONO, size, &track, lx - off + k as f32 * tw, oy + 32.0 * u, ON, 255, clip);
    }
    let small = (5.0 * u).round();
    let rx = ox + 146.0 * u;
    let src = if w.label.is_empty() { "PERCH".to_string() } else { w.label.to_uppercase() };
    let src = f.fit(MONO, small, &src, 86.0 * u);
    f.draw(pm, MONO, small, &src, rx, oy + 46.0 * u, ON);
    f.draw(pm, MONO, small, &format!("VOL {:>3}", (level * 100.0).round() as i32), rx, oy + 56.0 * u, ON);
    f.draw(pm, MONO, small, "STEREO", rx + 48.0 * u, oy + 56.0 * u, ON);
    let shuf = if shuffle == "smart" { "SMART" } else { "SHUF" };
    f.draw(pm, MONO, small, shuf, rx, oy + 66.0 * u, if matches!(shuffle, "on" | "smart") { ON } else { OFF });
    let rep = match repeat {
        "one" => "REP 1",
        "all" => "REP ALL",
        _ => "REP",
    };
    f.draw(pm, MONO, small, rep, rx + 34.0 * u, oy + 66.0 * u, if matches!(repeat, "one" | "all") { ON } else { OFF });
    let title = "PERCH PLAYER";
    let ts = (5.5 * u).round();
    let tw2 = f.width(BOLD, ts, title);
    f.draw(pm, BOLD, ts, title, ox + 118.0 * u - tw2 / 2.0, oy + 9.5 * u, INK);

    let labels = [
        if shuffle == "smart" { "SMART" } else { "SHUFFLE" },
        match repeat {
            "one" => "REPEAT 1",
            "all" => "REP ALL",
            _ => "REPEAT",
        },
        "LIBRARY",
        "MODERN",
    ];
    let ls = (5.5 * u).round();
    for (i, l) in labels.iter().enumerate() {
        let bx = ox + (4.0 + i as f32 * 62.0) * u;
        let (lead, avail) = if i < 2 { (14.0 * u, 44.0 * u) } else { (4.0 * u, 53.0 * u) };
        let s = f.fit(BOLD, ls, l, avail);
        let sw = f.width(BOLD, ls, &s);
        f.draw(pm, BOLD, ls, &s, bx + lead + (avail - sw) / 2.0, oy + 127.5 * u, INK);
    }
}
