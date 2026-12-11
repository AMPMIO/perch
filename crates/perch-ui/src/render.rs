//! Layout + widgets + overlays -> one 800x480 frame.

use std::time::Instant;

use perch_proto::{Screen, Widget};
use tiny_skia::{Color, Pixmap, PixmapPaint, Transform};

use crate::draw::*;
use crate::state::Ui;
use crate::text::{Fonts, BOLD, MONO, SANS};
use crate::theme::{mix, Rgb};
use crate::{ease_out, H, W};

pub const HEADER_H: f32 = 48.0;
/// Content area: x, y, w, h.
pub const CONTENT: [f32; 4] = [14.0, 58.0, 772.0, 408.0];
pub const GAP: f32 = 10.0;

/// Grid placement: (widget index, [x, y, w, h]). Explicit `at` first-come, others auto-flow.
pub fn layout(s: &Screen) -> Vec<(usize, [f32; 4])> {
    let cols = s.cols.max(1) as usize;
    let rows = s.rows.max(1) as usize;
    let [x0, y0, w, h] = CONTENT;
    let cw = (w - GAP * (cols - 1) as f32) / cols as f32;
    let ch = (h - GAP * (rows - 1) as f32) / rows as f32;
    let mut occ = vec![false; cols * rows];
    let fits = |occ: &Vec<bool>, c: usize, r: usize, sw: usize, sh: usize| {
        c + sw <= cols && r + sh <= rows && (r..r + sh).all(|rr| (c..c + sw).all(|cc| !occ[rr * cols + cc]))
    };
    let mut out = Vec::new();
    // Explicitly placed widgets claim their cells first; the rest flow into what's left.
    let explicit = s.widgets.iter().enumerate().filter(|(_, w)| w.at.is_some());
    let auto = s.widgets.iter().enumerate().filter(|(_, w)| w.at.is_none());
    for (i, wd) in explicit.chain(auto) {
        let [sw, sh] = wd.span.unwrap_or([1, 1]);
        let (sw, sh) = ((sw.max(1) as usize).min(cols), (sh.max(1) as usize).min(rows));
        let pos = match wd.at {
            Some([c, r]) if fits(&occ, c as usize, r as usize, sw, sh) => Some((c as usize, r as usize)),
            Some(_) => None,
            None => (0..rows).flat_map(|r| (0..cols).map(move |c| (c, r))).find(|&(c, r)| fits(&occ, c, r, sw, sh)),
        };
        let Some((c, r)) = pos else { continue };
        for rr in r..r + sh {
            for cc in c..c + sw {
                occ[rr * cols + cc] = true;
            }
        }
        out.push((
            i,
            [
                x0 + c as f32 * (cw + GAP),
                y0 + r as f32 * (ch + GAP),
                cw * sw as f32 + GAP * (sw - 1) as f32,
                ch * sh as f32 + GAP * (sh - 1) as f32,
            ],
        ));
    }
    out
}

pub fn request_buttons(n: usize) -> Vec<[f32; 4]> {
    let n = n.clamp(1, 4);
    let (x0, y0, w, h, gap) = (18.0, 384.0, 764.0, 74.0, 12.0);
    let bw = (w - gap * (n as f32 - 1.0)) / n as f32;
    (0..n).map(|i| [x0 + i as f32 * (bw + gap), y0, bw, h]).collect()
}

/// Transport hit zones inside a `nowplaying` widget rect: [prev, toggle, next].
pub fn transport_zones(r: [f32; 4]) -> [[f32; 4]; 3] {
    let [x, y, wd, ht] = r;
    let art = (ht - 44.0).min(wd * 0.46);
    let ay = y + (ht - art) / 2.0;
    let tx = x + 22.0 + art + 30.0;
    let cy = ay + art - 96.0;
    let s = 60.0;
    [[tx - 8.0, cy - s / 2.0, s, s], [tx + 66.0, cy - s / 2.0, s, s], [tx + 140.0, cy - s / 2.0, s, s]]
}

