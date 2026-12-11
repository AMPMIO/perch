//! The quick menu: hold preset 4, turn the knob around a ring of actions, press to choose.
//! Some items act at once; Brightness opens a dial and Notifications a smaller ring, in the
//! same place. Back goes up a level (and undoes an unfinished dial); 4 closes from anywhere.

use std::time::{Duration, Instant};

use tiny_skia::Pixmap;

use crate::draw::*;
use crate::state::{Key, Out, Ui, INBOX, SETTINGS};
use crate::text::{Fonts, BOLD, SANS};
use crate::theme::Rgb;
use crate::{ease_out, H, W};

/// `screen.show` with this id opens the menu (`perch show menu`).
pub const MENU: &str = "device/menu";
/// How long "Quiet for 1 hour" lasts.
pub const QUIET: Duration = Duration::from_secs(3600);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Brightness,
    Notifications,
    Quiet,
    Inbox,
    Dictate,
    NowPlaying,
    ScreenOff,
    Settings,
}

pub const ITEMS: [Item; 8] = [
    Item::Brightness,
    Item::Notifications,
    Item::Quiet,
    Item::Inbox,
    Item::Dictate,
    Item::NowPlaying,
    Item::ScreenOff,
    Item::Settings,
];

impl Item {
    pub fn label(self) -> &'static str {
        match self {
            Item::Brightness => "Brightness",
            Item::Notifications => "Notifications",
            Item::Quiet => "Quiet 1 h",
            Item::Inbox => "Inbox",
            Item::Dictate => "Dictate",
            Item::NowPlaying => "Now Playing",
            Item::ScreenOff => "Screen off",
            Item::Settings => "Settings",
        }
    }
    fn icon(self) -> Icon {
        match self {
            Item::Brightness => Icon::Sun,
            Item::Notifications => Icon::Bell,
            Item::Quiet => Icon::Timer,
            Item::Inbox => Icon::Inbox,
            Item::Dictate => Icon::Mic,
            Item::NowPlaying => Icon::Note,
            Item::ScreenOff => Icon::Moon,
            Item::Settings => Icon::Sliders,
        }
    }
}

/// The notification levels of the second ring, in ring order (top, right, bottom, left).
pub const LEVELS: [&str; 4] = ["All", "Important only", "Quiet for 1 hour", "Do not disturb"];
const LEVEL_NOTES: [&str; 4] = [
    "Every notification shows a banner.",
    "Banners for agent questions, warnings and errors. The rest waits in Notifications.",
    "Nothing pops up for an hour, then everything is back to normal.",
    "No banners. Questions wait in Notifications until you turn it off.",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Top,
    Brightness,
    Notify,
}

#[derive(Clone, Debug)]
pub struct Radial {
    pub level: Level,
    /// Highlighted item on the current level.
    pub sel: usize,
    /// Highlighted item on the top ring (kept while in a sub-level).
    pub top: usize,
    pub at: Instant,
    /// Brightness and automatic brightness before the dial opened, for Back.
    pub was: (u8, bool),
}

const CX: f32 = 400.0;
const CY: f32 = 264.0;
const R: f32 = 140.0;
const NCY: f32 = 250.0;
const NR: f32 = 110.0;

fn top_pos(i: usize) -> (f32, f32) {
    let a = (i as f32 * 45.0 - 90.0).to_radians();
    (CX + R * a.cos(), CY + R * a.sin())
}

fn notify_pos(i: usize) -> (f32, f32) {
    let a = (i as f32 * 90.0 - 90.0).to_radians();
    (CX + NR * a.cos(), NCY + NR * a.sin())
}

impl Ui {
    pub fn open_radial(&mut self, now: Instant) {
        let top = self.radial_last;
        self.radial = Some(Radial { level: Level::Top, sel: top, top, at: now, was: (self.prefs.brightness, self.prefs.auto_brightness) });
        self.last_active = now;
    }

    pub fn close_radial(&mut self) {
        if let Some(r) = self.radial.take() {
            self.radial_last = r.top;
        }
    }

    /// 0 all, 1 important only, 2 quiet for an hour, 3 do not disturb.
    pub fn notify_level(&self) -> usize {
        match (self.prefs.dnd, self.dnd_until.is_some(), self.prefs.important_only) {
            (true, true, _) => 2,
            (true, false, _) => 3,
            (false, _, true) => 1,
            _ => 0,
        }
    }

