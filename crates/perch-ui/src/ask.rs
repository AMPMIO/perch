//! Designed question screens. When an agent asks something, each theme with its own look
//! (Second Impact has `si::request`) gives the question the whole screen, to its Pen design:
//! the four buttons above the screen labelled along the top, who's asking and what, the detail
//! (scrolled with the knob), and the answers where that theme puts its biggest keys.

use std::time::Instant;

use tiny_skia::Pixmap;

use crate::draw::*;
use crate::fx::{self, rgba};
use crate::icons;
use crate::np::{ell, frame, tx, tx_center, tx_right, wrap};
use crate::render::preset_chips;
use crate::state::{Pending, Ui, LOCAL, REPLY_SECS};
use crate::text::{Fonts, BOLD, MONO, NARROW, SANS, SEMI, STRONG};
use crate::theme::{mix, Rgb, Theme};
use crate::{H, W};

pub(crate) fn designed(t: &Theme) -> bool {
    crate::agent::designed(t)
}

fn row(x0: f32, x1: f32, y: f32, h: f32, n: usize, gap: f32) -> Vec<[f32; 4]> {
    let n = n.clamp(1, 4);
    let w = (x1 - x0 - gap * (n as f32 - 1.0)) / n as f32;
    (0..n).map(|i| [x0 + i as f32 * (w + gap), y, w, h]).collect()
}

/// Where the answers are, in this theme.
pub(crate) fn zones(t: &Theme, n: usize) -> Vec<[f32; 4]> {
    match t.layout.as_str() {
        "object" => row(32.0, 768.0, 372.0, 80.0, n, 16.0),
        "sleeve" => row(0.0, 800.0, 369.0, 111.0, n, 0.0),
        "tiles" => row(28.0, 772.0, 344.0, 108.0, n, 12.0),
        "radio" => row(28.0, 772.0, 400.0, 56.0, n, 10.0),
        _ => row(28.0, 749.0, 360.0, 92.0, n, 12.0),
    }
}

