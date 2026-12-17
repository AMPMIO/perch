//! The UI model: a pure state machine. Protocol messages and keys go in; outbound messages
//! come out. No I/O, no clocks of its own (callers pass `now`), so the device and the
//! simulator behave identically.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use perch_proto::{Decision, Input, Msg, Notify, Request, Screen, Settings};

use crate::images::Images;
use crate::render::{menu_geom, menu_top, np_zones};
use crate::theme::Theme;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    /// Knob detents, +1 clockwise.
    Knob(i32),
    /// Knob pressed.
    Press,
    /// Back button (below the knob).
    Back,
    /// Preset buttons 1..=4 on top.
    Preset(u8),
    /// Tap in logical coordinates.
    Tap(f32, f32),
    /// Horizontal swipe: -1 = to the left (next), +1 = to the right (previous).
    Swipe(i32),
    /// Vertical swipe: -1 = finger moved up (scroll forward), +1 = down.
    SwipeV(i32),
}

/// Something to send. `to: Some(peer)` = reply to that peer, `None` = broadcast.
#[derive(Debug, Clone)]
pub struct Out {
    pub to: Option<u64>,
    pub msg: Msg,
}

pub struct Pending {
    pub req: Request,
    pub origin: u64,
    pub at: Instant,
}

/// `origin` of popups the device opens itself (a notification opened from the center).
pub const LOCAL: u64 = u64::MAX;
/// The device's own screens.
pub const INBOX: &str = "device/inbox";
pub const SETTINGS: &str = "device/settings";
/// The pseudo-screen a quick note is recorded for (the hub saves what it hears).
pub const NOTE: &str = "device/note";
/// How long the knob's ring stays on a Deck button after the last turn.
pub const BUTTON_SEL_SHOWN: Duration = Duration::from_secs(5);
/// How long a saved quick note stays on screen (and Back can undo it).
pub const NOTE_SHOWN: Duration = Duration::from_secs(6);

/// A notification kept in the Notification Center.
#[derive(Clone, Debug)]
pub struct Note {
    pub id: String,
    pub n: Notify,
    pub at: Instant,
    pub read: bool,
}

/// Device preferences: the concrete form of `perch_proto::Settings`.
#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    pub brightness: u8,
    pub auto_brightness: bool,
    pub dim_after_min: u32,
    pub off_after_min: u32,
    pub dnd: bool,
    pub important_only: bool,
    pub center: bool,
    pub knob_reverse: bool,
    /// Quick menu items by id, in order (see `radial::Item::id`).
    pub menu: Vec<String>,
    /// What holding each top button does (1-5; 5 is the one above the knob): an action (see
    /// `buttons`), a screen id or "" for nothing. "menu" is the quick menu (button 5's, at first).
    pub holds: [String; 5],
    /// What pressing and holding Back do ("back" and "talk" at first).
    pub back_press: String,
    pub back_hold: String,
    /// How banners look.
    pub banner: Banner,
    pub standby_after_min: u32,
    pub standby_locked: bool,
    pub standby_rotate_min: u32,
    pub standby_faces: Vec<String>,
    pub game_best: u32,
    /// The warm filter over everything (see `fx::warm`).
    pub warm: bool,
    /// The mini player along the bottom of other screens while music plays (see `mini`).
    pub mini: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        // the stock behaviour: light sensor on, nothing dims or sleeps
        Prefs {
            brightness: 80,
            auto_brightness: true,
            dim_after_min: 0,
            off_after_min: 0,
            dnd: false,
            important_only: false,
            center: true,
            knob_reverse: false,
            menu: crate::radial::ITEMS.iter().map(|i| i.id().to_string()).collect(),
            holds: [String::new(), String::new(), String::new(), String::new(), "menu".into()],
            back_press: "back".into(),
            back_hold: "talk".into(),
            banner: Banner::default(),
            standby_after_min: 0,
            standby_locked: true,
            standby_rotate_min: 0,
            standby_faces: crate::standby::FACES.iter().map(|f| f.to_string()).collect(),
            game_best: 0,
            warm: false,
            mini: true,
        }
    }
}

/// Banner typefaces the Notifications page offers.
pub const BANNER_FONTS: [&str; 8] = ["theme", "rounded", "inter", "manrope", "condensed", "serif", "mono", "pixel"];

/// How banners look (Perch for Mac, Notifications).
#[derive(Clone, Debug, PartialEq)]
pub struct Banner {
    pub size: String,
    /// Text size, percent of the theme's.
    pub text: u8,
    /// Seconds on screen; 0 = as its sender asks.
    pub secs: f32,
    pub opacity: u8,
    pub font: String,
    pub colors: String,
}

impl Default for Banner {
    fn default() -> Self {
        Banner { size: "standard".into(), text: 100, secs: 0.0, opacity: 98, font: "theme".into(), colors: "theme".into() }
    }
}

impl Prefs {
    /// The first top button whose hold opens the quick menu (1-5), or 0.
    pub fn menu_button(&self) -> u8 {
        self.holds.iter().position(|h| h == "menu").map_or(0, |i| i as u8 + 1)
    }

    /// Take whatever `s` sets. Returns true when something changed.
    pub fn merge(&mut self, s: &Settings) -> bool {
        let before = self.clone();
        if let Some(v) = s.brightness {
            self.brightness = v.clamp(5, 100);
        }
        if let Some(v) = s.auto_brightness {
            self.auto_brightness = v;
        }
        if let Some(v) = s.dim_after_min {
            self.dim_after_min = v.min(24 * 60);
        }
        if let Some(v) = s.off_after_min {
            self.off_after_min = v.min(24 * 60);
        }
        if let Some(v) = s.dnd {
            self.dnd = v;
        }
        if let Some(v) = s.important_only {
            self.important_only = v;
        }
        if let Some(v) = s.center {
            self.center = v;
        }
        if let Some(v) = s.knob_reverse {
            self.knob_reverse = v;
        }
        if let Some(v) = &s.menu {
            // known ids only, each once; an empty menu isn't a menu, so that's ignored
            let mut ids: Vec<String> = Vec::new();
            for id in v {
                if crate::radial::Item::from_id(id).is_some() && !ids.contains(id) {
                    ids.push(id.clone());
                }
            }
            // new quick-menu items join a menu that had every item there was before them
            let before_note = ["brightness", "notifications", "quiet", "inbox", "dictate", "nowplaying", "screenoff", "settings"];
            if before_note.iter().all(|i| ids.iter().any(|x| x == i)) {
                for (new, after) in [("note", "dictate"), ("standby", "screenoff")] {
                    if !ids.iter().any(|x| x == new) {
                        let at = ids.iter().position(|x| x == after).map_or(ids.len(), |i| i + 1);
                        ids.insert(at, new.into());
                    }
                }
            }
            // the warm filter joins a menu that had every item before it, next to Brightness
            let before_warm = ["brightness", "notifications", "quiet", "inbox", "dictate", "note", "nowplaying", "screenoff", "standby", "settings"];
            if before_warm.iter().all(|i| ids.iter().any(|x| x == i)) && !ids.iter().any(|x| x == "warm") {
                let at = ids.iter().position(|x| x == "brightness").map_or(ids.len(), |i| i + 1);
                ids.insert(at, "warm".into());
            }
            if !ids.is_empty() {
                self.menu = ids;
            }
        }
        if let Some(v) = &s.holds {
            for (i, h) in self.holds.iter_mut().enumerate() {
                *h = crate::buttons::clean(v.get(i).map(String::as_str).unwrap_or(""));
            }
        } else if let Some(v) = s.menu_button {
            // the old way to say it: one button holds the quick menu
            let v = v.min(5);
            for h in self.holds.iter_mut().filter(|h| *h == "menu") {
                h.clear();
            }
            if (1..=5).contains(&v) {
                self.holds[v as usize - 1] = "menu".into();
            }
        }
        if let Some(v) = &s.back_press {
            self.back_press = crate::buttons::clean(v);
        }
        if let Some(v) = &s.back_hold {
            self.back_hold = crate::buttons::clean(v);
        }
        let b = &mut self.banner;
        if let Some(v) = &s.banner_size {
            if ["compact", "standard", "large"].contains(&v.as_str()) {
                b.size = v.clone();
            }
        }
        if let Some(v) = s.banner_text {
            b.text = v.clamp(80, 180);
        }
        if let Some(v) = s.banner_secs {
            b.secs = if v <= 0.0 { 0.0 } else { v.clamp(2.0, 60.0) };
        }
        if let Some(v) = s.banner_opacity {
            b.opacity = v.clamp(40, 100);
        }
        if let Some(v) = &s.banner_font {
            if BANNER_FONTS.contains(&v.as_str()) {
                b.font = v.clone();
            }
        }
        if let Some(v) = &s.banner_colors {
            if ["theme", "dark", "light", "tone"].contains(&v.as_str()) {
                b.colors = v.clone();
            }
        }
        if let Some(v) = s.standby_after_min {
            self.standby_after_min = v.min(24 * 60);
        }
        if let Some(v) = s.standby_locked {
            self.standby_locked = v;
        }
        if let Some(v) = s.standby_rotate_min {
            self.standby_rotate_min = v.min(24 * 60);
        }
        if let Some(v) = s.game_best {
            self.game_best = self.game_best.max(v);
        }
        if let Some(v) = s.warm {
            self.warm = v;
        }
        if let Some(v) = s.mini {
            self.mini = v;
        }
        if let Some(v) = &s.standby_faces {
            let f: Vec<String> = v.iter().filter(|x| crate::standby::FACES.contains(&x.as_str())).cloned().collect();
            if !f.is_empty() {
                self.standby_faces = f;
            }
        }
        *self != before
    }

