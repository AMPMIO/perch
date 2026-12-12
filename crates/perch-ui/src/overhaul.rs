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
use crate::text::{Fonts, CONDENSED, MINCHO, MONO};
use crate::theme::Rgb;
use crate::{ease_out, H, W};

/// How long the launch sequence runs, in seconds (Perch for Mac plays its own for as long).
pub const BOOT: f32 = 6.2;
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
pub fn marks(f: &mut Fonts, ui: &Ui, wg: &perch_proto::Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let s = secs(ui, now);
    let [x, y, w, h] = r;
    if w < 90.0 || h < 60.0 {
        return;
    }
    let hsh = hash(&wg.id);
    // running hot: a flag in the corner (gauges and bars by their value, bars by the highest)
    let hot = match wg.kind.as_str() {
        "gauge" | "bar" => wg.value.map(|v| v / wg.max.unwrap_or(1.0).max(1e-6)),
        "bars" => wg.values.iter().cloned().reduce(f32::max),
        _ => None,
    };
    if let Some(v) = hot {
        let flag = if v >= 0.9 { Some(("DANGER", t.err)) } else if v >= 0.75 { Some(("CAUTION", t.warn)) } else { None };
        if let Some((word, c)) = flag {
            // bottom left, after the unit code: the widget's own words stay clear
            let fw = f.width(MONO, 9.0, word) + 10.0;
            let fx = x + 8.0 + f.width(MONO, 8.0, "UNIT-00") + 8.0;
            if blink(s, 0.7, 0.7) || word == "CAUTION" {
                rect(pm, fx, y + h - 16.0, fw, 13.0, c, 255);
                f.draw(pm, MONO, 9.0, word, fx + 5.0, y + h - 6.0, t.bg);
            }
        }
    }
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

/// The launch sequence, drawn over everything while it runs. It plays when Second Impact is
/// started, in step with the one Perch for Mac plays: alarm, title card, countdown and a sync
/// rate filling, the launch word, a white flash, then a wipe onto the screen underneath.
pub fn boot(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let Some(at) = ui.boot_at else { return };
    let k = now.saturating_duration_since(at).as_secs_f32();
    if k >= BOOT || !ui.requests.is_empty() {
        return;
    }
    let (w, h) = (W as f32, H as f32);
    let reveal = ((k - 5.6) / 0.5).clamp(0.0, 1.0);
    let x0 = ease_out(reveal) * w;
    let clip = (x0 as i32, 0, W as i32, H as i32);
    // the whole frame shakes as it launches
    let (sx, sy) = if (4.45..4.95).contains(&k) { ((k * 70.0).sin() * 6.0, (k * 53.0).cos() * 5.0) } else { (0.0, 0.0) };
    rect(pm, x0, 0.0, w - x0, h, [0, 0, 0], 255);
    if reveal > 0.0 {
        rect(pm, x0 - 2.0, 0.0, 3.0, h, t.accent, 255);
        rect(pm, x0 + 4.0, 0.0, 1.0, h, t.ok, 160);
    }
    let at = |f: &mut Fonts, pm: &mut Pixmap, font: usize, px: f32, s: &str, x: f32, y: f32, c: Rgb, a: u8| {
        f.draw_ex(pm, font, px, s, x + sx, y + sy, c, a, clip);
    };
    let mid = |f: &mut Fonts, pm: &mut Pixmap, font: usize, px: f32, s: &str, y: f32, c: Rgb, a: u8| {
        let sw = f.width(font, px, s);
        f.draw_ex(pm, font, px, s, (w - sw) / 2.0 + sx, y + sy, c, a, clip);
    };

    // 1. alarm: the screen pulses red, 警告 fills it, then sinks back
    if k < 1.25 && ((k * 5.0) as i32) % 2 == 0 {
        rect(pm, x0, 0.0, w - x0, h, t.err, 190);
    }
    let warn_a = if k < 1.3 { (k / 0.3).clamp(0.0, 1.0) } else { (1.0 - (k - 1.3) / 0.5).clamp(0.12, 1.0) };
    if k < 4.4 {
        mid(f, pm, MINCHO, 210.0, "警告", 330.0, if k < 1.25 { [0, 0, 0] } else { t.err }, (warn_a * 255.0) as u8);
    }
    // hazard tape top and bottom
    if k > 0.2 {
        let o = (k * 90.0) % 22.0;
        hazard_off(pm, x0, 16.0 + sy, w - x0, 26.0, t.warn, [0, 0, 0], o);
        hazard_off(pm, x0, h - 42.0 + sy, w - x0, 26.0, t.warn, [0, 0, 0], 22.0 - o);
    }

    // 2. the title card, a turning emblem, the countdown
    let launch = k > 4.45;
    let dimmed = if launch { 60 } else { 255 };
    if k > 1.3 {
        let g = ease_out(((k - 1.3) / 0.4).clamp(0.0, 1.0));
        at(f, pm, MINCHO, 26.0, "第二衝撃", 34.0, 92.0, t.accent, (g * dimmed as f32) as u8);
        at(f, pm, MINCHO, 62.0, "SECOND", 30.0, 156.0, t.text, (g * dimmed as f32) as u8);
        at(f, pm, MINCHO, 62.0, "IMPACT", 30.0, 216.0, t.text, (g * dimmed as f32) as u8);
        let (cx, cy) = (610.0 + sx, 236.0 + sy);
        for (n, (r, turn)) in [(96.0, k * 30.0), (70.0, -k * 55.0), (44.0, k * 90.0)].into_iter().enumerate() {
            if let Some(p) = polyline(&hexagon(cx, cy, r * g, turn)) {
                stroke(pm, &p, if n == 2 { t.ok } else { t.accent }, if launch { 50 } else { 170 }, 1.5, false);
            }
        }
    }
    if (2.0..4.1).contains(&k) {
        let n = 3 - ((k - 2.0) / 0.7) as i32;
        let s = n.max(1).to_string();
        let sw = f.width(CONDENSED, 150.0, &s);
        at(f, pm, CONDENSED, 150.0, &s, 610.0 - sw / 2.0, 290.0, t.err, 255);
    }

    // 3. the log and the sync rate
    let lines = ["EMERGENCY OVERRIDE  緊急", "PILOT LINK  OK", "SYNC START  同期開始", "ALL SYSTEMS TO CONSOLE  全系統切替", "SAFETY LOCKS  RELEASED", "LAUNCH  発進"];
    for (i, l) in lines.iter().enumerate() {
        let start = 1.6 + i as f32 * 0.42;
        if k < start {
            break;
        }
        let typed = (((k - start) / 0.2).clamp(0.0, 1.0) * l.chars().count() as f32) as usize;
        let shown: String = l.chars().take(typed.max(1)).collect();
        at(f, pm, MONO, 12.0, &shown, 34.0, 268.0 + i as f32 * 20.0, if i == 5 { t.ok } else { t.dim }, dimmed);
    }
    if k > 2.4 {
        let p = 1.0 - (1.0 - ((k - 2.4) / 2.0).clamp(0.0, 1.0)).powi(3);
        let pct = format!("{:.1}%", p * 100.0);
        let pw = f.width(CONDENSED, 56.0, &pct);
        at(f, pm, CONDENSED, 56.0, &pct, w - 40.0 - pw, 400.0, t.ok, dimmed);
        let lw = f.width(MINCHO, 13.0, "同期率 // SYNC");
        at(f, pm, MINCHO, 13.0, "同期率 // SYNC", w - 40.0 - lw, 420.0, t.ok, dimmed);
    }

    // 4. launch
    if launch && k < 5.6 {
        let g = ease_out(((k - 4.45) / 0.35).clamp(0.0, 1.0));
        let size = 260.0 - 90.0 * g;
        for (d, a) in [(10.0, 40u8), (5.0, 70)] {
            for (dx, dy) in [(-d, 0.0), (d, 0.0), (0.0, -d), (0.0, d)] {
                let sw = f.width(MINCHO, size, "発進");
                f.draw_ex(pm, MINCHO, size, "発進", (w - sw) / 2.0 + dx + sx, 300.0 + dy + sy, t.accent, a, clip);
            }
        }
        mid(f, pm, MINCHO, size, "発進", 300.0, [255, 255, 255], (g * 255.0) as u8);
    }
    // 5. white out
    if (5.15..5.9).contains(&k) {
        let a = if k < 5.3 { (k - 5.15) / 0.15 } else { 1.0 - (k - 5.3) / 0.6 };
        rect(pm, x0, 0.0, w - x0, h, [255, 255, 255], (a.clamp(0.0, 1.0) * 255.0) as u8);
    }
}

/// A chamfered panel outline (corners cut at 45°), filled.
fn chamfer(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, cut: f32, fill_c: Rgb, fa: u8, edge: Rgb, ea: u8, width: f32) {
    let pts = [(x + cut, y), (x + w - cut, y), (x + w, y + cut), (x + w, y + h - cut), (x + w - cut, y + h), (x + cut, y + h), (x, y + h - cut), (x, y + cut), (x + cut, y)];
    if let Some(p) = polyline(&pts) {
        fill(pm, &p, fill_c, fa);
        stroke(pm, &p, edge, ea, width, false);
    }
}

fn bot_status(state: &str) -> &'static str {
    match state {
        "listening" => "RECEIVING",
        "thinking" => "PROCESSING",
        "talking" => "TRANSMITTING",
        "error" => "NO LINK",
        "starting" => "WAKING",
        _ => "STANDING BY",
    }
}