/// The labels on the four buttons above the screen, and whether each does anything here.
fn chips(ui: &Ui, p: &Pending) -> [(&'static str, bool); 4] {
    // a notification opened from the center has no "Later": it's already waiting there
    let local = p.origin == LOCAL;
    [
        (if local { "Back" } else { "Dismiss" }, true),
        ("Open", !p.req.open.is_empty()),
        ("Later", !local),
        ("Next", ui.requests.len() > 1),
    ]
}

fn hint(ui: &Ui, p: &Pending) -> String {
    let max = ui.rmax.get();
    let h = if ui.reply.is_some() {
        "Sending… press the knob to send now, Back to cancel"
    } else if max > 0.0 && ui.rscroll < max - 0.5 && !ui.sel_on {
        "Turn the knob to read on"
    } else if !ui.sel_on {
        "Turn the knob to pick, or tap an answer"
    } else {
        "Press the knob to choose"
    };
    if p.req.no_voice || ui.reply.is_some() { h.to_string() } else { format!("{h}  ·  hold Back to answer by voice") }
}

/// How a theme sets the detail.
struct Body {
    z: [f32; 4],
    face: usize,
    size: f32,
    lh: f32,
    color: Rgb,
    quiet: Rgb,
    accent: Rgb,
    track: Rgb,
}

/// The detail, scrolled by the knob and clipped to its well; or, once you've spoken, your reply
/// about to go out.
fn detail(f: &mut Fonts, ui: &Ui, p: &Pending, b: &Body, pm: &mut Pixmap) {
    let [x, y, w, h] = b.z;
    if let Some((text, _)) = &ui.reply {
        tx(f, pm, STRONG, b.size * 0.8, 1.0, "YOUR REPLY", x, y, b.quiet);
        let mut yy = y + b.size * 1.6;
        for line in wrap(f, STRONG, b.size * 1.25, 0.0, &format!("“{text}”"), w).iter().take(3) {
            tx(f, pm, STRONG, b.size * 1.25, 0.0, line, x, yy, b.color);
            yy += b.size * 1.25 * 1.3;
        }
        return;
    }
    // paragraphs keep their breaks (a command, then what it does)
    let mut lines = Vec::new();
    for para in p.req.detail.split('\n') {
        if para.trim().is_empty() {
            lines.push(String::new());
        } else {
            lines.extend(wrap(f, b.face, b.size, 0.0, para, w - 12.0));
        }
    }
    let step = b.size * b.lh;
    let total = lines.len() as f32 * step;
    let max = (total - h).max(0.0);
    ui.rmax.set(max);
    let scroll = ui.rscroll.min(max);
    let clip = (x as i32, y as i32, (x + w) as i32, (y + h) as i32);
    for (i, line) in lines.iter().enumerate() {
        let top = y + i as f32 * step - scroll;
        if top + step < y || top > y + h {
            continue;
        }
        let base = f.baseline(b.face | crate::text::EXACT, b.size, top, b.lh, 0);
        f.draw_ex(pm, b.face | crate::text::EXACT, b.size, line, x, base, b.color, 255, clip);
    }
    if max > 0.0 {
        let th = (h * h / total).max(20.0);
        let ty = y + (h - th) * (scroll / max);
        fill_rrect(pm, x + w - 4.0, y, 4.0, h, 2.0, b.track, 255);
        fill_rrect(pm, x + w - 4.0, ty, 4.0, th, 2.0, b.accent, 255);
    }
}

/// The sending bar under a spoken reply (it moves, so it's drawn every frame).
fn reply_bar(ui: &Ui, b: &Body, pm: &mut Pixmap, now: Instant) {
    let Some((_, at)) = &ui.reply else { return };
    let k = (now.saturating_duration_since(*at).as_secs_f32() / REPLY_SECS).clamp(0.0, 1.0);
    let [x, y, w, h] = b.z;
    fill_rrect(pm, x, y + h - 6.0, w, 6.0, 3.0, b.track, 255);
    fill_rrect(pm, x, y + h - 6.0, (w * (1.0 - k)).max(6.0), 6.0, 3.0, b.accent, 255);
}

fn answers(p: &Pending) -> Vec<String> {
    p.req.options_or_default()
}

/// Which answer the knob is on, if it's reached them.
fn picked(ui: &Ui, i: usize) -> bool {
    ui.sel_on && i == ui.sel
}

fn source(p: &Pending) -> String {
    if p.req.source.is_empty() { "Agent".into() } else { p.req.source.clone() }
}

fn count(ui: &Ui) -> Option<(usize, usize)> {
    (ui.requests.len() > 1).then(|| (1, ui.requests.len()))
}

pub(crate) fn draw(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let Some(p) = ui.requests.front() else { return };
    let t = &ui.theme;
    let key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        ("ask", t.name.as_str(), t.layout.as_str(), t.bg, t.surface, t.accent, t.text).hash(&mut h);
        (&p.req.id, &p.req.title, &p.req.detail, &p.req.source, &p.req.options, &p.req.open, p.origin).hash(&mut h);
        (ui.requests.len(), ui.sel_on, ui.sel, (ui.rscroll * 4.0) as i32, ui.reply.as_ref().map(|r| r.0.clone())).hash(&mut h);
        h.finish()
    };
    let body = match t.layout.as_str() {
        "object" => {
            let b = Body { z: [52.0, 170.0, 664.0, 140.0], face: MONO, size: 16.0, lh: 1.6, color: mix(t.dim, t.text, 0.5), quiet: t.faint, accent: t.accent, track: t.raised };
            fx::layer(pm, key, |pm| object(f, ui, p, &b, pm));
            b
        }
        "sleeve" => {
            let b = Body { z: [392.0, 176.0, 360.0, 150.0], face: MONO, size: 14.0, lh: 1.55, color: t.dim, quiet: t.faint, accent: t.accent, track: t.line };
            fx::layer(pm, key, |pm| sleeve(f, ui, p, &b, pm));
            b
        }
        "tiles" => {
            let b = Body { z: [66.0, 174.0, 614.0, 96.0], face: MONO, size: 15.0, lh: 1.5, color: t.dim, quiet: t.faint, accent: t.accent, track: mix(t.raised, t.faint, 0.3) };
            fx::layer(pm, key, |pm| tiles(f, ui, p, &b, pm));
            b
        }
        "radio" => {
            let b = Body { z: [36.0, 138.0, 720.0, 150.0], face: SANS, size: 26.0, lh: 1.0, color: t.dim, quiet: t.faint, accent: t.accent, track: t.raised };
            fx::layer(pm, key, |pm| radio(f, ui, p, &b, pm));
            radio_moving(f, ui, pm, now);
            b
        }
        _ => {
            let b = Body { z: [28.0, 206.0, 690.0, 124.0], face: MONO, size: 15.0, lh: 1.55, color: t.dim, quiet: t.dim, accent: t.accent, track: mix(t.surface, t.line, 0.15) };
            fx::layer(pm, key, |pm| swiss(f, ui, p, &b, pm));
            b
        }
    };
    reply_bar(ui, &body, pm, now);
}