    pub fn to_settings(&self) -> Settings {
        Settings {
            brightness: Some(self.brightness),
            auto_brightness: Some(self.auto_brightness),
            dim_after_min: Some(self.dim_after_min),
            off_after_min: Some(self.off_after_min),
            dnd: Some(self.dnd),
            important_only: Some(self.important_only),
            center: Some(self.center),
            knob_reverse: Some(self.knob_reverse),
            menu: Some(self.menu.clone()),
            menu_button: Some(self.menu_button()),
            holds: Some(self.holds.to_vec()),
            back_press: Some(self.back_press.clone()),
            back_hold: Some(self.back_hold.clone()),
            banner_size: Some(self.banner.size.clone()),
            banner_text: Some(self.banner.text),
            banner_secs: Some(self.banner.secs),
            banner_opacity: Some(self.banner.opacity),
            banner_font: Some(self.banner.font.clone()),
            banner_colors: Some(self.banner.colors.clone()),
            standby_after_min: Some(self.standby_after_min),
            standby_locked: Some(self.standby_locked),
            standby_rotate_min: Some(self.standby_rotate_min),
            standby_faces: Some(self.standby_faces.clone()),
            game_best: Some(self.game_best),
            warm: Some(self.warm),
            mini: Some(self.mini),
        }
    }
}

/// Animation clock for a widget's `value` (and `level`).
#[derive(Clone, Copy, Debug)]
pub struct Tween {
    pub from: f32,
    pub to: f32,
    pub at: Instant,
    pub playing: Option<bool>,
    pub level: Option<f32>,
    pub level_at: Option<Instant>,
}

const TWEEN: f32 = 0.35;

/// Selection and scroll of a `menu` widget, kept on the device so the knob feels instant.
#[derive(Clone, Copy, Debug, Default)]
pub struct Menu {
    pub sel: usize,
    pub top: usize,
}

/// Push-to-talk overlay.
#[derive(Clone, Debug)]
pub enum VoiceUi {
    Listening { at: Instant, level: f32, latched: bool },
    Thinking { at: Instant },
    Heard { text: String, error: bool, at: Instant },
}

/// Frame urgency: Active = every vsync (60 fps), Ambient = background motion (30 fps),
/// Idle = redraw only on change (plus once a second for the clock).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anim {
    Idle,
    Ambient,
    Active,
}

pub struct Ui {
    pub theme: Theme,
    pub screens: HashMap<String, Screen>,
    pub tweens: HashMap<(String, String), Tween>,
    /// When each bot's current call began (it left standby): the agent screen's call time.
    pub(crate) calls: HashMap<(String, String), Instant>,
    pub(crate) arrival: Vec<String>,
    pub order: Vec<String>,
    pub presets: Vec<String>,
    pub current: Option<String>,
    pub nav_at: Option<Instant>,
    pub nav_dir: i32,
    pub requests: VecDeque<Pending>,
    pub sel: usize,
    pub toast: Option<(Notify, Instant)>,
    /// Decision feedback: label, negative?, when.
    pub flash: Option<(String, bool, Instant)>,
    pub images: Images,
    /// (epoch at sync, instant at sync, tz offset minutes)
    pub clock: Option<(f64, Instant, i32)>,
    pub hub: bool,
    pub touch: Option<(f32, f32)>,
    /// Where the finger on the screen came down (kept after it lifts, for the gesture it made).
    pub touch_from: Option<(f32, f32)>,
    /// Where it was last.
    pub touch_last: Option<(f32, f32)>,
    pub started: Instant,
    /// When overhaul mode last switched on: its boot sequence plays from here.
    pub boot_at: Option<Instant>,
    pub want_screenshot: bool,
    pub menus: HashMap<(String, String), Menu>,
    /// Where Back goes from a hidden screen.
    pub back_to: Option<String>,
    pub voice: Option<VoiceUi>,
    /// Popup: has the knob reached the options yet (otherwise it scrolls the text)?
    pub sel_on: bool,
    /// Popup: text scroll in pixels, and how far it can go (the renderer measures it).
    pub rscroll: f32,
    pub rmax: std::cell::Cell<f32>,
    /// Popup: a spoken reply waiting to be sent (auto-sends after REPLY_SECS).
    pub reply: Option<(String, Instant)>,
    /// Popups put off with "Later", and when they come back.
    pub snoozed: Vec<(Pending, Instant)>,
    /// Notification Center: newest first.
    pub inbox: VecDeque<Note>,
    /// Questions that arrived during do-not-disturb; they wait in the center.
    pub held: Vec<Pending>,
    pub prefs: Prefs,
    /// Preferences changed since the device last saved / reported them.
    pub prefs_dirty: bool,
    /// Last touch, button or popup: drives dim / screen off when idle.
    pub last_active: Instant,
    /// Settings: the knob is adjusting brightness.
    pub editing: bool,
    /// Settings: the About row (the device fills it in: temperature, uptime...).
    pub about: String,
    /// Settings: "Restart Perch" was chosen.
    pub want_restart: bool,
    pub(crate) inbox_at: Instant,
    pub(crate) note_seq: u64,
    /// The quick menu (hold button 5, above the knob), when open.
    pub radial: Option<crate::radial::Radial>,
    /// Now Playing's look picker, while it's open.
    pub look_pick: Option<crate::pick::LookPick>,
    pub(crate) radial_last: usize,
    /// "Quiet for 1 hour": do not disturb ends by itself at this time.
    pub dnd_until: Option<Instant>,
    /// When each video stream last delivered a frame.
    pub frames: HashMap<String, Instant>,
    /// After the hub reconnects: the screen you were on, to go back to when it arrives.
    pub resume: Option<String>,
    /// The current screen was picked automatically (nobody chose it yet), so the screen you
    /// were on, or else the first in `order`, may take its place as screens arrive.
    pub auto_pick: bool,
    /// Quick menu asked the device to start dictation / turn the screen off.
    pub want_dictate: bool,
    /// The quick menu asked for a quick note: perchd starts the mic for it.
    pub want_note: bool,
    /// A button asked to talk to this agent (mic on until the next press).
    pub want_talk: Option<String>,
    /// The next recording goes to this agent, whatever screen shows (consumed when it starts).
    pub talk_to: Option<String>,
    /// The agent the current recording is for, while it records and is worked out.
    pub talking_to: Option<String>,
    /// A module asked for the mic (a call wanting your next turn): its screen, and whether the
    /// recording ends by itself when you stop talking.
    pub want_listen: Option<(String, bool)>,
    /// The next recording is for this screen, whatever shows (consumed when it starts).
    pub listen_screen: Option<String>,
    /// The call is over: close a call's mic if it's open.
    pub listen_stop: bool,
    /// The next recording is a quick note (consumed when it starts).
    pub note_next: bool,
    /// A quick note is being recorded or transcribed.
    pub noting: bool,
    /// A saved quick note on screen: words, where they went, the stream (for undo), when.
    pub note: Option<(String, String, String, Instant)>,
    /// Standby faces are showing.
    pub standby: Option<crate::standby::Standby>,
    /// The knob's choice among a screen's buttons, and when it last moved.
    pub button_sel: HashMap<String, (usize, Instant)>,
    /// A button just pressed (screen, widget, when), for the flash.
    pub pressed: Option<(String, String, Instant)>,
    /// The hidden game, while it's open.
    pub game: Option<crate::game::Game>,
    /// Presses on About in Settings: how many, the last one.
    pub about_taps: (u32, Instant),
    pub want_sleep: bool,
    seq: u64,
}