/// Transport hit zones for the retro player: [prev, toggle(play/pause), next].
pub fn retro_zones(r: [f32; 4]) -> [[f32; 4]; 3] {
    let [x, y, wd, ht] = r;
    let u = (wd / 256.0).min(ht / 106.0).floor().max(1.0);
    let ox = (x + (wd - 256.0 * u) / 2.0).floor();
    let oy = (y + (ht - 104.0 * u) / 2.0).floor();
    let b = |i: f32| [ox + (4.0 + i * 20.0) * u, oy + 84.0 * u, 18.0 * u, 15.0 * u];
    let play = b(1.0);
    [b(0.0), [play[0], play[1], 38.0 * u, play[3]], b(4.0)]
}

fn tri(pm: &mut Pixmap, pts: [(f32, f32); 3], c: Rgb) {
    if let Some(p) = polyline(&[pts[0], pts[1], pts[2], pts[0]]) {
        fill(pm, &p, c, 255);
    }
}

fn transport(pm: &mut Pixmap, r: [f32; 4], playing: bool, fg: Rgb, accent: Rgb, ink: Rgb) {
    let z = transport_zones(r);
    let c = |i: usize| (z[i][0] + z[i][2] / 2.0, z[i][1] + z[i][3] / 2.0);
    let (px, py) = c(0);
    rect(pm, px - 11.0, py - 9.0, 3.0, 18.0, fg, 255);
    tri(pm, [(px + 10.0, py - 9.0), (px + 10.0, py + 9.0), (px - 6.0, py)], fg);
    let (cx, cy) = c(1);
    circle(pm, cx, cy, 26.0, accent, 255);
    if playing {
        fill_rrect(pm, cx - 9.0, cy - 10.0, 6.0, 20.0, 2.0, ink, 255);
        fill_rrect(pm, cx + 3.0, cy - 10.0, 6.0, 20.0, 2.0, ink, 255);
    } else {
        tri(pm, [(cx - 7.0, cy - 12.0), (cx - 7.0, cy + 12.0), (cx + 12.0, cy)], ink);
    }
    let (nx, ny) = c(2);
    tri(pm, [(nx - 10.0, ny - 9.0), (nx - 10.0, ny + 9.0), (nx + 6.0, ny)], fg);
    rect(pm, nx + 8.0, ny - 9.0, 3.0, 18.0, fg, 255);
}