/// The Bots screen as a consensus console: up to three units side by side (the one you're
/// talking to lit, its state animated), and the conversation as a comms log under them.
pub fn bot(f: &mut Fonts, ui: &Ui, w: &perch_proto::Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let s = secs(ui, now);
    let [x, y, wd, ht] = r;
    let state = w.state.as_str();
    let n = w.items.len();
    let sel = w.sel.unwrap_or(0) as usize;
    // which units are on the console: all of up to three, else the one picked and its neighbours
    let shown: Vec<usize> = if n == 0 {
        vec![usize::MAX]
    } else if n <= 3 {
        (0..n).collect()
    } else {
        vec![(sel + n - 1) % n, sel % n, (sel + 1) % n]
    };
    let (py, ph) = (y + 6.0, 150.0);
    let right = t.right_limit(py, py + ph).min(x + wd) - 8.0;
    let gap = 10.0;
    let k = shown.len() as f32;
    let pw = ((right - x - 8.0) - gap * (k - 1.0)) / k;
    for (slot, &i) in shown.iter().enumerate() {
        let px = x + 8.0 + slot as f32 * (pw + gap);
        let picked = n == 0 || i == sel % n.max(1);
        let item = w.items.get(i);
        let tone = item.and_then(|it| crate::theme::parse_hex(&it.tone)).unwrap_or(t.accent);
        let name = if picked && !w.label.is_empty() { w.label.clone() } else { item.map(|it| it.label.clone()).unwrap_or_else(|| "UNIT".into()) };
        let pulse = 0.5 + 0.5 * (s * 2.4).sin();
        if picked {
            chamfer(pm, px, py, pw, ph, 14.0, crate::theme::mix(t.surface, t.accent, 0.10 + 0.08 * pulse), 255, t.accent, 255, 2.0);
        } else {
            chamfer(pm, px, py, pw, ph, 14.0, t.surface, 255, t.line, 255, 1.0);
        }
        f.draw(pm, MONO, 9.0, &format!("UNIT-{:02}", if n == 0 { 1 } else { i + 1 }), px + 14.0, py + 18.0, t.faint);
        rect(pm, px + pw - 22.0, py + 10.0, 10.0, 10.0, tone, 255);
        let nm = f.fit(CONDENSED, 32.0, &name.to_uppercase(), pw - 28.0);
        f.draw(pm, CONDENSED, 32.0, &nm, px + 14.0, py + 54.0, if picked { t.text } else { t.dim });
        if let Some(it) = item.filter(|it| !it.sub.is_empty()) {
            let sub = f.fit(MONO, 10.0, &it.sub.to_uppercase(), pw - 28.0);
            f.draw(pm, MONO, 10.0, &sub, px + 14.0, py + 72.0, t.faint);
        }
        let (word, wc) = if !picked {
            ("STANDBY", t.faint)
        } else {
            let c = match state {
                "error" => t.err,
                "" | "idle" => t.ok,
                _ => t.accent,
            };
            (bot_status(state), c)
        };
        let on = !picked || !matches!(state, "listening" | "error") || blink(s, 0.6, 0.65);
        if on {
            f.draw(pm, CONDENSED, 24.0, word, px + 14.0, py + 104.0, wc);
        }
        // the lit unit's activity strip
        let (sx, sy, sw, sh) = (px + 14.0, py + 116.0, pw - 28.0, ph - 126.0);
        rect(pm, sx, sy, sw, sh, t.bg, 255);
        if picked {
            match state {
                "listening" => {
                    let bars = 18;
                    let bw = sw / bars as f32;
                    for b in 0..bars {
                        let v = 0.2 + 0.8 * ((s * 7.0 + b as f32 * 1.7).sin() * (s * 3.1 + b as f32 * 0.6).cos()).abs();
                        let hh = v * (sh - 2.0);
                        rect(pm, sx + b as f32 * bw + 1.0, sy + sh - 1.0 - hh, bw - 2.0, hh, t.ok, 255);
                    }
                }
                "thinking" | "starting" => {
                    let cols = (sw / 22.0) as usize;
                    for c in 0..cols {
                        let row = ((s * 6.0) as usize + c * 3) % 9;
                        let code = format!("{:02X}", hash(&format!("{c}{row}")) & 0xff);
                        f.draw(pm, MONO, 9.0, &code, sx + 2.0 + c as f32 * 22.0, sy + sh - 3.0, if (c + row) % 4 == 0 { t.accent } else { t.faint });
                    }
                }
                "talking" => {
                    let pts: Vec<(f32, f32)> = (0..=40)
                        .map(|i| {
                            let p = i as f32 * 0.5 - s * 9.0;
                            (sx + sw * i as f32 / 40.0, sy + sh / 2.0 + (sh / 2.0 - 2.0) * (p.sin() * (s * 5.0 + i as f32 * 0.3).sin()))
                        })
                        .collect();
                    if let Some(p) = polyline(&pts) {
                        stroke(pm, &p, t.accent, 255, 1.5, false);
                    }
                }
                "error" => hazard_off(pm, sx, sy, sw, sh, t.err, t.bg, (s * 30.0) % 22.0),
                _ => {
                    let kx = sx + ((s / 2.5).fract()) * sw;
                    rect(pm, sx, sy + sh / 2.0, sw, 1.0, t.ok, 90);
                    rect(pm, kx, sy + 1.0, 2.0, sh - 2.0, t.ok, 200);
                }
            }
        }
    }

    // the comms log
    let (lx, ly) = (x + 8.0, py + ph + 12.0);
    let (lw, lh) = (x + wd - 8.0 - lx, y + ht - 26.0 - ly);
    rect(pm, lx, ly, lw, lh, t.bg, 255);
    rect(pm, lx, ly, lw, 1.0, t.line, 255);
    rect(pm, lx, ly + lh - 1.0, lw, 1.0, t.line, 255);
    let me = if w.label.is_empty() { "UNIT".to_string() } else { w.label.to_uppercase() };
    f.draw(pm, MONO, 10.0, &format!("COMMS LOG // {me}"), lx + 8.0, ly + 14.0, t.dim);
    let mut entries: Vec<(String, String, Rgb)> = w
        .lines
        .iter()
        .map(|l| match l.label.as_str() {
            "you" => ("YOU".to_string(), l.sub.clone(), t.dim),
            "tool" => ("TOOL".to_string(), l.sub.clone(), t.faint),
            _ => (me.clone(), l.sub.clone(), t.text),
        })
        .collect();
    let reply = w.text.trim();
    if !reply.is_empty() && entries.last().map_or(true, |e| e.1.trim() != reply) {
        entries.push((me.clone(), reply.to_string(), t.text));
    }
    if entries.is_empty() && !w.sub.is_empty() {
        entries.push(("YOU".into(), w.sub.trim_start_matches("You: ").to_string(), t.dim));
    }
    let tx = lx + 70.0;
    let maxw = lx + lw - 10.0 - tx;
    let mut rows: Vec<(Option<(String, Rgb)>, String, Rgb)> = Vec::new();
    for (who, text, c) in entries {
        for (k, line) in f.wrap(MONO, 13.0, &text, maxw).into_iter().enumerate() {
            rows.push((if k == 0 { Some((who.clone(), c)) } else { None }, line, c));
        }
    }
    let fit = ((lh - 30.0) / 18.0).floor().max(1.0) as usize;
    let start = rows.len().saturating_sub(fit);
    let mut yy = ly + 36.0;
    if rows.is_empty() {
        if blink(s, 1.2, 0.7) {
            f.draw(pm, MONO, 13.0, "HOLD BACK TO TRANSMIT_", lx + 10.0, yy, t.dim);
        }
    }
    for (who, line, c) in &rows[start..] {
        if let Some((name, nc)) = who {
            let tag = f.fit(MONO, 11.0, name, 60.0);
            f.draw(pm, MONO, 11.0, &tag, lx + 10.0, yy, if *nc == t.text { t.accent } else { *nc });
        }
        f.draw(pm, MONO, 13.0, line, tx, yy, *c);
        yy += 18.0;
    }
    if state == "talking" && blink(s, 0.5, 0.5) {
        if let Some((_, last, _)) = rows.last() {
            let lw = f.width(MONO, 13.0, last);
            rect(pm, tx + lw + 3.0, yy - 18.0 - 10.0, 7.0, 12.0, t.accent, 255);
        }
    }
    f.draw(pm, MONO, 9.0, "KNOB  SELECT UNIT   //   HOLD BACK  TRANSMIT   //   PRESS  FULL LOG", lx, y + ht - 9.0, t.faint);
}

