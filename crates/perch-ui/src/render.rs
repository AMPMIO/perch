//! Layout + widgets + overlays -> one 800x480 frame.

use std::time::Instant;

use perch_proto::{Screen, Widget};
use tiny_skia::{Color, Pixmap, PixmapPaint, Transform};

use crate::draw::*;
use crate::state::{Ui, VoiceUi};
use crate::text::{Fonts, BOLD, MONO, NARROW, SANS};
use crate::theme::{mix, Deco, Panel, Rgb, Theme};
use crate::{ease_out, H, W};

pub const HEADER_H: f32 = 48.0;
/// Content area: x, y, w, h.
pub const CONTENT: [f32; 4] = [14.0, 58.0, 772.0, 408.0];
pub const GAP: f32 = 10.0;

/// Widgets that keep their own content clear of the knob get their whole cell.
fn keepout_aware(kind: &str) -> bool {
    matches!(kind, "nowplaying" | "menu" | "list" | "video" | "bot")
}

/// Now Playing in a theme with its own layout owns the whole screen, as designed: no header (each
/// layout carries its own source line and clock where the design puts them).
pub fn fullbleed(s: &Screen, t: &Theme) -> bool {
    let one = s.widgets.len() == 1;
    (one && s.widgets[0].kind == "nowplaying" && crate::looks::is(&s.widgets[0].style))
        || (one && crate::np::styled(t) && s.widgets[0].kind == "nowplaying" && s.widgets[0].style != "retro")
        || (one && crate::agent::designed(t) && s.widgets[0].kind == "bot")
}

/// Grid placement: (widget index, [x, y, w, h]). Explicit `at` first-come, others auto-flow.
/// Cells that would reach under the keep-out circle (the knob) are narrowed to clear it.
pub fn layout(s: &Screen, t: &Theme) -> Vec<(usize, [f32; 4])> {
    layout_in(s, t, CONTENT)
}

/// The layout on the device right now: with the mini player showing, the grid stops above it.
pub fn layout_ui(ui: &Ui, s: &Screen) -> Vec<(usize, [f32; 4])> {
    if crate::mini::shows(ui, &s.id) {
        let [x, y, w, _] = CONTENT;
        layout_in(s, &ui.theme, [x, y, w, crate::mini::TOP - 8.0 - y])
    } else {
        layout(s, &ui.theme)
    }
}

fn layout_in(s: &Screen, t: &Theme, content: [f32; 4]) -> Vec<(usize, [f32; 4])> {
    if fullbleed(s, t) {
        return vec![(0, [0.0, 0.0, W as f32, H as f32])];
    }
    let cols = s.cols.max(1) as usize;
    let rows = s.rows.max(1) as usize;
    let [x0, y0, w, h] = content;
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
        let mut rect = [
            x0 + c as f32 * (cw + GAP),
            y0 + r as f32 * (ch + GAP),
            cw * sw as f32 + GAP * (sw - 1) as f32,
            ch * sh as f32 + GAP * (sh - 1) as f32,
        ];
        if !keepout_aware(&wd.kind) {
            let lim = t.right_limit(rect[1], rect[1] + rect[3]);
            if rect[0] + rect[2] > lim {
                rect[2] = (lim - rect[0]).max(48.0);
            }
        }
        out.push((i, rect));
    }
    out
}

/// Where a question's answers are, in this theme (taps land on these).
pub fn answer_zones(t: &Theme, n: usize) -> Vec<[f32; 4]> {
    if t.mode == "overhaul" {
        crate::si::answers(n)
    } else if crate::ask::designed(t) {
        crate::ask::zones(t, n)
    } else {
        request_buttons(n)
    }
}

pub fn request_buttons(n: usize) -> Vec<[f32; 4]> {
    let n = n.clamp(1, 4);
    let (x0, y0, w, h, gap) = (18.0, 384.0, 764.0, 74.0, 12.0);
    let bw = (w - gap * (n as f32 - 1.0)) / n as f32;
    (0..n).map(|i| [x0 + i as f32 * (bw + gap), y0, bw, h]).collect()
}

pub(crate) fn tri(pm: &mut Pixmap, pts: [(f32, f32); 3], c: Rgb) {
    if let Some(p) = polyline(&[pts[0], pts[1], pts[2], pts[0]]) {
        fill(pm, &p, c, 255);
    }
}

