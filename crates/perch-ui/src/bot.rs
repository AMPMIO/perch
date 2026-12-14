//! The `bot` widget: one agent with a face that shows what it's doing (idle, listening,
//! thinking, talking, error), its last exchange, and dots for the other bots in the roster.
//! The device animates the face itself; modules only send the state.

use std::sync::OnceLock;
use std::time::Instant;

use perch_proto::Widget;
use tiny_skia::Pixmap;

use crate::draw::*;
use crate::state::Ui;
use crate::text::{Fonts, BOLD, SANS};
use crate::theme::{mix, parse_hex, Rgb, Theme};

/// States that move, so the device keeps redrawing while one is showing.
pub fn animating(w: &Widget) -> bool {
    matches!(w.state.as_str(), "thinking" | "talking" | "listening" | "starting")
}

pub(crate) fn phase(now: Instant) -> f32 {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    now.saturating_duration_since(*ORIGIN.get_or_init(|| now)).as_secs_f32()
}

pub(crate) fn status_word(state: &str) -> &'static str {
    match state {
        "thinking" => "Thinking…",
        "talking" => "Talking",
        "listening" => "Listening…",
        "error" => "Can't reach it",
        "starting" => "Waking up…",
        _ => "Ready",
    }
}

pub fn draw(f: &mut Fonts, ui: &Ui, w: &Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let [x, y, wd, ht] = r;
    let c: Rgb = parse_hex(&w.tone).unwrap_or(t.accent);
    let ph = phase(now);
    let state = w.state.as_str();
    crate::render::panel(pm, t, x, y, wd, ht);

    // split: the face on the left, the conversation on the right
    let split = !w.lines.is_empty() && wd > 560.0;
    let lw = (wd * 0.36).clamp(220.0, 300.0);

    // ---- the face
    let rad = if split { (ht * 0.22).min(86.0) } else { (ht * 0.27).min(110.0) };
    let cx = if split { x + lw / 2.0 } else { x + 34.0 + rad + 14.0 };
    let cy = if split { y + ht * 0.36 } else { y + ht * 0.47 };
    face(pm, t, w, c, cx, cy, rad, ph);

    // roster dots under the face
    let n = w.items.len();
    let sel = w.sel.unwrap_or(0) as usize;
    let dy = y + ht - 24.0;
    if n > 1 && n <= 9 {
        let gap = 22.0;
        let x0 = cx - gap * (n as f32 - 1.0) / 2.0;
        for (i, it) in w.items.iter().enumerate() {
            let col = parse_hex(&it.tone).unwrap_or(t.dim);
            if i == sel {
                circle(pm, x0 + gap * i as f32, dy, 7.0, col, 255);
            } else {
                circle(pm, x0 + gap * i as f32, dy, 4.5, mix(col, t.surface, 0.45), 255);
            }
        }
    } else if n > 9 {
        f.centered(pm, SANS, 14.0, &format!("{} / {n}", sel + 1), cx, dy + 5.0, t.dim);
    }

    if split {
        // name and state under the face
        let name = if w.label.is_empty() { "Bot" } else { w.label.as_str() };
        let shown = if t.caps { name.to_uppercase() } else { name.to_string() };
        let size = f.shrink_to_fit(t.display, if t.display == BOLD { 28.0 } else { 34.0 }, 18.0, &shown, lw - 30.0);
        f.centered(pm, t.display, size, &shown, cx, cy + rad + 52.0, t.text);
        let word = status_word(state);
        let kind = w.items.get(sel).map(|i| i.sub.clone()).unwrap_or_default();
        let line = if kind.is_empty() { word.to_string() } else { format!("{word} · {kind}") };
        let line = f.fit(SANS, 14.0, &line, lw - 30.0);
        f.centered(pm, SANS, 14.0, &line, cx, cy + rad + 76.0, t.dim);
        rect(pm, x + lw, y + 18.0, 1.0, ht - 36.0, t.line, 255);
        transcript(f, ui, w, [x + lw + 16.0, y + 16.0, x + wd - 14.0, y + ht - 16.0], c, pm);
        return;
    }

    // ---- words
    let tx = cx + rad + 44.0;
    let right = |y0: f32, y1: f32| t.right_limit(y0, y1).min(x + wd - 22.0);
    let mut by = y + 58.0;
    let name = if w.label.is_empty() { "Bot" } else { w.label.as_str() };
    let shown = if t.caps { name.to_uppercase() } else { name.to_string() };
    let big = if t.display == BOLD { 34.0 } else { 40.0 };
    let size = f.shrink_to_fit(t.display, big, 22.0, &shown, right(by - 30.0, by) - tx);
    f.draw(pm, t.display, size, &shown, tx, by, t.text);
    by += 30.0;
    let kind = w.items.get(sel).map(|i| i.sub.clone()).unwrap_or_default();
    let word = status_word(state);
    let dot = if state == "idle" || state.is_empty() { t.ok } else if state == "error" { t.err } else { c };
    circle(pm, tx + 5.0, by - 5.0, 5.0, dot, 255);
    let line = if kind.is_empty() { word.to_string() } else { format!("{word}  ·  {kind}") };
    let line = f.fit(SANS, 15.0, &line, right(by - 16.0, by) - tx - 18.0);
    f.draw(pm, SANS, 15.0, &line, tx + 18.0, by, t.dim);
    by += 30.0;

    if !w.sub.is_empty() {
        for l in f.wrap(SANS, 16.0, &w.sub, right(by - 16.0, by + 24.0) - tx).into_iter().take(2) {
            f.draw(pm, SANS, 16.0, &l, tx, by, t.faint);
            by += 22.0;
        }
        by += 8.0;
    }

    let hint_y = y + ht - 18.0;
    let bottom = hint_y - 24.0;
    let reply = w.text.trim();
    if !reply.is_empty() {
        let maxw = right(by - 20.0, bottom) - tx;
        let lines = f.wrap(SANS, 19.0, reply, maxw);
        let fit = (((bottom - by) / 26.0).floor().max(1.0)) as usize;
        // while it's talking show the newest words; once done, the start of the answer
        let (shown, cut_top) = if lines.len() <= fit {
            (lines, false)
        } else if state == "talking" {
            (lines[lines.len() - (fit - 1)..].to_vec(), true)
        } else {
            let mut v = lines[..fit].to_vec();
            if let Some(last) = v.last_mut() {
                *last = format!("{}…", last.trim_end());
            }
            (v, false)
        };
        if cut_top {
            f.draw(pm, SANS, 19.0, "…", tx, by, t.faint);
            by += 26.0;
        }
        for l in shown {
            f.draw(pm, SANS, 19.0, &l, tx, by, t.text);
            by += 26.0;
        }
    } else if state == "idle" || state.is_empty() {
        f.draw(pm, SANS, 19.0, "Hold Back and talk.", tx, by, t.dim);
    }

    let hint = match state {
        "thinking" | "talking" => "Press to stop",
        "error" => "Press to try again",
        "starting" => "Waking it up…",
        _ if n > 1 => "Turn or swipe for others  ·  press for the conversation",
        _ => "Press for the conversation",
    };
    let hint = f.fit(SANS, 13.0, hint, right(hint_y - 13.0, hint_y) - tx);
    f.draw(pm, SANS, 13.0, &hint, tx, hint_y, t.faint);
}