fn fmt_t(s: f32) -> String {
    let s = s.max(0.0) as u32;
    format!("{:02}:{:02}", s / 60, s % 60)
}

/// Now Playing as a signal console: the cover under a crosshair and a sweeping scan, the track in
/// tall caps, the visualiser as a scope with caution and danger zones, a segmented timeline with
/// time codes, and angular controls. Same places as the normal player, so taps land the same.
pub fn player(f: &mut Fonts, ui: &Ui, sid: &str, w: &perch_proto::Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let s = secs(ui, now);
    let [x, y, wd, ht] = r;
    let g = crate::render::np_geom(w, r);
    let playing = w.playing == Some(true);
    let has = !w.text.is_empty();
    crate::render::panel(pm, t, x, y, wd, ht);

    // the cover
    let [ax, ay, art, _] = g.art;
    match ui.images.get(&w.image) {
        Some(i) => image_rrect(pm, &i.pm, ax, ay, art, art, 0.0, 1.0),
        None => {
            rect(pm, ax, ay, art, art, t.raised, 255);
            f.centered(pm, CONDENSED, 30.0, "NO IMAGE", ax + art / 2.0, ay + art / 2.0 + 10.0, t.faint);
        }
    }
    rect(pm, ax, ay + art / 2.0, art, 1.0, t.accent, 80);
    rect(pm, ax + art / 2.0, ay, 1.0, art, t.accent, 80);
    stroke_rrect(pm, ax + art / 2.0 - 18.0, ay + art / 2.0 - 18.0, 36.0, 36.0, 0.0, t.accent, 120, 1.0);
    if playing {
        let k = (s / 3.2).fract();
        rect(pm, ax, ay + k * (art - 2.0), art, 2.0, t.ok, 150);
    }
    for (bx, by, bw, bh) in [(ax - 4.0, ay - 4.0, 24.0, 3.0), (ax - 4.0, ay - 4.0, 3.0, 24.0), (ax + art - 20.0, ay - 4.0, 24.0, 3.0), (ax + art + 1.0, ay - 4.0, 3.0, 24.0), (ax - 4.0, ay + art + 1.0, 24.0, 3.0), (ax - 4.0, ay + art - 20.0, 3.0, 24.0), (ax + art - 20.0, ay + art + 1.0, 24.0, 3.0), (ax + art + 1.0, ay + art - 20.0, 3.0, 24.0)] {
        rect(pm, bx, by, bw, bh, t.accent, 255);
    }
    rect(pm, ax, ay, art, 17.0, t.bg, 210);
    let src = w.label.split('·').next().unwrap_or("").trim().to_uppercase();
    let src = if src.is_empty() { "NONE".to_string() } else { src };
    f.draw(pm, MONO, 9.0, &format!("SIGNAL SOURCE // {src}"), ax + 6.0, ay + 12.0, t.dim);

    // words
    let tx = g.tx;
    let edge = x + wd - 20.0;
    let lim = |yy0: f32, yy1: f32| t.right_limit(yy0, yy1).min(edge) - tx;
    let ly = ay + 16.0;
    let (word, wc) = if !has { ("IDLE", t.faint) } else if playing { ("LIVE", t.ok) } else { ("HOLD", t.warn) };
    let cw = cell(f, pm, tx, ly - 12.0, word, !playing || blink(s, 1.0, 0.7), wc, t.bg, wc);
    let label = f.fit(MONO, 10.0, &w.label.to_uppercase(), lim(ly - 12.0, ly) - cw - 12.0);
    f.draw(pm, MONO, 10.0, &label, tx + cw + 8.0, ly, t.dim);
    let title = if has { w.text.to_uppercase() } else { "NO SIGNAL".into() };
    let (tsize, ty) = (44.0, ay + 66.0);
    let tw = lim(ty - 36.0, ty + 6.0);
    let tlen = f.width(CONDENSED, tsize, &title);
    let clip = (tx as i32, (ty - 44.0) as i32, (tx + tw) as i32, (ty + 10.0) as i32);
    if tlen > tw && playing {
        let span = tlen + 60.0;
        let off = ((s - 2.0).max(0.0) * 40.0) % span;
        f.draw_ex(pm, CONDENSED, tsize, &title, tx - off, ty, t.text, 255, clip);
        f.draw_ex(pm, CONDENSED, tsize, &title, tx - off + span, ty, t.text, 255, clip);
    } else {
        let tt = f.fit(CONDENSED, tsize, &title, tw);
        f.draw(pm, CONDENSED, tsize, &tt, tx, ty, t.text);
    }
    if !w.sub.is_empty() {
        let a = f.fit(CONDENSED, 24.0, &w.sub.to_uppercase(), lim(ty + 10.0, ty + 32.0));
        f.draw(pm, CONDENSED, 24.0, &a, tx, ty + 30.0, t.dim);
    }
    if let Some(it) = w.items.first() {
        let a = f.fit(MONO, 12.0, &it.label.to_uppercase(), lim(ty + 40.0, ty + 54.0));
        f.draw(pm, MONO, 12.0, &a, tx, ty + 52.0, t.faint);
    }

    // the scope
    let top = ay + 140.0;
    let bottom = g.seek[1] - 24.0;
    let right = g.seek[0] + g.seek[2];
    if bottom - top >= 30.0 {
        let (sx, sw, sh) = (tx, right - tx, bottom - top);
        rect(pm, sx, top, sw, sh, t.bg, 255);
        for (yy, a) in [(top, 255u8), (bottom - 1.0, 255)] {
            rect(pm, sx, yy, sw, 1.0, t.line, a);
        }
        rect(pm, sx, top, 1.0, sh, t.line, 255);
        rect(pm, sx + sw - 1.0, top, 1.0, sh, t.line, 255);
        let mut gx = sx + 40.0;
        while gx < sx + sw {
            rect(pm, gx, top + 1.0, 1.0, sh - 2.0, t.line, 90);
            gx += 40.0;
        }
        let lvl = |v: f32| bottom - 2.0 - v * (sh - 4.0);
        rect(pm, sx + 1.0, lvl(0.6), sw - 2.0, 1.0, t.warn, 120);
        rect(pm, sx + 1.0, lvl(0.85), sw - 2.0, 1.0, t.err, 150);
        f.right(pm, MONO, 8.0, "CAUTION", sx + sw - 4.0, lvl(0.6) - 2.0, t.warn);
        f.right(pm, MONO, 8.0, "DANGER", sx + sw - 4.0, lvl(0.85) - 2.0, t.err);
        if playing && !w.values.is_empty() {
            let n = w.values.len();
            let gap = 3.0;
            let bw = ((sw - 60.0) - gap * (n as f32 - 1.0)) / n as f32;
            for (i, v) in w.values.iter().enumerate() {
                let v = v.clamp(0.0, 1.0);
                let bx = sx + 4.0 + i as f32 * (bw + gap);
                let mut yy = bottom - 6.0;
                let mut lv = 0.0;
                while lv < v {
                    let c = if lv >= 0.85 { t.err } else if lv >= 0.6 { t.warn } else { t.ok };
                    rect(pm, bx, yy, bw, 3.0, c, 255);
                    yy -= 5.0;
                    lv += 5.0 / (sh - 4.0);
                }
            }
        } else {
            let mid = top + sh / 2.0;
            let pts: Vec<(f32, f32)> = (0..=60)
                .map(|i| {
                    let p = i as f32 * 1.9 + s * 23.0;
                    (sx + 2.0 + (sw - 4.0) * i as f32 / 60.0, mid + 1.5 * (p.sin() * (p * 0.37).cos()))
                })
                .collect();
            if let Some(p) = polyline(&pts) {
                stroke(pm, &p, t.faint, 220, 1.0, false);
            }
            if blink(s, 1.4, 0.6) {
                f.draw(pm, MONO, 11.0, if playing { "NO SIGNAL // AUDIO CAPTURE OFF" } else { "NO SIGNAL" }, sx + 10.0, top + 16.0, t.faint);
            }
        }
    }

    // the timeline
    let dur = w.max.unwrap_or(0.0);
    let [px, py, pw, _] = g.seek;
    let segs = (pw / 10.0) as usize;
    let pos = if dur > 0.0 { ui.media_position(sid, w, now) } else { 0.0 };
    let frac = if dur > 0.0 { (pos / dur).clamp(0.0, 1.0) } else { 0.0 };
    let lit = (frac * segs as f32) as usize;
    for i in 0..segs {
        let c = if i < lit { t.accent } else if i == lit && dur > 0.0 && (blink(s, 0.5, 0.5) || !playing) { t.text } else { t.raised };
        rect(pm, px + i as f32 * 10.0, py - 2.0, 8.0, 10.0, c, 255);
    }
    if dur > 0.0 {
        f.draw(pm, MONO, 13.0, &format!("T+{}", fmt_t(pos)), px, py + 28.0, t.dim);
        f.right(pm, MONO, 13.0, &format!("T-{}", fmt_t(dur - pos)), px + pw, py + 28.0, t.dim);
    }

    // controls: angular boxes in the same places as the normal player's
    for (name, z) in &g.row {
        let (bx, by, bw, bh) = (z[0] + 4.0, z[1] + 14.0, z[2] - 8.0, z[3] - 28.0);
        let (cx, cy) = (bx + bw / 2.0, by + bh / 2.0);
        let c = if has { t.text } else { t.faint };
        match *name {
            "toggle" => {
                chamfer(pm, bx, by, bw, bh, 10.0, if has { t.accent } else { t.raised }, 255, t.accent, 255, 1.0);
                let ink = if has { t.bg } else { t.faint };
                if playing {
                    rect(pm, cx - 11.0, cy - 13.0, 8.0, 26.0, ink, 255);
                    rect(pm, cx + 3.0, cy - 13.0, 8.0, 26.0, ink, 255);
                } else {
                    poly(pm, &[(cx - 9.0, cy - 15.0), (cx - 9.0, cy + 15.0), (cx + 15.0, cy)], ink, 255);
                }
            }
            "prev" | "next" => {
                chamfer(pm, bx, by, bw, bh, 8.0, t.surface, 255, t.line, 255, 1.0);
                let d = if *name == "next" { 1.0 } else { -1.0 };
                poly(pm, &[(cx - 9.0 * d, cy - 11.0), (cx - 9.0 * d, cy + 11.0), (cx + 9.0 * d, cy)], c, 255);
                rect(pm, cx + 10.0 * d - 1.5, cy - 11.0, 3.0, 22.0, c, 255);
            }
            "shuffle" | "repeat" => {
                let (word, on) = if *name == "shuffle" {
                    (if w.shuffle == "smart" { "SMART" } else { "SHUF" }, w.shuffle != "off" && !w.shuffle.is_empty())
                } else {
                    (if w.repeat == "one" { "RPT 1" } else { "RPT" }, w.repeat != "off" && !w.repeat.is_empty())
                };
                chamfer(pm, bx, by, bw, bh, 8.0, if on { t.ok } else { t.surface }, 255, if on { t.ok } else { t.line }, 255, 1.0);
                f.centered(pm, MONO, 11.0, word, cx, cy + 4.0, if on { t.bg } else { t.dim });
            }
            _ => {}
        }
    }
    for (name, z) in &g.under {
        chamfer(pm, z[0], z[1], z[2], z[3], 8.0, t.surface, 255, t.line, 255, 1.0);
        let label = match *name {
            "library" => "LIBRARY",
            _ if w.style == "retro" => "MODERN",
            _ => "RETRO",
        };
        f.centered(pm, CONDENSED, 20.0, label, z[0] + z[2] / 2.0, z[1] + z[3] / 2.0 + 7.0, t.text);
    }

    // volume: a segmented meter over the cover while it changes
    if let (Some(level), Some(age)) = (w.level, ui.level_age(sid, &w.id, now)) {
        if age < 1.5 {
            let a = ((1.5 - age) / 0.3).clamp(0.0, 1.0);
            rect(pm, ax, ay + art / 2.0 - 46.0, art, 92.0, t.bg, (a * 220.0) as u8);
            let v = format!("VOL {:.0}", level.clamp(0.0, 1.0) * 100.0);
            let vw = f.width(CONDENSED, 40.0, &v);
            f.draw_ex(pm, CONDENSED, 40.0, &v, ax + (art - vw) / 2.0, ay + art / 2.0 + 4.0, t.text, (a * 255.0) as u8, (0, 0, W as i32, H as i32));
            let n = 20;
            let sw = (art - 40.0) / n as f32;
            for i in 0..n {
                let on = (i as f32) < level * n as f32;
                rect(pm, ax + 20.0 + i as f32 * sw, ay + art / 2.0 + 18.0, sw - 2.0, 12.0, if on { t.accent } else { t.raised }, (a * 255.0) as u8);
            }
        }
    }
}