// ---- Object: raised round chips and answers, the detail in a sunken well

fn object(f: &mut Fonts, ui: &Ui, p: &Pending, b: &Body, pm: &mut Pixmap) {
    let t = &ui.theme;
    let accent = t.tone_or(&p.req.tone, t.accent);
    fx::backdrop(pm, t.bg, rgba(accent, 0x2E), 0.2, 0.3, 0.65, 0.8);
    let (top, bottom) = (mix(t.raised, t.text, 0.045), mix(t.raised, t.bg, 0.3));
    for (r, (l, on)) in preset_chips().iter().zip(chips(ui, p)) {
        fx::shadow(pm, r[0], r[1], r[2], r[3], 16.0, 0.0, 8.0, 18.0, 0.0, [0, 0, 0, 0x80]);
        fx::vgrad_rrect(pm, r[0], r[1], r[2], r[3], 16.0, rgba(top, 255), rgba(bottom, 255));
        fx::inner(pm, r[0], r[1], r[2], r[3], 16.0, 0.0, 1.0, 0.0, [255, 255, 255, 0x1F]);
        let i = preset_chips().iter().position(|x| x == r).unwrap_or(0);
        circle(pm, r[0] + 18.0, r[1] + 16.0, 10.0, mix(t.raised, t.text, 0.08), 255);
        tx_center(f, pm, BOLD, 12.0, 0.0, &(i + 1).to_string(), r[0] + 18.0, r[1] + 8.0, if on { t.text } else { t.faint });
        tx(f, pm, STRONG, 15.0, 0.0, l, r[0] + 36.0, r[1] + 7.0, if on { t.dim } else { t.faint });
    }
    icons::draw(pm, "bot", 32.0, 64.0, 16.0, accent, 255);
    let s = ell(f, BOLD, 13.0, 1.4, &source(p).to_uppercase(), 560.0);
    tx(f, pm, BOLD, 13.0, 1.4, &s, 56.0, 64.0, t.faint);
    if let Some((i, n)) = count(ui) {
        tx_right(f, pm, BOLD, 13.0, 1.4, &format!("{i} OF {n}"), 736.0, 64.0, t.faint);
    }
    let title = ell(f, BOLD, 40.0, -1.0, &p.req.title, 706.0);
    tx(f, pm, BOLD, 40.0, -1.0, &title, 30.0, 86.0, t.text);
    fill_rrect(pm, 32.0, 152.0, 704.0, 176.0, 18.0, mix(t.raised, t.bg, 0.55), 255);
    fx::inner(pm, 32.0, 152.0, 704.0, 176.0, 18.0, 0.0, 2.0, 6.0, [0, 0, 0, 0x66]);
    detail(f, ui, p, b, pm);
    let h = ell(f, SEMI, 13.0, 0.0, &hint(ui, p), 704.0);
    tx(f, pm, SEMI, 13.0, 0.0, &h, 32.0, 340.0, t.faint);

    let ink = mix([0, 0, 0], accent, 0.1);
    for (i, (z, label)) in zones(t, answers(p).len()).iter().zip(answers(p)).enumerate() {
        let [x, y, w, hh] = *z;
        let r = hh / 2.0;
        let on = picked(ui, i);
        if on {
            let c = if Ui::is_negative(&label) { t.err } else { accent };
            fx::shadow(pm, x, y, w, hh, r, 0.0, 8.0, 18.0, 0.0, rgba(c, 0x40));
            fx::vgrad_rrect(pm, x, y, w, hh, r, rgba(mix(c, [255, 255, 255], 0.24), 255), rgba([(c[0] as f32 * 0.94) as u8, (c[1] as f32 * 0.87) as u8, (c[2] as f32 * 0.5) as u8], 255));
        } else {
            fx::shadow(pm, x, y, w, hh, r, 0.0, 8.0, 18.0, 0.0, [0, 0, 0, 0x80]);
            fx::vgrad_rrect(pm, x, y, w, hh, r, rgba(top, 255), rgba(bottom, 255));
        }
        fx::inner(pm, x, y, w, hh, r, 0.0, 1.0, 0.0, [255, 255, 255, 0x1F]);
        let l = ell(f, BOLD, 22.0, 0.0, &label, w - 32.0);
        tx_center(f, pm, BOLD, 22.0, 0.0, &l, x + w / 2.0, y + 26.0, if on { ink } else { t.text });
    }
}