    pub fn set_notify_level(&mut self, level: usize, now: Instant) {
        let before = self.prefs.clone();
        self.dnd_until = None;
        match level {
            0 => {
                self.prefs.dnd = false;
                self.prefs.important_only = false;
            }
            1 => {
                self.prefs.dnd = false;
                self.prefs.important_only = true;
            }
            2 => {
                self.prefs.dnd = true;
                self.dnd_until = Some(now + QUIET);
            }
            _ => self.prefs.dnd = true,
        }
        self.prefs_changed(&before, now);
        self.refresh_settings();
    }

    /// What the menu's middle says about an item right now.
    pub fn radial_note(&self, item: Item) -> String {
        match item {
            Item::Brightness if self.prefs.auto_brightness => "Auto · press to adjust".into(),
            Item::Brightness => format!("{}% · press to adjust", self.prefs.brightness),
            Item::Notifications => LEVELS[self.notify_level()].into(),
            Item::Quiet => match self.dnd_until.and_then(|t| self.clock_hm(t)) {
                Some(t) => format!("quiet until {t}"),
                None => "do not disturb for an hour".into(),
            },
            Item::Inbox => {
                let (waiting, unread) = self.badge();
                match (waiting, unread) {
                    (0, 0) => "nothing new".into(),
                    (w, 0) => format!("{w} waiting"),
                    (0, u) => format!("{u} new"),
                    (w, u) => format!("{w} waiting, {u} new"),
                }
            }
            Item::Dictate => "talk until you press Back".into(),
            Item::NowPlaying => "open the player".into(),
            Item::ScreenOff => "any touch wakes it".into(),
            Item::Settings => "everything else".into(),
        }
    }

    fn player_screen(&self) -> Option<String> {
        self.nav_list().into_iter().find(|id| self.screens.get(id).is_some_and(|s| s.widgets.iter().any(|w| w.kind == "nowplaying")))
    }

    fn radial_choose(&mut self, now: Instant) -> Vec<Out> {
        let level = self.notify_level();
        let was = (self.prefs.brightness, self.prefs.auto_brightness);
        let Some(r) = self.radial.as_mut() else { return Vec::new() };
        let item = ITEMS[r.top];
        match item {
            Item::Brightness => {
                r.level = Level::Brightness;
                r.was = was;
                return Vec::new();
            }
            Item::Notifications => {
                r.level = Level::Notify;
                r.sel = level;
                return Vec::new();
            }
            _ => {}
        }
        self.close_radial();
        match item {
            Item::Quiet => {
                self.set_notify_level(2, now);
                let until = self.dnd_until.and_then(|t| self.clock_hm(t)).map(|t| format!("Quiet until {t}")).unwrap_or_else(|| "Quiet for 1 h".into());
                self.flash = Some((until, false, now));
                Vec::new()
            }
            Item::Inbox if self.prefs.center => self.show(INBOX, 1, now),
            Item::Inbox => {
                self.flash = Some(("Notification Center is off".into(), true, now));
                Vec::new()
            }
            Item::Dictate => {
                self.want_dictate = true;
                Vec::new()
            }
            Item::NowPlaying => match self.player_screen() {
                Some(id) => self.show(&id, 1, now),
                None => {
                    self.flash = Some(("No player running".into(), true, now));
                    Vec::new()
                }
            },
            Item::ScreenOff => {
                self.want_sleep = true;
                Vec::new()
            }
            Item::Settings => self.show(SETTINGS, 1, now),
            Item::Brightness | Item::Notifications => Vec::new(),
        }
    }

    fn adjust_brightness(&mut self, d: i32, now: Instant) {
        let before = self.prefs.clone();
        let p = &mut self.prefs;
        if p.auto_brightness {
            if d < 0 {
                p.auto_brightness = false;
                p.brightness = 100;
            }
        } else {
            let b = p.brightness as i32 + d.signum() * 5;
            if b > 100 {
                p.auto_brightness = true;
            } else {
                p.brightness = b.clamp(5, 100) as u8;
            }
        }
        if self.prefs != before {
            self.prefs_changed(&before, now);
        }
    }