/// The face, centred on (`cx`, `cy`): what the bot is doing shows in its eyes and mouth, rings
/// while it listens, dots chasing round it while it thinks, a bounce while it talks.
#[allow(clippy::too_many_arguments)]
pub(crate) fn face(pm: &mut Pixmap, t: &Theme, w: &Widget, c: Rgb, cx: f32, cy: f32, rad: f32, ph: f32) {
    let bounce = if w.state == "talking" { (ph * 9.0).sin().abs() * 3.0 } else { 0.0 };
    glow(pm, cx - rad - 10.0, cy - bounce - rad - 10.0, rad * 2.0 + 20.0, rad * 2.0 + 20.0, rad + 10.0, c, 0.35);
    face_only(pm, t, w, c, cx, cy, rad, ph);
}

/// The face without its glow (for a caller that keeps the glow on a ground it reuses).
#[allow(clippy::too_many_arguments)]
pub(crate) fn face_only(pm: &mut Pixmap, t: &Theme, w: &Widget, c: Rgb, cx: f32, cy: f32, rad: f32, ph: f32) {
    let state = w.state.as_str();
    let bounce = if state == "talking" { (ph * 9.0).sin().abs() * 3.0 } else { 0.0 };
    let cy = cy - bounce;
    if state == "listening" {
        for k in 0..2 {
            let p = ((ph / 1.3) + k as f32 * 0.5).fract();
            if let Some(path) = arc_path(cx, cy, rad + 8.0 + p * 44.0, 0.0, 359.9) {
                stroke(pm, &path, c, ((1.0 - p) * 200.0) as u8, 4.0, false);
            }
        }
    }
    let body = if state == "error" { mix(c, t.err, 0.55) } else { c };
    circle(pm, cx, cy, rad, mix(body, t.bg, 0.4), 255);
    circle(pm, cx, cy, rad - 6.0, body, 255);
    if let Some(shine) = arc_path(cx, cy, rad - 16.0, 200.0, 55.0) {
        stroke(pm, &shine, mix(body, [255, 255, 255], 0.55), 150, 5.0, true);
    }
    let ink = mix(body, [0, 0, 0], 0.78);

    // eyes
    let (look_x, look_y) = match state {
        "thinking" => (9.0 + (ph * 1.4).sin() * 3.0, -10.0),
        "listening" => (0.0, -2.0),
        _ => (0.0, 0.0),
    };
    // blink only while the face is moving anyway: a still frame must never catch it mid-blink
    let blink = animating(w) && (ph % 3.7) < 0.14;
    let (ew, eh) = match state {
        "listening" => (rad * 0.24, rad * 0.40),
        "thinking" => (rad * 0.19, rad * 0.26),
        "error" => (rad * 0.26, rad * 0.07),
        _ => (rad * 0.21, rad * 0.33),
    };
    let eh = if blink { rad * 0.05 } else { eh };
    for side in [-1.0f32, 1.0] {
        let ex = cx + side * rad * 0.33 + look_x - ew / 2.0;
        let ey = cy - rad * 0.16 + look_y - eh / 2.0;
        fill_rrect(pm, ex, ey, ew, eh, ew.min(eh) / 2.0, ink, 255);
    }

    // mouth
    let my = cy + rad * 0.34;
    match state {
        "talking" => {
            let open = 0.25 + 0.75 * ((ph * 11.0).sin() * 0.6 + (ph * 17.0).sin() * 0.4).abs();
            let mh = 6.0 + rad * 0.26 * open;
            let mw = rad * 0.46;
            fill_rrect(pm, cx - mw / 2.0, my - mh / 2.0, mw, mh, (mh / 2.0).min(mw / 2.0), ink, 255);
        }
        "listening" => circle(pm, cx, my, rad * 0.09, ink, 255),
        "thinking" => fill_rrect(pm, cx + rad * 0.05, my - 3.0, rad * 0.24, 6.0, 3.0, ink, 255),
        "error" => fill_rrect(pm, cx - rad * 0.2, my - 3.0, rad * 0.4, 6.0, 3.0, ink, 255),
        _ => {
            if let Some(path) = arc_path(cx, my - rad * 0.2, rad * 0.26, 25.0, 130.0) {
                stroke(pm, &path, ink, 255, 6.0, true);
            }
        }
    }

    // thinking: three dots chasing round the face
    if state == "thinking" || state == "starting" {
        for k in 0..3 {
            let a = ph * 3.4 - k as f32 * 0.42;
            let (dx, dy) = (a.cos() * (rad + 22.0), a.sin() * (rad + 22.0));
            circle(pm, cx + dx, cy + dy, 8.0 - k as f32 * 2.0, c, [255u8, 170, 100][k]);
        }
    }
}