// ---- Sleeve: the asker on the cover, the answers along the spine

fn sleeve(f: &mut Fonts, ui: &Ui, p: &Pending, b: &Body, pm: &mut Pixmap) {
    let t = &ui.theme;
    let accent = t.tone_or(&p.req.tone, t.accent);
    rect(pm, 0.0, 0.0, W as f32, H as f32, t.bg, 255);
    for (i, (r, (l, on))) in preset_chips().iter().zip(chips(ui, p)).enumerate() {
        frame(pm, [r[0] + 8.0, 14.0, 20.0, 20.0], 1.0, t.line);
        tx_center(f, pm, STRONG, 12.0, 0.0, &(i + 1).to_string(), r[0] + 18.0, 17.0, if on { t.text } else { t.faint });
        tx(f, pm, STRONG, 12.0, 1.4, &l.to_uppercase(), r[0] + 38.0, 18.0, if on { t.faint } else { mix(t.faint, t.bg, 0.5) });
        if i > 0 {
            rect(pm, r[0] - 4.0, 12.0, 1.0, 24.0, t.line, 255);
        }
    }
    rect(pm, 0.0, 47.0, W as f32, 1.0, t.line, 255);
    fx::vgrad_rrect(pm, 0.0, 48.0, 368.0, 320.0, 0.0, rgba(mix(accent, t.bg, 0.42), 255), rgba(mix(accent, t.bg, 0.72), 255));
    let pale = mix(t.text, mix(accent, t.bg, 0.5), 0.3);
    tx(f, pm, STRONG, 13.0, 1.6, "QUESTION", 24.0, 68.0, pale);
    // the asker, set big: the agent's name on the cover, what it's working on at its foot
    let src = source(p);
    let (who, what) = match src.split_once(" · ") {
        Some((a, b)) => (a.to_string(), b.to_string()),
        None => (src.clone(), String::new()),
    };
    let up = who.to_uppercase();
    let mut size = 88.0;
    let mut lines = wrap(f, NARROW, size, -1.0, &up, 330.0);
    while size > 44.0 && (lines.len() > 2 || lines.iter().any(|l| crate::np::tw(f, NARROW, size, -1.0, l) > 330.0)) {
        size -= 4.0;
        lines = wrap(f, NARROW, size, -1.0, &up, 330.0);
    }
    for (i, l) in lines.iter().take(3).enumerate() {
        let base = f.baseline(NARROW | crate::text::EXACT, size, 92.0, 0.88, i);
        f.draw_t(pm, NARROW | crate::text::EXACT, size, l, 22.0, base, t.text, -1.0);
    }
    let mut foot = what.to_uppercase();
    if let Some((i, n)) = count(ui) {
        foot = if foot.is_empty() { format!("{i} / {n}") } else { format!("{foot} · {i} / {n}") };
    }
    let foot = ell(f, STRONG, 13.0, 1.6, &foot, 320.0);
    tx(f, pm, STRONG, 13.0, 1.6, &foot, 24.0, 336.0, pale);

    let mut ty = 70.0;
    for l in wrap(f, STRONG, 32.0, 0.0, &p.req.title, 360.0).iter().take(2) {
        tx(f, pm, STRONG, 32.0, 0.0, l, 392.0, ty, t.text);
        ty += 35.2;
    }
    rect(pm, 392.0, 158.0, 330.0, 1.0, t.line, 255);
    detail(f, ui, p, b, pm);
    let h = ell(f, STRONG, 10.0, 1.4, &hint(ui, p).to_uppercase(), 384.0);
    tx(f, pm, STRONG, 10.0, 1.4, &h, 392.0, 342.0, t.faint);

    rect(pm, 0.0, 368.0, W as f32, 1.0, t.line, 255);
    let ink = mix([0, 0, 0], accent, 0.11);
    let zs = zones(t, answers(p).len());
    for (i, (z, label)) in zs.iter().zip(answers(p)).enumerate() {
        let on = picked(ui, i);
        if on {
            rect(pm, z[0], z[1], z[2], z[3], if Ui::is_negative(&label) { t.err } else { accent }, 255);
        }
        if i > 0 && !on && !picked(ui, i - 1) {
            rect(pm, z[0], 392.0, 1.0, 64.0, t.line, 255);
        }
        let l = ell(f, NARROW, 34.0, 0.0, &label.to_uppercase(), z[2] - 24.0);
        tx_center(f, pm, NARROW, 34.0, 0.0, &l, z[0] + z[2] / 2.0, z[1] + 38.0, if on { ink } else { t.text });
    }
}

