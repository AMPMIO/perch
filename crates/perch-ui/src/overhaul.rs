//! Overhaul mode: one fully designed command-centre look, the same for everyone and not
//! editable. It keeps every screen's content and layout, and replaces the chrome around it: a
//! tabbed header with status cells and a moving ruler, a scan sweeping the hex field, live marks
//! on every panel, a ticker along the bottom, a boot sequence when it switches on, and questions
//! that arrive as a full-screen alert before settling into the alarm card.
//!
//! Everything here is original: names, codes and lettering are Perch's own.

use std::time::Instant;

use tiny_skia::Pixmap;

use crate::draw::*;
use crate::render::{hazard_off, HEADER_H};
use crate::state::Ui;
use crate::text::{Fonts, CONDENSED, MONO};
use crate::theme::Rgb;
use crate::{ease_out, H, W};

/// How long the boot sequence runs, in seconds.
pub const BOOT: f32 = 2.8;
/// The ticker strip under the content.
const FOOT_Y: f32 = 467.0;

pub fn on(ui: &Ui) -> bool {
    ui.theme.mode == "overhaul"
}

fn secs(ui: &Ui, now: Instant) -> f32 {
    now.saturating_duration_since(ui.started).as_secs_f32()
}

fn hash(s: &str) -> u32 {
    s.bytes().fold(0x811c9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x01000193))
}

/// On for `duty` of every `period` seconds.
fn blink(t: f32, period: f32, duty: f32) -> bool {
    (t / period).fract() < duty
}

fn poly(pm: &mut Pixmap, pts: &[(f32, f32)], c: Rgb, a: u8) {
    if let Some(p) = polyline(pts) {
        fill(pm, &p, c, a);
    }
}

/// A status cell: a small filled box with a word in it.
fn cell(f: &mut Fonts, pm: &mut Pixmap, x: f32, y: f32, word: &str, on: bool, c: Rgb, ink: Rgb, off: Rgb) -> f32 {
    let w = f.width(MONO, 10.0, word) + 12.0;
    if on {
        rect(pm, x, y, w, 15.0, c, 255);
        f.draw(pm, MONO, 10.0, word, x + 6.0, y + 11.5, ink);
    } else {
        rect(pm, x, y, w, 1.0, off, 255);
        rect(pm, x, y + 14.0, w, 1.0, off, 255);
        rect(pm, x, y, 1.0, 15.0, off, 255);
        rect(pm, x + w - 1.0, y, 1.0, 15.0, off, 255);
        f.draw(pm, MONO, 10.0, word, x + 6.0, y + 11.5, off);
    }
    w
}

/// Under the screen: a scan sweeping down the hex field every five seconds.
pub fn backdrop(ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let s = secs(ui, now);
    let span = H as f32 - HEADER_H;
    let y = HEADER_H + (s / 5.0).fract() * (span + 80.0) - 40.0;
    rect(pm, 0.0, (y - 36.0).max(HEADER_H), W as f32, 36.0, t.accent, 16);
    if y > HEADER_H {
        rect(pm, 0.0, y, W as f32, 1.0, t.accent, 70);
    }
}