/// A spoken reply is shown this long before it goes out (knob press sends it now).
pub const REPLY_SECS: f32 = 3.0;
/// "Later" brings a popup back after this long.
pub const SNOOZE_SECS: u64 = 600;
const LINE: f32 = 26.0;

impl Default for Ui {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) fn input_out(screen: &str, kind: &str, widget: &str, value: i32) -> Out {
    input(screen, kind, widget, value)
}

impl Ui {
    /// The look picker has the controls: the knob turns it, press or a tap on one wears it,
    /// Back (or a tap anywhere else, or a top button) leaves it.
    fn look_pick_key(&mut self, k: Key, now: Instant) -> Vec<Out> {
        let Some(mut p) = self.look_pick.take() else { return Vec::new() };
        let wear = |ui: &mut Ui, p: &crate::pick::LookPick| {
            // show it straight away; the module confirms
            let look = p.options[p.sel].clone();
            if let Some(w) = ui.screens.get_mut(&p.screen).and_then(|s| s.widgets.iter_mut().find(|w| w.id == p.widget)) {
                w.style = look;
            }
            vec![p.choose()]
        };
        match k {
            Key::Knob(d) => {
                p.turn(d.signum(), now);
                self.look_pick = Some(p);
                Vec::new()
            }
            Key::Press => wear(self, &p),
            Key::Tap(x, y) => match p.hit(self, x, y, now) {
                Some(i) => {
                    p.sel = i;
                    wear(self, &p)
                }
                None => Vec::new(),
            },
            Key::Swipe(_) | Key::SwipeV(_) => {
                self.look_pick = Some(p);
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// A Now Playing look that takes the finger itself (the waveform scrubs, the row of covers
    /// changes song), when the swipe began on it: its widget.
    fn look_gesture(&self, cur: &str) -> Option<perch_proto::Widget> {
        let s = self.screens.get(cur)?;
        let w = s.widgets.first().filter(|w| s.widgets.len() == 1 && w.kind == "nowplaying")?;
        let area = crate::looks::gesture_area(w)?;
        let (x, y) = self.touch_from?;
        (x >= area[0] && x <= area[0] + area[2] && y >= area[1] && y <= area[1] + area[3]).then(|| w.clone())
    }

    fn look_swipe(&mut self, cur: &str, d: i32, now: Instant) -> Vec<Out> {
        let Some(w) = self.look_gesture(cur) else { return Vec::new() };
        if w.style == "waveform" {
            // scrub: the song goes where the finger lifted
            let Some(area) = crate::looks::gesture_area(&w) else { return Vec::new() };
            let x = self.touch_last.map(|t| t.0).unwrap_or(area[0]).clamp(area[0], area[0] + area[2]);
            let v = (((x - area[0]) / area[2]).clamp(0.0, 1.0) * 1000.0) as i32;
            return vec![input(cur, "tap", &format!("{}#seek", w.id), v)];
        }
        // the row of covers: a swipe to the left brings the next song
        let next = d < 0;
        crate::looks::shift(if next { 1 } else { -1 }, now);
        vec![input(cur, "tap", &format!("{}#{}", w.id, if next { "next" } else { "prev" }), 0)]
    }
}

fn input(screen: &str, kind: &str, widget: &str, value: i32) -> Out {
    Out {
        to: None,
        msg: Msg::Input(Input { screen: screen.into(), kind: kind.into(), widget: widget.into(), value }),
    }
}

fn is_negative(label: &str) -> bool {
    label
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| matches!(w, "deny" | "no" | "reject" | "cancel" | "skip" | "ignore" | "later" | "not" | "stop"))
}

impl Ui {
    pub fn new() -> Self {
        Ui {
            theme: Theme::default(),
            screens: HashMap::new(),
            tweens: HashMap::new(),
            calls: HashMap::new(),
            arrival: Vec::new(),
            order: Vec::new(),
            presets: Vec::new(),
            current: None,
            nav_at: None,
            nav_dir: 1,
            requests: VecDeque::new(),
            sel: 0,
            toast: None,
            flash: None,
            images: Images::default(),
            clock: None,
            hub: false,
            touch: None,
            touch_from: None,
            touch_last: None,
            started: Instant::now(),
            boot_at: None,
            want_screenshot: false,
            menus: HashMap::new(),
            back_to: None,
            voice: None,
            sel_on: false,
            rscroll: 0.0,
            rmax: std::cell::Cell::new(0.0),
            reply: None,
            snoozed: Vec::new(),
            inbox: VecDeque::new(),
            held: Vec::new(),
            prefs: Prefs::default(),
            prefs_dirty: false,
            last_active: Instant::now(),
            editing: false,
            about: String::new(),
            want_restart: false,
            inbox_at: Instant::now(),
            note_seq: 0,
            radial: None,
            look_pick: None,
            radial_last: 0,
            dnd_until: None,
            frames: HashMap::new(),
            resume: None,
            auto_pick: true,
            want_dictate: false,
            want_note: false,
            want_talk: None,
            talk_to: None,
            talking_to: None,
            want_listen: None,
            listen_screen: None,
            listen_stop: false,
            note_next: false,
            noting: false,
            note: None,
            standby: None,
            button_sel: HashMap::new(),
            pressed: None,
            game: None,
            about_taps: (0, Instant::now()),
            want_sleep: false,
            seq: 0,
        }
    }

    // ------------------------------------------------------------ queries

    /// Screens in navigation order: explicit order first, then arrival order,
    /// device-local screens (`device/...`) last.
    pub fn nav_list(&self) -> Vec<String> {
        let mut out: Vec<String> = self.order.iter().filter(|id| self.screens.contains_key(*id) && !self.is_hidden(id)).cloned().collect();
        for id in &self.arrival {
            if !out.contains(id) && !id.starts_with("device/") && !self.is_hidden(id) {
                out.push(id.clone());
            }
        }
        for id in &self.arrival {
            if !out.contains(id) && !self.is_hidden(id) {
                out.push(id.clone());
            }
        }
        out
    }

    pub fn is_hidden(&self, id: &str) -> bool {
        self.screens.get(id).is_some_and(|s| s.hidden)
    }

    /// Selection state of a menu widget (defaults to the widget's own `sel`).
    pub fn menu_state(&self, screen: &str, w: &perch_proto::Widget) -> Menu {
        self.menus
            .get(&(screen.to_string(), w.id.clone()))
            .copied()
            .unwrap_or(Menu { sel: w.sel.unwrap_or(0) as usize, top: 0 })
    }

    pub fn current_screen(&self) -> Option<&Screen> {
        self.current.as_ref().and_then(|id| self.screens.get(id))
    }

    pub fn request_options(&self) -> Vec<String> {
        self.requests.front().map(|p| p.req.options_or_default()).unwrap_or_default()
    }

    /// Eased display value of a widget (or its raw value when not animating).
    pub fn value(&self, screen: &str, w: &perch_proto::Widget, now: Instant) -> f32 {
        let target = w.value.unwrap_or(0.0);
        match self.tweens.get(&(screen.to_string(), w.id.clone())) {
            Some(t) if t.to == target => {
                let k = crate::ease_out(now.saturating_duration_since(t.at).as_secs_f32() / TWEEN);
                t.from + (t.to - t.from) * k
            }
            _ => target,
        }
    }

    /// Media position in seconds, advancing on its own while `playing`.
    pub fn media_position(&self, screen: &str, w: &perch_proto::Widget, now: Instant) -> f32 {
        let pos = w.value.unwrap_or(0.0);
        let dur = w.max.unwrap_or(0.0);
        if w.playing != Some(true) {
            return pos;
        }
        let at = self.tweens.get(&(screen.to_string(), w.id.clone())).map(|t| t.at).unwrap_or(now);
        let p = pos + now.saturating_duration_since(at).as_secs_f32();
        if dur > 0.0 { p.min(dur) } else { p }
    }

    /// Seconds since the widget's `level` last changed (for the volume overlay).
    pub fn level_age(&self, screen: &str, id: &str, now: Instant) -> Option<f32> {
        let t = self.tweens.get(&(screen.to_string(), id.to_string()))?;
        Some(now.saturating_duration_since(t.level_at?).as_secs_f32())
    }

    pub fn local_secs(&self, now: Instant) -> Option<i64> {
        let (epoch, at, tz) = self.clock?;
        Some((epoch + now.saturating_duration_since(at).as_secs_f64()) as i64 + tz as i64 * 60)
    }

    /// The knob's ring is on this button right now.
    pub fn button_sel_shown(&self, screen: &str, id: &str, now: Instant) -> bool {
        let Some((i, at)) = self.button_sel.get(screen) else { return false };
        if now.saturating_duration_since(*at) >= BUTTON_SEL_SHOWN {
            return false;
        }
        self.screens.get(screen).and_then(|s| s.widgets.iter().filter(|w| w.kind == "button").nth(*i)).is_some_and(|w| w.id == id)
    }

    pub fn clock_hm(&self, now: Instant) -> Option<String> {
        let s = self.local_secs(now)?;
        Some(format!("{:02}:{:02}", (s / 3600).rem_euclid(24), (s / 60).rem_euclid(60)))
    }

    /// e.g. "Fri 11 Dec"
    pub fn date_str(&self, now: Instant) -> Option<String> {
        let days = self.local_secs(now)?.div_euclid(86_400);
        let wd = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][days.rem_euclid(7) as usize];
        // civil-from-days (H. Hinnant)
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let mon = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(m - 1) as usize];
        Some(format!("{wd} {d} {mon}"))
    }

