//! Standby: calm full-screen faces when nothing is happening. It starts after some idle
//! minutes, when the Mac locks, or from the quick menu; the knob flips faces, anything else
//! brings Perch back.

use std::time::{Duration, Instant};

use tiny_skia::Pixmap;

use crate::draw::*;
use crate::state::Ui;
use crate::text::{Fonts, BOLD, SANS};
use crate::theme::{mix, Rgb};
use crate::{H, W};

pub const FACES: [&str; 6] = ["clock", "album", "weather", "photos", "analog", "words"];

pub fn face_title(id: &str) -> &'static str {
    match id {
        "clock" => "Big clock",
        "album" => "Album art",
        "weather" => "Weather",
        "photos" => "Photo frame",
        "analog" => "Analog clock",
        "words" => "Word clock",
        _ => "",
    }
}

#[derive(Clone, Debug)]
pub struct Standby {
    /// Index into the faces that can show right now.
    pub face: usize,
    pub at: Instant,
    pub face_at: Instant,
    /// Started because the Mac locked (it ends again when it unlocks).
    pub locked: bool,
}

/// The screen that carries the weather (from the standby module).
pub const WEATHER: &str = "standby/weather";

impl Ui {
    /// Faces that have something to show, in the user's order.
    pub fn standby_faces(&self) -> Vec<&'static str> {
        let album = self.album().is_some();
        let weather = self.screens.get(WEATHER).is_some_and(|s| !s.widgets.is_empty());
        let photos = self.photo_ids().len() > 0;
        let mut out: Vec<&'static str> = Vec::new();
        for id in &self.prefs.standby_faces {
            if let Some(f) = FACES.iter().find(|f| *f == id) {
                let ok = match *f {
                    "album" => album,
                    "weather" => weather,
                    "photos" => photos,
                    _ => true,
                };
                if ok && !out.contains(f) {
                    out.push(f);
                }
            }
        }
        if out.is_empty() {
            out.push("clock");
        }
        out
    }

    pub fn photo_ids(&self) -> Vec<String> {
        let mut v: Vec<String> = self.images.ids().into_iter().filter(|k| k.starts_with("photo/")).collect();
        // in the order they were sent: photo/2 before photo/10
        v.sort_by_key(|k| (k[6..].parse::<u32>().unwrap_or(u32::MAX), k.clone()));
        v
    }

    /// The playing track's widget, if something is playing with artwork.
    pub fn album(&self) -> Option<&perch_proto::Widget> {
        self.screens.values().flat_map(|s| s.widgets.iter()).find(|w| w.kind == "nowplaying" && w.playing == Some(true) && !w.image.is_empty())
    }

    pub fn standby_start(&mut self, locked: bool, now: Instant) {
        if self.standby.is_some() {
            return;
        }
        self.close_radial();
        self.standby = Some(Standby { face: 0, at: now, face_at: now, locked });
    }

    pub fn standby_stop(&mut self) {
        self.standby = None;
    }

    pub fn standby_turn(&mut self, d: i32, now: Instant) {
        let n = self.standby_faces().len().max(1);
        if let Some(s) = self.standby.as_mut() {
            s.face = ((s.face as i64 + d.signum() as i64).rem_euclid(n as i64)) as usize;
            s.face_at = now;
        }
    }

    /// Start after idle minutes; rotate faces.
    pub fn standby_tick(&mut self, now: Instant) {
        let busy = !self.requests.is_empty() || self.radial.is_some() || self.voice.is_some() || self.note.is_some();
        match &mut self.standby {
            None => {
                let after = self.prefs.standby_after_min;
                if after > 0 && !busy && self.full_video().is_none() && now.saturating_duration_since(self.last_active) >= Duration::from_secs(after as u64 * 60) {
                    self.standby_start(false, now);
                }
            }
            Some(s) => {
                let rot = self.prefs.standby_rotate_min;
                if rot > 0 && now.saturating_duration_since(s.face_at) >= Duration::from_secs(rot as u64 * 60) {
                    self.standby_turn(1, now);
                }
            }
        }
    }
}

/// Local (hours, minutes, seconds).
fn hms(ui: &Ui, now: Instant) -> Option<(i64, i64, i64)> {
    let s = ui.local_secs(now)?;
    Some(((s / 3600).rem_euclid(24), (s / 60).rem_euclid(60), s.rem_euclid(60)))
}

