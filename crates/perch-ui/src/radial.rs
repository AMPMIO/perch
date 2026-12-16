//! The quick menu: hold button 5 (top right, above the knob) and a wheel of actions turns around the physical knob as you
//! turn it, so the pick always sits right next to the knob. Press to choose. Some items act at
//! once; Brightness and Notifications go a level in: the pick slides in towards the knob (and
//! stays there, so you can see where you are), the rest fade, and a dial or a second ring opens
//! one layer further out, round the same knob. Back goes up a level (and undoes an unfinished
//! dial); any top button closes it.

use std::time::{Duration, Instant};

use tiny_skia::Pixmap;

use crate::draw::*;
use crate::state::{Key, Out, Ui, INBOX, SETTINGS};
use crate::text::{Fonts, BOLD, SANS};
use crate::theme::{mix, Rgb, KNOB};
use crate::{ease_out, H, W};

/// `screen.show` with this id opens the menu (`perch show menu`).
pub const MENU: &str = "device/menu";
/// How long "Quiet for 1 hour" lasts.
pub const QUIET: Duration = Duration::from_secs(3600);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Brightness,
    Warm,
    Notifications,
    Quiet,
    Inbox,
    Dictate,
    QuickNote,
    NowPlaying,
    ScreenOff,
    Standby,
    Settings,
}

pub const ITEMS: [Item; 11] = [
    Item::Brightness,
    Item::Warm,
    Item::Notifications,
    Item::Quiet,
    Item::Inbox,
    Item::Dictate,
    Item::QuickNote,
    Item::NowPlaying,
    Item::ScreenOff,
    Item::Standby,
    Item::Settings,
];