// ---- Daylight, Nightfall, Nocturnal: a soft tile, the answers as tiles

fn tiles(f: &mut Fonts, ui: &Ui, p: &Pending, b: &Body, pm: &mut Pixmap) {
    let t = &ui.theme;
    let accent = t.tone_or(&p.req.tone, t.accent);
    let light = t.light();
    let (tile_sh, play_sh) = if light { ([27, 42, 68, 0x14], rgba(accent, 0x55)) } else { ([0, 0, 0, 0x66], rgba(accent, 0x40)) };
    let tint = if light { 0x1F as f32 / 255.0 } else { 0x24 as f32 / 255.0 };
    let ink = if light { [255, 255, 255] } else { mix([0, 0, 0], accent, 0.08) };
    rect(pm, 0.0, 0.0, W as f32, H as f32, t.bg, 255);
    for (i, (r, (l, on))) in preset_chips().iter().zip(chips(ui, p)).enumerate() {
        fx::shadow(pm, r[0], r[1], r[2], r[3], 16.0, 0.0, 4.0, 14.0, 0.0, tile_sh);
        fill_rrect(pm, r[0], r[1], r[2], r[3], 16.0, t.surface, 255);
        circle(pm, r[0] + 18.0, r[1] + 16.0, 10.0, t.raised, 255);
        tx_center(f, pm, BOLD, 12.0, 0.0, &(i + 1).to_string(), r[0] + 18.0, 16.0, if on { t.text } else { t.faint });
        tx(f, pm, STRONG, 15.0, 0.0, l, r[0] + 36.0, 15.0, if on { t.dim } else { t.faint });
    }
    fx::shadow(pm, 28.0, 56.0, 690.0, 272.0, 24.0, 0.0, 4.0, 14.0, 0.0, tile_sh);
    fill_rrect(pm, 28.0, 56.0, 690.0, 272.0, 24.0, t.surface, 255);
    let src = ell(f, STRONG, 13.0, 0.0, &source(p), 520.0);
    let cw = 40.0 + crate::np::tw(f, STRONG, 13.0, 0.0, &src);
    fill_rrect(pm, 50.0, 76.0, cw, 26.0, 13.0, mix(t.surface, accent, tint), 255);
    icons::draw(pm, "bot", 60.0, 82.0, 14.0, accent, 255);
    tx(f, pm, STRONG, 13.0, 0.0, &src, 80.0, 81.0, accent);
    if let Some((i, n)) = count(ui) {
        tx_right(f, pm, STRONG, 13.0, 0.0, &format!("{i} of {n}"), 696.0, 81.0, t.faint);
    }
    let title = ell(f, BOLD, 32.0, -0.5, &p.req.title, 646.0);
    tx(f, pm, BOLD, 32.0, -0.5, &title, 50.0, 112.0, t.text);
    fill_rrect(pm, 50.0, 160.0, 646.0, 122.0, 14.0, t.raised, 255);
    detail(f, ui, p, b, pm);
    let h = ell(f, SEMI, 13.0, 0.0, &hint(ui, p), 646.0);
    tx(f, pm, SEMI, 13.0, 0.0, &h, 50.0, 297.0, t.faint);

    for (i, (z, label)) in zones(t, answers(p).len()).iter().zip(answers(p)).enumerate() {
        let [x, y, w, hh] = *z;
        let on = picked(ui, i);
        if on {
            let c = if Ui::is_negative(&label) { t.err } else { accent };
            fx::shadow(pm, x, y, w, hh, 22.0, 0.0, 8.0, 18.0, 0.0, if c == accent { play_sh } else { rgba(c, 0x40) });
            fill_rrect(pm, x, y, w, hh, 22.0, c, 255);
        } else {
            fx::shadow(pm, x, y, w, hh, 22.0, 0.0, 4.0, 14.0, 0.0, tile_sh);
            fill_rrect(pm, x, y, w, hh, 22.0, t.surface, 255);
        }
        let l = ell(f, BOLD, 22.0, 0.0, &label, w - 24.0);
        tx_center(f, pm, BOLD, 22.0, 0.0, &l, x + w / 2.0, y + 40.0, if on { ink } else { t.text });
    }
}