pub(crate) fn fmt_time(s: f32) -> String {
    let s = s.max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

pub struct Renderer {
    pub fonts: Fonts,
    layer: Option<Pixmap>,
    /// The theme's background (or scanline) layer, drawn once per theme and reused.
    deco: Option<(String, Pixmap)>,
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

impl Renderer {
    pub fn new() -> Self {
        Renderer { fonts: Fonts::new(), layer: None, deco: None }
    }

    /// The background with the theme's pattern (hex grid, grid, dots) already on it, made once
    /// per theme and copied each frame (a copy is far cheaper than blending a layer).
    fn deco_layer(&mut self, t: &Theme) -> Option<&Pixmap> {
        if matches!(t.deco, Deco::None | Deco::Scanlines) {
            return None;
        }
        let key = format!("{:?}{:?}{:?}{:?}", t.deco, t.line, t.bg, t.faint);
        if self.deco.as_ref().map(|(k, _)| k != &key).unwrap_or(true) {
            let mut layer = Pixmap::new(W, H)?;
            layer.fill(Color::from_rgba8(t.bg[0], t.bg[1], t.bg[2], 255));
            draw_deco(&mut layer, t);
            self.deco = Some((key, layer));
        }
        self.deco.as_ref().map(|(_, p)| p)
    }

    /// One frame, then the warm filter over all of it when it's on.
    pub fn render(&mut self, ui: &Ui, pm: &mut Pixmap, now: Instant) {
        self.frame(ui, pm, now);
        if ui.prefs.warm {
            crate::fx::warm(pm);
        }
    }

    fn frame(&mut self, ui: &Ui, pm: &mut Pixmap, now: Instant) {
        self.fonts.set_family(if ui.theme.mode == "overhaul" { "" } else { &ui.theme.font });
        match self.deco_layer(&ui.theme) {
            Some(layer) if layer.data().len() == pm.data().len() => pm.data_mut().copy_from_slice(layer.data()),
            _ => {
                let t = &ui.theme;
                pm.fill(Color::from_rgba8(t.bg[0], t.bg[1], t.bg[2], 255));
            }
        }
        let t = &ui.theme;
        if ui.game.is_some() && ui.requests.is_empty() {
            crate::game::draw(&mut self.fonts, ui, pm, now);
            flash(&mut self.fonts, ui, pm, now);
            toast(&mut self.fonts, ui, pm, now);
            return;
        }
        if ui.standby.is_some() && ui.requests.is_empty() {
            crate::standby::draw(&mut self.fonts, ui, pm, now);
            toast(&mut self.fonts, ui, pm, now);
            flash(&mut self.fonts, ui, pm, now);
            voice(&mut self.fonts, ui, pm, now);
            return;
        }
        // Second Impact asks its questions full screen: nothing else is drawn under them
        // a question gets the whole screen in Second Impact and in every theme with its own look
        let si_req = !ui.requests.is_empty() && (crate::overhaul::on(ui) || crate::ask::designed(&ui.theme));
        if crate::overhaul::on(ui) && !si_req {
            crate::overhaul::backdrop(ui, pm, now);
        }
        let trans = ui
            .nav_at
            .map(|a| now.saturating_duration_since(a).as_secs_f32() / 0.24)
            .filter(|k| *k < 1.0);
        let full = ui.full_video().cloned();
        match (ui.current_screen(), trans) {
            _ if si_req && crate::overhaul::on(ui) => crate::si::request(&mut self.fonts, ui, pm, now),
            _ if si_req => crate::ask::draw(&mut self.fonts, ui, pm, now),
            (Some(_), None) if full.is_some() => {
                if let Some(w) = &full {
                    video_w(&mut self.fonts, ui, w, [0.0, 0.0, W as f32, H as f32], pm, now, true);
                }
            }
            (Some(s), Some(_)) if ui.theme.motion == "none" => draw_screen(&mut self.fonts, ui, s, pm, now),
            (Some(s), Some(k)) => {
                let layer = self.layer.get_or_insert_with(|| Pixmap::new(W, H).expect("layer"));
                layer.fill(Color::TRANSPARENT);
                draw_screen(&mut self.fonts, ui, s, layer, now);
                let e = ease_out(k);
                let dir = ui.nav_dir as f32;
                match ui.theme.motion.as_str() {
                    "fade" => {
                        let paint = PixmapPaint { opacity: e, ..PixmapPaint::default() };
                        pm.draw_pixmap(0, 0, layer.as_ref(), &paint, Transform::identity(), None);
                    }
                    "wipe" => {
                        // the new screen is uncovered behind a bright edge, in the direction of travel
                        let edge = e * W as f32;
                        let (x0, x1) = if dir >= 0.0 { (0.0, edge) } else { (W as f32 - edge, W as f32) };
                        if let Some(mut mask) = tiny_skia::Mask::new(W, H) {
                            if let Some(r) = tiny_skia::Rect::from_ltrb(x0, 0.0, x1.max(x0 + 1.0), H as f32) {
                                mask.fill_path(&tiny_skia::PathBuilder::from_rect(r), tiny_skia::FillRule::Winding, false, Transform::identity());
                            }
                            pm.draw_pixmap(0, 0, layer.as_ref(), &PixmapPaint::default(), Transform::identity(), Some(&mask));
                        }
                        let bx = if dir >= 0.0 { edge } else { W as f32 - edge };
                        rect(pm, bx - 2.0, HEADER_H, 3.0, H as f32 - HEADER_H, ui.theme.accent, 220);
                    }
                    "glitch" => {
                        // split channels that snap together, and a few torn lines
                        let jit = (1.0 - e) * 18.0 * ((k * 97.0).sin() * 0.7 + 0.3);
                        for (off, a) in [(jit, 0.35f32), (-jit, 0.35)] {
                            let paint = PixmapPaint { opacity: a * (1.0 - e), ..PixmapPaint::default() };
                            pm.draw_pixmap(off.round() as i32, 0, layer.as_ref(), &paint, Transform::identity(), None);
                        }
                        let paint = PixmapPaint { opacity: e, ..PixmapPaint::default() };
                        pm.draw_pixmap(0, 0, layer.as_ref(), &paint, Transform::identity(), None);
                        for n in 0..3 {
                            let yy = HEADER_H + ((k * 13.0 + n as f32 * 0.37).fract()) * (H as f32 - HEADER_H);
                            rect(pm, 0.0, yy, W as f32, 2.0 + n as f32, ui.theme.accent, ((1.0 - e) * 200.0) as u8);
                        }
                    }
                    _ => {
                        let dx = (1.0 - e) * 56.0 * dir;
                        let paint = PixmapPaint { opacity: e, ..PixmapPaint::default() };
                        pm.draw_pixmap(dx.round() as i32, 0, layer.as_ref(), &paint, Transform::identity(), None);
                    }
                }
            }
            (Some(s), None) => draw_screen(&mut self.fonts, ui, s, pm, now),
            (None, _) => empty_state(&mut self.fonts, ui, pm, now),
        }
        let overhaul = crate::overhaul::on(ui);
        let bleed = ui.current_screen().map(|s| fullbleed(s, &ui.theme)).unwrap_or(false);
        if (full.is_none() || trans.is_some()) && !bleed && !si_req {
            if overhaul {
                crate::overhaul::header(&mut self.fonts, ui, pm, now);
                crate::overhaul::footer(&mut self.fonts, ui, pm, now);
            } else {
                header(&mut self.fonts, ui, pm, now);
            }
        }
        if trans.is_none() && full.is_none() && !si_req {
            crate::mini::draw(&mut self.fonts, ui, pm, now);
        }
        if !ui.requests.is_empty() {
            if !si_req {
                request_modal(&mut self.fonts, ui, pm, now);
            }
            if overhaul {
                crate::overhaul::alert(&mut self.fonts, ui, pm, now);
            }
        }
        toast(&mut self.fonts, ui, pm, now);
        crate::radial::draw(&mut self.fonts, ui, pm, now);
        crate::pick::draw(&mut self.fonts, ui, pm, now);
        flash(&mut self.fonts, ui, pm, now);
        voice(&mut self.fonts, ui, pm, now);
        if let Some((x, y)) = ui.touch {
            circle(pm, x, y, 24.0, t.accent, 70);
            if let Some(p) = tiny_skia::PathBuilder::from_circle(x, y, 24.0) {
                stroke(pm, &p, t.accent, 230, 2.0, false);
            }
        }
        // the glass of a CRT sits over everything: bloom, scanlines, vignette, a slight bulge
        // (the design's own shader settings)
        if ui.theme.deco == Deco::Scanlines {
            crate::fx::crt(pm, ui.theme.accent, 3.0, 0.5, 0.9, 0.45, 0.12);
        }
        if overhaul {
            crate::overhaul::boot(&mut self.fonts, ui, pm, now);
        }
    }
}

/// The background pattern a theme asks for.
fn draw_deco(pm: &mut Pixmap, t: &Theme) {
    let (w, h) = (W as f32, H as f32);
    match t.deco {
        Deco::None | Deco::Scanlines => {}
        Deco::Grid if t.layout == "swiss" => {
            // the six-column grid the type hangs from, barely there
            let c = mix(t.bg, t.line, 0.06);
            for i in 1..6 {
                rect(pm, 28.0 + i as f32 * 126.0 - 6.0, 0.0, 1.0, h, c, 255);
            }
        }
        Deco::Grid => {
            let c = mix(t.bg, t.line, 0.35);
            let mut x = 0.0;
            while x < w {
                rect(pm, x, 0.0, 1.0, h, c, 150);
                x += 40.0;
            }
            let mut y = 0.0;
            while y < h {
                rect(pm, 0.0, y, w, 1.0, c, 150);
                y += 40.0;
            }
        }
        Deco::Dots => {
            let mut y = 12.0;
            while y < h {
                let mut x = 12.0;
                while x < w {
                    circle(pm, x, y, 1.2, t.line, 255);
                    x += 24.0;
                }
                y += 24.0;
            }
        }
        Deco::Hex => {
            // flat-topped hexagons, 22 px from centre to corner
            let r = 22.0f32;
            let (dx, dy) = (r * 1.5, r * 3f32.sqrt());
            let mut col = 0;
            let mut cx = 0.0;
            while cx < w + r {
                let mut cy = if col % 2 == 0 { 0.0 } else { dy / 2.0 };
                while cy < h + r {
                    let pts: Vec<(f32, f32)> = (0..=6)
                        .map(|k| {
                            let a = (k as f32 * 60.0).to_radians();
                            (cx + r * a.cos(), cy + r * a.sin())
                        })
                        .collect();
                    if let Some(p) = polyline(&pts) {
                        stroke(pm, &p, t.line, 120, 1.0, false);
                    }
                    cy += dy;
                }
                cx += dx;
                col += 1;
            }
        }
    }
}

/// A widget's panel in the theme's style: a filled card, an outline frame with corner
/// brackets (and ruler ticks when the theme shows codes), or nothing at all.
pub fn panel(pm: &mut Pixmap, t: &Theme, x: f32, y: f32, w: f32, h: f32) {
    match t.panel {
        Panel::Card => fill_rrect(pm, x, y, w, h, t.radius, t.surface, 255),
        // a rule along the top, like a column in print
        Panel::Flat => rect(pm, x.round(), y.round(), w.round(), if t.layout == "swiss" { 2.0 } else { 1.0 }, t.line, 255),
        Panel::Frame => {
            let (x, y, w, h) = (x.round(), y.round(), w.round(), h.round());
            if t.radius < 0.5 {
                rect(pm, x, y, w, h, t.surface, 255);
                rect(pm, x, y, w, 1.0, t.line, 255);
                rect(pm, x, y + h - 1.0, w, 1.0, t.line, 255);
                rect(pm, x, y, 1.0, h, t.line, 255);
                rect(pm, x + w - 1.0, y, 1.0, h, t.line, 255);
            } else {
                fill_rrect(pm, x, y, w, h, t.radius, t.surface, 255);
                stroke_rrect(pm, x + 0.5, y + 0.5, w - 1.0, h - 1.0, t.radius, t.line, 255, 1.0);
            }
            let l = 14.0f32.min(w / 4.0).min(h / 4.0);
            for (bx, by, bw, bh) in [
                (x, y, l, 2.0),
                (x, y, 2.0, l),
                (x + w - l, y, l, 2.0),
                (x + w - 2.0, y, 2.0, l),
                (x, y + h - 2.0, l, 2.0),
                (x, y + h - l, 2.0, l),
                (x + w - l, y + h - 2.0, l, 2.0),
                (x + w - 2.0, y + h - l, 2.0, l),
            ] {
                rect(pm, bx, by, bw, bh, t.accent, 255);
            }
            if t.codes && w > 120.0 {
                for k in 0..9 {
                    let th = if k % 4 == 0 { 6.0 } else { 3.0 };
                    rect(pm, x + w - 24.0 - k as f32 * 6.0, y + h - th - 4.0, 1.0, th, t.faint, 255);
                }
            }
        }
    }
}

/// A short system code for a panel (stable per widget id): "3F".
fn code_for(id: &str) -> String {
    let h = id.bytes().fold(0x811c9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x01000193));
    format!("{:02X}", h & 0xff)
}

/// Diagonal hazard stripes filling a band.
pub fn hazard(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, a: Rgb, b: Rgb) {
    hazard_off(pm, x, y, w, h, a, b, 0.0);
}

/// Hazard stripes shifted `off` pixels (0..22 is one full stripe), for bands that crawl.
pub fn hazard_off(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, a: Rgb, b: Rgb, off: f32) {
    rect(pm, x, y, w, h, b, 255);
    let step = 22.0;
    let mut sx = x - h - 22.0 + off.rem_euclid(22.0);
    while sx < x + w {
        let clamp = |v: f32| v.clamp(x, x + w);
        let pts = [(clamp(sx), y + h), (clamp(sx + h), y), (clamp(sx + h + 11.0), y), (clamp(sx + 11.0), y + h), (clamp(sx), y + h)];
        if let Some(p) = polyline(&pts) {
            fill(pm, &p, a, 255);
        }
        sx += step;
    }
}

// ---------------------------------------------------------------- chrome

fn header(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    rect(pm, 0.0, 0.0, W as f32, HEADER_H, t.bg, 255);
    circle(pm, 22.0, 24.0, 5.0, if ui.hub { t.ok } else { t.faint }, 255);
    let title = ui.current_screen().map(|s| if s.title.is_empty() { s.id.clone() } else { s.title.clone() });
    let title = title.as_deref().unwrap_or("perch").to_string();
    let title = if t.caps { title.to_uppercase() } else { title };
    let tsize = if t.display == BOLD { 18.0 } else { 21.0 };
    let title = f.fit(t.display, tsize, &title, 380.0);
    f.draw(pm, t.display, tsize, &title, 36.0, 31.0, t.text);

    // the clock and pager dots stop where the knob starts
    let mut right = t.right_limit(10.0, 38.0).min(W as f32 - 18.0);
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
    // Notification Center badge: accent when questions are waiting, quiet for unread news
    let (waiting, unread) = ui.badge();
    if ui.prefs.center && waiting + unread > 0 {
        let s = format!("{}", waiting + unread);
        let w = f.width(BOLD, 14.0, &s) + 34.0;
        let (bg, fg) = if waiting > 0 { (t.accent, t.bg) } else { (t.raised, t.text) };
        fill_rrect(pm, right - w, 13.0, w, 24.0, 12.0, bg, 255);
        bell(pm, right - w + 13.0, 25.0, fg);
        f.draw(pm, BOLD, 14.0, &s, right - w + 22.0, 30.0, fg);
        right -= w + 12.0;
    }
    if ui.prefs.dnd {
        // crescent moon
        circle(pm, right - 10.0, 25.0, 8.0, t.dim, 255);
        circle(pm, right - 6.0, 21.5, 7.0, t.bg, 255);
    }
    if t.panel == Panel::Frame {
        rect(pm, 0.0, HEADER_H - 2.0, W as f32, 2.0, t.accent, 200);
        let mut x = 0.0;
        while x < W as f32 {
            rect(pm, x, HEADER_H - 7.0, 1.0, 5.0, t.accent, 160);
            x += 40.0;
        }
    } else {
        rect(pm, 0.0, HEADER_H - 1.0, W as f32, 1.0, t.line, 255);
    }
}

/// A small bell for the notification badge.
fn bell(pm: &mut Pixmap, cx: f32, cy: f32, c: Rgb) {
    let mut pb = tiny_skia::PathBuilder::new();
    pb.move_to(cx - 5.0, cy + 3.0);
    pb.line_to(cx - 4.0, cy - 2.0);
    pb.quad_to(cx - 4.0, cy - 6.5, cx, cy - 6.5);
    pb.quad_to(cx + 4.0, cy - 6.5, cx + 4.0, cy - 2.0);
    pb.line_to(cx + 5.0, cy + 3.0);
    pb.close();
    if let Some(path) = pb.finish() {
        let mut paint = tiny_skia::Paint::default();
        paint.set_color_rgba8(c[0], c[1], c[2], 255);
        paint.anti_alias = true;
        pm.fill_path(&path, &paint, tiny_skia::FillRule::Winding, Transform::identity(), None);
    }
    circle(pm, cx, cy + 5.0, 1.8, c, 255);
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

/// Where the four top buttons' labels sit while a popup is open (also tappable).
pub fn preset_chips() -> [[f32; 4]; 4] {
    let (x0, w, gap) = (14.0, 164.0, 8.0);
    [0, 1, 2, 3].map(|i| [x0 + i as f32 * (w + gap), 8.0, w, 32.0])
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

    // the four top buttons, labelled right under them
    rect(pm, 0.0, 0.0, W as f32, HEADER_H, t.bg, 255);
    // a notification opened from the center has no "Later": it's already waiting there
    let local = p.origin == crate::state::LOCAL;
    let labels = [if local { "Back" } else { "Dismiss" }, "Open", if local { "—" } else { "Later" }, if ui.requests.len() > 1 { "Next" } else { "—" }];
    for (i, (r, l)) in preset_chips().iter().zip(labels).enumerate() {
        let enabled = match i {
            1 => !p.req.open.is_empty(),
            2 => !local,
            3 => ui.requests.len() > 1,
            _ => true,
        };
        fill_rrect(pm, r[0], r[1], r[2], r[3], 16.0, t.surface, 255);
        circle(pm, r[0] + 18.0, r[1] + 16.0, 10.0, if enabled { t.raised } else { t.surface }, 255);
        f.centered(pm, BOLD, 13.0, &format!("{}", i + 1), r[0] + 18.0, r[1] + 20.5, if enabled { t.text } else { t.faint });
        f.draw(pm, BOLD, 15.0, l, r[0] + 36.0, r[1] + 21.5, if enabled { t.dim } else { t.faint });
    }
    rect(pm, 0.0, HEADER_H - 1.0, W as f32, 1.0, t.line, 255);

    let cw = t.right_limit(60.0, 368.0).min(782.0) - 18.0;
    let inner = cw - 48.0;
    let (px, py, ph) = (18.0, 60.0 + off, 308.0);
    let src = if p.req.source.is_empty() { "AGENT".to_string() } else { p.req.source.to_uppercase() };
    if t.alarm {
        // the alarm: a red wash, hazard stripes along the card, the title in the display face
        let edge = (60.0 + 120.0 * pulse) as u8;
        let (sw_, sh_) = (W as f32, H as f32);
        rect(pm, 0.0, HEADER_H, sw_, 4.0, t.err, edge);
        rect(pm, 0.0, sh_ - 4.0, sw_, 4.0, t.err, edge);
        rect(pm, 0.0, HEADER_H + 4.0, 4.0, sh_ - HEADER_H - 8.0, t.err, edge);
        rect(pm, sw_ - 4.0, HEADER_H + 4.0, 4.0, sh_ - HEADER_H - 8.0, t.err, edge);
        fill_rrect(pm, px, py, cw, ph, t.radius, t.surface, 255);
        hazard_off(pm, px, py, cw, 14.0, t.warn, t.bg, if crate::overhaul::on(ui) { (secs * 30.0) % 22.0 } else { 0.0 });
        stroke_rrect(pm, px, py, cw, ph, t.radius, t.err, (120.0 + 135.0 * pulse) as u8, 3.0);
        let tag = f.fit(NARROW, 16.0, &format!("ALERT // {src}"), inner - 100.0);
        f.draw(pm, NARROW, 16.0, &tag, 42.0, py + 40.0, t.err);
    } else {
        fill_rrect(pm, px, py, cw, ph, 18.0, t.surface, 255);
        stroke_rrect(pm, px, py, cw, ph, 18.0, accent, (50.0 + 170.0 * pulse) as u8, 2.0);
        let src = f.fit(BOLD, 14.0, &src, inner - 100.0);
        f.draw(pm, BOLD, 14.0, &src, 42.0, py + 34.0, accent);
    }
    if ui.requests.len() > 1 {
        f.right(pm, SANS, 14.0, &format!("1 of {}", ui.requests.len()), 42.0 + inner, py + 34.0, t.dim);
    }
    let (tface, tsize) = if t.display == BOLD { (BOLD, 28.0) } else { (t.display, 34.0) };
    let title_text = if t.alarm && t.caps { p.req.title.to_uppercase() } else { p.req.title.clone() };
    let title = f.fit(tface, tsize, &title_text, inner);
    f.draw(pm, tface, tsize, &title, 42.0, py + 76.0, t.text);

    // body: the message, or the spoken reply about to go out
    let (by, bh) = (py + 96.0, ph - 96.0 - 34.0);
    if let Some((text, at)) = &ui.reply {
        let k = (now.saturating_duration_since(*at).as_secs_f32() / crate::state::REPLY_SECS).clamp(0.0, 1.0);
        f.draw(pm, BOLD, 13.0, "YOUR REPLY", 42.0, by + 18.0, t.dim);
        let mut y = by + 50.0;
        for line in f.wrap(BOLD, 22.0, &format!("“{text}”"), inner).iter().take(4) {
            f.draw(pm, BOLD, 22.0, line, 42.0, y, t.text);
            y += 30.0;
        }
        fill_rrect(pm, 42.0, py + ph - 30.0, inner, 6.0, 3.0, t.raised, 255);
        fill_rrect(pm, 42.0, py + ph - 30.0, (inner * (1.0 - k)).max(6.0), 6.0, 3.0, accent, 255);
        f.draw(pm, SANS, 13.0, "Sending… press the knob to send now, Back to cancel", 42.0, py + ph - 10.0, t.dim);
    } else {
        let lines = f.wrap(MONO, 17.0, &p.req.detail, inner - 14.0);
        let total = lines.len() as f32 * 26.0;
        let max = (total - bh + 8.0).max(0.0);
        ui.rmax.set(max);
        let scroll = ui.rscroll.min(max);
        let clip = (40, by as i32, (42.0 + inner) as i32, (by + bh) as i32);
        let mut y = by + 20.0 - scroll;
        for line in &lines {
            if y > by - 4.0 && y < by + bh + 22.0 {
                f.draw_ex(pm, MONO, 17.0, line, 42.0, y, mix(t.dim, t.text, 0.4), 255, clip);
            }
            y += 26.0;
        }
        if max > 0.0 {
            // scrollbar + where the knob goes next
            let track = bh - 8.0;
            let th = (track * bh / total).max(24.0);
            let ty = by + 4.0 + (track - th) * (scroll / max);
            fill_rrect(pm, 30.0 + inner, by + 4.0, 4.0, track, 2.0, t.raised, 255);
            fill_rrect(pm, 30.0 + inner, ty, 4.0, th, 2.0, t.dim, 255);
        }
        let hint = if max > 0.0 && scroll < max - 0.5 && !ui.sel_on {
            "Turn the knob to read on"
        } else if !ui.sel_on {
            "Turn the knob to pick, or tap a button"
        } else {
            "Press the knob to choose"
        };
        let voice = if p.req.no_voice { "" } else { "  ·  hold Back to answer by voice" };
        let s = f.fit(SANS, 13.0, &format!("{hint}{voice}"), inner);
        f.draw(pm, SANS, 13.0, &s, 42.0, py + ph - 14.0, t.faint);
    }

    let opts = p.req.options_or_default();
    for (i, (r, label)) in request_buttons(opts.len()).iter().zip(opts.iter()).enumerate() {
        let selected = ui.sel_on && i == ui.sel;
        let bg = match (selected, Ui::is_negative(label)) {
            (true, true) => t.err,
            (true, false) => accent,
            _ => t.raised,
        };
        let fg = if selected { t.bg } else { t.text };
        fill_rrect(pm, r[0], r[1], r[2], r[3], 14.0, bg, 255);
        let text = f.fit(BOLD, 20.0, label, r[2] - 16.0);
        f.centered(pm, BOLD, 20.0, &text, r[0] + r[2] / 2.0, r[1] + r[3] / 2.0 + 7.0, fg);
    }
}

thread_local! {
    static NP_BG: std::cell::RefCell<Option<(String, Pixmap)>> = const { std::cell::RefCell::new(None) };
}

/// The player's background: a glow in the album's colour from behind the artwork, in a few
/// flat steps blended with a 4x4 ordered (Bayer) dither in 2-pixel dots. Made once per
/// album and size, then copied row by row inside the rounded corners.
fn dithered_glow(pm: &mut Pixmap, r: [f32; 4], radius: f32, centre: (f32, f32), surface: Rgb, dom: Rgb) {
    const BAYER: [[f32; 4]; 4] = [[0.0, 8.0, 2.0, 10.0], [12.0, 4.0, 14.0, 6.0], [3.0, 11.0, 1.0, 9.0], [15.0, 7.0, 13.0, 5.0]];
    let (x0, y0) = (r[0].round().max(0.0) as i32, r[1].round().max(0.0) as i32);
    let (w, h) = (r[2].round() as i32, r[3].round() as i32);
    if w < 8 || h < 8 {
        return;
    }
    let key = format!("{w}x{h}{surface:?}{dom:?}{:.0}{:.0}", centre.0 - x0 as f32, centre.1 - y0 as f32);
    NP_BG.with(|cell| {
        let mut cache = cell.borrow_mut();
        if cache.as_ref().map(|(k, _)| k != &key).unwrap_or(true) {
            let Some(mut layer) = Pixmap::new(w as u32, h as u32) else { return };
            let steps = 5.0f32;
            let (cx, cy) = (centre.0 - x0 as f32, centre.1 - y0 as f32);
            let reach = w as f32 * 0.8;
            let cols: Vec<Rgb> = (0..=steps as usize).map(|k| mix(mix(surface, dom, 0.10), dom, 0.22 * k as f32 / steps)).collect();
            let data = layer.data_mut();
            for py in 0..h {
                for px in 0..w {
                    let d = ((px as f32 - cx).powi(2) + (py as f32 - cy).powi(2)).sqrt();
                    let v = (1.0 - d / reach).clamp(0.0, 1.0).powf(1.4) * steps;
                    let threshold = (BAYER[((py / 2) & 3) as usize][((px / 2) & 3) as usize] + 0.5) / 16.0;
                    let k = (v.floor() + if v.fract() > threshold { 1.0 } else { 0.0 }).min(steps) as usize;
                    let c = cols[k];
                    let i = ((py * w + px) * 4) as usize;
                    data[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
                }
            }
            *cache = Some((key, layer));
        }
        let Some((_, layer)) = cache.as_ref() else { return };
        let (pw, ph) = (pm.width() as i32, pm.height() as i32);
        let src = layer.data();
        let dst = pm.data_mut();
        let rad = radius.max(0.0);
        for py in 0..h {
            let gy = y0 + py;
            if gy < 0 || gy >= ph {
                continue;
            }
            // inset at the rounded corners (one pixel in, so the anti-aliased edge stays)
            let dy = if (py as f32) < rad { rad - py as f32 - 0.5 } else if (py as f32) > h as f32 - rad { py as f32 + 0.5 - (h as f32 - rad) } else { 0.0 };
            let inset = if dy > 0.0 { (rad - (rad * rad - dy * dy).max(0.0).sqrt()).ceil() as i32 + 1 } else { 0 };
            let (a, b) = (inset.max(0), (w - inset).min(pw - x0));
            if b <= a {
                continue;
            }
            let s0 = ((py * w + a) * 4) as usize;
            let d0 = ((gy * pw + x0 + a) * 4) as usize;
            let n = ((b - a) * 4) as usize;
            dst[d0..d0 + n].copy_from_slice(&src[s0..s0 + n]);
        }
    });
}

/// A Deck button: a big glyph or short word, its name, an optional live value. `state: "on"`
/// lights it in its colour; the knob's choice gets a ring; a tap flashes it.
fn button(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let [x, y, wd, ht] = r;
    let col = t.tone_or(&w.tone, t.accent);
    let on = w.state == "on";
    let pressed = ui.pressed.as_ref().is_some_and(|(s, id, at)| s == sid && id == &w.id && now.saturating_duration_since(*at).as_secs_f32() < 0.25);
    let fill = if on || pressed { col } else { mix(t.surface, col, 0.16) };
    let ink = if on || pressed { t.bg } else { t.text };
    let rad = t.radius.max(4.0) + 2.0;
    match t.panel {
        crate::theme::Panel::Frame => {
            rect(pm, x, y, wd, ht, fill, 255);
            rect(pm, x, y, wd, 2.0, col, 255);
        }
        _ => fill_rrect(pm, x, y, wd, ht, rad, fill, 255),
    }
    if ui.button_sel_shown(sid, &w.id, now) {
        stroke_rrect(pm, x - 3.0, y - 3.0, wd + 6.0, ht + 6.0, rad + 3.0, t.text, 230, 3.0);
    }
    let glyph = if w.text.is_empty() { w.label.chars().take(2).collect::<String>().to_uppercase() } else { w.text.clone() };
    let big = (ht * 0.38).min(wd * 0.42).clamp(16.0, 56.0);
    // symbols (⌘ ⇧ ▶) only exist in DejaVu
    let face = if glyph.chars().count() <= 2 || !glyph.is_ascii() { BOLD } else { t.display };
    let size = f.shrink_to_fit(face, big, 12.0, &glyph, wd - 20.0);
    let label_h = if w.label.is_empty() { 0.0 } else { 26.0 };
    f.centered(pm, face, size, &glyph, x + wd / 2.0, y + (ht - label_h) / 2.0 + size * 0.36, ink);
    if !w.label.is_empty() {
        let l = f.fit(SANS, 15.0, &w.label, wd - 16.0);
        f.centered(pm, SANS, 15.0, &l, x + wd / 2.0, y + ht - 14.0, if on || pressed { t.bg } else { t.dim });
    }
    if !w.sub.is_empty() {
        let s = f.fit(BOLD, 12.0, &w.sub, wd - 16.0);
        f.draw(pm, BOLD, 12.0, &s, x + 10.0, y + 20.0, if on || pressed { t.bg } else { col });
    }
}

/// Where a banner settles (and where a tap opens it).
pub const TOAST_Y: f32 = 60.0;
pub const TOAST_H: f32 = 76.0;

/// The banner's typefaces (title, text) and how much bigger they draw, as the Notifications page
/// set them.
fn banner_faces(ui: &Ui) -> (usize, usize, f32) {
    use crate::text::FILE;
    match ui.prefs.banner.font.as_str() {
        "rounded" => (FILE | 21, FILE | 11, 1.0),
        "inter" => (FILE | 14, FILE | 13, 1.0),
        "manrope" => (FILE | 18, FILE | 6, 1.0),
        "condensed" => (FILE | 23, FILE | 22, 1.08),
        "serif" => (FILE | 5, FILE | 5, 1.04),
        "mono" => (MONO, MONO, 0.94),
        "pixel" => (FILE | 15, FILE | 15, 1.4),
        _ => (BOLD, SANS, 1.0),
    }
}

/// The text size, in multiples of the theme's.
fn banner_scale(ui: &Ui) -> f32 {
    ui.prefs.banner.text as f32 / 100.0
}

/// A banner's height with `lines` lines of text under the title.
fn banner_h(ui: &Ui, lines: usize) -> f32 {
    let s = banner_scale(ui) * banner_faces(ui).2;
    let (ts, ds) = (20.0 * s, 16.0 * s);
    match ui.prefs.banner.size.as_str() {
        "compact" => 30.0 + 24.0 * s,
        _ => 14.0 + ts + 10.0 * s + ds + lines.saturating_sub(1) as f32 * ds * 1.3 + 15.0,
    }
}

/// The tallest a banner gets with these settings (where a tap opens it).
pub fn toast_h(ui: &Ui) -> f32 {
    banner_h(ui, if ui.prefs.banner.size == "large" { 3 } else { 1 })
}

fn toast(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let Some((n, at)) = &ui.toast else { return };
    let b = &ui.prefs.banner;
    let age = now.saturating_duration_since(*at).as_secs_f32();
    let ttl = ui.toast_ttl(n);
    let fade = ((ttl - age) / 0.4).clamp(0.0, 1.0);
    let (tf, bf, k) = banner_faces(ui);
    let s = banner_scale(ui) * k;
    let (ts, ds, hs) = (20.0 * s, 16.0 * s, 13.0 * banner_scale(ui));
    let tone = t.tone_or(&n.tone, t.accent);
    // colours: the theme's, or always dark, always light, or the notification's own colour
    let (bg, title_c, text_c, hint_c, stripe) = match b.colors.as_str() {
        "dark" => ([22, 22, 24], [246, 246, 248], [198, 198, 204], [142, 142, 150], tone),
        "light" => ([250, 250, 248], [16, 16, 18], [68, 68, 74], [120, 120, 126], tone),
        "tone" => {
            let ink = if crate::gfx::lum(tone) > 0.6 { [16, 16, 18] } else { [255, 255, 255] };
            (tone, ink, mix(ink, tone, 0.18), mix(ink, tone, 0.4), mix(tone, [0, 0, 0], 0.3))
        }
        _ => (t.raised, t.text, t.dim, t.faint, tone),
    };
    // how tall: the title alone, a line under it, or the text wrapped over up to three lines
    let size = b.size.as_str();
    let h_max = toast_h(ui);
    let x = 16.0;
    let w = t.right_limit(TOAST_Y, TOAST_Y + h_max) - 16.0 - 16.0;
    let text_w = w - 48.0;
    let lines: Vec<String> = match size {
        "compact" => Vec::new(),
        "large" if !n.detail.is_empty() => {
            let mut l = f.wrap(bf, ds, &n.detail, text_w);
            if l.len() > 3 {
                l.truncate(3);
                if let Some(last) = l.last_mut() {
                    *last = f.fit(bf, ds, &format!("{last}…"), text_w);
                }
            }
            l
        }
        _ if n.detail.is_empty() => Vec::new(),
        _ => vec![f.fit(bf, ds, &n.detail, text_w)],
    };
    let bh = banner_h(ui, lines.len().max(1));
    let y = -(bh + 4.0) + ease_out(age / 0.28) * (TOAST_Y + bh + 4.0);
    let box_a = (fade * 255.0 * b.opacity as f32 / 100.0) as u8;
    let a = (fade * 255.0) as u8;
    fill_rrect(pm, x, y, w, bh, t.radius.min(16.0), bg, box_a);
    fill_rrect(pm, x, y, 6.0, bh, 3.0f32.min(t.radius), stripe, a.min(box_a.max(160)));
    let clip = (0, 0, W as i32, H as i32);
    let hint = if size == "compact" { "" } else { "tap to open" };
    let hw = if hint.is_empty() { 0.0 } else { f.width(SANS, hs, hint) + 16.0 };
    let title_y = if size == "compact" { y + bh / 2.0 + ts * 0.36 } else { y + 14.0 + ts };
    if size == "compact" && !n.detail.is_empty() {
        // the title, then as much of the text as fits beside it
        let title = f.fit(tf, ts, &n.title, text_w * 0.6);
        let tw = f.width(tf, ts, &title);
        f.draw_ex(pm, tf, ts, &title, x + 24.0, title_y, title_c, a, clip);
        let rest = f.fit(bf, ds, &format!("·  {}", n.detail), text_w - tw - 12.0);
        f.draw_ex(pm, bf, ds, &rest, x + 24.0 + tw + 12.0, title_y, text_c, a, clip);
    } else {
        let title = f.fit(tf, ts, &n.title, text_w - hw);
        f.draw_ex(pm, tf, ts, &title, x + 24.0, title_y, title_c, a, clip);
    }
    if !hint.is_empty() {
        f.draw_ex(pm, SANS, hs, hint, x + w - 20.0 - (hw - 16.0), y + 14.0 + ts - 1.0, hint_c, a, clip);
    }
    for (i, l) in lines.iter().enumerate() {
        f.draw_ex(pm, bf, ds, l, x + 24.0, title_y + 10.0 * s + ds + i as f32 * ds * 1.3, text_c, a, clip);
    }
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
    for (i, r) in layout_ui(ui, s) {
        widget(f, ui, &s.id, &s.widgets[i], r, pm, now);
    }
}

fn widget(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    if !matches!(w.kind.as_str(), "nowplaying" | "image" | "menu" | "bot" | "button") {
        panel(pm, t, r[0], r[1], r[2], r[3]);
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
        "video" => video_w(f, ui, w, r, pm, now, false),
        "bot" if crate::agent::applies(t, r) => crate::agent::draw(f, ui, sid, w, pm, now),
        "bot" if crate::overhaul::on(ui) => crate::overhaul::bot(f, ui, w, r, pm, now),
        "bot" => crate::bot::draw(f, ui, w, r, pm, now),
        "button" => button(f, ui, sid, w, r, pm, now),
        "menu" if crate::overhaul::on(ui) => crate::overhaul::menu(f, ui, sid, w, r, pm, now),
        "menu" => menu(f, ui, sid, w, r, pm),
        "nowplaying" if crate::looks::is(&w.style) => crate::looks::draw(f, ui, sid, w, pm, now),
        "nowplaying" if w.style == "retro" && crate::skin::active(ui) => crate::skin::draw(f, ui, sid, w, r, pm, now),
        "nowplaying" if w.style == "retro" => crate::retro::draw(f, ui, sid, w, r, pm, now),
        "nowplaying" if crate::overhaul::on(ui) && !crate::np::applies(&ui.theme, r) => crate::overhaul::player(f, ui, sid, w, r, pm, now),
        "nowplaying" => nowplaying(f, ui, sid, w, r, pm, now),
        _ => stat(f, ui, w, r, pm),
    }
    if crate::overhaul::on(ui) && !matches!(w.kind.as_str(), "nowplaying" | "image" | "menu" | "bot" | "button" | "video") {
        crate::overhaul::marks(f, ui, w, r, pm, now);
    }
}

fn label(f: &mut Fonts, ui: &Ui, w: &Widget, r: [f32; 4], pm: &mut Pixmap) {
    if w.label.is_empty() {
        return;
    }
    let t = &ui.theme;
    let (face, size) = if t.display == crate::text::CONDENSED { (NARROW, 14.0) } else { (BOLD, 12.0) };
    let mut x = r[0] + 16.0;
    if t.codes {
        let code = format!("{} //", code_for(&w.id));
        x += f.draw(pm, face, size, &code, x, r[1] + 26.0, t.accent) + 6.0;
    }
    let s = f.fit(face, size, &w.label.to_uppercase(), r[0] + r[2] - 16.0 - x);
    f.draw(pm, face, size, &s, x, r[1] + 26.0, t.dim);
}

fn stat(f: &mut Fonts, ui: &Ui, w: &Widget, r: [f32; 4], pm: &mut Pixmap) {
    let t = &ui.theme;
    let [x, y, wd, ht] = r;
    label(f, ui, w, r, pm);
    let avail = wd - 32.0;
    let big = (ht * 0.34).min(56.0) * if t.display == BOLD { 1.0 } else { 1.2 };
    let size = f.shrink_to_fit(t.display, big, 14.0, &w.text, avail);
    let col = t.tone_or(&w.tone, t.text);
    if size < 24.0 && w.text.contains(' ') {
        // a sentence (an issue title, a headline): wrap it rather than shrink it to nothing
        let ws = 22.0f32.min(big);
        let room = ((ht - 30.0 - if w.sub.is_empty() { 10.0 } else { 34.0 }) / (ws * 1.3)).floor().max(1.0) as usize;
        let mut lines = f.wrap(BOLD, ws, &w.text, avail);
        if lines.len() > room {
            lines.truncate(room);
            if let Some(last) = lines.last_mut() {
                *last = f.fit(BOLD, ws, &format!("{last}…"), avail);
            }
        }
        let top = y + 30.0 + (ht - 30.0 - if w.sub.is_empty() { 0.0 } else { 22.0 } - lines.len() as f32 * ws * 1.3) / 2.0 + ws;
        for (i, l) in lines.iter().enumerate() {
            f.draw(pm, BOLD, ws, l, x + 16.0, top + i as f32 * ws * 1.3, col);
        }
    } else {
        let base = y + 30.0 + (ht - 30.0 - if w.sub.is_empty() { 0.0 } else { 22.0 }) / 2.0 + size * 0.36;
        f.draw(pm, t.display, size, &w.text, x + 16.0, base, col);
    }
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
    if t.segments {
        let n = 27.0;
        let lit = (frac * n).round();
        let each = 270.0 / n;
        let seg = rad * each.to_radians();
        let gap = rad * 3f32.to_radians();
        if let Some(p) = arc_path(cx, cy, rad, 135.0, 270.0) {
            stroke_dashed(pm, &p, t.raised, 255, sw, seg - gap, gap);
        }
        if lit > 0.0 {
            if let Some(p) = arc_path(cx, cy, rad, 135.0, each * lit) {
                stroke_dashed(pm, &p, col, 255, sw, seg - gap, gap);
            }
        }
    } else {
        if let Some(p) = arc_path(cx, cy, rad, 135.0, 270.0) {
            stroke(pm, &p, t.raised, 255, sw, true);
        }
        if let Some(p) = arc_path(cx, cy, rad, 135.0, 270.0 * frac.max(0.004)) {
            stroke(pm, &p, col, 255, sw, true);
        }
    }
    let txt = if w.text.is_empty() { format!("{:.0}%", frac * 100.0) } else { w.text.clone() };
    let grow = if t.display == BOLD { 1.0 } else { 1.25 };
    let size = f.shrink_to_fit(t.display, (rad * 0.52 * grow).clamp(14.0, 48.0), 12.0, &txt, rad * 1.5);
    f.centered(pm, t.display, size, &txt, cx, cy + size * 0.36, t.text);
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
    let size = f.shrink_to_fit(t.display, (ht * 0.2).clamp(18.0, 34.0) * if t.display == BOLD { 1.0 } else { 1.2 }, 14.0, &w.text, wd - 32.0);
    let by = y + ht * 0.62;
    f.draw(pm, t.display, size, &w.text, x + 16.0, by - 14.0, t.text);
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
        // each row stops short of the knob on its own, so rows below it get the full width
        let right = (x + wd - 16.0).min(t.right_limit(ry - 15.0, ry + 5.0));
        let vw = if it.value.is_empty() { 0.0 } else { f.width(MONO, 14.0, &it.value) };
        if vw > 0.0 {
            f.draw(pm, MONO, 14.0, &it.value, right - vw, ry, t.dim);
        }
        let s = f.fit(SANS, 15.0, &it.label, right - vw - 10.0 - lx);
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
    let size = f.shrink_to_fit(t.display, (ht * 0.5).min(130.0) * if t.display == BOLD { 1.0 } else { 1.25 }, 20.0, &hm, wd - 32.0);
    let cy = y + ht / 2.0 + size * 0.3;
    f.centered(pm, t.display, size, &hm, x + wd / 2.0, cy, t.text);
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

/// Live video (camera, a call, a clip): the latest `frame` for `w.image`, cover-fit, with a
/// small label and a live dot; a calm placeholder until frames arrive or when they stop.
fn video_w(f: &mut Fonts, ui: &Ui, w: &Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant, full: bool) {
    let t = &ui.theme;
    let radius = if full { 0.0 } else { t.radius };
    let age = ui.frames.get(&w.image).map(|at| now.saturating_duration_since(*at).as_secs_f32());
    match (ui.images.get(&w.image), age) {
        (Some(img), Some(_)) => image_rrect(pm, &img.pm, r[0], r[1], r[2], r[3], radius, 1.0),
        _ => {
            fill_rrect(pm, r[0], r[1], r[2], r[3], radius, t.surface, 255);
            let msg = if w.text.is_empty() { "Waiting for video…" } else { w.text.as_str() };
            f.centered(pm, SANS, 18.0, msg, r[0] + r[2] / 2.0, r[1] + r[3] / 2.0, t.dim);
        }
    }
    let live = age.is_some_and(|a| a < 2.0);
    let label = if w.label.is_empty() { String::new() } else { w.label.clone() };
    let paused = age.is_some() && !live;
    if !label.is_empty() || paused {
        let text = if paused { format!("{label}  ·  paused") } else { label };
        let tw = f.width(BOLD, 14.0, &text) + if live { 44.0 } else { 26.0 };
        let (x, y) = (r[0] + 14.0, r[1] + r[3] - 46.0);
        fill_rrect(pm, x, y, tw, 32.0, 16.0, t.bg, 190);
        let mut tx = x + 13.0;
        if live {
            circle(pm, x + 18.0, y + 16.0, 5.0, t.err, 255);
            tx += 16.0;
        }
        f.draw(pm, BOLD, 14.0, &text, tx, y + 21.0, t.text);
    }
}

// ---------------------------------------------------------------- media card

/// Geometry of the modern media card, shared by drawing and hit-testing so they never drift.
pub(crate) struct NpGeom {
    pub(crate) art: [f32; 4],
    /// Pill buttons under the artwork ("library", "style").
    pub(crate) under: Vec<(&'static str, [f32; 4])>,
    pub(crate) tx: f32,
    pub(crate) seek: [f32; 4],
    /// Transport row: shuffle?, prev, toggle, next, repeat?
    pub(crate) row: Vec<(&'static str, [f32; 4])>,
}

/// Band `i` of `n` from a list of levels of any length: the mean of its share (0..1).
pub fn band(values: &[f32], i: usize, n: usize) -> f32 {
    if values.is_empty() || n == 0 {
        return 0.0;
    }
    let len = values.len();
    let a = i * len / n;
    let z = ((i + 1) * len / n).max(a + 1).min(len);
    if a >= len {
        return values[len - 1].clamp(0.0, 1.0);
    }
    (values[a..z].iter().sum::<f32>() / (z - a) as f32).clamp(0.0, 1.0)
}

pub(crate) fn np_geom(w: &Widget, r: [f32; 4]) -> NpGeom {
    let [x, y, wd, ht] = r;
    let pad = 20.0;
    let has = |c: &str| w.controls.iter().any(|x| x == c);
    let unders: Vec<&'static str> = ["library", "style"].into_iter().filter(|c| has(c)).collect();
    let under_h = if unders.is_empty() { 0.0 } else { 76.0 };
    let a = (ht - 2.0 * pad - under_h).min(wd * 0.4).max(80.0);
    let (ax, ay) = (x + pad, y + pad);
    let mut under = Vec::new();
    if !unders.is_empty() {
        let n = unders.len() as f32;
        let bw = (a - 12.0 * (n - 1.0)) / n;
        for (i, c) in unders.iter().enumerate() {
            under.push((*c, [ax + i as f32 * (bw + 12.0), ay + a + 12.0, bw, under_h - 12.0]));
        }
    }
    let tx = ax + a + 28.0;
    let right = x + wd - pad;
    // Transport sits along the bottom: big targets, and clear of the knob in the top-right.
    let cy = y + ht - pad - 44.0;
    let seek = [tx, cy - 96.0, right - tx, 6.0];
    let mut items: Vec<(&'static str, f32)> = Vec::new();
    if has("shuffle") {
        items.push(("shuffle", 64.0));
    }
    items.extend([("prev", 76.0), ("toggle", 96.0), ("next", 76.0)]);
    if has("repeat") {
        items.push(("repeat", 64.0));
    }
    let total: f32 = items.iter().map(|i| i.1).sum();
    let gap = ((right - tx - total) / (items.len() as f32 - 1.0)).clamp(4.0, 40.0);
    let used = total + gap * (items.len() as f32 - 1.0);
    let mut bx = tx + ((right - tx) - used) / 2.0;
    let mut row = Vec::new();
    for (name, bw) in items {
        row.push((name, [bx, cy - 44.0, bw, 88.0]));
        bx += bw + gap;
    }
    NpGeom { art: [ax, ay, a, a], under, tx, seek, row }
}

/// Tap zones of a modern media card. "seek" reports the tapped fraction (0..1000).
pub fn np_zones(w: &Widget, r: [f32; 4], t: &Theme) -> Vec<(&'static str, [f32; 4])> {
    let g = if crate::np::applies(t, r) { crate::np::geom(t, w, r) } else { np_geom(w, r) };
    let mut z = g.row.clone();
    z.extend(g.under.iter().cloned());
    if w.max.unwrap_or(0.0) > 0.0 {
        z.push(("seek", [g.seek[0], g.seek[1] - 18.0, g.seek[2], 42.0]));
    }
    z
}

pub(crate) fn shuffle_icon(pm: &mut Pixmap, cx: f32, cy: f32, state: &str, on: Rgb, off: Rgb, halo: bool) {
    let active = matches!(state, "on" | "smart");
    let c = if active { on } else { off };
    if active && halo {
        circle(pm, cx, cy, 30.0, on, 46);
    }
    for (a, b) in [(-9.0, 9.0), (9.0, -9.0)] {
        if let Some(p) = polyline(&[(cx - 17.0, cy + a), (cx - 7.0, cy + a), (cx + 5.0, cy + b), (cx + 12.0, cy + b)]) {
            stroke(pm, &p, c, 255, 3.0, false);
        }
        tri(pm, [(cx + 11.0, cy + b - 6.5), (cx + 11.0, cy + b + 6.5), (cx + 19.0, cy + b)], c);
    }
    if active && halo {
        circle(pm, cx, cy + 26.0, 3.0, c, 255);
    }
    if state == "smart" {
        // four-point sparkle
        let (sx, sy) = (cx + 20.0, cy - 20.0);
        tri(pm, [(sx, sy - 7.0), (sx - 2.0, sy), (sx + 2.0, sy)], c);
        tri(pm, [(sx, sy + 7.0), (sx - 2.0, sy), (sx + 2.0, sy)], c);
        tri(pm, [(sx - 7.0, sy), (sx, sy - 2.0), (sx, sy + 2.0)], c);
        tri(pm, [(sx + 7.0, sy), (sx, sy - 2.0), (sx, sy + 2.0)], c);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn repeat_icon(f: &mut Fonts, pm: &mut Pixmap, cx: f32, cy: f32, state: &str, on: Rgb, off: Rgb, ink: Rgb, halo: bool) {
    let active = matches!(state, "one" | "all");
    let c = if active { on } else { off };
    if active && halo {
        circle(pm, cx, cy, 30.0, on, 46);
    }
    stroke_rrect(pm, cx - 16.0, cy - 10.0, 32.0, 20.0, 8.0, c, 255, 3.0);
    tri(pm, [(cx - 2.0, cy - 16.0), (cx - 2.0, cy - 4.0), (cx + 7.0, cy - 10.0)], c);
    tri(pm, [(cx + 2.0, cy + 4.0), (cx + 2.0, cy + 16.0), (cx - 7.0, cy + 10.0)], c);
    if state == "one" {
        circle(pm, cx + 17.0, cy - 13.0, 9.0, c, 255);
        f.centered(pm, BOLD, 12.0, "1", cx + 17.0, cy - 8.5, ink);
    }
    if active && halo {
        circle(pm, cx, cy + 26.0, 3.0, c, 255);
    }
}

/// The media card: artwork with an ambient glow in its dominant colour, marquee title,
/// equaliser, self-advancing progress, a volume overlay when `level` changes, and
/// finger-sized controls along the bottom.
fn nowplaying(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, r: [f32; 4], pm: &mut Pixmap, now: Instant) {
    if crate::np::applies(&ui.theme, r) {
        return crate::np::draw(f, ui, sid, w, pm, now);
    }
    let t = &ui.theme;
    let [x, y, wd, ht] = r;
    let g = np_geom(w, r);
    let img = ui.images.get(&w.image);
    let dom: Rgb = img.map(|i| i.dominant).unwrap_or(t.accent);
    let playing = w.playing == Some(true);
    let secs = now.saturating_duration_since(ui.started).as_secs_f32();

    fill_rrect(pm, x, y, wd, ht, t.radius + 4.0, mix(t.surface, dom, 0.12), 255);
    let [ax0, ay0, art0, _] = g.art;
    dithered_glow(pm, [x, y, wd, ht], t.radius + 4.0, (ax0 + art0 / 2.0, ay0 + art0 / 2.0), t.surface, dom);

    // artwork
    let [ax, ay, art, _] = g.art;
    // live bands from the Mac (`values`, 0..1 low to high) when the visualiser hears something
    let live = playing && !w.values.is_empty();
    let breathe = if live {
        0.55 + 0.45 * band(&w.values, 0, 6)
    } else if playing {
        0.75 + 0.25 * (secs * 1.8).sin()
    } else {
        0.35
    };
    glow(pm, ax, ay, art, art, 20.0, dom, breathe);
    match img {
        Some(i) => image_rrect(pm, &i.pm, ax, ay, art, art, 20.0, 1.0),
        None => {
            fill_rrect(pm, ax, ay, art, art, 20.0, t.raised, 255);
            f.centered(pm, SANS, art * 0.36, "♪", ax + art / 2.0, ay + art * 0.62, t.faint);
        }
    }

    // text column; every line stops short of the knob
    let tx = g.tx;
    let edge = x + wd - 20.0;
    let lim = |y0: f32, y1: f32| t.right_limit(y0, y1).min(edge) - tx;
    let ly = ay + 26.0;
    let mut lx = tx;
    if !w.label.is_empty() {
        let s = f.fit(BOLD, 14.0, &w.label.to_uppercase(), lim(ly - 14.0, ly + 2.0) - 70.0);
        lx += f.draw(pm, BOLD, 14.0, &s, tx, ly, dom) + 12.0;
    }
    if playing {
        for i in 0..4 {
            let h = if live {
                4.0 + 12.0 * band(&w.values, i, 4)
            } else {
                4.0 + 12.0 * (secs * (5.0 + i as f32 * 1.7) + i as f32 * 1.3).sin().abs()
            };
            fill_rrect(pm, lx + i as f32 * 6.0, ly - h, 4.0, h, 1.5, dom, 255);
        }
    } else if !w.text.is_empty() {
        f.draw(pm, BOLD, 12.0, "PAUSED", lx, ly - 1.0, t.faint);
    }

    let title = if w.text.is_empty() { "Nothing playing" } else { w.text.as_str() };
    let (tsize, ty) = (40.0, ay + 82.0);
    let tw = lim(ty - 32.0, ty + 10.0);
    let tlen = f.width(BOLD, tsize, title);
    let clip = (tx as i32, (ty - 40.0) as i32, (tx + tw) as i32, (ty + 12.0) as i32);
    if tlen > tw && playing {
        let span = tlen + 64.0;
        let off = ((secs - 2.0).max(0.0) * 36.0) % span;
        f.draw_ex(pm, BOLD, tsize, title, tx - off, ty, t.text, 255, clip);
        f.draw_ex(pm, BOLD, tsize, title, tx - off + span, ty, t.text, 255, clip);
    } else {
        let s = f.fit(BOLD, tsize, title, tw);
        f.draw(pm, BOLD, tsize, &s, tx, ty, t.text);
    }
    if !w.sub.is_empty() {
        let sy = ay + 122.0;
        let s = f.fit(SANS, 25.0, &w.sub, lim(sy - 20.0, sy + 6.0));
        f.draw(pm, SANS, 25.0, &s, tx, sy, mix(t.dim, t.text, 0.35));
    }
    if let Some(it) = w.items.first() {
        let sy = ay + 154.0;
        let s = f.fit(SANS, 18.0, &it.label, lim(sy - 15.0, sy + 5.0));
        f.draw(pm, SANS, 18.0, &s, tx, sy, t.dim);
    }

    // the visualiser: tall, soft bars rising behind the progress bar and the controls, each with a
    // bright cap, so the whole lower half moves with the music
    if live {
        let top = ay + if w.items.is_empty() { 140.0 } else { 172.0 };
        let bottom = y + ht - (t.radius + 4.0).max(8.0) * 0.5;
        let right = g.seek[0] + g.seek[2];
        let n = w.values.len();
        let gap = if n > 32 { 3.0 } else { 4.0 };
        let bw = ((right - tx) - gap * (n as f32 - 1.0)) / n as f32;
        let tall = bottom - top;
        for (i, v) in w.values.iter().enumerate() {
            let v = v.clamp(0.0, 1.0);
            let h = (v.powf(1.3) * tall).max(3.0);
            let bx = tx + i as f32 * (bw + gap);
            rect(pm, bx, bottom - h, bw, h, dom, (26.0 + 44.0 * v) as u8);
            rect(pm, bx, bottom - h, bw, 3.0, mix(dom, t.text, 0.3), (70.0 + 150.0 * v) as u8);
        }
    }

    // progress
    let dur = w.max.unwrap_or(0.0);
    if dur > 0.0 {
        let [px, py, pw, _] = g.seek;
        let pos = ui.media_position(sid, w, now);
        let frac = (pos / dur).clamp(0.0, 1.0);
        fill_rrect(pm, px, py, pw, 6.0, 3.0, mix(t.raised, dom, 0.15), 255);
        fill_rrect(pm, px, py, (pw * frac).max(6.0), 6.0, 3.0, dom, 255);
        circle(pm, px + pw * frac, py + 3.0, if playing { 8.0 } else { 6.0 }, t.text, 255);
        f.draw(pm, MONO, 14.0, &fmt_time(pos), px, py + 30.0, t.dim);
        f.right(pm, MONO, 14.0, &format!("-{}", fmt_time(dur - pos)), px + pw, py + 30.0, t.dim);
    }

    // transport row
    let fg = mix(t.dim, t.text, 0.6);
    let live = !w.text.is_empty();
    for (name, z) in &g.row {
        let (cx, cy) = (z[0] + z[2] / 2.0, z[1] + z[3] / 2.0);
        let c = if live { fg } else { t.faint };
        match *name {
            "prev" => {
                rect(pm, cx - 15.0, cy - 13.0, 4.0, 26.0, c, 255);
                tri(pm, [(cx + 14.0, cy - 13.0), (cx + 14.0, cy + 13.0), (cx - 9.0, cy)], c);
            }
            "next" => {
                tri(pm, [(cx - 14.0, cy - 13.0), (cx - 14.0, cy + 13.0), (cx + 9.0, cy)], c);
                rect(pm, cx + 11.0, cy - 13.0, 4.0, 26.0, c, 255);
            }
            "toggle" => {
                circle(pm, cx, cy, 42.0, if live { dom } else { t.raised }, 255);
                let ink = if live { t.bg } else { t.faint };
                if playing {
                    fill_rrect(pm, cx - 12.0, cy - 15.0, 9.0, 30.0, 2.5, ink, 255);
                    fill_rrect(pm, cx + 3.0, cy - 15.0, 9.0, 30.0, 2.5, ink, 255);
                } else {
                    tri(pm, [(cx - 10.0, cy - 17.0), (cx - 10.0, cy + 17.0), (cx + 17.0, cy)], ink);
                }
            }
            "shuffle" => shuffle_icon(pm, cx, cy, &w.shuffle, mix(dom, t.text, 0.25), c, true),
            "repeat" => repeat_icon(f, pm, cx, cy, &w.repeat, mix(dom, t.text, 0.25), c, t.bg, true),
            _ => {}
        }
    }

    // pill buttons under the art
    for (name, z) in &g.under {
        fill_rrect(pm, z[0], z[1], z[2], z[3], 16.0, mix(t.raised, dom, 0.12), 255);
        let label = match *name {
            "library" => "Library",
            _ if w.style == "retro" => "Modern",
            _ => "Retro",
        };
        let lw = f.width(BOLD, 18.0, label);
        let sx = z[0] + (z[2] - (24.0 + 12.0 + lw)) / 2.0;
        let cy = z[1] + z[3] / 2.0;
        if *name == "library" {
            for k in 0..3 {
                fill_rrect(pm, sx, cy - 9.0 + k as f32 * 7.5, 22.0, 3.5, 1.5, fg, 255);
            }
        } else {
            for i in 0..3 {
                for j in 0..3 {
                    if (i + j) % 2 == 0 {
                        rect(pm, sx + i as f32 * 8.0, cy - 11.0 + j as f32 * 8.0, 6.0, 6.0, fg, 255);
                    }
                }
            }
        }
        f.draw(pm, BOLD, 18.0, label, sx + 36.0, cy + 6.5, t.text);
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

// ---------------------------------------------------------------- menu

/// Geometry of a `menu` widget: tab pills, list area, row height, rows that fit.
pub struct MenuGeom {
    pub tabs: Vec<[f32; 4]>,
    pub list: [f32; 4],
    pub row_h: f32,
    pub visible: usize,
}

pub fn menu_geom(t: &Theme, w: &Widget, r: [f32; 4]) -> MenuGeom {
    let [x, y, wd, ht] = r;
    let mut tabs = Vec::new();
    let mut top = y;
    if !w.tabs.is_empty() {
        let th = 54.0;
        let right = t.right_limit(y, y + th).min(x + wd);
        let n = w.tabs.len() as f32;
        let gap = 8.0;
        let tw = (right - x - gap * (n - 1.0)) / n;
        for i in 0..w.tabs.len() {
            tabs.push([x + i as f32 * (tw + gap), y, tw, th]);
        }
        top = y + th + 10.0;
    }
    let row_h = 66.0;
    let list = [x, top, wd, y + ht - top];
    let visible = ((list[3] + 6.0) / row_h).floor().max(1.0) as usize;
    MenuGeom { tabs, list, row_h, visible }
}

/// First visible row so that `sel` stays on screen.
pub fn menu_top(sel: usize, top: usize, visible: usize, n: usize) -> usize {
    let mut top = top.min(sel);
    if sel >= top + visible {
        top = sel + 1 - visible;
    }
    top.min(n.saturating_sub(visible))
}

fn menu(f: &mut Fonts, ui: &Ui, sid: &str, w: &Widget, r: [f32; 4], pm: &mut Pixmap) {
    let t = &ui.theme;
    let g = menu_geom(t, w, r);
    let active = w.tab.unwrap_or(0) as usize;
    for (i, (z, label)) in g.tabs.iter().zip(&w.tabs).enumerate() {
        let on = i == active;
        fill_rrect(pm, z[0], z[1], z[2], z[3], z[3] / 2.0, if on { t.accent } else { t.surface }, 255);
        let s = f.fit(BOLD, 18.0, label, z[2] - 20.0);
        f.centered(pm, BOLD, 18.0, &s, z[0] + z[2] / 2.0, z[1] + z[3] / 2.0 + 6.5, if on { t.bg } else { t.dim });
    }
    let n = w.items.len();
    let [lx0, ly0, lw0, lh0] = g.list;
    if n == 0 {
        let msg = if w.text.is_empty() { "Nothing here" } else { w.text.as_str() };
        f.centered(pm, SANS, 20.0, msg, lx0 + lw0 / 2.0, ly0 + lh0 / 2.0, t.dim);
        return;
    }
    let st = ui.menu_state(sid, w);
    let sel = st.sel.min(n - 1);
    let top = menu_top(sel, st.top, g.visible, n);
    for i in top..(top + g.visible).min(n) {
        let it = &w.items[i];
        let ry = ly0 + (i - top) as f32 * g.row_h;
        let rh = g.row_h - 6.0;
        let rw = t.right_limit(ry, ry + rh).min(lx0 + lw0) - lx0;
        let selected = i == sel;
        fill_rrect(pm, lx0, ry, rw, rh, 14.0, if selected { mix(t.surface, t.accent, 0.24) } else { t.surface }, 255);
        if selected {
            fill_rrect(pm, lx0, ry + 12.0, 5.0, rh - 24.0, 2.5, t.accent, 255);
        }
        let mut tx = lx0 + 22.0;
        if !it.tone.is_empty() {
            circle(pm, tx + 5.0, ry + rh / 2.0, 5.0, t.tone_or(&it.tone, t.dim), 255);
            tx += 20.0;
        }
        let vw = if it.value.is_empty() { 0.0 } else { f.width(MONO, 15.0, &it.value) + 16.0 };
        if vw > 0.0 {
            f.right(pm, MONO, 15.0, &it.value, lx0 + rw - 18.0, ry + rh / 2.0 + 5.0, t.dim);
        }
        let avail = lx0 + rw - 18.0 - vw - tx;
        let s = f.fit(BOLD, 20.0, &it.label, avail);
        if it.sub.is_empty() {
            f.draw(pm, BOLD, 20.0, &s, tx, ry + rh / 2.0 + 7.0, t.text);
        } else {
            f.draw(pm, BOLD, 20.0, &s, tx, ry + 27.0, t.text);
            let sub = f.fit(SANS, 15.0, &it.sub, avail);
            f.draw(pm, SANS, 15.0, &sub, tx, ry + 49.0, t.dim);
        }
    }
    if n > g.visible {
        // scroll thumb in the right margin
        let track = lh0 - 6.0;
        let th = (track * g.visible as f32 / n as f32).max(24.0);
        let ty = ly0 + (track - th) * top as f32 / (n - g.visible) as f32;
        fill_rrect(pm, W as f32 - 9.0, ly0, 4.0, track, 2.0, t.raised, 255);
        fill_rrect(pm, W as f32 - 9.0, ty, 4.0, th, 2.0, t.dim, 255);
    }
}

// ---------------------------------------------------------------- voice

fn mic_glyph(pm: &mut Pixmap, cx: f32, cy: f32, c: Rgb) {
    fill_rrect(pm, cx - 11.0, cy - 30.0, 22.0, 38.0, 11.0, c, 255);
    if let Some(p) = arc_path(cx, cy - 6.0, 21.0, 0.0, 180.0) {
        stroke(pm, &p, c, 255, 4.0, true);
    }
    rect(pm, cx - 2.0, cy + 15.0, 4.0, 11.0, c, 255);
    fill_rrect(pm, cx - 12.0, cy + 25.0, 24.0, 4.0, 2.0, c, 255);
}

/// A quick note just saved: the words, where they went, and how to take them back.
fn note_card(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let Some((text, saved, _, at)) = &ui.note else { return };
    let age = now.saturating_duration_since(*at).as_secs_f32();
    let shown = crate::state::NOTE_SHOWN.as_secs_f32();
    if age > shown {
        return;
    }
    let a = (((shown - age) / 0.4).clamp(0.0, 1.0) * ease_out(age / 0.2)).clamp(0.0, 1.0);
    let al = |v: f32| (v * a) as u8;
    rect(pm, 0.0, HEADER_H, W as f32, H as f32 - HEADER_H, t.bg, al(200.0));
    let (x, w) = (40.0, t.right_limit(80.0, 400.0).min(W as f32) - 80.0);
    let lines = f.wrap(BOLD, 26.0, &format!("“{}”", text.trim()), w - 56.0);
    let lines = &lines[..lines.len().min(5)];
    let h = 92.0 + lines.len() as f32 * 34.0 + 40.0;
    let y = (HEADER_H + (H as f32 - HEADER_H - h) / 2.0).max(HEADER_H + 10.0);
    fill_rrect(pm, x, y, w, h, t.radius.max(6.0), t.surface, al(255.0));
    fill_rrect(pm, x, y, 6.0, h, 3.0f32.min(t.radius), t.ok, al(255.0));
    let clip = (0, 0, W as i32, H as i32);
    let head = f.fit(BOLD, 14.0, &format!("SAVED · {}", saved.to_uppercase()), w - 56.0);
    f.draw_ex(pm, BOLD, 14.0, &head, x + 28.0, y + 38.0, t.ok, al(255.0), clip);
    for (i, l) in lines.iter().enumerate() {
        f.draw_ex(pm, BOLD, 26.0, l, x + 28.0, y + 84.0 + i as f32 * 34.0, t.text, al(255.0), clip);
    }
    // the time left to undo, as a shrinking line
    let left = (1.0 - age / shown).clamp(0.0, 1.0);
    rect(pm, x + 28.0, y + h - 30.0, (w - 56.0) * left, 3.0, t.ok, al(200.0));
    f.draw_ex(pm, SANS, 14.0, "Back takes it back", x + 28.0, y + h - 10.0, t.dim, al(255.0), clip);
}

fn voice(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    note_card(f, ui, pm, now);
    let t = &ui.theme;
    let Some(v) = &ui.voice else { return };
    // the agent screen shows you talking in its own design
    if crate::agent::showing(ui) && !ui.noting && ui.talking_to.is_none() && !matches!(v, VoiceUi::Heard { error: true, .. }) {
        return;
    }
    let secs = now.saturating_duration_since(ui.started).as_secs_f32();
    let (cx, cy) = (W as f32 / 2.0, 236.0);
    match v {
        VoiceUi::Listening { at, level, latched } => {
            let e = ease_out(now.saturating_duration_since(*at).as_secs_f32() / 0.2);
            rect(pm, 0.0, HEADER_H, W as f32, H as f32 - HEADER_H, t.bg, (e * 225.0) as u8);
            let lvl = level.clamp(0.0, 1.0);
            circle(pm, cx, cy, 70.0 + lvl * 46.0, t.accent, 40);
            circle(pm, cx, cy, 70.0 + lvl * 24.0, t.accent, 70);
            circle(pm, cx, cy, 62.0, t.accent, 255);
            mic_glyph(pm, cx, cy + 2.0, t.bg);
            let head = match &ui.talking_to {
                _ if ui.noting => "Quick note…".to_string(),
                Some(a) => format!("To {a}…"),
                None => "Listening…".to_string(),
            };
            let head = f.fit(BOLD, 28.0, &head, 620.0);
            f.centered(pm, BOLD, 28.0, &head, cx, cy + 140.0, t.text);
            let to = ui.requests.front().filter(|_| !ui.noting && ui.talking_to.is_none()).map(|p| if p.req.source.is_empty() { "the agent".to_string() } else { p.req.source.clone() });
            let hint = match (to, *latched) {
                (None, true) if ui.noting => "Say it, then press Back to save".to_string(),
                (None, false) if ui.noting => "Say it, then let go to save".to_string(),
                (None, true) if ui.talking_to.is_some() => "Press Back to send it".to_string(),
                (None, false) if ui.talking_to.is_some() => "Let go to send it".to_string(),
                (Some(s), true) => format!("Answering {s} · press Back when you're done"),
                (Some(s), false) => format!("Answering {s} · let go when you're done"),
                (None, true) => "Press Back when you're done".to_string(),
                (None, false) => "Let go when you're done".to_string(),
            };
            let hint = f.fit(SANS, 17.0, &hint, 600.0);
            f.centered(pm, SANS, 17.0, &hint, cx, cy + 172.0, t.dim);
        }
        VoiceUi::Thinking { .. } => {
            rect(pm, 0.0, HEADER_H, W as f32, H as f32 - HEADER_H, t.bg, 225);
            circle(pm, cx, cy, 62.0, t.raised, 255);
            mic_glyph(pm, cx, cy + 2.0, t.dim);
            if let Some(p) = arc_path(cx, cy, 80.0, secs * 360.0, 100.0) {
                stroke(pm, &p, t.accent, 255, 6.0, true);
            }
            f.centered(pm, BOLD, 26.0, "Working it out…", cx, cy + 140.0, t.text);
        }
        VoiceUi::Heard { text, error, at } => {
            let age = now.saturating_duration_since(*at).as_secs_f32();
            let a = ((3.6 - age) / 0.4).clamp(0.0, 1.0);
            let col = if *error { t.err } else { t.accent };
            let s = if *error { text.clone() } else { format!("“{text}”") };
            let s = f.fit(BOLD, 24.0, &s, 540.0);
            let bw = f.width(BOLD, 24.0, &s) + 96.0;
            // bottom of the screen, or the top while a request's buttons are showing
            let (bx, by) = (cx - bw / 2.0, if ui.requests.is_empty() { 382.0 } else { 62.0 });
            fill_rrect(pm, bx, by, bw, 64.0, 32.0, t.raised, (a * 250.0) as u8);
            circle(pm, bx + 34.0, by + 32.0, 18.0, col, (a * 255.0) as u8);
            f.draw_ex(pm, BOLD, 24.0, &s, bx + 64.0, by + 41.0, t.text, (a * 255.0) as u8, (0, 0, W as i32, H as i32));
        }
    }
}