    /// Keys while the menu is open: it takes all of them.
    pub(crate) fn radial_key(&mut self, k: Key, now: Instant) -> Vec<Out> {
        let Some(r) = self.radial.clone() else { return Vec::new() };
        match (r.level, k) {
            (_, Key::Preset(_)) => {
                self.close_radial();
                Vec::new()
            }
            (Level::Top, Key::Knob(d)) => {
                let s = (r.sel as i32 + d.signum()).rem_euclid(ITEMS.len() as i32) as usize;
                if let Some(m) = self.radial.as_mut() {
                    m.sel = s;
                    m.top = s;
                }
                Vec::new()
            }
            (Level::Top, Key::Press) => self.radial_choose(now),
            (Level::Top, Key::Back) => {
                self.close_radial();
                Vec::new()
            }
            (Level::Brightness, Key::Knob(d)) => {
                self.adjust_brightness(d, now);
                Vec::new()
            }
            (Level::Brightness, Key::Press) => {
                self.close_radial();
                Vec::new()
            }
            (Level::Brightness, Key::Back) => {
                let before = self.prefs.clone();
                (self.prefs.brightness, self.prefs.auto_brightness) = r.was;
                if self.prefs != before {
                    self.prefs_changed(&before, now);
                }
                if let Some(m) = self.radial.as_mut() {
                    m.level = Level::Top;
                    m.sel = m.top;
                }
                Vec::new()
            }
            (Level::Notify, Key::Knob(d)) => {
                if let Some(m) = self.radial.as_mut() {
                    m.sel = (m.sel as i32 + d.signum()).rem_euclid(LEVELS.len() as i32) as usize;
                }
                Vec::new()
            }
            (Level::Notify, Key::Press) => {
                self.close_radial();
                self.set_notify_level(r.sel, now);
                self.flash = Some((LEVELS[r.sel].into(), false, now));
                Vec::new()
            }
            (Level::Notify, Key::Back) => {
                if let Some(m) = self.radial.as_mut() {
                    m.level = Level::Top;
                    m.sel = m.top;
                }
                Vec::new()
            }
            (level, Key::Tap(x, y)) => {
                let near = |(px, py): (f32, f32), rad: f32| (x - px).powi(2) + (y - py).powi(2) <= rad * rad;
                match level {
                    Level::Top => {
                        if let Some(i) = (0..ITEMS.len()).find(|i| near(top_pos(*i), 44.0)) {
                            if let Some(m) = self.radial.as_mut() {
                                m.sel = i;
                                m.top = i;
                            }
                            self.radial_choose(now)
                        } else if near((CX, CY), 90.0) {
                            self.radial_choose(now)
                        } else {
                            self.close_radial();
                            Vec::new()
                        }
                    }
                    Level::Notify => match (0..LEVELS.len()).find(|i| near(notify_pos(*i), 48.0)) {
                        Some(i) => {
                            if let Some(m) = self.radial.as_mut() {
                                m.sel = i;
                            }
                            self.radial_key(Key::Press, now)
                        }
                        None => self.radial_key(Key::Back, now),
                    },
                    Level::Brightness => self.radial_key(Key::Press, now),
                }
            }
            _ => Vec::new(),
        }
    }
}

// ---------------------------------------------------------------- drawing

#[derive(Clone, Copy)]
enum Icon {
    Sun,
    Bell,
    BellBang,
    Timer,
    Inbox,
    Mic,
    Note,
    Moon,
    Sliders,
}