// ---- Phosphor: an incoming message on the field radio

fn radio(f: &mut Fonts, ui: &Ui, p: &Pending, b: &Body, pm: &mut Pixmap) {
    let t = &ui.theme;
    rect(pm, 0.0, 0.0, W as f32, H as f32, t.bg, 255);
    for (i, (r, (l, on))) in preset_chips().iter().zip(chips(ui, p)).enumerate() {
        let c = if !on { t.faint } else if i == 0 { t.accent } else { t.dim };
        tx(f, pm, SANS, 22.0, 0.0, &format!("[{}] {}", i + 1, l.to_uppercase()), r[0] + 6.0, 4.0, c);
    }
    rect(pm, 20.0, 32.0, 708.0, 1.0, t.line, 255);
    frame(pm, [18.0, 40.0, 764.0, 260.0], 2.0, t.faint);
    let s = ell(f, SANS, 22.0, 0.0, &format!("RX  INCOMING QUERY · {}", source(p).to_uppercase()), 560.0);
    tx(f, pm, SANS, 22.0, 0.0, &s, 56.0, 46.0, t.accent);
    if let Some((i, n)) = count(ui) {
        tx(f, pm, SANS, 22.0, 0.0, &format!("MSG {i}/{n}"), 640.0, 46.0, t.dim);
    }
    let title = ell(f, SANS, 48.0, 0.0, &p.req.title.to_uppercase(), 720.0);
    tx(f, pm, SANS, 48.0, 0.0, &title, 36.0, 76.0, t.text);
    detail(f, ui, p, b, pm);
    frame(pm, [18.0, 312.0, 764.0, 156.0], 2.0, t.faint);
    let h = ell(f, SANS, 24.0, 0.0, &hint(ui, p).to_uppercase().replace("  ·  ", " · "), 720.0);
    tx(f, pm, SANS, 24.0, 0.0, &h, 36.0, 324.0, t.dim);
    for (i, (z, label)) in zones(t, answers(p).len()).iter().zip(answers(p)).enumerate() {
        let on = picked(ui, i);
        let c = if Ui::is_negative(&label) && on { t.err } else { t.accent };
        if on {
            rect(pm, z[0], z[1], z[2], z[3], c, 255);
        } else {
            frame(pm, *z, 2.0, t.faint);
        }
        let l = ell(f, SANS, 30.0, 0.0, &label.to_uppercase(), z[2] - 16.0);
        tx_center(f, pm, SANS, 30.0, 0.0, &l, z[0] + z[2] / 2.0, z[1] + 10.0, if on { t.bg } else { t.dim });
    }
}

