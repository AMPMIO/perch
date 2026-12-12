//! The retro player drawn with a user's classic Winamp 2.x skin (`.wsz`). The hub unpacks the
//! skin into sprite sheets (`skin/main`, `skin/cbuttons`, ...) and names it in the theme; this
//! draws the classic 275x116 main window from them, scaled up so its pixels stay crisp, keeps
//! it left of the knob, and adds a row of big touch buttons underneath.

use std::time::Instant;

use perch_proto::Widget;
use tiny_skia::{FilterQuality, Paint, Pattern, Pixmap, Rect, SpreadMode, Transform};

use crate::state::Ui;
use crate::text::{Fonts, BOLD};

const MW: f32 = 275.0;
const MH: f32 = 116.0;
const BAR_H: f32 = 58.0;

/// Is a skin loaded and selected?
pub fn active(ui: &Ui) -> bool {
    !ui.theme.skin.is_empty() && ui.images.get("skin/main").is_some()
}

/// Parts of the classic window (in its own 275x116 pixels) that must stay clear of the knob:
/// the clock, the scrolling title, kbps/kHz, the sliders and every button. The title-bar buttons
/// and the mono/stereo lights in the top-right corner are decoration and may sit under it.
const KEEP_CLEAR: [[f32; 4]; 8] = [
    [9.0, 22.0, 100.0, 40.0],   // clock and visualiser
    [111.0, 26.0, 155.0, 8.0],  // scrolling title
    [111.0, 41.0, 60.0, 8.0],   // kbps, kHz
    [107.0, 55.0, 110.0, 17.0], // volume and balance
    [16.0, 70.0, 248.0, 14.0],  // seek bar
    [16.0, 88.0, 222.0, 18.0],  // transport, eject, shuffle, repeat
    [242.0, 58.0, 23.0, 12.0],  // equaliser/playlist toggles (the library here)
    [0.0, 14.0, 4.0, 102.0],    // left edge
];

/// Origin and scale of the skin window inside `r`, plus the touch bar below it: as big as the
/// card allows, as long as nothing you read or touch ends up under the knob.
fn geom(ui: &Ui, r: [f32; 4]) -> (f32, f32, f32, [f32; 4]) {
    let [x, y, wd, ht] = r;
    let avail_h = ht - BAR_H - 8.0;
    let clear = |s: f32| {
        KEEP_CLEAR.iter().all(|[kx, ky, kw, kh]| {
            let (top, bottom) = (y + ky * s, y + (ky + kh) * s);
            x + (kx + kw) * s <= ui.theme.right_limit(top, bottom)
        })
    };
    let mut s = (wd / MW).min(avail_h / MH).max(1.0);
    while s > 1.0 && !clear(s) {
        s -= 0.02;
    }
    let s = s.max(1.0);
    // the touch bar takes whatever height the window leaves: bigger targets, no dead gap
    let top = (y + MH * s + 12.0).min(y + ht - BAR_H);
    let bar = [x, top, wd, y + ht - top];
    (x, y, s, bar)
}

const BAR: [&str; 4] = ["shuffle", "repeat", "library", "style"];

pub fn zones(ui: &Ui, _w: &Widget, r: [f32; 4]) -> Vec<(&'static str, [f32; 4])> {
    let (ox, oy, s, bar) = geom(ui, r);
    let z = |x: f32, y: f32, w: f32, h: f32| [ox + x * s, oy + y * s, w * s, h * s];
    let mut out = vec![
        ("prev", z(16.0, 88.0, 23.0, 18.0)),
        ("play", z(39.0, 88.0, 23.0, 18.0)),
        ("pause", z(62.0, 88.0, 23.0, 18.0)),
        ("stop", z(85.0, 88.0, 23.0, 18.0)),
        ("next", z(108.0, 88.0, 22.0, 18.0)),
        // eject opened files in Winamp; here it opens the library
        ("library", z(136.0, 89.0, 22.0, 16.0)),
        ("shuffle", z(164.0, 89.0, 47.0, 15.0)),
        ("repeat", z(210.0, 89.0, 28.0, 15.0)),
        ("library", z(242.0, 58.0, 23.0, 12.0)),
        ("seek", z(16.0, 70.0, 248.0, 14.0)),
        ("vol", z(107.0, 55.0, 68.0, 17.0)),
    ];
    let bw = (bar[2] - 3.0 * 8.0) / 4.0;
    for (i, n) in BAR.iter().enumerate() {
        out.push((*n, [bar[0] + i as f32 * (bw + 8.0), bar[1], bw, bar[3]]));
    }
    out
}