pub fn draw(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let Some(sb) = &ui.standby else { return };
    let t = &ui.theme;
    let faces = ui.standby_faces();
    let face = faces[sb.face.min(faces.len() - 1)];
    let (w, h) = (W as f32, H as f32);
    rect(pm, 0.0, 0.0, w, h, t.bg, 255);
    match face {
        "album" => album(f, ui, pm, now),
        "weather" => weather(f, ui, pm),
        "photos" => photos(f, ui, pm, now, sb),
        "analog" => analog(f, ui, pm, now),
        "words" => words(f, ui, pm, now),
        _ if crate::overhaul::on(ui) => crate::overhaul::standby_clock(f, ui, pm, now, hms(ui, now), &date_line(ui, now)),
        _ => big_clock(f, ui, pm, now),
    }
    // which face, for a moment after it changes
    let age = now.saturating_duration_since(sb.face_at).as_secs_f32();
    if age < 1.6 && faces.len() > 1 {
        let a = ((1.6 - age) / 0.4).clamp(0.0, 1.0);
        let n = faces.len() as f32;
        let x0 = 24.0;
        for i in 0..faces.len() {
            circle(pm, x0 + i as f32 * 14.0, h - 24.0, 3.5, if faces[i] == face { t.accent } else { t.faint }, (a * 255.0) as u8);
        }
        let _ = n;
        f.draw_ex(pm, SANS, 14.0, face_title(face), x0 + faces.len() as f32 * 14.0 + 8.0, h - 19.0, t.dim, (a * 255.0) as u8, (0, 0, W as i32, H as i32));
    }
}

fn date_line(ui: &Ui, now: Instant) -> String {
    ui.date_str(now).unwrap_or_default()
}

/// Two big cards for hours and minutes, split across the middle like a flip clock.
fn big_clock(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let Some((hh, mm, ss)) = hms(ui, now) else {
        f.centered(pm, BOLD, 30.0, "Waiting for the time…", W as f32 / 2.0, H as f32 / 2.0, t.dim);
        return;
    };
    // keep clear of the knob: the cards sit left of it
    let right = t.right_limit(60.0, 420.0).min(W as f32) - 24.0;
    let gap = 18.0;
    let cw = ((right - 24.0 - gap) / 2.0).min(300.0);
    let ch = cw * 1.12;
    let x0 = (24.0 + right - (cw * 2.0 + gap)) / 2.0;
    let y0 = 40.0 + (H as f32 - 110.0 - ch) / 2.0;
    let face = if t.display == BOLD { BOLD } else { t.display };
    for (i, v) in [hh, mm].iter().enumerate() {
        let x = x0 + i as f32 * (cw + gap);
        fill_rrect(pm, x, y0, cw, ch, t.radius.max(4.0) + 4.0, t.surface, 255);
        let s = format!("{v:02}");
        let size = f.shrink_to_fit(face, ch * 0.78, 40.0, &s, cw - 24.0);
        f.centered(pm, face, size, &s, x + cw / 2.0, y0 + ch / 2.0 + size * 0.36, t.text);
        // the split
        rect(pm, x, y0 + ch / 2.0 - 1.5, cw, 3.0, t.bg, 255);
        circle(pm, x + 1.0, y0 + ch / 2.0, 5.0, t.bg, 255);
        circle(pm, x + cw - 1.0, y0 + ch / 2.0, 5.0, t.bg, 255);
    }
    // seconds as a thin line under the cards
    let lw = cw * 2.0 + gap;
    rect(pm, x0, y0 + ch + 18.0, lw, 3.0, t.raised, 255);
    rect(pm, x0, y0 + ch + 18.0, lw * (ss as f32 / 59.0), 3.0, t.accent, 255);
    f.centered(pm, SANS, 24.0, &date_line(ui, now), x0 + lw / 2.0, y0 + ch + 58.0, t.dim);
}