/// The header bar: a slanted tab with the screen's code and title, status cells, a moving hazard
/// band, alert and silence cells, pager pips and the clock, over a ruler that never stops.
pub fn header(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let s = secs(ui, now);
    rect(pm, 0.0, 0.0, W as f32, HEADER_H, t.bg, 255);

    let title = ui.current_screen().map(|s| if s.title.is_empty() { s.id.clone() } else { s.title.clone() });
    let title = title.as_deref().unwrap_or("standby").to_uppercase();
    let title = f.fit(CONDENSED, 23.0, &title, 300.0);
    let id = ui.current.clone().unwrap_or_default();
    let code = format!("SEC-{:02X} // {}", hash(&id) & 0xff, id.split('/').next().unwrap_or("").to_uppercase());
    let tw = (f.width(CONDENSED, 23.0, &title).max(f.width(MONO, 9.0, &code)) + 44.0).clamp(170.0, 380.0);
    poly(pm, &[(0.0, 0.0), (tw, 0.0), (tw - 16.0, 40.0), (0.0, 40.0)], t.accent, 255);
    poly(pm, &[(tw + 4.0, 0.0), (tw + 10.0, 0.0), (tw - 6.0, 40.0), (tw - 12.0, 40.0)], t.accent, 140);
    f.draw(pm, MONO, 9.0, &code, 12.0, 12.0, t.bg);
    f.draw(pm, CONDENSED, 23.0, &title, 12.0, 35.0, t.bg);

    // status cells, then a hazard band that crawls
    let mut x = tw + 14.0;
    let link = ui.hub;
    x += cell(f, pm, x, 5.0, "LINK", link || blink(s, 0.5, 0.5), if link { t.ok } else { t.err }, t.bg, t.faint) + 5.0;
    x += cell(f, pm, x, 5.0, "SYNC", blink(s, 1.0, 0.75), t.ok, t.bg, t.faint) + 5.0;
    let _ = cell(f, pm, x, 5.0, "PWR", true, t.dim, t.bg, t.faint);
    hazard_off(pm, tw + 2.0, 25.0, 150.0, 9.0, t.warn, t.bg, (s * 24.0) % 22.0);

    // from the right, stopping where the knob starts: clock, pips, alerts
    let mut right = t.right_limit(4.0, 40.0).min(W as f32 - 14.0);
    if let Some(c) = ui.clock_hm(now) {
        let sec = ui.clock.map(|(epoch, at, tz)| {
            let e = epoch + now.saturating_duration_since(at).as_secs_f64() + tz as f64 * 60.0;
            (e as i64).rem_euclid(60)
        });
        let ss = sec.map(|v| format!("{v:02}")).unwrap_or_default();
        let sw = f.width(MONO, 11.0, &ss);
        f.draw(pm, MONO, 11.0, &ss, right - sw, 22.0, t.dim);
        let cw = f.width(CONDENSED, 30.0, &c);
        f.draw(pm, CONDENSED, 30.0, &c, right - sw - 4.0 - cw, 35.0, t.text);
        right -= sw + cw + 18.0;
    }
    let list = ui.nav_list();
    if list.len() > 1 {
        let n = list.len().min(12);
        let cur = ui.current.as_ref().and_then(|c| list.iter().position(|x| x == c));
        for i in 0..n {
            let px = right - (n - i) as f32 * 9.0;
            let on = Some(i) == cur;
            rect(pm, px, if on { 14.0 } else { 18.0 }, 6.0, if on { 14.0 } else { 6.0 }, if on { t.accent } else { t.faint }, 255);
        }
        right -= n as f32 * 9.0 + 12.0;
    }
    let (waiting, unread) = ui.badge();
    if waiting > 0 {
        let word = format!("ALERT x{waiting}");
        let w = f.width(MONO, 10.0, &word) + 12.0;
        right -= w;
        cell(f, pm, right, 12.0, &word, blink(s, 0.4, 0.6), t.err, t.bg, t.err);
        right -= 6.0;
    } else if unread > 0 && ui.prefs.center {
        let word = format!("MSG {unread}");
        let w = f.width(MONO, 10.0, &word) + 12.0;
        right -= w;
        cell(f, pm, right, 12.0, &word, true, t.raised, t.text, t.faint);
        right -= 6.0;
    }
    if ui.prefs.dnd {
        let w = f.width(MONO, 10.0, "SILENT") + 12.0;
        cell(f, pm, right - w, 12.0, "SILENT", true, t.dim, t.bg, t.faint);
    }

    // the ruler under it all, crawling left
    rect(pm, 0.0, HEADER_H - 4.0, W as f32, 2.0, t.accent, 230);
    rect(pm, 0.0, HEADER_H - 1.0, W as f32, 1.0, t.line, 255);
    let off = (s * 30.0) % 16.0;
    let mut x = -off;
    let mut k = 0;
    while x < W as f32 {
        let h = if k % 5 == 0 { 4.0 } else { 2.0 };
        rect(pm, x, HEADER_H - 4.0 - h, 1.0, h, t.accent, 200);
        x += 16.0;
        k += 1;
    }
}