    /// How urgently the next frame is needed.
    pub fn anim(&self, now: Instant) -> Anim {
        let recent = |t: &Instant, secs: f32| now.saturating_duration_since(*t).as_secs_f32() < secs;
        if self.boot_at.as_ref().is_some_and(|b| recent(b, crate::overhaul::BOOT)) {
            return Anim::Active;
        }
        if !self.requests.is_empty() || self.toast.is_some() || self.touch.is_some() || crate::looks::moving(now) {
            return Anim::Active;
        }
        if self.radial.as_ref().is_some_and(|r| r.moving(now)) || self.look_pick.as_ref().is_some_and(|p| p.moving(now)) {
            return Anim::Active;
        }
        match &self.voice {
            Some(VoiceUi::Listening { .. }) | Some(VoiceUi::Thinking { .. }) => return Anim::Active,
            Some(VoiceUi::Heard { at, .. }) if recent(at, 3.6) => return Anim::Active,
            _ if self.note.as_ref().is_some_and(|n| recent(&n.3, NOTE_SHOWN.as_secs_f32())) => return Anim::Active,
            _ => {}
        }
        if self.pressed.as_ref().is_some_and(|p| recent(&p.2, 0.3)) || self.game.is_some() {
            return Anim::Active;
        }
        if let Some(cur) = &self.current {
            if self.button_sel.get(cur).is_some_and(|(_, at)| recent(at, BUTTON_SEL_SHOWN.as_secs_f32() + 0.1)) {
                return Anim::Ambient;
            }
        }
        if let Some(sb) = &self.standby {
            if recent(&sb.face_at, 1.8) {
                return Anim::Active;
            }
            let faces = self.standby_faces();
            return match faces.get(sb.face.min(faces.len().saturating_sub(1))) {
                // the photo frame pans; the rest only change once a second
                Some(&"photos") => Anim::Ambient,
                _ => Anim::Idle,
            };
        }
        if self.nav_at.as_ref().is_some_and(|t| recent(t, 0.3)) || self.flash.as_ref().is_some_and(|f| recent(&f.2, 0.8)) {
            return Anim::Active;
        }
        let Some(cur) = &self.current else { return Anim::Idle };
        let Some(s) = self.screens.get(cur) else { return Anim::Idle };
        let mut mode = Anim::Idle;
        for w in &s.widgets {
            let tween = self.tweens.get(&(cur.clone(), w.id.clone()));
            if tween.is_some_and(|t| recent(&t.at, TWEEN + 0.05) || t.level_at.as_ref().is_some_and(|l| recent(l, 1.6))) {
                return Anim::Active;
            }
            if w.kind == "nowplaying" && w.playing == Some(true) {
                mode = Anim::Ambient;
            }
            if w.kind == "bot" && crate::bot::animating(w) {
                return Anim::Active;
            }
        }
        // overhaul mode never stands still (30 frames a second)
        if self.theme.mode == "overhaul" && mode == Anim::Idle {
            return Anim::Ambient;
        }
        mode
    }

    /// Does the next frame need to be drawn soon (any animation running)?
    pub fn animating(&self, now: Instant) -> bool {
        self.anim(now) != Anim::Idle
    }

    // ------------------------------------------------------------ messages in

    fn retween(&mut self, screen: &str, id: &str, now: Instant) {
        let Some(s) = self.screens.get(screen) else { return };
        let Some(w) = s.widgets.iter().find(|w| w.id == id) else { return };
        let (to, playing, level) = (w.value.unwrap_or(0.0), w.playing, w.level);
        let key = (screen.to_string(), id.to_string());
        let prev = self.tweens.get(&key).copied();
        let shown = self.value_of_tween(screen, id, now).unwrap_or(to);
        // Only restart the value clock when value/playing actually changed, so a volume-only
        // patch doesn't rewind an interpolated media position.
        let moved = prev.map_or(true, |p| p.to != to || p.playing != playing);
        let tw = Tween {
            from: if moved { shown } else { prev.map_or(to, |p| p.from) },
            to,
            at: if moved { now } else { prev.map_or(now, |p| p.at) },
            playing,
            level,
            level_at: match prev {
                Some(p) if p.level != level => Some(now),
                Some(p) => p.level_at,
                None => None,
            },
        };
        self.tweens.insert(key, tw);
    }