/// Line icons on a 24-unit grid, `s` pixels per unit, centred on (cx, cy). `bg` is the
/// colour under the icon (the moon's bite and the sliders' knobs are cut out with it).
fn icon(pm: &mut Pixmap, kind: Icon, cx: f32, cy: f32, s: f32, c: Rgb, bg: Rgb) {
    let p = |x: f32, y: f32| (cx + (x - 12.0) * s, cy + (y - 12.0) * s);
    let w = 2.0 * s;
    let line = |pm: &mut Pixmap, pts: &[(f32, f32)]| {
        let pts: Vec<(f32, f32)> = pts.iter().map(|(x, y)| p(*x, *y)).collect();
        if let Some(path) = polyline(&pts) {
            stroke(pm, &path, c, 255, w, true);
        }
    };
    let ring = |pm: &mut Pixmap, x: f32, y: f32, r: f32| {
        let (px, py) = p(x, y);
        if let Some(path) = arc_path(px, py, r * s, 0.0, 360.0) {
            stroke(pm, &path, c, 255, w, true);
        }
    };
    match kind {
        Icon::Sun => {
            ring(pm, 12.0, 12.0, 4.0);
            for k in 0..8 {
                let a = (k as f32 * 45.0).to_radians();
                line(pm, &[(12.0 + 7.0 * a.cos(), 12.0 + 7.0 * a.sin()), (12.0 + 9.5 * a.cos(), 12.0 + 9.5 * a.sin())]);
            }
        }
        Icon::Bell | Icon::BellBang => {
            let mut pts = vec![(5.0, 18.0), (6.0, 16.0), (6.0, 11.0)];
            for k in 0..=12 {
                let a = (180.0 + k as f32 * 15.0f32).to_radians();
                pts.push((12.0 + 6.0 * a.cos(), 11.0 + 6.0 * a.sin()));
            }
            pts.extend([(18.0, 16.0), (19.0, 18.0), (5.0, 18.0)]);
            line(pm, &pts);
            line(pm, &[(10.5, 20.5), (13.5, 20.5)]);
            if matches!(kind, Icon::BellBang) {
                line(pm, &[(12.0, 8.5), (12.0, 12.0)]);
                let (dx, dy) = p(12.0, 14.6);
                circle(pm, dx, dy, 1.2 * s, c, 255);
            }
        }
        Icon::Timer => {
            ring(pm, 12.0, 12.0, 9.0);
            line(pm, &[(12.0, 7.0), (12.0, 12.0), (15.0, 14.0)]);
        }
        Icon::Inbox => {
            line(pm, &[(3.0, 13.0), (6.0, 5.0), (18.0, 5.0), (21.0, 13.0), (21.0, 19.0), (3.0, 19.0), (3.0, 13.0)]);
            line(pm, &[(3.0, 13.0), (8.0, 13.0), (9.0, 16.0), (15.0, 16.0), (16.0, 13.0), (21.0, 13.0)]);
        }
        Icon::Mic => {
            let (x, y) = p(9.0, 2.0);
            if let Some(path) = rrect_path(x, y, 6.0 * s, 12.0 * s, 3.0 * s) {
                stroke(pm, &path, c, 255, w, false);
            }
            let (ax, ay) = p(12.0, 11.0);
            if let Some(path) = arc_path(ax, ay, 7.0 * s, 0.0, 180.0) {
                stroke(pm, &path, c, 255, w, true);
            }
            line(pm, &[(12.0, 18.0), (12.0, 21.5)]);
        }
        Icon::Note => {
            line(pm, &[(9.0, 18.0), (9.0, 5.0), (20.0, 3.0), (20.0, 16.0)]);
            let (a, b) = p(6.0, 18.0);
            circle(pm, a, b, 3.0 * s, c, 255);
            let (a, b) = p(17.0, 16.0);
            circle(pm, a, b, 3.0 * s, c, 255);
        }
        Icon::Moon => {
            let (a, b) = p(11.0, 13.0);
            circle(pm, a, b, 8.0 * s, c, 255);
            let (a, b) = p(15.5, 8.5);
            circle(pm, a, b, 6.5 * s, bg, 255);
        }
        Icon::Sliders => {
            for (y, k) in [(6.0, 15.0), (12.0, 9.0), (18.0, 17.0)] {
                line(pm, &[(4.0, y), (20.0, y)]);
                let (a, b) = p(k, y);
                circle(pm, a, b, 2.6 * s, bg, 255);
                if let Some(path) = arc_path(a, b, 2.6 * s, 0.0, 360.0) {
                    stroke(pm, &path, c, 255, w, true);
                }
            }
        }
    }
}

fn hint_pills(f: &mut Fonts, pm: &mut Pixmap, ui: &Ui, labels: &[&str], y: f32) {
    let t = &ui.theme;
    let widths: Vec<f32> = labels.iter().map(|l| f.width(SANS, 14.0, l) + 28.0).collect();
    let total: f32 = widths.iter().sum::<f32>() + 10.0 * (labels.len() as f32 - 1.0);
    let mut x = W as f32 / 2.0 - total / 2.0;
    for (l, w) in labels.iter().zip(widths) {
        fill_rrect(pm, x, y, w, 34.0, 17.0, t.surface, 255);
        f.draw(pm, SANS, 14.0, l, x + 14.0, y + 22.0, t.dim);
        x += w + 10.0;
    }
}