/// The ticker along the bottom: a stream of codes, a sync trace, and the state of things.
pub fn footer(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let s = secs(ui, now);
    let y = FOOT_Y;
    rect(pm, 0.0, y - 1.0, W as f32, H as f32 - y + 1.0, t.bg, 255);
    rect(pm, 0.0, y - 1.0, W as f32, 1.0, t.line, 255);

    // codes: a fixed tape scrolled through a window
    let tape: String = (0..16u32)
        .map(|i| format!("{:02X}{} ", hash(&format!("{i}")) & 0xff, if i % 6 == 5 { " //" } else { "" }))
        .collect();
    let tw = f.width(MONO, 9.0, &tape);
    let off = (s * 26.0) % tw.max(1.0);
    let clip = (8, y as i32, 290, H as i32);
    f.draw_ex(pm, MONO, 9.0, &tape, 8.0 - off, y + 9.5, t.faint, 255, clip);
    f.draw_ex(pm, MONO, 9.0, &tape, 8.0 - off + tw, y + 9.5, t.faint, 255, clip);

    // a sync trace that keeps moving
    let (x0, x1, mid) = (300.0, 520.0, y + 6.0);
    let pts: Vec<(f32, f32)> = (0..=55)
        .map(|i| {
            let x = x0 + (x1 - x0) * i as f32 / 55.0;
            let p = i as f32 * 0.35 - s * 5.0;
            (x, mid + 3.2 * p.sin() + 1.4 * (p * 2.7 + s).sin())
        })
        .collect();
    if let Some(p) = polyline(&pts) {
        stroke(pm, &p, t.ok, 200, 1.0, false);
    }

    // state, and how long Perch has been up
    let up = s as u64;
    let clockw = format!("T+{:02}:{:02}:{:02}", up / 3600, up / 60 % 60, up % 60);
    let waiting = !ui.requests.is_empty();
    let (word, c) = if waiting {
        ("AWAITING DECISION", if blink(s, 0.5, 0.6) { t.err } else { t.faint })
    } else if !ui.hub {
        ("HUB LINK LOST", t.warn)
    } else {
        ("ALL SYSTEMS NOMINAL", t.ok)
    };
    f.right(pm, MONO, 9.0, &clockw, W as f32 - 10.0, y + 9.5, t.faint);
    let cw = f.width(MONO, 9.0, &clockw);
    f.right(pm, MONO, 9.0, word, W as f32 - 22.0 - cw, y + 9.5, c);
}

/// Live marks on a widget's panel: an activity light, a unit code, and a scan line crossing it.
pub fn marks(f: &mut Fonts, ui: &Ui, id: &str, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let s = secs(ui, now);
    let [x, y, w, h] = r;
    if w < 90.0 || h < 60.0 {
        return;
    }
    let hsh = hash(id);
    let period = 0.6 + (hsh % 10) as f32 * 0.1;
    let lx = (x + w - 14.0).min(t.right_limit(y + 6.0, y + 14.0) - 10.0);
    if lx > x + w * 0.5 && blink(s + (hsh % 7) as f32 * 0.13, period, 0.55) {
        rect(pm, lx, y + 7.0, 6.0, 6.0, t.ok, 255);
    }
    f.draw(pm, MONO, 8.0, &format!("UNIT-{:02X}", hsh & 0xff), x + 8.0, y + h - 6.0, t.faint);
    // a thin scan crossing the panel, each at its own pace
    let k = ((s + (hsh % 13) as f32 * 0.31) / (2.4 + (hsh % 5) as f32 * 0.4)).fract();
    rect(pm, x + 2.0, y + 2.0 + k * (h - 4.0), w - 4.0, 1.0, t.accent, 34);
}