    /// Start or end each bot's call clock as its state moves in and out of standby.
    fn note_calls(&mut self, screen: &str, now: Instant) {
        let Some(s) = self.screens.get(screen) else { return };
        for w in s.widgets.iter().filter(|w| w.kind == "bot") {
            let key = (screen.to_string(), w.id.clone());
            if matches!(w.state.as_str(), "listening" | "thinking" | "talking") {
                self.calls.entry(key).or_insert(now);
            } else {
                self.calls.remove(&key);
            }
        }
    }

    /// Seconds since a bot's call began, if it's in one.
    pub fn call_secs(&self, screen: &str, id: &str, now: Instant) -> Option<f32> {
        self.calls.get(&(screen.to_string(), id.to_string())).map(|at| now.saturating_duration_since(*at).as_secs_f32())
    }

    fn value_of_tween(&self, screen: &str, id: &str, now: Instant) -> Option<f32> {
        let t = self.tweens.get(&(screen.to_string(), id.to_string()))?;
        let k = crate::ease_out(now.saturating_duration_since(t.at).as_secs_f32() / TWEEN);
        Some(t.from + (t.to - t.from) * k)
    }

    /// Apply a message from peer `origin`. Returns replies (e.g. pong).
    pub fn apply(&mut self, msg: Msg, origin: u64, now: Instant) -> Vec<Out> {
        let mut out = Vec::new();
        match msg {
            Msg::Hello(h) => {
                if h.epoch > 0.0 {
                    self.clock = Some((h.epoch, now, h.tz_offset_min));
                }
                if h.role == "hub" {
                    // The hub is the source of truth and replays everything right after hello:
                    // drop whatever an earlier hub session left behind.
                    self.hub = true;
                    self.reset_remote();
                }
            }
            Msg::Theme(t) => {
                let was = self.theme.mode.clone();
                self.theme.apply(&t);
                if self.theme.mode == "overhaul" && was != "overhaul" {
                    self.boot_at = Some(now);
                }
            }
            Msg::ScreenSet(s) => {
                let id = s.id.clone();
                let hidden = s.hidden;
                self.menus.retain(|(sid, _), _| sid != &id);
                let ids: Vec<String> = s.widgets.iter().filter(|w| w.value.is_some() || w.level.is_some()).map(|w| w.id.clone()).collect();
                if !self.arrival.contains(&id) {
                    self.arrival.push(id.clone());
                }
                self.screens.insert(id.clone(), s);
                for wid in ids {
                    self.retween(&id, &wid, now);
                }
                self.note_calls(&id, now);
                // First real screen wins over the device's own status page. Until somebody
                // picks a screen, the one you were on (after a hub restart), or else the first
                // in `order`, takes over when it arrives: not whichever module was quickest.
                let on_device_page = self.current.as_deref().map_or(true, |c| c.starts_with("device/"));
                let resumed = self.resume.as_deref() == Some(id.as_str());
                let wanted = self.auto_pick
                    && self.current.as_deref() != Some(id.as_str())
                    && (resumed
                        || (self.order.first() == Some(&id)
                            && !self.resume.as_ref().is_some_and(|r| self.screens.contains_key(r))));
                if !hidden
                    && (wanted
                        || self.current.is_none()
                        || !self.screens.contains_key(self.current.as_ref().unwrap())
                        || (on_device_page && !id.starts_with("device/")))
                {
                    if resumed {
                        self.resume = None;
                        self.auto_pick = false;
                    }
                    self.current = Some(id.clone());
                    out.push(Out { to: None, msg: Msg::Visible { screen: id } });
                }
            }
            Msg::ScreenPatch(p) => {
                let id = p.screen.clone();
                for w in &p.widgets {
                    if let Some(wid) = w.get("id").and_then(|v| v.as_str()) {
                        if ["items", "tab", "sel"].iter().any(|k| w.contains_key(*k)) {
                            self.menus.remove(&(id.clone(), wid.to_string()));
                        }
                    }
                }
                let touched = match self.screens.get_mut(&id) {
                    Some(s) => s.apply(&p),
                    None => Vec::new(),
                };
                for wid in touched {
                    self.retween(&id, &wid, now);
                }
                self.note_calls(&id, now);
            }
            Msg::ScreenRemove { id } => {
                self.screens.remove(&id);
                self.arrival.retain(|x| x != &id);
                self.tweens.retain(|(s, _), _| s != &id);
                self.calls.retain(|(s, _), _| s != &id);
                self.menus.retain(|(s, _), _| s != &id);
                if self.current.as_deref() == Some(id.as_str()) {
                    self.current = self.nav_list().into_iter().next();
                }
            }
            Msg::ScreenOrder(o) => {
                self.order = o.order;
                self.presets = o.presets;
            }
            Msg::ScreenShow { id } => out.extend(self.show(&id, 1, now)),
            Msg::Listen { stop: true, .. } => self.listen_stop = true,
            Msg::Listen { screen, auto, .. } => self.want_listen = Some((screen, auto)),
            Msg::ImagePut(ip) => {
                if ip.drop {
                    self.images.remove(&ip.id);
                } else if !ip.png.is_empty() {
                    if let Err(e) = self.images.put_png_b64(&ip.id, &ip.png) {
                        out.push(Out { to: Some(origin), msg: Msg::Log { level: "warn".into(), msg: format!("image {}: {e}", ip.id) } });
                    }
                }
            }
            Msg::Request(mut r) => {
                if r.id.is_empty() {
                    self.seq += 1;
                    r.id = format!("r{}", self.seq);
                }
                if self.prefs.dnd && self.prefs.center {
                    self.held.push(Pending { req: r, origin, at: now });
                    self.refresh_inbox(now);
                } else {
                    if self.requests.is_empty() {
                        self.reset_popup();
                    }
                    self.requests.push_back(Pending { req: r, origin, at: now });
                    self.last_active = now;
                }
            }
            Msg::Cancel { id } => {
                let was_front = self.requests.front().is_some_and(|p| p.req.id == id);
                self.requests.retain(|p| p.req.id != id);
                self.snoozed.retain(|(p, _)| p.req.id != id);
                self.held.retain(|p| p.req.id != id);
                if was_front {
                    self.reset_popup();
                }
                self.refresh_inbox(now);
            }
            Msg::Notify(n) => self.add_note(n, now),
            Msg::Settings(st) => self.set_prefs(&st, now),
            Msg::Voice(v) if !v.request.is_empty() && v.error.is_empty() => {
                if self.requests.front().is_some_and(|p| p.req.id == v.request) && !v.text.is_empty() {
                    self.reply = Some((v.text, now));
                }
                self.voice = None;
            }
            Msg::Standby { on } => {
                if on && self.prefs.standby_locked {
                    self.standby_start(true, now);
                } else if !on && self.standby.as_ref().is_some_and(|s| s.locked) {
                    self.standby_stop();
                    self.last_active = now;
                }
            }
            Msg::Voice(v) if v.via == "note" => {
                self.noting = false;
                self.talking_to = None;
                if v.error.is_empty() && !v.saved.is_empty() {
                    self.note = Some((v.text, v.saved, v.stream, now));
                    self.voice = None;
                } else {
                    let text = if v.error.is_empty() { "Didn't catch anything".to_string() } else { v.error };
                    self.voice = Some(VoiceUi::Heard { text, error: true, at: now });
                }
            }
            Msg::Voice(v) => {
                self.talking_to = None;
                let error = !v.error.is_empty();
                let text = if error { v.error } else { v.text };
                self.voice = if text.is_empty() { None } else { Some(VoiceUi::Heard { text, error, at: now }) };
            }
            Msg::Frame { id, jpg } => {
                if let Err(e) = self.put_frame(&id, &jpg, now) {
                    out.push(Out { to: Some(origin), msg: Msg::Log { level: "warn".into(), msg: format!("frame {id}: {e}") } });
                }
            }
            Msg::Ping {} => out.push(Out { to: Some(origin), msg: Msg::Pong { pending: self.requests.len() } }),
            Msg::Screenshot {} => self.want_screenshot = true,
            _ => {}
        }
        out
    }