fn fmt_time(s: f32) -> String {
    let s = s.max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

pub struct Renderer {
    pub fonts: Fonts,
    layer: Option<Pixmap>,
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

impl Renderer {
    pub fn new() -> Self {
        Renderer { fonts: Fonts::new(), layer: None }
    }

    pub fn render(&mut self, ui: &Ui, pm: &mut Pixmap, now: Instant) {
        let t = &ui.theme;
        pm.fill(Color::from_rgba8(t.bg[0], t.bg[1], t.bg[2], 255));
        let trans = ui
            .nav_at
            .map(|a| now.saturating_duration_since(a).as_secs_f32() / 0.24)
            .filter(|k| *k < 1.0);
        match (ui.current_screen(), trans) {
            (Some(s), Some(k)) => {
                let layer = self.layer.get_or_insert_with(|| Pixmap::new(W, H).expect("layer"));
                layer.fill(Color::TRANSPARENT);
                draw_screen(&mut self.fonts, ui, s, layer, now);
                let e = ease_out(k);
                let dx = (1.0 - e) * 56.0 * ui.nav_dir as f32;
                let paint = PixmapPaint { opacity: e, ..PixmapPaint::default() };
                pm.draw_pixmap(dx.round() as i32, 0, layer.as_ref(), &paint, Transform::identity(), None);
            }
            (Some(s), None) => draw_screen(&mut self.fonts, ui, s, pm, now),
            (None, _) => empty_state(&mut self.fonts, ui, pm, now),
        }
        header(&mut self.fonts, ui, pm, now);
        if !ui.requests.is_empty() {
            request_modal(&mut self.fonts, ui, pm, now);
        }
        toast(&mut self.fonts, ui, pm, now);
        flash(&mut self.fonts, ui, pm, now);
        if let Some((x, y)) = ui.touch {
            circle(pm, x, y, 24.0, t.accent, 70);
            if let Some(p) = tiny_skia::PathBuilder::from_circle(x, y, 24.0) {
                stroke(pm, &p, t.accent, 230, 2.0, false);
            }
        }
    }
}

// ---------------------------------------------------------------- chrome

fn header(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    rect(pm, 0.0, 0.0, W as f32, HEADER_H, t.bg, 255);
    circle(pm, 22.0, 24.0, 5.0, if ui.hub { t.ok } else { t.faint }, 255);
    let title = ui.current_screen().map(|s| if s.title.is_empty() { s.id.clone() } else { s.title.clone() });
    let title = f.fit(BOLD, 18.0, title.as_deref().unwrap_or("perch"), 380.0);
    f.draw(pm, BOLD, 18.0, &title, 36.0, 31.0, t.text);

    let mut right = W as f32 - 18.0;
    if let Some(c) = ui.clock_hm(now) {
        let w = f.width(SANS, 18.0, &c);
        f.draw(pm, SANS, 18.0, &c, right - w, 31.0, t.text);
        right -= w + 22.0;
    }
    let list = ui.nav_list();
    if list.len() > 1 {
        let n = list.len().min(12);
        let cur = ui.current.as_ref().and_then(|c| list.iter().position(|x| x == c));
        for i in 0..n {
            let cx = right - (n - 1 - i) as f32 * 14.0 - 4.0;
            if Some(i) == cur {
                circle(pm, cx, 25.0, 4.0, t.accent, 255);
            } else {
                circle(pm, cx, 25.0, 3.0, t.faint, 255);
            }
        }
        right -= n as f32 * 14.0 + 14.0;
    }
    if !ui.requests.is_empty() {
        let s = format!("{}", ui.requests.len());
        let w = f.width(BOLD, 14.0, &s) + 18.0;
        fill_rrect(pm, right - w, 13.0, w, 24.0, 12.0, t.accent, 255);
        f.centered(pm, BOLD, 14.0, &s, right - w / 2.0, 30.0, t.bg);
    }
    rect(pm, 0.0, HEADER_H - 1.0, W as f32, 1.0, t.line, 255);
}

fn empty_state(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let cx = W as f32 / 2.0;
    let big = ui.clock_hm(now).unwrap_or_else(|| "perch".into());
    f.centered(pm, BOLD, 120.0, &big, cx, 240.0, t.text);
    if let Some(d) = ui.date_str(now) {
        f.centered(pm, SANS, 24.0, &d, cx, 284.0, t.dim);
    }
    let msg = if ui.hub { "No screens yet" } else { "Waiting for perch-hub…" };
    f.centered(pm, SANS, 18.0, msg, cx, 352.0, t.faint);
}

fn request_modal(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let Some(p) = ui.requests.front() else { return };
    rect(pm, 0.0, HEADER_H, W as f32, H as f32 - HEADER_H, t.bg, 225);
    let age = now.saturating_duration_since(p.at).as_secs_f32();
    let e = ease_out(age / 0.25);
    let off = (1.0 - e) * 28.0;
    let secs = now.saturating_duration_since(ui.started).as_secs_f32();
    let pulse = 0.5 + 0.5 * (secs * 3.2).sin();
    let accent = t.tone_or(&p.req.tone, t.accent);

    fill_rrect(pm, 18.0, 60.0 + off, 764.0, 308.0, 18.0, t.surface, 255);
    stroke_rrect(pm, 18.0, 60.0 + off, 764.0, 308.0, 18.0, accent, (50.0 + 170.0 * pulse) as u8, 2.0);
    let src = if p.req.source.is_empty() { "AGENT".to_string() } else { p.req.source.to_uppercase() };
    let src = f.fit(BOLD, 14.0, &src, 600.0);
    f.draw(pm, BOLD, 14.0, &src, 42.0, 94.0 + off, accent);
    if ui.requests.len() > 1 {
        f.right(pm, SANS, 14.0, &format!("1 of {}", ui.requests.len()), 758.0, 94.0 + off, t.dim);
    }
    let title = f.fit(BOLD, 30.0, &p.req.title, 716.0);
    f.draw(pm, BOLD, 30.0, &title, 42.0, 138.0 + off, t.text);
    let mut y = 180.0 + off;
    for line in f.wrap(MONO, 17.0, &p.req.detail, 716.0).iter().take(6) {
        f.draw(pm, MONO, 17.0, line, 42.0, y, mix(t.dim, t.text, 0.4));
        y += 26.0;
    }

    let opts = p.req.options_or_default();
    for (i, (r, label)) in request_buttons(opts.len()).iter().zip(opts.iter()).enumerate() {
        let selected = i == ui.sel;
        let bg = match (selected, Ui::is_negative(label)) {
            (true, true) => t.err,
            (true, false) => accent,
            _ => t.raised,
        };
        let fg = if selected { t.bg } else { t.text };
        fill_rrect(pm, r[0], r[1], r[2], r[3], 14.0, bg, 255);
        let text = f.fit(BOLD, 20.0, &format!("{}  {}", i + 1, label), r[2] - 16.0);
        f.centered(pm, BOLD, 20.0, &text, r[0] + r[2] / 2.0, r[1] + r[3] / 2.0 + 7.0, fg);
    }
}

fn toast(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let Some((n, at)) = &ui.toast else { return };
    let age = now.saturating_duration_since(*at).as_secs_f32();
    let ttl = n.ttl_s.unwrap_or(5.0).clamp(1.0, 60.0);
    let fade = ((ttl - age) / 0.4).clamp(0.0, 1.0);
    let y = -80.0 + ease_out(age / 0.28) * 140.0;
    let a = (fade * 250.0) as u8;
    let tone = t.tone_or(&n.tone, t.accent);
    fill_rrect(pm, 110.0, y, 580.0, 76.0, 16.0, t.raised, a);
    fill_rrect(pm, 110.0, y, 6.0, 76.0, 3.0, tone, a);
    let title = f.fit(BOLD, 20.0, &n.title, 530.0);
    let clip = (0, 0, W as i32, H as i32);
    f.draw_ex(pm, BOLD, 20.0, &title, 134.0, y + 32.0, t.text, a, clip);
    let detail = f.fit(SANS, 16.0, &n.detail, 530.0);
    f.draw_ex(pm, SANS, 16.0, &detail, 134.0, y + 58.0, t.dim, a, clip);
}

fn flash(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let Some((label, neg, at)) = &ui.flash else { return };
    let age = now.saturating_duration_since(*at).as_secs_f32();
    if age > 0.8 {
        return;
    }
    let a = ((1.0 - age / 0.8) * 255.0) as u8;
    let s = format!("{}  {}", if *neg { "✕" } else { "✓" }, label);
    let w = f.width(BOLD, 26.0, &s) + 64.0;
    let grow = 0.9 + 0.1 * ease_out(age / 0.2);
    let (bw, bh) = (w * grow, 66.0 * grow);
    let (cx, cy) = (W as f32 / 2.0, H as f32 / 2.0 + 20.0);
    fill_rrect(pm, cx - bw / 2.0, cy - bh / 2.0, bw, bh, bh / 2.0, if *neg { t.err } else { t.ok }, a);
    let tw = f.width(BOLD, 26.0, &s);
    f.draw_ex(pm, BOLD, 26.0, &s, cx - tw / 2.0, cy + 9.0, t.bg, a, (0, 0, W as i32, H as i32));
}

// ---------------------------------------------------------------- widgets

fn draw_screen(f: &mut Fonts, ui: &Ui, s: &Screen, pm: &mut Pixmap, now: Instant) {
    for (i, r) in layout(s) {
        widget(f, ui, &s.id, &s.widgets[i], r, pm, now);
    }
}

fn widget(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    if !matches!(w.kind.as_str(), "nowplaying" | "image") {
        fill_rrect(pm, r[0], r[1], r[2], r[3], t.radius, t.surface, 255);
    }
    match w.kind.as_str() {
        "gauge" => gauge(f, ui, sid, w, r, pm, now),
        "bar" => bar(f, ui, sid, w, r, pm, now),
        "spark" => spark(f, ui, w, r, pm),
        "bars" => bars(f, ui, w, r, pm),
        "list" => list(f, ui, w, r, pm),
        "text" => text_w(f, ui, w, r, pm),
        "clock" => clock_w(f, ui, w, r, pm, now),
        "image" => image_w(f, ui, w, r, pm),
        "nowplaying" if w.style == "retro" => crate::retro::draw(f, ui, sid, w, r, pm, now),
        "nowplaying" => nowplaying(f, ui, sid, w, r, pm, now),
        _ => stat(f, ui, w, r, pm),
    }
}

fn label(f: &mut Fonts, ui: &Ui, w: &Widget, r: [f32; 4], pm: &mut Pixmap) {
    if w.label.is_empty() {
        return;
    }
    let s = f.fit(BOLD, 12.0, &w.label.to_uppercase(), r[2] - 32.0);
    f.draw(pm, BOLD, 12.0, &s, r[0] + 16.0, r[1] + 26.0, ui.theme.dim);
}

fn stat(f: &mut Fonts, ui: &Ui, w: &Widget, r: [f32; 4], pm: &mut Pixmap) {
    let t = &ui.theme;
    let [x, y, wd, ht] = r;
    label(f, ui, w, r, pm);
    let avail = wd - 32.0;
    let size = f.shrink_to_fit(BOLD, (ht * 0.34).min(56.0), 14.0, &w.text, avail);
    let base = y + 30.0 + (ht - 30.0 - if w.sub.is_empty() { 0.0 } else { 22.0 }) / 2.0 + size * 0.36;
    f.draw(pm, BOLD, size, &w.text, x + 16.0, base, t.tone_or(&w.tone, t.text));
    if !w.sub.is_empty() {
        let s = f.fit(SANS, 14.0, &w.sub, avail);
        f.draw(pm, SANS, 14.0, &s, x + 16.0, y + ht - 16.0, t.dim);
    }
}

fn gauge(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let [x, y, wd, ht] = r;
    label(f, ui, w, r, pm);
    let max = w.max.unwrap_or(1.0).max(1e-6);
    let frac = (ui.value(sid, w, now) / max).clamp(0.0, 1.0);
    let bottom = if w.sub.is_empty() { 14.0 } else { 34.0 };
    let area_top = y + 36.0;
    let area_h = ht - 36.0 - bottom;
    let rad = ((area_h.min(wd - 32.0)) / 2.0 - 6.0).max(10.0);
    let (cx, cy) = (x + wd / 2.0, area_top + area_h / 2.0 + rad * 0.12);
    let sw = (rad * 0.17).clamp(6.0, 14.0);
    let col = t.tone_or(&w.tone, t.accent);
    if let Some(p) = arc_path(cx, cy, rad, 135.0, 270.0) {
        stroke(pm, &p, t.raised, 255, sw, true);
    }
    if let Some(p) = arc_path(cx, cy, rad, 135.0, 270.0 * frac.max(0.004)) {
        stroke(pm, &p, col, 255, sw, true);
    }
    let txt = if w.text.is_empty() { format!("{:.0}%", frac * 100.0) } else { w.text.clone() };
    let size = f.shrink_to_fit(BOLD, (rad * 0.52).clamp(14.0, 40.0), 12.0, &txt, rad * 1.5);
    f.centered(pm, BOLD, size, &txt, cx, cy + size * 0.36, t.text);
    if !w.sub.is_empty() {
        let s = f.fit(SANS, 13.0, &w.sub, wd - 24.0);
        f.centered(pm, SANS, 13.0, &s, cx, y + ht - 14.0, t.dim);
    }
}

fn bar(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let [x, y, wd, ht] = r;
    label(f, ui, w, r, pm);
    let max = w.max.unwrap_or(1.0).max(1e-6);
    let frac = (ui.value(sid, w, now) / max).clamp(0.0, 1.0);
    let size = f.shrink_to_fit(BOLD, (ht * 0.2).clamp(18.0, 34.0), 14.0, &w.text, wd - 32.0);
    let by = y + ht * 0.62;
    f.draw(pm, BOLD, size, &w.text, x + 16.0, by - 14.0, t.text);
    fill_rrect(pm, x + 16.0, by, wd - 32.0, 12.0, 6.0, t.raised, 255);
    fill_rrect(pm, x + 16.0, by, ((wd - 32.0) * frac).max(12.0), 12.0, 6.0, t.tone_or(&w.tone, t.accent), 255);
    if !w.sub.is_empty() {
        let s = f.fit(SANS, 14.0, &w.sub, wd - 32.0);
        f.draw(pm, SANS, 14.0, &s, x + 16.0, y + ht - 16.0, t.dim);
    }
}

fn spark(f: &mut Fonts, ui: &Ui, w: &Widget, r: [f32; 4], pm: &mut Pixmap) {
    let t = &ui.theme;
    let [x, y, wd, ht] = r;
    label(f, ui, w, r, pm);
    let col = t.tone_or(&w.tone, t.accent);
    let size = (ht * 0.15).clamp(16.0, 28.0);
    let tw = f.draw(pm, BOLD, size, &w.text, x + 16.0, y + 36.0 + size, t.text);
    if !w.sub.is_empty() {
        let s = f.fit(SANS, 14.0, &w.sub, wd - 48.0 - tw);
        f.draw(pm, SANS, 14.0, &s, x + 28.0 + tw, y + 36.0 + size, t.dim);
    }
    let gy0 = y + 52.0 + size;
    let gy1 = y + ht - 14.0;
    let (gx0, gx1) = (x + 16.0, x + wd - 16.0);
    let n = w.values.len();
    if n < 2 || gy1 - gy0 < 8.0 {
        return;
    }
    let mx = w.max.unwrap_or_else(|| w.values.iter().cloned().fold(0.0, f32::max)).max(1e-6);
    let pts: Vec<(f32, f32)> = w
        .values
        .iter()
        .enumerate()
        .map(|(i, v)| (gx0 + (gx1 - gx0) * i as f32 / (n - 1) as f32, gy1 - (gy1 - gy0) * (v / mx).clamp(0.0, 1.0)))
        .collect();
    let mut area = pts.clone();
    area.push((gx1, gy1));
    area.push((gx0, gy1));
    if let Some(p) = polyline(&area) {
        fill(pm, &p, col, 46);
    }
    if let Some(p) = polyline(&pts) {
        stroke(pm, &p, col, 255, 2.0, true);
    }
    if let Some(&(lx, ly)) = pts.last() {
        circle(pm, lx, ly, 4.0, col, 255);
    }
}

fn bars(f: &mut Fonts, ui: &Ui, w: &Widget, r: [f32; 4], pm: &mut Pixmap) {
    let t = &ui.theme;
    let [x, y, wd, ht] = r;
    label(f, ui, w, r, pm);
    if !w.text.is_empty() {
        f.right(pm, MONO, 14.0, &w.text, x + wd - 16.0, y + 26.0, t.text);
    }
    let n = w.values.len();
    if n == 0 {
        return;
    }
    let mx = w.max.unwrap_or(1.0).max(1e-6);
    let (ax, ay, aw, ah) = (x + 16.0, y + 42.0, wd - 32.0, ht - 42.0 - if w.sub.is_empty() { 14.0 } else { 34.0 });
    let gap = if n > 16 { 2.0 } else { 5.0 };
    let bw = ((aw - gap * (n - 1) as f32) / n as f32).max(1.0);
    for (i, v) in w.values.iter().enumerate() {
        let frac = (v / mx).clamp(0.0, 1.0);
        let bx = ax + i as f32 * (bw + gap);
        fill_rrect(pm, bx, ay, bw, ah, 3.0, t.raised, 255);
        let col = if frac > 0.85 { t.warn } else { t.tone_or(&w.tone, t.accent) };
        let bh = (ah * frac).max(3.0);
        fill_rrect(pm, bx, ay + ah - bh, bw, bh, 3.0, col, 255);
    }
    if !w.sub.is_empty() {
        let s = f.fit(SANS, 13.0, &w.sub, wd - 32.0);
        f.draw(pm, SANS, 13.0, &s, x + 16.0, y + ht - 14.0, t.dim);
    }
}

fn list(f: &mut Fonts, ui: &Ui, w: &Widget, r: [f32; 4], pm: &mut Pixmap) {
    let t = &ui.theme;
    let [x, y, wd, ht] = r;
    label(f, ui, w, r, pm);
    let mut ry = y + if w.label.is_empty() { 30.0 } else { 54.0 };
    for it in &w.items {
        if ry > y + ht - 10.0 {
            break;
        }
        let mut lx = x + 16.0;
        if !it.tone.is_empty() {
            circle(pm, lx + 4.0, ry - 5.0, 4.0, t.tone_or(&it.tone, t.dim), 255);
            lx += 16.0;
        }
        let vw = if it.value.is_empty() { 0.0 } else { f.width(MONO, 14.0, &it.value) };
        if vw > 0.0 {
            f.draw(pm, MONO, 14.0, &it.value, x + wd - 16.0 - vw, ry, t.dim);
        }
        let s = f.fit(SANS, 15.0, &it.label, x + wd - 16.0 - vw - 10.0 - lx);
        f.draw(pm, SANS, 15.0, &s, lx, ry, t.text);
        ry += 26.0;
    }
}

fn text_w(f: &mut Fonts, ui: &Ui, w: &Widget, r: [f32; 4], pm: &mut Pixmap) {
    let t = &ui.theme;
    let [x, y, wd, ht] = r;
    label(f, ui, w, r, pm);
    let mut ry = y + if w.label.is_empty() { 34.0 } else { 56.0 };
    for line in f.wrap(SANS, 16.0, &w.text, wd - 32.0) {
        if ry > y + ht - 10.0 {
            break;
        }
        f.draw(pm, SANS, 16.0, &line, x + 16.0, ry, t.tone_or(&w.tone, t.text));
        ry += 23.0;
    }
}

fn clock_w(f: &mut Fonts, ui: &Ui, w: &Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let [x, y, wd, ht] = r;
    label(f, ui, w, r, pm);
    let hm = ui.clock_hm(now).unwrap_or_else(|| "--:--".into());
    let size = f.shrink_to_fit(BOLD, (ht * 0.5).min(130.0), 20.0, &hm, wd - 32.0);
    let cy = y + ht / 2.0 + size * 0.3;
    f.centered(pm, BOLD, size, &hm, x + wd / 2.0, cy, t.text);
    let sub = if w.sub.is_empty() { ui.date_str(now).unwrap_or_default() } else { w.sub.clone() };
    f.centered(pm, SANS, (size * 0.2).max(14.0), &sub, x + wd / 2.0, cy + size * 0.42, t.dim);
}

fn image_w(f: &mut Fonts, ui: &Ui, w: &Widget, r: [f32; 4], pm: &mut Pixmap) {
    let t = &ui.theme;
    match ui.images.get(&w.image) {
        Some(img) => image_rrect(pm, &img.pm, r[0], r[1], r[2], r[3], t.radius, 1.0),
        None => {
            fill_rrect(pm, r[0], r[1], r[2], r[3], t.radius, t.surface, 255);
            f.centered(pm, SANS, 14.0, "no image", r[0] + r[2] / 2.0, r[1] + r[3] / 2.0, t.faint);
        }
    }
}

/// The media card: artwork with an ambient glow in its dominant colour, marquee title,
/// equaliser, self-advancing progress, and a volume overlay when `level` changes.
fn nowplaying(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let [x, y, wd, ht] = r;
    let img = ui.images.get(&w.image);
    let dom: Rgb = img.map(|i| i.dominant).unwrap_or(t.accent);
    let playing = w.playing == Some(true);
    let secs = now.saturating_duration_since(ui.started).as_secs_f32();

    fill_rrect(pm, x, y, wd, ht, t.radius + 4.0, mix(t.surface, dom, 0.12), 255);

    // artwork
    let art = (ht - 44.0).min(wd * 0.46);
    let (ax, ay) = (x + 22.0, y + (ht - art) / 2.0);
    let breathe = if playing { 0.75 + 0.25 * (secs * 1.8).sin() } else { 0.35 };
    glow(pm, ax, ay, art, art, 20.0, dom, breathe);
    match img {
        Some(i) => image_rrect(pm, &i.pm, ax, ay, art, art, 20.0, 1.0),
        None => {
            fill_rrect(pm, ax, ay, art, art, 20.0, t.raised, 255);
            f.centered(pm, SANS, art * 0.36, "♪", ax + art / 2.0, ay + art * 0.62, t.faint);
        }
    }

    // text column
    let tx = ax + art + 30.0;
    let tw = x + wd - 26.0 - tx;
    let mut lx = tx;
    if !w.label.is_empty() {
        let s = f.fit(BOLD, 13.0, &w.label.to_uppercase(), tw - 60.0);
        lx += f.draw(pm, BOLD, 13.0, &s, tx, ay + 22.0, dom) + 12.0;
    }
    if playing {
        for i in 0..4 {
            let h = 4.0 + 12.0 * (secs * (5.0 + i as f32 * 1.7) + i as f32 * 1.3).sin().abs();
            fill_rrect(pm, lx + i as f32 * 6.0, ay + 22.0 - h, 4.0, h, 1.5, dom, 255);
        }
    } else if !w.text.is_empty() {
        f.draw(pm, BOLD, 11.0, "PAUSED", lx, ay + 21.0, t.faint);
    }

    let title = if w.text.is_empty() { "Nothing playing" } else { w.text.as_str() };
    let tsize = 34.0;
    let tlen = f.width(BOLD, tsize, title);
    let clip = (tx as i32, (ay + 30.0) as i32, (tx + tw) as i32, (ay + 84.0) as i32);
    if tlen > tw && playing {
        let span = tlen + 64.0;
        let off = ((secs - 2.0).max(0.0) * 36.0) % span;
        f.draw_ex(pm, BOLD, tsize, title, tx - off, ay + 72.0, t.text, 255, clip);
        f.draw_ex(pm, BOLD, tsize, title, tx - off + span, ay + 72.0, t.text, 255, clip);
    } else {
        let s = f.fit(BOLD, tsize, title, tw);
        f.draw(pm, BOLD, tsize, &s, tx, ay + 72.0, t.text);
    }
    if !w.sub.is_empty() {
        let s = f.fit(SANS, 23.0, &w.sub, tw);
        f.draw(pm, SANS, 23.0, &s, tx, ay + 110.0, mix(t.dim, t.text, 0.35));
    }
    if let Some(it) = w.items.first() {
        let s = f.fit(SANS, 16.0, &it.label, tw);
        f.draw(pm, SANS, 16.0, &s, tx, ay + 138.0, t.dim);
    }

    if !w.text.is_empty() {
        transport(pm, r, playing, mix(t.dim, t.text, 0.5), dom, t.bg);
    }

    // progress
    let dur = w.max.unwrap_or(0.0);
    if dur > 0.0 {
        let pos = ui.media_position(sid, w, now);
        let frac = (pos / dur).clamp(0.0, 1.0);
        let py = ay + art - 34.0;
        fill_rrect(pm, tx, py, tw, 6.0, 3.0, mix(t.raised, dom, 0.15), 255);
        fill_rrect(pm, tx, py, (tw * frac).max(6.0), 6.0, 3.0, dom, 255);
        circle(pm, tx + tw * frac, py + 3.0, if playing { 7.0 } else { 5.0 }, t.text, 255);
        f.draw(pm, MONO, 13.0, &fmt_time(pos), tx, py + 28.0, t.dim);
        f.right(pm, MONO, 13.0, &format!("-{}", fmt_time(dur - pos)), tx + tw, py + 28.0, t.dim);
    }

    // volume overlay
    if let (Some(level), Some(age)) = (w.level, ui.level_age(sid, &w.id, now)) {
        if age < 1.5 {
            let a = ((1.5 - age) / 0.3).clamp(0.0, 1.0);
            fill_rrect(pm, ax, ay, art, art, 20.0, t.bg, (a * 170.0) as u8);
            let (cx, cy, rad) = (ax + art / 2.0, ay + art / 2.0, art * 0.3);
            if let Some(p) = arc_path(cx, cy, rad, 135.0, 270.0) {
                stroke(pm, &p, t.raised, (a * 255.0) as u8, 10.0, true);
            }
            if let Some(p) = arc_path(cx, cy, rad, 135.0, 270.0 * level.clamp(0.004, 1.0)) {
                stroke(pm, &p, dom, (a * 255.0) as u8, 10.0, true);
            }
            let s = format!("{:.0}", level.clamp(0.0, 1.0) * 100.0);
            let sw = f.width(BOLD, 34.0, &s);
            f.draw_ex(pm, BOLD, 34.0, &s, cx - sw / 2.0, cy + 12.0, t.text, (a * 255.0) as u8, (0, 0, W as i32, H as i32));
        }
    }
}