/// Copy `[sx, sy, sw, sh]` of a sheet to `(dx, dy)` at scale `s`, nearest-neighbour.
fn blit(pm: &mut Pixmap, sheet: &Pixmap, src: [f32; 4], dx: f32, dy: f32, s: f32) {
    let [sx, sy, sw, sh] = src;
    if sx + sw > sheet.width() as f32 + 0.5 || sy + sh > sheet.height() as f32 + 0.5 {
        return; // skin sheet smaller than the classic layout: leave the background
    }
    let t = Transform::from_translate(-sx, -sy).post_scale(s, s).post_translate(dx, dy);
    let paint = Paint {
        shader: Pattern::new(sheet.as_ref(), SpreadMode::Pad, FilterQuality::Nearest, 1.0, t),
        anti_alias: false,
        ..Paint::default()
    };
    if let Some(r) = Rect::from_xywh(dx, dy, sw * s, sh * s) {
        pm.fill_rect(r, &paint, Transform::identity(), None);
    }
}

/// text.bmp glyph cell for a character (5x6 cells, the classic font map).
fn glyph(c: char) -> (u32, u32) {
    let c = c.to_ascii_lowercase();
    match c {
        'a'..='z' => (c as u32 - 'a' as u32, 0),
        '"' => (26, 0),
        '@' => (27, 0),
        '0'..='9' => (c as u32 - '0' as u32, 1),
        '…' => (10, 1),
        '.' => (11, 1),
        ':' => (12, 1),
        '(' | '<' | '{' => (13, 1),
        ')' | '>' | '}' => (14, 1),
        '-' | '–' | '—' => (15, 1),
        '\'' | '`' | '’' => (16, 1),
        '!' => (17, 1),
        '_' => (18, 1),
        '+' => (19, 1),
        '\\' => (20, 1),
        '/' => (21, 1),
        '[' => (22, 1),
        ']' => (23, 1),
        '^' => (24, 1),
        '&' => (25, 1),
        '%' => (26, 1),
        ',' => (27, 1),
        '=' => (28, 1),
        '$' => (29, 1),
        '#' => (30, 1),
        'å' => (0, 2),
        'ö' => (1, 2),
        'ä' => (2, 2),
        '?' => (3, 2),
        '*' => (4, 2),
        _ => (30, 0), // space
    }
}