/// The conversation as bubbles, newest at the bottom: yours on the right, the bot's on the left
/// in its colour, what it's doing (tools) as quiet mono lines. While it talks, its words so far
/// are the last bubble.
fn transcript(f: &mut Fonts, ui: &Ui, w: &Widget, area: [f32; 4], c: Rgb, pm: &mut Pixmap) {
    let t = &ui.theme;
    let [x0, y0, x1, y1] = area;
    let mut entries: Vec<(String, String)> = w.lines.iter().map(|l| (l.label.clone(), l.sub.clone())).collect();
    if w.state == "talking" && !w.text.trim().is_empty() && entries.last().is_none_or(|(who, said)| who != "bot" || said.trim() != w.text.trim()) {
        entries.push(("bot".into(), w.text.trim().to_string()));
    }
    let mut y = y1;
    for (i, (who, said)) in entries.iter().enumerate().rev() {
        let newest = i + 1 == entries.len();
        let (face, size, lh) = if who == "tool" { (crate::text::MONO, 13.0, 18.0) } else { (SANS, 16.0, 21.0) };
        let right = t.right_limit((y - 120.0).max(y0), y).min(x1);
        let maxw = ((right - x0) * 0.86).max(80.0);
        let mut lines = f.wrap(face, size, said.trim(), maxw - 24.0);
        let cap = if newest { 9 } else { 5 };
        if lines.len() > cap {
            if newest && w.state == "talking" {
                lines = lines[lines.len() - cap..].to_vec();
            } else {
                lines.truncate(cap);
                if let Some(l) = lines.last_mut() {
                    *l = format!("{}…", l.trim_end());
                }
            }
        }
        let h = lines.len() as f32 * lh + if who == "tool" { 6.0 } else { 16.0 };
        if y - h < y0 {
            break;
        }
        y -= h;
        let tw = lines.iter().map(|l| f.width(face, size, l)).fold(0.0f32, f32::max) + 24.0;
        let right = t.right_limit(y, y + h).min(x1);
        let bx = match who.as_str() {
            "you" => right - tw,
            _ => x0,
        };
        match who.as_str() {
            "you" => fill_rrect(pm, bx, y, tw, h, 12.0, t.raised, 255),
            "tool" => {}
            _ => fill_rrect(pm, bx, y, tw, h, 12.0, mix(t.surface, c, 0.2), 255),
        }
        let col = match who.as_str() {
            "tool" => t.faint,
            "you" => t.dim,
            _ => t.text,
        };
        for (k, l) in lines.iter().enumerate() {
            f.draw(pm, face, size, l, bx + 12.0, y + 8.0 + size + k as f32 * lh - 3.0, col);
        }
        y -= 8.0;
    }
    if entries.is_empty() {
        f.draw(pm, SANS, 16.0, "Hold Back and talk.", x0, y1 - 10.0, t.dim);
    }
}