/// The first second of a question: the whole screen turns to an alert, then settles into the
/// alarm card underneath.
pub fn alert(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let Some(p) = ui.requests.back() else { return };
    let age = now.saturating_duration_since(p.at).as_secs_f32();
    if age > 1.1 {
        return;
    }
    let s = secs(ui, now);
    let fade = 1.0 - ((age - 0.7) / 0.4).clamp(0.0, 1.0);
    let strobe = if blink(age, 0.16, 0.5) { 1.0 } else { 0.45 };
    // one blend for the whole screen: red, darker between flashes
    let c = crate::theme::mix([0, 0, 0], t.err, 0.35 + 0.65 * strobe);
    rect(pm, 0.0, 0.0, W as f32, H as f32, c, (190.0 * fade) as u8);
    let band = 34.0;
    let o = (s * 60.0) % 22.0;
    hazard_off(pm, 0.0, 70.0, W as f32, band, t.warn, t.bg, o);
    hazard_off(pm, 0.0, H as f32 - 70.0 - band, W as f32, band, t.warn, t.bg, 22.0 - o);
    let a = (255.0 * fade) as u8;
    // one size (glyphs are cached per size), slammed in from above
    let e = ease_out(age / 0.18);
    let word = "ALERT";
    let ww = f.width(CONDENSED, 150.0, word);
    f.draw_ex(pm, CONDENSED, 150.0, word, (W as f32 - ww) / 2.0, 300.0 - (1.0 - e) * 40.0, t.text, a, (0, 0, W as i32, H as i32));
    let src = if p.req.source.is_empty() { "AGENT".to_string() } else { p.req.source.to_uppercase() };
    let sub = format!("DECISION REQUIRED  //  {src}");
    let sw = f.width(MONO, 15.0, &sub);
    f.draw_ex(pm, MONO, 15.0, &sub, (W as f32 - sw) / 2.0, 340.0, t.warn, a, (0, 0, W as i32, H as i32));
}