pub fn draw(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let (ox, oy, s, bar) = geom(ui, r);
    let img = |n: &str| ui.images.get(&format!("skin/{n}")).map(|i| &i.pm);
    let secs = now.saturating_duration_since(ui.started).as_secs_f32();
    let playing = w.playing == Some(true);
    let live = !w.text.is_empty();
    let pos = ui.media_position(sid, w, now);
    let dur = w.max.unwrap_or(0.0);
    let level = w.level.unwrap_or(0.5).clamp(0.0, 1.0);
    let at = |x: f32, y: f32| (ox + x * s, oy + y * s);

    crate::draw::rect(pm, r[0], r[1], r[2], r[3], [6, 6, 10], 255);
    let Some(main) = img("main") else { return };
    blit(pm, main, [0.0, 0.0, MW, MH], ox, oy, s);
    if let Some(t) = img("titlebar") {
        blit(pm, t, [27.0, 0.0, MW, 14.0], ox, oy, s);
    }
    // play state
    if let Some(pp) = img("playpaus") {
        let (x, y) = at(26.0, 28.0);
        let src = if playing { [0.0, 0.0, 9.0, 9.0] } else if live { [9.0, 0.0, 9.0, 9.0] } else { [18.0, 0.0, 9.0, 9.0] };
        blit(pm, pp, src, x, y, s);
    }
    // time
    if let Some(nums) = img("nums_ex").or_else(|| img("numbers")) {
        let t = pos.max(0.0) as u32;
        let (m, sec) = ((t / 60).min(99), t % 60);
        let blink = !playing && live && (secs * 2.0) as i32 % 2 == 1;
        for (d, x) in [(m / 10, 48.0), (m % 10, 60.0), (sec / 10, 78.0), (sec % 10, 90.0)] {
            let (dx, dy) = at(x, 26.0);
            let idx = if blink || !live { 10.0 } else { d as f32 };
            blit(pm, nums, [idx * 9.0, 0.0, 9.0, 13.0], dx, dy, s);
        }
    }
    // visualiser, in the skin's own colours
    let vis = ui.images.get("skin/viscolor");
    let colour = |i: usize| -> [u8; 3] {
        vis.map(|v| {
            let d = v.pm.data();
            let k = i.min(v.pm.width() as usize - 1) * 4;
            [d[k], d[k + 1], d[k + 2]]
        })
        .unwrap_or([40, 220, 40])
    };
    if playing {
        for i in 0..19 {
            let fi = i as f32;
            let a = 0.5 + 0.5 * (secs * (4.0 + fi * 0.41) + fi * 1.7).sin();
            let b = 0.6 + 0.4 * (secs * 1.3 + fi * 0.9).sin();
            let hgt = ((a * b * (1.0 - fi / 40.0)) * 16.0) as i32;
            for j in 0..hgt.min(16) {
                let row = 15 - j; // 0 = top
                let (x, y) = at(24.0 + fi * 4.0, 43.0 + row as f32);
                crate::draw::rect(pm, x, y, 3.0 * s, s, colour(2 + row as usize), 255);
            }
        }
    }
    // marquee in the skin's bitmap font
    if let Some(txt) = img("text") {
        let line = if live { format!("{}. {} - {}  ***  ", 1, w.sub, w.text) } else { "PERCH  ***  NOTHING PLAYING  ***  ".into() };
        let chars: Vec<char> = line.chars().collect();
        let n = chars.len().max(1);
        let shift = if playing { (secs * 6.0) as usize } else { 0 };
        let px_shift = if playing { ((secs * 30.0) % 5.0).floor() } else { 0.0 };
        for k in 0..31 {
            let c = chars[(k + shift) % n];
            let (gx, gy) = glyph(c);
            let (x, y) = at(111.0 + k as f32 * 5.0 - px_shift, 27.0);
            if x < ox + 111.0 * s - 0.5 {
                continue;
            }
            blit(pm, txt, [gx as f32 * 5.0, gy as f32 * 6.0, 5.0, 6.0], x, y, s);
        }
        for (k, c) in "320".chars().enumerate() {
            let (gx, gy) = glyph(c);
            let (x, y) = at(111.0 + k as f32 * 5.0, 43.0);
            blit(pm, txt, [gx as f32 * 5.0, gy as f32 * 6.0, 5.0, 6.0], x, y, s);
        }
        for (k, c) in "44".chars().enumerate() {
            let (gx, gy) = glyph(c);
            let (x, y) = at(156.0 + k as f32 * 5.0, 43.0);
            blit(pm, txt, [gx as f32 * 5.0, gy as f32 * 6.0, 5.0, 6.0], x, y, s);
        }
    }
    if let Some(ms) = img("monoster") {
        let (x, y) = at(212.0, 41.0);
        blit(pm, ms, [29.0, 12.0, 27.0, 12.0], x, y, s);
        let (x, y) = at(239.0, 41.0);
        blit(pm, ms, [0.0, if live { 0.0 } else { 12.0 }, 29.0, 12.0], x, y, s);
    }
    // volume: 28 frames, then the thumb
    if let Some(v) = img("volume") {
        let frame = (level * 27.0).round();
        let (x, y) = at(107.0, 57.0);
        blit(pm, v, [0.0, frame * 15.0, 68.0, 13.0], x, y, s);
        let (x, y) = at(107.0 + level * 54.0, 58.0);
        blit(pm, v, [15.0, 422.0, 14.0, 11.0], x, y, s);
    }
    if let Some(pb) = img("posbar") {
        let (x, y) = at(16.0, 72.0);
        blit(pm, pb, [0.0, 0.0, 248.0, 10.0], x, y, s);
        if dur > 0.0 {
            let frac = (pos / dur).clamp(0.0, 1.0);
            let (x, y) = at(16.0 + frac * 219.0, 72.0);
            blit(pm, pb, [248.0, 0.0, 29.0, 10.0], x, y, s);
        }
    }
    if let Some(cb) = img("cbuttons") {
        for (i, x) in [16.0, 39.0, 62.0, 85.0, 108.0].iter().enumerate() {
            let pressed = (i == 1 && playing) || (i == 2 && !playing && live);
            let (dx, dy) = at(*x, 88.0);
            let sw = if i == 4 { 22.0 } else { 23.0 };
            blit(pm, cb, [i as f32 * 23.0, if pressed { 18.0 } else { 0.0 }, sw, 18.0], dx, dy, s);
        }
        let (dx, dy) = at(136.0, 89.0);
        blit(pm, cb, [114.0, 0.0, 22.0, 16.0], dx, dy, s);
    }
    if let Some(sr) = img("shufrep") {
        let shuf = matches!(w.shuffle.as_str(), "on" | "smart");
        let rep = matches!(w.repeat.as_str(), "one" | "all");
        let (x, y) = at(164.0, 89.0);
        blit(pm, sr, [28.0, if shuf { 30.0 } else { 0.0 }, 47.0, 15.0], x, y, s);
        let (x, y) = at(210.0, 89.0);
        blit(pm, sr, [0.0, if rep { 30.0 } else { 0.0 }, 28.0, 15.0], x, y, s);
    }

    // big touch buttons under the window
    let labels = [
        if w.shuffle == "smart" { "SMART" } else { "SHUFFLE" },
        match w.repeat.as_str() {
            "one" => "REPEAT 1",
            "all" => "REPEAT ALL",
            _ => "REPEAT",
        },
        "LIBRARY",
        "MODERN",
    ];
    let on = [matches!(w.shuffle.as_str(), "on" | "smart"), matches!(w.repeat.as_str(), "one" | "all"), false, false];
    let bw = (bar[2] - 3.0 * 8.0) / 4.0;
    // the bar borrows the skin's frame colour and its brightest visualiser colour
    let face = {
        let d = main.data();
        let k = (((MH as usize - 3) * main.width() as usize) + 3) * 4;
        if k + 2 < d.len() { [d[k], d[k + 1], d[k + 2]] } else { [40, 44, 60] }
    };
    let face = crate::theme::mix(face, [0, 0, 0], 0.15);
    for i in 0..4 {
        let bx = bar[0] + i as f32 * (bw + 8.0);
        crate::draw::rect(pm, bx, bar[1], bw, bar[3], face, 255);
        crate::draw::rect(pm, bx, bar[1], bw, 2.0, face.map(|c| c.saturating_add(50)), 255);
        crate::draw::rect(pm, bx, bar[1] + bar[3] - 2.0, bw, 2.0, [0, 0, 0], 255);
        let ink = if on[i] { vis.map(|_| colour(2)).unwrap_or([255, 168, 56]) } else { [220, 224, 236] };
        f.centered(pm, BOLD, 18.0, labels[i], bx + bw / 2.0, bar[1] + bar[3] / 2.0 + 6.5, ink);
    }
}