/// Lists (Settings, the Notification Center, the library, issues) as a terminal index: numbered
/// chamfered rows, the picked one lit with a cursor, tabs as angular cells. Same geometry as the
/// normal list, so touch and the knob land the same.
pub fn menu(f: &mut Fonts, ui: &Ui, sid: &str, w: &perch_proto::Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let s = secs(ui, now);
    let g = crate::render::menu_geom(t, w, r);
    let active = w.tab.unwrap_or(0) as usize;
    for (i, (z, label)) in g.tabs.iter().zip(&w.tabs).enumerate() {
        let on = i == active;
        chamfer(pm, z[0], z[1], z[2], z[3], 10.0, if on { t.accent } else { t.surface }, 255, if on { t.accent } else { t.line }, 255, 1.0);
        f.draw(pm, MONO, 9.0, &format!("{:02}", i + 1), z[0] + 10.0, z[1] + 14.0, if on { t.bg } else { t.faint });
        let lab = f.fit(CONDENSED, 22.0, &label.to_uppercase(), z[2] - 20.0);
        f.centered(pm, CONDENSED, 22.0, &lab, z[0] + z[2] / 2.0, z[1] + z[3] / 2.0 + 9.0, if on { t.bg } else { t.dim });
    }
    let n = w.items.len();
    let [lx0, ly0, lw0, lh0] = g.list;
    if n == 0 {
        let msg = if w.text.is_empty() { "NO ENTRIES" } else { w.text.as_str() };
        let on = blink(s, 1.2, 0.7);
        if on {
            f.centered(pm, MONO, 15.0, &msg.to_uppercase(), lx0 + lw0 / 2.0, ly0 + lh0 / 2.0, t.dim);
        }
        return;
    }
    let st = ui.menu_state(sid, w);
    let sel = st.sel.min(n - 1);
    let top = crate::render::menu_top(sel, st.top, g.visible, n);
    for i in top..(top + g.visible).min(n) {
        let it = &w.items[i];
        let ry = ly0 + (i - top) as f32 * g.row_h;
        let rh = g.row_h - 6.0;
        let rw = t.right_limit(ry, ry + rh).min(lx0 + lw0) - lx0;
        let picked = i == sel;
        if picked {
            chamfer(pm, lx0, ry, rw, rh, 10.0, crate::theme::mix(t.surface, t.accent, 0.16), 255, t.accent, 255, 2.0);
            if blink(s, 0.8, 0.6) {
                rect(pm, lx0 + 8.0, ry + 14.0, 5.0, rh - 28.0, t.accent, 255);
            }
        } else {
            chamfer(pm, lx0, ry, rw, rh, 10.0, t.surface, 255, t.line, 255, 1.0);
        }
        f.draw(pm, MONO, 11.0, &format!("{:02}", i + 1), lx0 + 20.0, ry + rh / 2.0 + 4.0, if picked { t.accent } else { t.faint });
        let mut tx = lx0 + 48.0;
        if !it.tone.is_empty() {
            rect(pm, tx, ry + rh / 2.0 - 5.0, 10.0, 10.0, t.tone_or(&it.tone, t.dim), 255);
            tx += 20.0;
        }
        let vw = if it.value.is_empty() { 0.0 } else { f.width(MONO, 14.0, &it.value.to_uppercase()) + 16.0 };
        if vw > 0.0 {
            f.right(pm, MONO, 14.0, &it.value.to_uppercase(), lx0 + rw - 18.0, ry + rh / 2.0 + 5.0, if picked { t.text } else { t.dim });
        }
        let avail = lx0 + rw - 18.0 - vw - tx;
        let lab = f.fit(CONDENSED, 24.0, &it.label.to_uppercase(), avail);
        if it.sub.is_empty() {
            f.draw(pm, CONDENSED, 24.0, &lab, tx, ry + rh / 2.0 + 8.0, if picked { t.text } else { t.dim });
        } else {
            f.draw(pm, CONDENSED, 24.0, &lab, tx, ry + 28.0, if picked { t.text } else { t.dim });
            let sub = f.fit(MONO, 12.0, &it.sub.to_uppercase(), avail);
            f.draw(pm, MONO, 12.0, &sub, tx, ry + 48.0, t.faint);
        }
    }
    if n > g.visible {
        let track = lh0 - 6.0;
        let segs = 12;
        let sh = track / segs as f32;
        let first = (top as f32 / n as f32 * segs as f32) as usize;
        let last = (((top + g.visible) as f32 / n as f32) * segs as f32).ceil() as usize;
        for k in 0..segs {
            let on = k >= first && k < last.max(first + 1);
            rect(pm, W as f32 - 10.0, ly0 + k as f32 * sh, 5.0, sh - 2.0, if on { t.accent } else { t.raised }, 255);
        }
    }
}