fn hexagon(cx: f32, cy: f32, r: f32, turn: f32) -> Vec<(f32, f32)> {
    (0..=6)
        .map(|k| {
            let a = (k as f32 * 60.0 + turn).to_radians();
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// The boot sequence, drawn over everything while it runs: a system log typing in, the emblem
/// assembling, a sync bar filling, ONLINE, then a wipe onto the screen underneath.
pub fn boot(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let Some(at) = ui.boot_at else { return };
    let k = now.saturating_duration_since(at).as_secs_f32();
    if k >= BOOT || !ui.requests.is_empty() {
        return;
    }
    let (w, h) = (W as f32, H as f32);
    let reveal = ((k - 2.45) / 0.35).clamp(0.0, 1.0);
    let x0 = ease_out(reveal) * w;
    rect(pm, x0, 0.0, w - x0, h, t.bg, 255);
    if reveal > 0.0 {
        rect(pm, x0 - 2.0, 0.0, 3.0, h, t.accent, 255);
        rect(pm, x0 + 4.0, 0.0, 1.0, h, t.ok, 160);
    }
    let clip = (x0 as i32, 0, W as i32, H as i32);
    let text = |f: &mut Fonts, pm: &mut Pixmap, font: usize, px: f32, s: &str, x: f32, y: f32, c: Rgb| {
        f.draw_ex(pm, font, px, s, x, y, c, 255, clip);
    };

    text(f, pm, MONO, 12.0, "PERCH // COMMAND INTERFACE", 24.0, 34.0, t.accent);
    text(f, pm, MONO, 10.0, "BOOT SEQUENCE  REV 7  //  ORIGINAL SYSTEM", 24.0, 52.0, t.faint);

    // the log
    let screens = ui.screens.values().filter(|s| !s.hidden).count();
    let lines: [(&str, String, Rgb); 8] = [
        ("POWER BUS", "OK".into(), t.ok),
        ("DISPLAY 800X480", "OK".into(), t.ok),
        ("HUB LINK", if ui.hub { "OK".into() } else { "WAIT".into() }, if ui.hub { t.ok } else { t.warn }),
        ("SCREENS", format!("{screens} UP"), t.ok),
        ("AGENT CHANNELS", "OPEN".into(), t.ok),
        ("PATTERN CHECK", "CLEAR".into(), t.ok),
        ("SYNC RATIO", "99.8%".into(), t.dim),
        ("COMMAND INTERFACE", "READY".into(), t.accent),
    ];
    for (i, (name, val, c)) in lines.iter().enumerate() {
        let start = 0.25 + i as f32 * 0.17;
        if k < start {
            break;
        }
        let y = 92.0 + i as f32 * 22.0;
        let typed = (((k - start) / 0.12).clamp(0.0, 1.0) * 26.0) as usize;
        let dots = format!("{name} {}", ".".repeat(26usize.saturating_sub(name.len())));
        let shown: String = dots.chars().take(typed.max(1)).collect();
        text(f, pm, MONO, 13.0, &shown, 24.0, y, t.text);
        if k > start + 0.14 {
            text(f, pm, MONO, 13.0, val, 260.0, y, *c);
        }
    }

    // the emblem: hexagons growing and turning
    let (cx, cy) = (540.0, 236.0);
    let g = ease_out(k / 0.9);
    for (n, (r, turn, a)) in [(118.0, 0.0, 255u8), (92.0, -k * 40.0, 200), (66.0, k * 70.0, 160), (40.0, -k * 120.0, 255)].into_iter().enumerate() {
        let pts = hexagon(cx, cy, r * g, turn);
        if x0 > cx - 130.0 {
            break;
        }
        if let Some(p) = polyline(&pts) {
            let c = if n == 3 { t.ok } else { t.accent };
            stroke(pm, &p, c, a, if n == 0 { 3.0 } else { 1.5 }, false);
        }
    }
    if k > 0.6 {
        let s = "PERCH";
        let sw = f.width(CONDENSED, 34.0, s);
        text(f, pm, CONDENSED, 34.0, s, cx - sw / 2.0, cy + 12.0, t.text);
    }

    // the sync bar
    let p = ((k - 0.4) / 1.7).clamp(0.0, 1.0);
    let (bx, by, bw, bh) = (24.0, 400.0, 660.0, 16.0);
    let n = 30;
    let seg = bw / n as f32;
    for i in 0..n {
        let on = (i as f32) < p * n as f32;
        let sx = bx + i as f32 * seg;
        if sx + seg - 3.0 > x0 {
            rect(pm, sx.max(x0), by, (seg - 3.0).min(sx + seg - 3.0 - x0), bh, if on { if i > 25 { t.ok } else { t.accent } } else { t.raised }, 255);
        }
    }
    text(f, pm, MONO, 11.0, "SYNCHRONISING WITH HUB", 24.0, 392.0, t.dim);
    let pct = format!("{:>3}%", (p * 100.0) as u32);
    let pw = f.width(CONDENSED, 40.0, &pct);
    text(f, pm, CONDENSED, 40.0, &pct, bx + bw - pw, 390.0, t.text);

    // ONLINE
    if k > 2.1 {
        let on = blink(k, 0.12, 0.6) || k > 2.35;
        let band = 26.0;
        let o = (k * 80.0) % 22.0;
        if x0 < w {
            hazard_off(pm, x0, 150.0, w - x0, band, t.warn, t.bg, o);
            hazard_off(pm, x0, 320.0, w - x0, band, t.warn, t.bg, 22.0 - o);
            rect(pm, x0, 150.0 + band, w - x0, 320.0 - 150.0 - band, t.bg, 235);
        }
        if on {
            let s = "ONLINE";
            let sw = f.width(CONDENSED, 120.0, s);
            text(f, pm, CONDENSED, 120.0, s, (w - sw) / 2.0, 290.0, t.ok);
        }
    }
}