fn radio_moving(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let blink = (now.saturating_duration_since(ui.started).as_secs_f32() * 2.0) as i32 % 2 == 0;
    rect(pm, 36.0, 54.0, 12.0, 12.0, if blink { t.warn } else { t.raised }, 255);
    let _ = f;
}

// ---- Swiss: the question set big on the grid, answers in plain boxes

fn swiss(f: &mut Fonts, ui: &Ui, p: &Pending, b: &Body, pm: &mut Pixmap) {
    let t = &ui.theme;
    for (i, (r, (l, on))) in preset_chips().iter().zip(chips(ui, p)).enumerate() {
        tx(f, pm, STRONG, 14.0, 0.0, &(i + 1).to_string(), r[0] + 14.0, 16.0, if on { t.accent } else { t.faint });
        tx(f, pm, SANS, 14.0, 0.0, l, r[0] + 28.0, 16.0, if on { t.text } else { t.faint });
    }
    rect(pm, 28.0, 44.0, 712.0, 2.0, t.line, 255);
    // the design's line height is 1.0: the box sits a little higher than a normal line's
    let mut ty = 50.0;
    for l in wrap(f, STRONG, 60.0, -2.5, &p.req.title, 700.0).iter().take(2) {
        tx(f, pm, STRONG, 60.0, -2.5, l, 24.0, ty, t.text);
        ty += 60.0;
    }
    let src = ell(f, STRONG, 18.0, 0.0, &source(p).replace(" · ", ", "), 360.0);
    tx(f, pm, STRONG, 18.0, 0.0, &src, 28.0, 170.0, t.text);
    if let Some((i, n)) = count(ui) {
        tx(f, pm, SANS, 18.0, 0.0, &format!("{i} / {n}"), 406.0, 170.0, t.dim);
    }
    detail(f, ui, p, b, pm);
    rect(pm, 28.0, 342.0, 712.0, 2.0, t.line, 255);
    for (i, (z, label)) in zones(t, answers(p).len()).iter().zip(answers(p)).enumerate() {
        let on = picked(ui, i);
        let fillc = if Ui::is_negative(&label) { t.text } else { t.accent };
        if on {
            rect(pm, z[0], z[1], z[2], z[3], fillc, 255);
        } else {
            frame(pm, *z, 2.0, t.line);
        }
        let l = ell(f, STRONG, 22.0, 0.0, &label, z[2] - 36.0);
        tx(f, pm, STRONG, 22.0, 0.0, &l, z[0] + 18.0, z[1] + 56.0, if on { t.bg } else { t.text });
    }
    let h = ell(f, SANS, 13.0, 0.0, &hint(ui, p), 712.0);
    tx(f, pm, SANS, 13.0, 0.0, &h, 28.0, 458.0, t.dim);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_fingertip_sized_and_clear_the_knob() {
        for layout in ["object", "sleeve", "tiles", "radio", "swiss"] {
            let t = Theme { layout: layout.into(), ..Theme::default() };
            for n in 1..=4 {
                let zs = zones(&t, n);
                assert_eq!(zs.len(), n);
                for z in zs {
                    assert!(z[2] >= 64.0 && z[3] >= 56.0, "{layout} {n} {z:?}");
                    let (cx, cy) = (z[0] + z[2], z[1]);
                    assert!(((cx - 912.0).powi(2) + (cy - 148.0).powi(2)).sqrt() > 176.0, "{layout} {z:?}");
                }
            }
        }
    }
}