fn analog(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let Some((hh, mm, ss)) = hms(ui, now) else { return };
    let (cx, cy, r) = (300.0, 250.0, 190.0);
    circle(pm, cx, cy, r, t.surface, 255);
    for i in 0..60 {
        let a = (i as f32 * 6.0 - 90.0).to_radians();
        let (len, wd) = if i % 5 == 0 { (22.0, 4.0) } else { (8.0, 1.5) };
        let p = |rr: f32| (cx + rr * a.cos(), cy + rr * a.sin());
        if let Some(path) = polyline(&[p(r - 14.0 - len), p(r - 14.0)]) {
            stroke(pm, &path, if i % 5 == 0 { t.text } else { t.faint }, 255, wd, true);
        }
    }
    let hand = |pm: &mut Pixmap, deg: f32, len: f32, wd: f32, c: Rgb| {
        let a = (deg - 90.0).to_radians();
        if let Some(path) = polyline(&[(cx - 18.0 * a.cos(), cy - 18.0 * a.sin()), (cx + len * a.cos(), cy + len * a.sin())]) {
            stroke(pm, &path, c, 255, wd, true);
        }
    };
    let (h, m, s) = (hh as f32, mm as f32, ss as f32);
    hand(pm, (h % 12.0 + m / 60.0) * 30.0, r * 0.52, 10.0, t.text);
    hand(pm, (m + s / 60.0) * 6.0, r * 0.78, 6.0, t.text);
    hand(pm, s * 6.0, r * 0.84, 2.5, t.accent);
    circle(pm, cx, cy, 9.0, t.accent, 255);
    let tx = 540.0;
    let face = t.display;
    f.draw(pm, face, 46.0, &format!("{hh:02}:{mm:02}"), tx, 330.0, t.text);
    f.draw(pm, SANS, 22.0, &date_line(ui, now), tx, 370.0, t.dim);
}

fn words(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let Some((hh, mm, _)) = hms(ui, now) else { return };
    let phrase = phrase_for(hh, mm);
    let maxw = t.right_limit(60.0, 420.0).min(W as f32) - 80.0;
    let face = if t.display == BOLD { BOLD } else { t.display };
    let lines = f.wrap(face, 64.0, &phrase, maxw);
    let lh = 74.0;
    let y0 = (H as f32 - lines.len() as f32 * lh) / 2.0 + 40.0;
    for (i, l) in lines.iter().enumerate() {
        f.draw(pm, face, 64.0, l, 48.0, y0 + i as f32 * lh, if i == lines.len() - 1 { t.accent } else { t.text });
    }
    f.draw(pm, SANS, 22.0, &date_line(ui, now), 50.0, y0 + lines.len() as f32 * lh + 10.0, t.dim);
}