/// The standby clock in overhaul mode: the time as a huge readout between hazard bands, the date,
/// and the link state. It redraws once a second, so nothing here sweeps.
pub fn standby_clock(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant, hms: Option<(i64, i64, i64)>, date: &str) {
    let t = &ui.theme;
    let (w, h) = (W as f32, H as f32);
    hazard_off(pm, 0.0, 0.0, w, 16.0, t.warn, t.bg, 0.0);
    hazard_off(pm, 0.0, h - 16.0, w, 16.0, t.warn, t.bg, 11.0);
    f.draw(pm, MONO, 12.0, "STANDBY MODE  //  LINK SECURE", 24.0, 42.0, t.dim);
    let right = t.right_limit(60.0, 400.0).min(w) - 24.0;
    let Some((hh, mm, ss)) = hms else {
        f.draw(pm, CONDENSED, 40.0, "AWAITING TIME SIGNAL", 24.0, h / 2.0, t.faint);
        return;
    };
    let s = format!("{hh:02}:{mm:02}");
    let size = f.shrink_to_fit(CONDENSED, 230.0, 80.0, &s, right - 24.0 - 120.0);
    let tw = f.width(CONDENSED, size, &s);
    let x0 = 24.0 + ((right - 24.0) - (tw + 110.0)) / 2.0;
    let base = h / 2.0 + size * 0.36;
    f.draw(pm, CONDENSED, size, &s, x0, base, t.text);
    let sec = format!("{ss:02}");
    f.draw(pm, CONDENSED, 72.0, &sec, x0 + tw + 18.0, base, t.accent);
    f.draw(pm, MONO, 11.0, "SEC", x0 + tw + 22.0, base - 70.0, t.faint);
    // the minute as sixty cells
    let (cx, cy, cw) = (x0, base + 26.0, (tw + 110.0) / 60.0);
    for k in 0..60 {
        let on = k <= ss;
        rect(pm, cx + k as f32 * cw, cy, cw - 2.0, 8.0, if on { t.accent } else { t.raised }, 255);
    }
    f.draw(pm, MONO, 18.0, &date.to_uppercase(), x0, cy + 40.0, t.dim);
    let mut x = 24.0;
    for (word, c) in [("LINK", if ui.hub { t.ok } else { t.err }), ("SYNC", t.ok), ("PWR", t.dim)] {
        x += cell(f, pm, x, h - 44.0, word, true, c, t.bg, t.faint) + 6.0;
    }
    let _ = now;
    f.right(pm, MONO, 11.0, "TOUCH OR PRESS TO RESUME", w - 24.0, h - 32.0, t.faint);
}