/// Draw the menu over everything else.
pub fn draw(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let Some(r) = &ui.radial else { return };
    let t = &ui.theme;
    let e = ease_out(now.saturating_duration_since(r.at).as_secs_f32() / 0.18);
    rect(pm, 0.0, 0.0, W as f32, H as f32, t.bg, (150.0 + 95.0 * e) as u8);
    rect(pm, 0.0, 0.0, W as f32, 48.0, t.bg, 255);
    let title = match r.level {
        Level::Top => "Quick menu".to_string(),
        Level::Brightness => "Quick menu  ›  Brightness".to_string(),
        Level::Notify => "Quick menu  ›  Notifications".to_string(),
    };
    f.draw(pm, BOLD, 18.0, &title, 24.0, 31.0, t.text);
    let back = if r.level == Level::Top { "Back closes" } else { "Back: up a level" };
    let bw = f.width(SANS, 14.0, back);
    f.draw(pm, SANS, 14.0, back, t.right_limit(10.0, 38.0).min(W as f32 - 18.0) - bw, 30.0, t.dim);

    match r.level {
        Level::Top => {
            let grow = 0.82 + 0.18 * e;
            if let Some(path) = arc_path(CX, CY, R * grow, 0.0, 360.0) {
                stroke(pm, &path, t.line, 255, 2.0, true);
            }
            for (i, item) in ITEMS.iter().enumerate() {
                let (px, py) = top_pos(i);
                let (px, py) = (CX + (px - CX) * grow, CY + (py - CY) * grow);
                if i == r.sel {
                    circle(pm, px, py, 47.0, t.accent, 56);
                    circle(pm, px, py, 40.0, t.accent, 255);
                    icon(pm, item.icon(), px, py, 1.4, t.bg, t.accent);
                } else {
                    circle(pm, px, py, 31.0, t.line, 255);
                    circle(pm, px, py, 30.0, t.surface, 255);
                    icon(pm, item.icon(), px, py, 1.0, t.text, t.surface);
                }
            }
            circle(pm, CX, CY, 88.0, t.surface, 255);
            let item = ITEMS[r.sel];
            f.centered(pm, BOLD, 24.0, item.label(), CX, CY + 2.0, t.text);
            let note = f.fit(SANS, 14.0, &ui.radial_note(item), 160.0);
            f.centered(pm, SANS, 14.0, &note, CX, CY + 28.0, t.dim);
            let hint = "Turn: move     Press: choose     4: close";
            f.centered(pm, SANS, 13.0, hint, CX, 462.0, t.faint);
        }
        Level::Brightness => {
            let (start, sweep, rad) = (135.0, 270.0, 150.0);
            if let Some(path) = arc_path(CX, CY, rad, start, sweep) {
                stroke(pm, &path, t.raised, 255, 18.0, true);
            }
            let p = &ui.prefs;
            let frac = if p.auto_brightness { 1.0 } else { (p.brightness as f32 - 5.0) / 95.0 };
            let fill_c = if p.auto_brightness { crate::theme::mix(t.accent, t.dim, 0.45) } else { t.accent };
            if let Some(path) = arc_path(CX, CY, rad, start, (sweep * frac).max(1.0)) {
                stroke(pm, &path, fill_c, 255, 18.0, true);
            }
            let a = (start + sweep * frac).to_radians();
            let (hx, hy) = (CX + rad * a.cos(), CY + rad * a.sin());
            circle(pm, hx, hy, 15.0, t.bg, 255);
            circle(pm, hx, hy, 11.0, fill_c, 255);
            let big = if p.auto_brightness { "Auto".to_string() } else { format!("{}%", p.brightness) };
            f.centered(pm, BOLD, 64.0, &big, CX, CY + 12.0, t.text);
            let sub = if p.auto_brightness { "light sensor" } else { "changes as you turn" };
            f.centered(pm, SANS, 15.0, sub, CX, CY + 44.0, t.dim);
            f.centered(pm, SANS, 13.0, "5%", CX - 106.0, CY + 134.0, t.faint);
            f.centered(pm, SANS, 13.0, "Auto", CX + 106.0, CY + 134.0, t.faint);
            let was = if r.was.1 { "Back: undo (was Auto)".to_string() } else { format!("Back: undo (was {}%)", r.was.0) };
            hint_pills(f, pm, ui, &["Press: keep it", &was], 424.0);
        }
        Level::Notify => {
            if let Some(path) = arc_path(CX, NCY, NR, 0.0, 360.0) {
                stroke(pm, &path, t.line, 255, 2.0, true);
            }
            let current = ui.notify_level();
            let icons = [Icon::Bell, Icon::BellBang, Icon::Timer, Icon::Moon];
            for i in 0..LEVELS.len() {
                let (px, py) = notify_pos(i);
                let sel = i == r.sel;
                let rad = if sel { 42.0 } else { 32.0 };
                if sel {
                    circle(pm, px, py, rad + 7.0, t.accent, 56);
                    circle(pm, px, py, rad, t.accent, 255);
                    icon(pm, icons[i], px, py, 1.4, t.bg, t.accent);
                } else {
                    circle(pm, px, py, rad + 1.0, t.line, 255);
                    circle(pm, px, py, rad, t.surface, 255);
                    icon(pm, icons[i], px, py, 1.05, t.text, t.surface);
                }
                let c = if sel { t.accent } else { t.text };
                let label = LEVELS[i];
                match i {
                    0 => f.centered(pm, BOLD, 16.0, label, px, py - rad - 14.0, c),
                    1 => {
                        f.draw(pm, BOLD, 16.0, label, px + rad + 16.0, py + 6.0, c);
                    }
                    2 => f.centered(pm, BOLD, 16.0, label, px, py + rad + 24.0, c),
                    _ => {
                        let w = f.width(BOLD, 16.0, label);
                        f.draw(pm, BOLD, 16.0, label, px - rad - 16.0 - w, py + 6.0, c);
                    }
                }
            }
            circle(pm, CX, NCY, 50.0, t.surface, 255);
            f.centered(pm, SANS, 12.0, "now", CX, NCY - 6.0, t.dim);
            let cur = f.fit(BOLD, 15.0, ["All", "Important", "Quiet 1 h", "Off"][current], 90.0);
            f.centered(pm, BOLD, 15.0, &cur, CX, NCY + 14.0, t.text);
            let note = f.fit(SANS, 14.0, LEVEL_NOTES[r.sel], 720.0);
            f.centered(pm, SANS, 14.0, &note, CX, 462.0, t.dim);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_levels_and_brightness() {
        let now = Instant::now();
        let mut ui = Ui::new();
        ui.install_local(now);
        ui.open_radial(now);
        assert_eq!(ui.radial.as_ref().unwrap().sel, 0);

        // notifications: second ring, pick "Important only"
        ui.key(Key::Knob(1), now);
        ui.key(Key::Press, now);
        assert_eq!(ui.radial.as_ref().unwrap().level, Level::Notify);
        ui.key(Key::Knob(1), now);
        ui.key(Key::Press, now);
        assert!(ui.radial.is_none() && ui.prefs.important_only && !ui.prefs.dnd);

        // brightness dial: manual, then Back undoes it
        ui.prefs.auto_brightness = false;
        ui.prefs.brightness = 50;
        ui.open_radial(now);
        ui.key(Key::Knob(-1), now); // the menu remembers Notifications; step back to Brightness
        ui.key(Key::Press, now);
        ui.key(Key::Knob(1), now);
        ui.key(Key::Knob(1), now);
        assert_eq!(ui.prefs.brightness, 60);
        ui.key(Key::Back, now);
        assert_eq!(ui.prefs.brightness, 50);
        assert_eq!(ui.radial.as_ref().unwrap().level, Level::Top);
        ui.key(Key::Preset(4), now);
        assert!(ui.radial.is_none());

        // quiet for an hour ends by itself
        ui.open_radial(now);
        ui.key(Key::Knob(1), now);
        ui.key(Key::Knob(1), now); // Quiet 1 h
        ui.key(Key::Press, now);
        assert!(ui.prefs.dnd && ui.dnd_until.is_some());
        let _ = ui.tick(now + QUIET + Duration::from_secs(1));
        assert!(!ui.prefs.dnd && ui.dnd_until.is_none());
    }
}