/// "It's twenty past nine": the time to the nearest five minutes, in words.
pub fn phrase_for(hh: i64, mm: i64) -> String {
    const N: [&str; 12] = ["twelve", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven"];
    let m5 = ((mm + 2) / 5 * 5) % 60;
    let hour = if mm + 2 >= 60 || m5 > 30 { hh + 1 } else { hh };
    let name = N[hour.rem_euclid(12) as usize];
    let by = |m: i64| match m {
        5 => "five",
        10 => "ten",
        15 => "quarter",
        20 => "twenty",
        25 => "twenty-five",
        _ => "half",
    };
    match m5 {
        0 => format!("It's {name} o'clock"),
        m if m <= 30 => format!("It's {} past {name}", by(m)),
        m => format!("It's {} to {name}", by(60 - m)),
    }
}

fn album(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let t = &ui.theme;
    let Some(w) = ui.album() else { return };
    let Some(img) = ui.images.get(&w.image) else { return };
    let dom = img.dominant;
    // the colour of the album behind everything, darker towards the edges
    rect(pm, 0.0, 0.0, W as f32, H as f32, mix(t.bg, dom, 0.18), 255);
    circle(pm, 240.0, 240.0, 330.0, mix(t.bg, dom, 0.28), 90);
    let side = 400.0;
    let (ax, ay) = (40.0, 40.0);
    image_rrect(pm, &img.pm, ax, ay, side, side, 18.0, 1.0);
    let tx = ax + side + 36.0;
    let maxw = t.right_limit(200.0, 460.0).min(W as f32) - tx - 20.0;
    let title = f.wrap(BOLD, 30.0, &w.text, maxw);
    let mut y = 250.0;
    for l in title.iter().take(3) {
        f.draw(pm, BOLD, 30.0, l, tx, y, t.text);
        y += 36.0;
    }
    let sub = f.fit(SANS, 20.0, &w.sub, maxw);
    f.draw(pm, SANS, 20.0, &sub, tx, y + 6.0, mix(t.text, dom, 0.3));
    if let (Some(v), Some(m)) = (w.value, w.max) {
        if m > 0.0 {
            let secs = now.saturating_duration_since(ui.started).as_secs_f32();
            let _ = secs;
            let frac = (v / m).clamp(0.0, 1.0) as f32;
            rect(pm, tx, 430.0, maxw, 4.0, mix(t.bg, dom, 0.4), 255);
            rect(pm, tx, 430.0, maxw * frac, 4.0, dom, 255);
        }
    }
}

fn weather(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap) {
    let t = &ui.theme;
    let Some(s) = ui.screens.get(WEATHER) else { return };
    let get = |id: &str| s.widgets.iter().find(|w| w.id == id);
    let face = t.display;
    if let Some(now_w) = get("now") {
        f.draw(pm, SANS, 22.0, &now_w.label.to_uppercase(), 48.0, 78.0, t.dim);
        let size = if face == BOLD { 150.0 } else { 180.0 };
        f.draw(pm, face, size, &now_w.text, 40.0, 240.0, t.text);
        let sub = f.wrap(SANS, 26.0, &now_w.sub, 420.0);
        for (i, l) in sub.iter().take(2).enumerate() {
            f.draw(pm, SANS, 26.0, l, 48.0, 292.0 + i as f32 * 32.0, t.dim);
        }
    }
    if let Some(next) = get("next") {
        let vals = &next.values;
        if vals.len() > 1 {
            let (x0, y0, gw, gh) = (48.0, 372.0, t.right_limit(330.0, 460.0).min(W as f32) - 96.0, 70.0);
            let (lo, hi) = vals.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
            let span = (hi - lo).max(1.0);
            let pts: Vec<(f32, f32)> = vals.iter().enumerate().map(|(i, v)| (x0 + gw * i as f32 / (vals.len() - 1) as f32, y0 + gh - ((*v - lo) / span) * gh)).collect();
            if let Some(p) = polyline(&pts) {
                stroke(pm, &p, t.accent, 255, 3.0, true);
            }
            f.draw(pm, SANS, 15.0, &next.label, x0, y0 - 12.0, t.faint);
            let sw_ = f.width(SANS, 15.0, &next.sub);
            f.draw(pm, SANS, 15.0, &next.sub, x0 + gw - sw_, y0 - 12.0, t.faint);
        }
    }
}

/// Slow pan and zoom over the photos the standby module sends, a new one every 20 seconds.
fn photos(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant, sb: &Standby) {
    let ids = ui.photo_ids();
    if ids.is_empty() {
        return;
    }
    let per = 20.0;
    let age = now.saturating_duration_since(sb.face_at).as_secs_f32();
    let k = (age / per) as usize;
    let id = &ids[k % ids.len()];
    let Some(img) = ui.images.get(id) else { return };
    let p = (age % per) / per; // 0..1 through this photo
    let (iw, ih) = (img.pm.width() as f32, img.pm.height() as f32);
    let cover = (W as f32 / iw).max(H as f32 / ih);
    let zoom = cover * (1.04 + 0.10 * if k % 2 == 0 { p } else { 1.0 - p });
    let (sw, sh) = (iw * zoom, ih * zoom);
    // pan from one corner towards the other, alternating
    let dir = if k % 2 == 0 { 1.0 } else { -1.0 };
    let x = (W as f32 - sw) / 2.0 + dir * (p - 0.5) * (sw - W as f32);
    let y = (H as f32 - sh) / 2.0 + dir * (0.5 - p) * (sh - H as f32) * 0.6;
    let tr = tiny_skia::Transform::from_row(zoom, 0.0, 0.0, zoom, x, y);
    pm.draw_pixmap(0, 0, img.pm.as_ref(), &tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() }, tr, None);
    // fade between photos
    let edge = (age % per).min(per - age % per);
    if edge < 0.8 {
        rect(pm, 0.0, 0.0, W as f32, H as f32, [0, 0, 0], ((0.8 - edge) / 0.8 * 255.0) as u8);
    }
    let _ = f;
}

#[cfg(test)]
mod tests {
    #[test]
    fn words() {
        use super::phrase_for;
        assert_eq!(phrase_for(9, 0), "It's nine o'clock");
        assert_eq!(phrase_for(9, 21), "It's twenty past nine");
        assert_eq!(phrase_for(9, 30), "It's half past nine");
        assert_eq!(phrase_for(9, 44), "It's quarter to ten");
        assert_eq!(phrase_for(23, 58), "It's twelve o'clock");
        assert_eq!(phrase_for(12, 5), "It's five past twelve");
    }
}