    /// Decode a video frame (base64 JPEG) into the image cache.
    pub fn put_frame(&mut self, id: &str, b64: &str, now: Instant) -> Result<(), String> {
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|e| e.to_string())?;
        self.images.put_jpeg(id, &bytes)?;
        self.frames.insert(id.to_string(), now);
        Ok(())
    }

    /// The visible screen's full-screen video widget, if it has one (it hides the header).
    pub fn full_video(&self) -> Option<&perch_proto::Widget> {
        self.current_screen()?.widgets.iter().find(|w| w.kind == "video" && w.style == "full")
    }

    /// Forget all hub-provided state, keeping the device's own `device/...` screens.
    pub fn reset_remote(&mut self) {
        self.screens.retain(|id, _| id.starts_with("device/"));
        self.arrival.retain(|id| id.starts_with("device/"));
        self.tweens.retain(|(s, _), _| s.starts_with("device/"));
        self.menus.retain(|(s, _), _| s.starts_with("device/"));
        self.back_to = None;
        self.requests.retain(|p| p.origin == LOCAL);
        self.held.clear();
        self.sel = 0;
        self.order.clear();
        self.presets.clear();
        if !self.current.as_deref().is_some_and(|c| c.starts_with("device/")) {
            let was = self.current.take();
            // a screen picked automatically during the last reconnect isn't worth going back to
            if !self.auto_pick || self.resume.is_none() {
                self.resume = was;
            }
        }
        self.auto_pick = true;
    }

    /// A peer went away: its unanswered requests disappear.
    pub fn peer_closed(&mut self, origin: u64) {
        let was_front = self.requests.front().is_some_and(|p| p.origin == origin);
        self.requests.retain(|p| p.origin != origin);
        self.snoozed.retain(|(p, _)| p.origin != origin);
        self.held.retain(|p| p.origin != origin);
        if was_front {
            self.reset_popup();
        }
        self.refresh_inbox(Instant::now());
    }

    /// Expire toasts, bring back snoozed popups, send replies whose preview ran out.
    /// Call once per loop; send what it returns.
    pub fn tick(&mut self, now: Instant) -> Vec<Out> {
        let mut out = Vec::new();
        if self.standby.is_some() && !self.requests.is_empty() {
            self.standby_stop();
        }
        self.game_tick(now);
        self.standby_tick(now);
        if self.dnd_until.is_some_and(|t| now >= t) {
            let before = self.prefs.clone();
            self.dnd_until = None;
            self.prefs.dnd = false;
            self.prefs_changed(&before, now);
        }
        if let Some((_, at)) = &self.reply {
            if now.saturating_duration_since(*at).as_secs_f32() >= REPLY_SECS {
                out.extend(self.send_reply(now));
            }
        }
        let due: Vec<usize> = self.snoozed.iter().enumerate().filter(|(_, (_, t))| now >= *t).map(|(i, _)| i).collect();
        let any_due = !due.is_empty();
        for i in due.into_iter().rev() {
            let (p, _) = self.snoozed.remove(i);
            if self.prefs.dnd && self.prefs.center {
                self.held.push(Pending { at: now, ..p });
                continue;
            }
            if self.requests.is_empty() {
                self.reset_popup();
            }
            self.requests.push_back(Pending { at: now, ..p });
            self.last_active = now;
        }
        // ages ("3m") and snooze countdowns on the Notification Center
        if any_due || (self.current.as_deref() == Some(INBOX) && now.saturating_duration_since(self.inbox_at) >= Duration::from_secs(20)) {
            self.refresh_inbox(now);
        }
        if let Some((n, at)) = &self.toast {
            let ttl = self.toast_ttl(n);
            if now.saturating_duration_since(*at) > Duration::from_secs_f32(ttl) {
                self.toast = None;
            }
        }
        let expired = match &self.voice {
            Some(VoiceUi::Heard { at, .. }) => now.saturating_duration_since(*at) > Duration::from_secs_f32(3.6),
            Some(VoiceUi::Thinking { at }) => now.saturating_duration_since(*at) > Duration::from_secs(25),
            _ => false,
        };
        if expired {
            self.voice = None;
        }
        out
    }

    pub(crate) fn reset_popup(&mut self) {
        self.sel = 0;
        self.sel_on = false;
        self.rscroll = 0.0;
        self.reply = None;
    }

    // ------------------------------------------------------------ navigation

    pub fn show(&mut self, id: &str, dir: i32, now: Instant) -> Vec<Out> {
        if id == crate::radial::MENU {
            self.open_radial(now);
            return Vec::new();
        }
        if id == crate::game::GAME {
            self.game_open(now);
            return Vec::new();
        }
        if !self.screens.contains_key(id) || self.current.as_deref() == Some(id) {
            return Vec::new();
        }
        if self.is_hidden(id) && !self.current.as_deref().is_some_and(|c| self.is_hidden(c)) {
            self.back_to = self.current.clone();
        }
        if self.editing {
            self.editing = false;
            self.refresh_settings();
        }
        self.auto_pick = false;
        self.resume = None;
        self.current = Some(id.to_string());
        if id == INBOX {
            self.mark_read(now);
        }
        self.nav_at = Some(now);
        self.nav_dir = dir;
        vec![Out { to: None, msg: Msg::Visible { screen: id.to_string() } }]
    }

    pub(crate) fn step(&mut self, d: i32, now: Instant) -> Vec<Out> {
        let list = self.nav_list();
        if list.is_empty() {
            return Vec::new();
        }
        let i = self.current.as_ref().and_then(|c| list.iter().position(|x| x == c)).unwrap_or(0) as i32;
        let n = list.len() as i32;
        let next = list[(i + d).rem_euclid(n) as usize].clone();
        self.show(&next, d.signum(), now)
    }

    // ------------------------------------------------------------ keys

    /// How long a banner stays: the Notifications page's choice, or as its sender asks.
    pub fn toast_ttl(&self, n: &perch_proto::Notify) -> f32 {
        if self.prefs.banner.secs > 0.0 {
            self.prefs.banner.secs
        } else {
            n.ttl_s.unwrap_or(5.0).clamp(1.0, 60.0)
        }
    }

    pub fn key(&mut self, k: Key, now: Instant) -> Vec<Out> {
        self.last_active = now;
        self.auto_pick = false;
        self.resume = None;
        let k = match k {
            Key::Knob(d) if self.prefs.knob_reverse => Key::Knob(-d),
            k => k,
        };
        if self.game.is_some() && self.requests.is_empty() && self.game_key(k, now) {
            return Vec::new();
        }
        if self.look_pick.is_some() {
            return self.look_pick_key(k, now);
        }
        if self.radial.is_some() {
            return self.radial_key(k, now);
        }
        if !self.requests.is_empty() {
            return self.request_key(k, now);
        }
        // standby: the knob flips faces, anything else brings Perch back (and does nothing else)
        if self.standby.is_some() {
            match k {
                Key::Knob(d) => self.standby_turn(d, now),
                _ => self.standby_stop(),
            }
            return Vec::new();
        }
        // a quick note just saved: Back takes it back, anything else just closes the card
        if let Some((_, _, stream, at)) = self.note.clone() {
            if now.saturating_duration_since(at) < NOTE_SHOWN {
                self.note = None;
                if k == Key::Back {
                    self.flash = Some(("Note removed".into(), true, now));
                    return vec![Out { to: None, msg: Msg::Input(perch_proto::Input { screen: NOTE.into(), kind: "undo".into(), widget: stream, value: 0 }) }];
                }
                return Vec::new();
            }
            self.note = None;
        }
        let cur = self.current.clone().unwrap_or_default();
        // a tap on the banner opens that notification
        if let (Key::Tap(_, y), Some((_, at))) = (k, &self.toast) {
            if now.saturating_duration_since(*at).as_secs_f32() > 0.15 && (crate::render::TOAST_Y..crate::render::TOAST_Y + crate::render::toast_h(self)).contains(&y) {
                self.open_toast(now);
                return Vec::new();
            }
        }
        if let Some(out) = self.local_key(&cur, k, now) {
            return out;
        }
        // the mini player along the bottom
        if let Key::Tap(x, y) = k {
            if let Some(out) = crate::mini::tap(self, x, y, now) {
                return out;
            }
        }
        // the badge corner of the header opens the Notification Center
        if let Key::Tap(x, y) = k {
            let bleed = self.screens.get(&cur).map(|s| crate::render::fullbleed(s, &self.theme)).unwrap_or(false);
            if y < crate::render::HEADER_H && x > 360.0 && self.prefs.center && cur != INBOX && !bleed {
                return self.show(INBOX, 1, now);
            }
        }
        let (capture, knob_nav, menu, swipes) = match self.screens.get(&cur) {
            Some(s) => (
                s.knob == "capture",
                s.knob == "nav",
                s.widgets.iter().find(|w| w.kind == "menu").map(|w| w.id.clone()),
                s.swipe == "capture",
            ),
            None => (false, false, None, false),
        };
        // a screen of buttons (a Deck): the knob picks one, a press fires it
        let buttons: Vec<String> = self.screens.get(&cur).map(|s| s.widgets.iter().filter(|w| w.kind == "button").map(|w| w.id.clone()).collect()).unwrap_or_default();
        if !buttons.is_empty() && !knob_nav && menu.is_none() && !capture {
            let shown = self.button_sel.get(&cur).is_some_and(|(_, at)| now.saturating_duration_since(*at) < BUTTON_SEL_SHOWN);
            match k {
                Key::Knob(d) => {
                    let n = buttons.len() as i64;
                    let cur_i = self.button_sel.get(&cur).map(|(i, _)| *i as i64).unwrap_or(-1);
                    let next = if shown { (cur_i + d.signum() as i64).rem_euclid(n) } else { cur_i.max(0).min(n - 1) };
                    self.button_sel.insert(cur.clone(), (next as usize, now));
                    return Vec::new();
                }
                Key::Press if shown => {
                    let i = self.button_sel.get(&cur).map(|(i, _)| *i).unwrap_or(0).min(buttons.len() - 1);
                    self.button_sel.insert(cur.clone(), (i, now));
                    self.pressed = Some((cur.clone(), buttons[i].clone(), now));
                    return vec![input(&cur, "tap", &buttons[i], 0)];
                }
                Key::Tap(x, y) => {
                    let out = self.tap(&cur, x, y);
                    if let Some(Out { msg: Msg::Input(i), .. }) = out.first() {
                        if buttons.contains(&i.widget) {
                            self.pressed = Some((cur.clone(), i.widget.clone(), now));
                        }
                    }
                    return out;
                }
                _ => {}
            }
        }
        match k {
            Key::Knob(d) if menu.is_some() && !knob_nav => {
                // clockwise moves the highlight up, like the quick-menu wheel turning with the knob
                self.menu_move(&cur, menu.as_deref().unwrap_or_default(), -d.signum() as i64, false);
                Vec::new()
            }
            Key::Knob(d) if capture => vec![input(&cur, "knob", "", d)],
            Key::Knob(d) => self.step(d.signum(), now),
            Key::Swipe(d) if self.look_gesture(&cur).is_some() => self.look_swipe(&cur, d, now),
            Key::Swipe(d) if swipes => vec![input(&cur, "swipe", "", -d.signum())],
            Key::Swipe(d) => self.step(-d.signum(), now),
            Key::SwipeV(d) => {
                if let Some(m) = &menu {
                    self.menu_move(&cur, m, -d.signum() as i64, true);
                }
                Vec::new()
            }
            Key::Press => match &menu {
                Some(m) => {
                    let st = self.screens.get(&cur).and_then(|s| s.widgets.iter().find(|w| &w.id == m)).map(|w| self.menu_state(&cur, w));
                    vec![input(&cur, "select", m, st.map_or(0, |s| s.sel) as i32)]
                }
                None => vec![input(&cur, "press", "", 0)],
            },
            Key::Back => {
                let mut out = vec![input(&cur, "back", "", 0)];
                // the screen goes up a level itself (a library album back to the list)
                if self.screens.get(&cur).is_some_and(|s| s.back == "capture") {
                    return out;
                }
                let target = if self.is_hidden(&cur) {
                    self.back_to.take().filter(|t| self.screens.contains_key(t)).or_else(|| self.nav_list().into_iter().next())
                } else {
                    self.nav_list().into_iter().next()
                };
                if let Some(t) = target {
                    out.extend(self.show(&t, -1, now));
                }
                out
            }
            Key::Preset(p) => {
                let target = self.presets.get((p as usize).wrapping_sub(1)).cloned();
                match target.as_deref() {
                    // a button can page like the knob: "prev" to the left, "next" to the right
                    Some("prev") => self.step(-1, now),
                    Some("next") => self.step(1, now),
                    Some(id) if self.screens.contains_key(id) => self.show(id, 1, now),
                    // or do something: the quick menu, a note, talk to an agent, play/pause...
                    Some(a) if crate::buttons::is_action(a) => self.act(a, now),
                    _ => vec![input(&cur, "preset", "", p as i32)],
                }
            }
            Key::Tap(x, y) => self.tap(&cur, x, y),
        }
    }

    /// Move a menu's highlight by `delta` rows (or pages when `page`).
    fn menu_move(&mut self, screen: &str, menu: &str, delta: i64, page: bool) {
        let Some(s) = self.screens.get(screen) else { return };
        let Some((i, r)) = crate::render::layout_ui(self, s).into_iter().find(|(i, _)| s.widgets[*i].id == menu) else { return };
        let w = &s.widgets[i];
        let n = w.items.len();
        if n == 0 {
            return;
        }
        let g = menu_geom(&self.theme, w, r);
        let st = self.menu_state(screen, w);
        let step = if page { delta * g.visible.max(1) as i64 } else { delta };
        let sel = (st.sel as i64 + step).clamp(0, n as i64 - 1) as usize;
        let top = if page {
            (st.top as i64 + step).clamp(0, n.saturating_sub(g.visible) as i64) as usize
        } else {
            st.top
        };
        let top = menu_top(sel, top, g.visible, n);
        // paging moves the view; keep the highlight inside it
        let sel = sel.clamp(top, (top + g.visible).min(n) - 1);
        self.menus.insert((screen.to_string(), menu.to_string()), Menu { sel, top });
    }

    pub(crate) fn tap(&mut self, cur: &str, x: f32, y: f32) -> Vec<Out> {
        let inside = |r: &[f32; 4]| x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3];
        let Some(s) = self.screens.get(cur) else { return Vec::new() };
        let Some((i, r)) = crate::render::layout_ui(self, s).into_iter().find(|(_, r)| inside(r)) else { return Vec::new() };
        let w = s.widgets[i].clone();
        match w.kind.as_str() {
            "menu" => {
                let g = menu_geom(&self.theme, &w, r);
                if let Some(t) = g.tabs.iter().position(|z| inside(z)) {
                    return vec![input(cur, "tab", &w.id, t as i32)];
                }
                let st = self.menu_state(cur, &w);
                let n = w.items.len();
                let top = menu_top(st.sel.min(n.saturating_sub(1)), st.top, g.visible, n);
                if y < g.list[1] {
                    return Vec::new();
                }
                let row = top + ((y - g.list[1]) / g.row_h) as usize;
                if row >= n || row >= top + g.visible {
                    return Vec::new();
                }
                self.menus.insert((cur.to_string(), w.id.clone()), Menu { sel: row, top });
                vec![input(cur, "select", &w.id, row as i32)]
            }
            "nowplaying" => {
                let zones = match (w.style == "retro", crate::skin::active(self)) {
                    _ if crate::looks::is(&w.style) => crate::looks::zones(&w),
                    (true, true) => crate::skin::zones(self, &w, r),
                    (true, false) => crate::retro::zones(&w, r),
                    _ => np_zones(&w, r, &self.theme),
                };
                match zones.iter().find(|(_, z)| inside(z)) {
                    Some((name, z)) => {
                        // Style opens the picker of the looks you switched on
                        if *name == "style" && w.looks.len() > 1 {
                            self.look_pick = Some(crate::pick::LookPick::new(cur, &w.id, w.looks.clone(), &w.style, Instant::now()));
                            return Vec::new();
                        }
                        if w.style == "jukebox" && matches!(*name, "prev" | "next") {
                            crate::looks::shift(if *name == "next" { 1 } else { -1 }, Instant::now());
                        }
                        let v = if matches!(*name, "seek" | "vol") { (((x - z[0]) / z[2]).clamp(0.0, 1.0) * 1000.0) as i32 } else { 0 };
                        vec![input(cur, "tap", &format!("{}#{}", w.id, name), v)]
                    }
                    None => vec![input(cur, "tap", &w.id, 0)],
                }
            }
            "bot" if crate::agent::applies(&self.theme, r) => match crate::agent::zones(&self.theme, &w, crate::agent::listening(self)).iter().find(|(_, z)| inside(z)) {
                // TALK starts the mic on the device itself, as the finger comes down
                Some(("talk", _)) => Vec::new(),
                Some((name, _)) => vec![input(cur, "tap", &format!("{}#{}", w.id, name), 0)],
                None => Vec::new(),
            },
            _ => vec![input(cur, "tap", &w.id, 0)],
        }
    }

    /// While a popup is open it owns the controls:
    /// knob = scroll the text, then step through the options; press = choose / send reply;
    /// presets 1 dismiss, 2 open, 3 later, 4 next; Back dismisses (hold it to answer by voice).
    fn request_key(&mut self, k: Key, now: Instant) -> Vec<Out> {
        let n = self.request_options().len().max(1);
        let rmax = self.rmax.get();
        match k {
            Key::Knob(d) if self.reply.is_some() => {
                let _ = d;
                Vec::new()
            }
            Key::Knob(d) if d > 0 => {
                if !self.sel_on && self.rscroll < rmax - 0.5 {
                    self.rscroll = (self.rscroll + LINE).min(rmax);
                } else if !self.sel_on {
                    self.sel_on = true;
                    self.sel = 0;
                } else {
                    self.sel = (self.sel + 1).min(n - 1);
                }
                Vec::new()
            }
            Key::Knob(_) => {
                if self.sel_on && self.sel > 0 {
                    self.sel -= 1;
                } else if self.sel_on {
                    self.sel_on = false;
                } else {
                    self.rscroll = (self.rscroll - LINE).max(0.0);
                }
                Vec::new()
            }
            Key::Press if self.reply.is_some() => self.send_reply(now),
            Key::Press if self.sel_on => self.decide(self.sel, "knob", now),
            Key::Press => {
                // first press shows where the knob goes next instead of choosing blindly
                if self.rscroll >= rmax - 0.5 {
                    self.sel_on = true;
                } else {
                    self.rscroll = (self.rscroll + LINE * 3.0).min(rmax);
                }
                Vec::new()
            }
            Key::Back | Key::Preset(1) if self.reply.is_some() => {
                self.reply = None;
                Vec::new()
            }
            Key::Back | Key::Preset(1) => self.close_popup("dismiss", "", now),
            Key::Preset(2) => self.close_popup("open", "", now),
            Key::Preset(3) if self.requests.front().is_some_and(|p| p.origin == LOCAL) => Vec::new(),
            Key::Preset(3) => {
                if let Some(p) = self.requests.pop_front() {
                    self.snoozed.push((p, now + Duration::from_secs(SNOOZE_SECS)));
                    self.flash = Some(("Later".into(), false, now));
                }
                self.reset_popup();
                Vec::new()
            }
            Key::Preset(4) => {
                if self.requests.len() > 1 {
                    if let Some(p) = self.requests.pop_front() {
                        self.requests.push_back(p);
                    }
                    self.reset_popup();
                }
                Vec::new()
            }
            Key::Tap(x, y) => {
                if self.reply.is_some() {
                    return self.send_reply(now);
                }
                match crate::render::answer_zones(&self.theme, n).iter().position(|r| x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3]) {
                    Some(i) => self.decide(i, "touch", now),
                    None => {
                        // tapping the header chips works like the top buttons
                        // (Second Impact's question has no chips up there)
                        if y < crate::render::HEADER_H && self.theme.mode != "overhaul" {
                            let i = crate::render::preset_chips().iter().position(|r| x >= r[0] && x <= r[0] + r[2]);
                            if let Some(i) = i {
                                return self.request_key(Key::Preset(i as u8 + 1), now);
                            }
                        }
                        Vec::new()
                    }
                }
            }
            Key::SwipeV(d) => {
                self.rscroll = (self.rscroll - d as f32 * LINE * 4.0).clamp(0.0, rmax);
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    pub fn decide(&mut self, idx: usize, via: &str, now: Instant) -> Vec<Out> {
        let Some(p) = self.requests.pop_front() else { return Vec::new() };
        let opts = p.req.options_or_default();
        let idx = idx.min(opts.len() - 1);
        let choice = opts[idx].clone();
        if p.origin == LOCAL {
            self.reset_popup();
            return self.local_decision(p, &choice, via, now);
        }
        self.flash = Some((choice.clone(), is_negative(&choice), now));
        self.reset_popup();
        vec![Out { to: Some(p.origin), msg: Msg::Decision(Decision { id: p.req.id, choice, index: idx, via: via.into(), text: String::new() }) }]
    }

    /// Close the front popup without choosing: "dismiss" (answer at the computer) or "open"
    /// (bring the asking app forward). The requester hears about it either way.
    fn close_popup(&mut self, via: &str, text: &str, now: Instant) -> Vec<Out> {
        let Some(p) = self.requests.pop_front() else { return Vec::new() };
        if p.origin == LOCAL {
            self.reset_popup();
            return self.local_decision(p, "", via, now);
        }
        self.flash = Some((if via == "open" { "Opening".into() } else { "Dismissed".into() }, false, now));
        self.reset_popup();
        vec![Out { to: Some(p.origin), msg: Msg::Decision(Decision { id: p.req.id, choice: String::new(), index: 0, via: via.into(), text: text.into() }) }]
    }

    fn send_reply(&mut self, now: Instant) -> Vec<Out> {
        let Some((text, _)) = self.reply.take() else { return Vec::new() };
        let Some(p) = self.requests.pop_front() else { return Vec::new() };
        self.flash = Some(("Sent".into(), false, now));
        self.reset_popup();
        vec![Out { to: Some(p.origin), msg: Msg::Decision(Decision { id: p.req.id, choice: String::new(), index: 0, via: "voice".into(), text }) }]
    }

    pub fn is_negative(label: &str) -> bool {
        is_negative(label)
    }
}