impl Item {
    /// The id used in settings (`menu`).
    pub fn id(self) -> &'static str {
        match self {
            Item::Brightness => "brightness",
            Item::Warm => "warm",
            Item::Notifications => "notifications",
            Item::Quiet => "quiet",
            Item::Inbox => "inbox",
            Item::Dictate => "dictate",
            Item::QuickNote => "note",
            Item::NowPlaying => "nowplaying",
            Item::ScreenOff => "screenoff",
            Item::Standby => "standby",
            Item::Settings => "settings",
        }
    }

    pub fn from_id(id: &str) -> Option<Item> {
        ITEMS.iter().copied().find(|i| i.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Item::Brightness => "Brightness",
            Item::Warm => "Warm filter",
            Item::Notifications => "Notifications",
            Item::Quiet => "Quiet 1 h",
            Item::Inbox => "Inbox",
            Item::Dictate => "Dictate",
            Item::QuickNote => "Quick note",
            Item::NowPlaying => "Now Playing",
            Item::ScreenOff => "Screen off",
            Item::Standby => "Standby",
            Item::Settings => "Settings",
        }
    }
    fn icon(self) -> Icon {
        match self {
            Item::Brightness => Icon::Sun,
            Item::Warm => Icon::Sunset,
            Item::Notifications => Icon::Bell,
            Item::Quiet => Icon::Timer,
            Item::Inbox => Icon::Inbox,
            Item::Dictate => Icon::Mic,
            Item::QuickNote => Icon::Pencil,
            Item::NowPlaying => Icon::Note,
            Item::ScreenOff => Icon::Moon,
            Item::Standby => Icon::Frame,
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
    /// The wheel's turn (in items, not wrapped) before and after the last knob step, and when.
    spin_from: f32,
    spin_to: f32,
    spin_at: Instant,
    /// When the menu last went a level in or back out, and which way.
    level_at: Instant,
    out: bool,
    /// The brightness dial is on Off (below 5%): the screen is dark until it moves back up.
    pub dark: bool,
}

impl Radial {
    fn new(top: usize, was: (u8, bool), now: Instant) -> Self {
        Radial { level: Level::Top, sel: top, top, at: now, was, spin_from: top as f32, spin_to: top as f32, spin_at: now, level_at: now, out: false, dark: false }
    }

    /// Where the wheel is right now, eased between knob steps.
    fn wheel(&self, now: Instant) -> f32 {
        let e = ease_out(now.saturating_duration_since(self.spin_at).as_secs_f32() / SPIN);
        self.spin_from + (self.spin_to - self.spin_from) * e
    }

    /// One knob step on a wheel of `n` items.
    fn step(&mut self, d: i32, n: usize, now: Instant) {
        self.spin_from = self.wheel(now);
        self.spin_to += d.signum() as f32;
        self.spin_at = now;
        self.sel = (self.spin_to.round() as i64).rem_euclid(n as i64) as usize;
        if self.level == Level::Top {
            self.top = self.sel;
        }
    }

    /// Jump the wheel to item `i` (a tap).
    fn pick(&mut self, i: usize, now: Instant) {
        self.sel = i;
        if self.level == Level::Top {
            self.top = i;
        }
        self.spin_from = i as f32;
        self.spin_to = i as f32;
        self.spin_at = now;
    }

    /// Go a level in (or back out to the top).
    fn go(&mut self, level: Level, sel: usize, now: Instant) {
        self.dark = false;
        self.out = level == Level::Top;
        self.level = level;
        self.level_at = now;
        self.pick(sel, now);
    }

    /// 0 on the top ring, 1 on a second level, in between while sliding.
    fn depth(&self, now: Instant) -> f32 {
        let e = ease_out(now.saturating_duration_since(self.level_at).as_secs_f32() / SLIDE);
        match (self.level, self.out) {
            (Level::Top, true) => 1.0 - e,
            (Level::Top, false) => 0.0,
            _ => e,
        }
    }

    /// Still moving: the device keeps redrawing.
    pub fn moving(&self, now: Instant) -> bool {
        let recent = |t: &Instant, secs: f32| now.saturating_duration_since(*t).as_secs_f32() < secs;
        recent(&self.at, 0.3) || recent(&self.spin_at, SPIN + 0.05) || recent(&self.level_at, SLIDE + 0.05)
    }
}

/// Degrees between neighbours on a wheel.
const STEP: f32 = 26.0;
/// The first ring's radius round the knob.
const R_TOP: f32 = 300.0;
/// Where the picked item waits on a second level, between the knob and the new ring.
const R_HUB: f32 = 214.0;
/// The second ring (or the brightness dial): one layer further out.
const R_SUB: f32 = 330.0;
/// Seconds a knob step takes to turn the wheel, and a level change to slide.
const SPIN: f32 = 0.16;
const SLIDE: f32 = 0.26;
/// The brightness dial runs up the arc from Off (bottom) through 5%…100% to Auto (top), like the
/// knob turns. Off and Auto get a notch each at the ends.
const DIAL_FROM: f32 = 120.0;
const DIAL_SWEEP: f32 = 76.0;
const DIAL_END: f32 = 0.07;

/// Where on the dial (0 = Off, 1 = Auto) a setting sits.
fn dial_frac(dark: bool, auto: bool, pct: u8) -> f32 {
    if dark {
        0.0
    } else if auto {
        1.0
    } else {
        DIAL_END + (1.0 - 2.0 * DIAL_END) * (pct as f32 - 5.0) / 95.0
    }
}

/// The knob's centre: the wheel turns around it.
fn knob(ui: &Ui) -> (f32, f32) {
    let [x, y, r] = ui.theme.keepout;
    if r > 0.0 { (x, y) } else { (KNOB[0], KNOB[1]) }
}

/// Item `k` places from the pick (+ = the next one, below; the pick sits straight left of the
/// knob, so turning the knob clockwise moves the wheel up, like the knob's own edge).
fn slot((kx, ky): (f32, f32), r: f32, k: f32) -> (f32, f32) {
    let a = (180.0 - k * STEP).to_radians();
    (kx + r * a.cos(), ky + r * a.sin())
}

/// `k` wrapped onto a wheel of `n`, as close to the pick as it gets.
fn wrap(k: f32, n: usize) -> f32 {
    let n = n as f32;
    let v = k.rem_euclid(n);
    if v > n / 2.0 { v - n } else { v }
}

impl Ui {
    /// The quick menu's items, as chosen in settings (all of them if none are).
    pub fn menu_items(&self) -> Vec<Item> {
        let v: Vec<Item> = self.prefs.menu.iter().filter_map(|id| Item::from_id(id)).collect();
        if v.is_empty() { ITEMS.to_vec() } else { v }
    }

    pub fn open_radial(&mut self, now: Instant) {
        let top = self.radial_last.min(self.menu_items().len() - 1);
        self.radial = Some(Radial::new(top, (self.prefs.brightness, self.prefs.auto_brightness), now));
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
            Item::Warm if self.prefs.warm => "on · press to turn it off".into(),
            Item::Warm => "less blue, softer · for late hours".into(),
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
            Item::QuickNote => "say it, it's saved".into(),
            Item::NowPlaying => "open the player".into(),
            Item::ScreenOff => "any touch wakes it".into(),
            Item::Standby => "clocks, weather, photos · knob flips".into(),
            Item::Settings => "everything else".into(),
        }
    }

    fn player_screen(&self) -> Option<String> {
        self.nav_list().into_iter().find(|id| self.screens.get(id).is_some_and(|s| s.widgets.iter().any(|w| w.kind == "nowplaying")))
    }

    fn radial_choose(&mut self, now: Instant) -> Vec<Out> {
        let items = self.menu_items();
        let level = self.notify_level();
        let was = (self.prefs.brightness, self.prefs.auto_brightness);
        let Some(r) = self.radial.as_mut() else { return Vec::new() };
        let item = items[r.top.min(items.len() - 1)];
        match item {
            Item::Brightness => {
                r.go(Level::Brightness, 0, now);
                r.was = was;
                return Vec::new();
            }
            Item::Notifications => {
                r.go(Level::Notify, level, now);
                return Vec::new();
            }
            _ => {}
        }
        self.close_radial();
        self.run_item(item, now)
    }

    /// What a quick-menu item does once chosen (or when a button is set to it).
    pub(crate) fn run_item(&mut self, item: Item, now: Instant) -> Vec<Out> {
        match item {
            Item::Warm => {
                let before = self.prefs.clone();
                self.prefs.warm = !self.prefs.warm;
                self.flash = Some((if self.prefs.warm { "Warm filter on" } else { "Warm filter off" }.into(), false, now));
                self.prefs_changed(&before, now);
                Vec::new()
            }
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
            Item::QuickNote => {
                self.want_note = true;
                Vec::new()
            }
            Item::Standby => {
                self.close_radial();
                self.standby_start(false, now);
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

    /// One knob step on the brightness dial: Off · 5% … 100% · Auto. Off isn't a setting; it
    /// darkens the screen while the dial sits there (press: screen off, Back: undo).
    fn adjust_brightness(&mut self, d: i32, now: Instant) {
        let dark = self.radial.as_ref().is_some_and(|r| r.dark);
        let before = self.prefs.clone();
        let p = &mut self.prefs;
        let mut now_dark = dark;
        if dark {
            if d > 0 {
                now_dark = false;
                p.auto_brightness = false;
                p.brightness = 5;
            }
        } else if p.auto_brightness {
            if d < 0 {
                p.auto_brightness = false;
                p.brightness = 100;
            }
        } else {
            let b = p.brightness as i32 + d.signum() * 5;
            if b > 100 {
                p.auto_brightness = true;
            } else if b < 5 {
                now_dark = true;
            } else {
                p.brightness = b as u8;
            }
        }
        if let Some(r) = self.radial.as_mut() {
            r.dark = now_dark;
        }
        if self.prefs != before {
            self.prefs_changed(&before, now);
        }
    }

    /// The brightness dial is on Off: perchd keeps the screen dark (and still takes input).
    pub fn dial_dark(&self) -> bool {
        self.radial.as_ref().is_some_and(|r| r.level == Level::Brightness && r.dark)
    }

    /// Keys while the menu is open: it takes all of them.
    pub(crate) fn radial_key(&mut self, k: Key, now: Instant) -> Vec<Out> {
        let Some(r) = self.radial.clone() else { return Vec::new() };
        let n_items = self.menu_items().len();
        match (r.level, k) {
            (_, Key::Preset(_)) => {
                self.close_radial();
                Vec::new()
            }
            (Level::Top, Key::Knob(d)) => {
                if let Some(m) = self.radial.as_mut() {
                    m.step(d, n_items, now);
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
            (Level::Brightness, Key::Press) if r.dark => {
                // Off: the screen goes off until the next touch, at the brightness from before
                let before = self.prefs.clone();
                (self.prefs.brightness, self.prefs.auto_brightness) = r.was;
                if self.prefs != before {
                    self.prefs_changed(&before, now);
                }
                self.close_radial();
                self.want_sleep = true;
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
                    let top = m.top;
                    m.go(Level::Top, top, now);
                }
                Vec::new()
            }
            (Level::Notify, Key::Knob(d)) => {
                if let Some(m) = self.radial.as_mut() {
                    m.step(d, LEVELS.len(), now);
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
                    let top = m.top;
                    m.go(Level::Top, top, now);
                }
                Vec::new()
            }
            (level, Key::Tap(x, y)) => {
                let near = |(px, py): (f32, f32), rad: f32| (x - px).powi(2) + (y - py).powi(2) <= rad * rad;
                let k = knob(self);
                match level {
                    Level::Top => {
                        let wheel = r.sel as f32;
                        if let Some(i) = (0..n_items).find(|i| near(slot(k, R_TOP, wrap(*i as f32 - wheel, n_items)), 40.0)) {
                            if let Some(m) = self.radial.as_mut() {
                                m.pick(i, now);
                            }
                            self.radial_choose(now)
                        } else if x < 440.0 && (80.0..240.0).contains(&y) {
                            // the big name on the left is the pick too
                            self.radial_choose(now)
                        } else {
                            self.close_radial();
                            Vec::new()
                        }
                    }
                    Level::Notify => {
                        let wheel = r.sel as f32;
                        match (0..LEVELS.len()).find(|i| near(slot(k, R_SUB, wrap(*i as f32 - wheel, LEVELS.len())), 40.0)) {
                            Some(i) => {
                                if let Some(m) = self.radial.as_mut() {
                                    m.pick(i, now);
                                }
                                self.radial_key(Key::Press, now)
                            }
                            None => self.radial_key(Key::Back, now),
                        }
                    }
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
    Sunset,
    Bell,
    BellBang,
    Timer,
    Inbox,
    Mic,
    Note,
    Moon,
    Sliders,
    Pencil,
    Frame,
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
        Icon::Sunset => {
            // a low sun on the horizon
            line(pm, &[(3.0, 17.0), (21.0, 17.0)]);
            let (ax, ay) = p(12.0, 17.0);
            if let Some(path) = arc_path(ax, ay, 5.0 * s, 180.0, 180.0) {
                stroke(pm, &path, c, 255, w, true);
            }
            for a in [205.0f32, 237.5, 270.0, 302.5, 335.0] {
                let a = a.to_radians();
                line(pm, &[(12.0 + 7.5 * a.cos(), 17.0 + 7.5 * a.sin()), (12.0 + 9.5 * a.cos(), 17.0 + 9.5 * a.sin())]);
            }
            line(pm, &[(8.0, 20.5), (16.0, 20.5)]);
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
        Icon::Frame => {
            let (x, y) = p(3.0, 5.0);
            if let Some(path) = rrect_path(x, y, 18.0 * s, 14.0 * s, 2.0 * s) {
                stroke(pm, &path, c, 255, w, false);
            }
            line(pm, &[(5.0, 17.0), (10.0, 11.0), (13.0, 14.0), (15.0, 12.0), (19.0, 17.0)]);
            let (a, b) = p(16.0, 9.0);
            circle(pm, a, b, 1.6 * s, c, 255);
        }
        Icon::Pencil => {
            // a pencil on a slant over a short writing line
            line(pm, &[(5.0, 19.0), (6.0, 15.0), (16.0, 5.0), (19.0, 8.0), (9.0, 18.0), (5.0, 19.0)]);
            line(pm, &[(14.0, 7.0), (17.0, 10.0)]);
            line(pm, &[(12.0, 21.0), (20.0, 21.0)]);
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

/// One disc on a wheel. `near` is 1 for the pick and falls to 0 one place away, so a disc
/// grows and lights up as the wheel turns it into place. `a` fades the whole thing in or out.
fn disc(pm: &mut Pixmap, ui: &Ui, kind: Icon, (x, y): (f32, f32), near: f32, a: f32, small: f32) {
    let t = &ui.theme;
    let near = near.clamp(0.0, 1.0);
    let rad = (28.0 + 14.0 * near) * small;
    let fade = |c: Rgb| mix(t.bg, c, a);
    if near > 0.05 {
        circle(pm, x, y, rad + 7.0, t.accent, (56.0 * near * a) as u8);
    }
    circle(pm, x, y, rad + 1.0, fade(mix(t.line, t.accent, near)), 255);
    let fill = fade(mix(t.surface, t.accent, near));
    circle(pm, x, y, rad, fill, 255);
    icon(pm, kind, x, y, (0.95 + 0.45 * near) * small, fade(mix(t.text, t.bg, near)), fill);
}

/// A wheel's discs and their labels (left of each disc; the pick's name is big on the left).
fn wheel_items(f: &mut Fonts, pm: &mut Pixmap, ui: &Ui, k: (f32, f32), r: f32, items: &[(Icon, &str)], wheel: f32, a: f32, skip: Option<usize>) {
    let t = &ui.theme;
    for (i, (kind, label)) in items.iter().enumerate() {
        if Some(i) == skip {
            continue;
        }
        let off = wrap(i as f32 - wheel, items.len());
        let (x, y) = slot(k, r, off);
        if !(-50.0..H as f32 + 50.0).contains(&y) || x > W as f32 + 40.0 {
            continue;
        }
        let near = 1.0 - off.abs().min(1.0);
        disc(pm, ui, *kind, (x, y), near, a, 1.0);
        // labels clear out in the first half of a level change and come back in the second,
        // so the old ring's names never sit on top of the new ones
        let la = ((a - 0.5) * 2.0).clamp(0.0, 1.0) * (1.0 - near).clamp(0.0, 1.0);
        if la > 0.05 && y > 8.0 {
            let lw = f.width(SANS, 15.0, label);
            f.draw(pm, SANS, 15.0, label, x - 42.0 - lw, y + 5.0, mix(t.bg, t.dim, la));
        }
    }
}

/// Draw the menu over everything else.
pub fn draw(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let Some(r) = &ui.radial else { return };
    let t = &ui.theme;
    let open = ease_out(now.saturating_duration_since(r.at).as_secs_f32() / 0.18);
    rect(pm, 0.0, 0.0, W as f32, H as f32, t.bg, (175.0 + 80.0 * open) as u8);
    let k = knob(ui);
    let depth = r.depth(now);
    let kr = ui.theme.keepout[2].max(0.0);

    // the knob's edge, and a faint guide for the ring in use
    if kr > 0.0 {
        circle(pm, k.0, k.1, kr, mix(t.bg, t.surface, 0.55), 255);
        if let Some(path) = arc_path(k.0, k.1, kr, 90.0, 180.0) {
            stroke(pm, &path, t.line, 255, 1.5, false);
        }
    }
    let guide = R_TOP + (R_SUB - R_TOP) * depth;
    let guide_a = if r.level == Level::Brightness { 1.0 - depth } else { 1.0 };
    if let Some(path) = arc_path(k.0, k.1, guide, 100.0, 160.0) {
        stroke(pm, &path, mix(t.bg, t.line, 0.8 * guide_a), 255, 2.0, false);
    }

    // title row
    let crumb = match r.level {
        Level::Top => "QUICK MENU".to_string(),
        Level::Brightness => "QUICK MENU  ›  BRIGHTNESS".to_string(),
        Level::Notify => "QUICK MENU  ›  NOTIFICATIONS".to_string(),
    };
    f.draw(pm, BOLD, 13.0, &crumb, 24.0, 34.0, t.dim);

    // the first wheel: frozen on the pick while a second level is open, fading as it goes
    let menu = ui.menu_items();
    let top_items: Vec<(Icon, &str)> = menu.iter().map(|i| (i.icon(), i.label())).collect();
    let top_wheel = if r.level == Level::Top { r.wheel(now) } else { r.top as f32 };
    let ring_a = (1.0 - depth) * open;
    if ring_a > 0.02 {
        wheel_items(f, pm, ui, k, R_TOP, &top_items, top_wheel, ring_a, if depth > 0.0 { Some(r.top) } else { None });
    }
    if depth > 0.0 {
        // the pick slides in towards the knob and stays there, smaller, so you know where you are
        let (x0, y0) = slot(k, R_TOP, 0.0);
        let (x1, y1) = slot(k, R_HUB, 0.0);
        let pos = (x0 + (x1 - x0) * depth, y0 + (y1 - y0) * depth);
        disc(pm, ui, menu[r.top.min(menu.len() - 1)].icon(), pos, 1.0, 1.0, 1.0 - 0.3 * depth);
    } else {
        // a short tick ties the pick to the knob
        let (x, y) = slot(k, R_TOP, 0.0);
        let edge = if kr > 0.0 { k.0 - kr - 6.0 } else { x + 70.0 };
        if edge > x + 52.0 {
            fill_rrect(pm, x + 50.0, y - 1.5, edge - x - 50.0, 3.0, 1.5, t.accent, (255.0 * open) as u8);
        }
    }

    let hint_y = H as f32 - 20.0;
    match r.level {
        Level::Top => {
            let item = menu[r.sel.min(menu.len() - 1)];
            let label = if t.caps { item.label().to_uppercase() } else { item.label().to_string() };
            let grow = if t.display == BOLD { 1.0 } else { 1.2 };
            let size = f.shrink_to_fit(t.display, 50.0 * grow, 28.0, &label, 400.0);
            f.draw(pm, t.display, size, &label, 24.0, 152.0, t.text);
            let note = f.fit(SANS, 18.0, &ui.radial_note(item), 400.0);
            f.draw(pm, SANS, 18.0, &note, 24.0, 186.0, t.dim);
            f.draw(pm, SANS, 13.0, "Turn: move  ·  Press: choose  ·  Back: close", 24.0, hint_y, t.faint);
        }
        Level::Notify => {
            let icons = [Icon::Bell, Icon::BellBang, Icon::Timer, Icon::Moon];
            let items: Vec<(Icon, &str)> = icons.iter().copied().zip(LEVELS.iter().copied()).collect();
            // the second ring grows out from the pick, one layer further out
            let rr = R_HUB + (R_SUB - R_HUB) * depth;
            wheel_items(f, pm, ui, k, rr, &items, r.wheel(now), depth * open, None);
            let current = ui.notify_level();
            let (cx, cy) = slot(k, rr, wrap(current as f32 - r.wheel(now), LEVELS.len()));
            if cy > 0.0 && cy < H as f32 {
                circle(pm, cx + 26.0, cy - 26.0, 7.0, t.bg, (255.0 * depth) as u8);
                circle(pm, cx + 26.0, cy - 26.0, 5.0, mix(t.bg, t.ok, depth), 255);
            }
            let label = if t.caps { LEVELS[r.sel].to_uppercase() } else { LEVELS[r.sel].to_string() };
            let grow = if t.display == BOLD { 1.0 } else { 1.2 };
            let size = f.shrink_to_fit(t.display, 44.0 * grow, 26.0, &label, 400.0);
            f.draw(pm, t.display, size, &label, 24.0, 152.0, t.text);
            let mut ny = 184.0;
            for line in f.wrap(SANS, 17.0, LEVEL_NOTES[r.sel], 380.0).into_iter().take(3) {
                f.draw(pm, SANS, 17.0, &line, 24.0, ny, t.dim);
                ny += 24.0;
            }
            let now_txt = format!("Now: {}", LEVELS[current]);
            f.draw(pm, SANS, 14.0, &now_txt, 24.0, ny + 8.0, t.faint);
            f.draw(pm, SANS, 13.0, "Turn: pick  ·  Press: set  ·  Back: up a level", 24.0, hint_y, t.faint);
        }
        Level::Brightness => {
            let p = &ui.prefs;
            let rr = R_HUB + (R_SUB - R_HUB) * depth;
            let a = depth * open;
            let frac = dial_frac(r.dark, p.auto_brightness, p.brightness);
            let fill_c = if p.auto_brightness { mix(t.accent, t.dim, 0.45) } else { t.accent };
            if let Some(path) = arc_path(k.0, k.1, rr, DIAL_FROM, DIAL_SWEEP) {
                stroke(pm, &path, mix(t.bg, t.raised, a), 255, 16.0, true);
            }
            if let Some(path) = arc_path(k.0, k.1, rr, DIAL_FROM, (DIAL_SWEEP * frac).max(0.5)) {
                stroke(pm, &path, mix(t.bg, fill_c, a), 255, 16.0, true);
            }
            let ang = (DIAL_FROM + DIAL_SWEEP * frac).to_radians();
            let (hx, hy) = (k.0 + rr * ang.cos(), k.1 + rr * ang.sin());
            circle(pm, hx, hy, 15.0, t.bg, (255.0 * a) as u8);
            circle(pm, hx, hy, 11.0, mix(t.bg, fill_c, a), 255);
            for (deg, label) in [(DIAL_FROM, "Off"), (DIAL_FROM + DIAL_SWEEP * DIAL_END, "5%"), (DIAL_FROM + DIAL_SWEEP * (1.0 - DIAL_END), "100%"), (DIAL_FROM + DIAL_SWEEP, "Auto")] {
                let r2 = deg.to_radians();
                let (lx, ly) = (k.0 + rr * r2.cos(), k.1 + rr * r2.sin());
                let lw = f.width(SANS, 14.0, label);
                f.draw(pm, SANS, 14.0, label, lx - 24.0 - lw, ly + 5.0, mix(t.bg, t.faint, a));
            }
            let big = if r.dark { "Off".to_string() } else if p.auto_brightness { "Auto".to_string() } else { format!("{}%", p.brightness) };
            f.draw(pm, BOLD, 64.0, &big, 24.0, 166.0, t.text);
            let sub = if r.dark {
                "press: screen off until you touch it"
            } else if p.auto_brightness {
                "follows the room's light · turn back for manual"
            } else {
                "changes as you turn"
            };
            f.draw(pm, SANS, 17.0, sub, 24.0, 198.0, t.dim);
            let was = if r.was.1 { "Back: undo (was Auto)".to_string() } else { format!("Back: undo (was {}%)", r.was.0) };
            let press = if r.dark { "Press: screen off" } else { "Press: keep" };
            f.draw(pm, SANS, 13.0, &format!("{press}  ·  {was}"), 24.0, hint_y, t.faint);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_items_from_settings() {
        let now = Instant::now();
        let mut ui = Ui::new();
        ui.install_local(now);
        let s = perch_proto::Settings { menu: Some(vec!["inbox".into(), "nope".into(), "brightness".into(), "inbox".into()]), menu_button: Some(9), ..Default::default() };
        assert!(ui.prefs.merge(&s));
        assert_eq!(ui.menu_items(), vec![Item::Inbox, Item::Brightness]);
        assert_eq!(ui.prefs.menu_button(), 5);
        // an empty list changes nothing
        assert!(!ui.prefs.merge(&perch_proto::Settings { menu: Some(vec![]), ..Default::default() }));
        ui.open_radial(now);
        ui.key(Key::Knob(1), now);
        ui.key(Key::Press, now);
        assert_eq!(ui.radial.as_ref().unwrap().level, Level::Brightness);
        // the wheel wraps round two items
        ui.key(Key::Back, now);
        ui.key(Key::Knob(1), now);
        assert_eq!(ui.radial.as_ref().unwrap().sel, 0);
    }

    #[test]
    fn the_warm_filter_joins_a_full_old_menu() {
        let mut ui = Ui::new();
        let old: Vec<String> = ["brightness", "notifications", "quiet", "inbox", "dictate", "note", "nowplaying", "screenoff", "standby", "settings"].map(String::from).to_vec();
        ui.prefs.merge(&perch_proto::Settings { menu: Some(old), ..Default::default() });
        assert_eq!(ui.prefs.menu[..3], ["brightness", "warm", "notifications"].map(String::from));
        // a menu someone trimmed stays as they left it
        ui.prefs.merge(&perch_proto::Settings { menu: Some(vec!["inbox".into(), "brightness".into()]), ..Default::default() });
        assert_eq!(ui.prefs.menu, vec!["inbox".to_string(), "brightness".to_string()]);
    }

    #[test]
    fn menu_levels_and_brightness() {
        let now = Instant::now();
        let mut ui = Ui::new();
        ui.install_local(now);
        ui.open_radial(now);
        assert_eq!(ui.radial.as_ref().unwrap().sel, 0);

        // the warm filter flips at once
        ui.key(Key::Knob(1), now);
        ui.key(Key::Press, now);
        assert!(ui.radial.is_none() && ui.prefs.warm);
        ui.open_radial(now);
        ui.key(Key::Press, now);
        assert!(!ui.prefs.warm);

        // notifications: second ring, pick "Important only"
        ui.open_radial(now);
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
        ui.key(Key::Knob(-1), now);
        ui.key(Key::Press, now);
        ui.key(Key::Knob(1), now);
        ui.key(Key::Knob(1), now);
        assert_eq!(ui.prefs.brightness, 60);
        ui.key(Key::Back, now);
        assert_eq!(ui.prefs.brightness, 50);
        assert_eq!(ui.radial.as_ref().unwrap().level, Level::Top);
        ui.key(Key::Preset(4), now);
        assert!(ui.radial.is_none());

        // below 5% is Off: dark while the dial sits there, up again brings it back
        ui.prefs.brightness = 10;
        ui.open_radial(now);
        while ui.radial.as_ref().unwrap().sel != 0 || ui.radial.as_ref().unwrap().top != 0 {
            ui.key(Key::Knob(-1), now);
        }
        ui.key(Key::Press, now);
        ui.key(Key::Knob(-1), now);
        assert_eq!(ui.prefs.brightness, 5);
        assert!(!ui.dial_dark());
        ui.key(Key::Knob(-1), now);
        assert!(ui.dial_dark() && ui.prefs.brightness == 5);
        ui.key(Key::Knob(1), now);
        assert!(!ui.dial_dark());
        ui.key(Key::Knob(-1), now);
        ui.key(Key::Press, now); // screen off, back to 10% for when it wakes
        assert!(ui.radial.is_none() && ui.want_sleep && ui.prefs.brightness == 10);
        ui.want_sleep = false;

        // quiet for an hour ends by itself
        ui.open_radial(now);
        ui.key(Key::Knob(1), now);
        ui.key(Key::Knob(1), now);
        ui.key(Key::Knob(1), now); // Quiet 1 h
        ui.key(Key::Press, now);
        assert!(ui.prefs.dnd && ui.dnd_until.is_some());
        let _ = ui.tick(now + QUIET + Duration::from_secs(1));
        assert!(!ui.prefs.dnd && ui.dnd_until.is_none());
    }
}
