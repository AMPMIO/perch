//! The UI model: a pure state machine. Protocol messages and keys go in; outbound messages
//! come out. No I/O, no clocks of its own (callers pass `now`), so the device and the
//! simulator behave identically.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use perch_proto::{Decision, Input, Msg, Notify, Request, Screen};

use crate::images::Images;
use crate::render::{layout, request_buttons, transport_zones};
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
    arrival: Vec<String>,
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
    pub started: Instant,
    pub want_screenshot: bool,
    seq: u64,
}

impl Default for Ui {
    fn default() -> Self {
        Self::new()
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
            started: Instant::now(),
            want_screenshot: false,
            seq: 0,
        }
    }

    // ------------------------------------------------------------ queries

    /// Screens in navigation order: explicit order first, then arrival order,
    /// device-local screens (`device/...`) last.
    pub fn nav_list(&self) -> Vec<String> {
        let mut out: Vec<String> = self.order.iter().filter(|id| self.screens.contains_key(*id)).cloned().collect();
        for id in &self.arrival {
            if !out.contains(id) && !id.starts_with("device/") {
                out.push(id.clone());
            }
        }
        for id in &self.arrival {
            if !out.contains(id) {
                out.push(id.clone());
            }
        }
        out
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
        if !self.requests.is_empty() || self.toast.is_some() || self.touch.is_some() {
            return Anim::Active;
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
            Msg::Theme(t) => self.theme.apply(&t),
            Msg::ScreenSet(s) => {
                let id = s.id.clone();
                let ids: Vec<String> = s.widgets.iter().filter(|w| w.value.is_some() || w.level.is_some()).map(|w| w.id.clone()).collect();
                if !self.arrival.contains(&id) {
                    self.arrival.push(id.clone());
                }
                self.screens.insert(id.clone(), s);
                for wid in ids {
                    self.retween(&id, &wid, now);
                }
                // First real screen wins over the device's own status page.
                let on_device_page = self.current.as_deref().map_or(true, |c| c.starts_with("device/"));
                if self.current.is_none()
                    || !self.screens.contains_key(self.current.as_ref().unwrap())
                    || (on_device_page && !id.starts_with("device/"))
                {
                    self.current = Some(id.clone());
                    out.push(Out { to: None, msg: Msg::Visible { screen: id } });
                }
            }
            Msg::ScreenPatch(p) => {
                let id = p.screen.clone();
                let touched = match self.screens.get_mut(&id) {
                    Some(s) => s.apply(&p),
                    None => Vec::new(),
                };
                for wid in touched {
                    self.retween(&id, &wid, now);
                }
            }
            Msg::ScreenRemove { id } => {
                self.screens.remove(&id);
                self.arrival.retain(|x| x != &id);
                self.tweens.retain(|(s, _), _| s != &id);
                if self.current.as_deref() == Some(id.as_str()) {
                    self.current = self.nav_list().into_iter().next();
                }
            }
            Msg::ScreenOrder(o) => {
                self.order = o.order;
                self.presets = o.presets;
            }
            Msg::ScreenShow { id } => out.extend(self.show(&id, 1, now)),
            Msg::ImagePut(ip) => {
                if !ip.png.is_empty() {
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
                if self.requests.is_empty() {
                    self.sel = 0;
                }
                self.requests.push_back(Pending { req: r, origin, at: now });
            }
            Msg::Cancel { id } => {
                let was_front = self.requests.front().is_some_and(|p| p.req.id == id);
                self.requests.retain(|p| p.req.id != id);
                if was_front {
                    self.sel = 0;
                }
            }
            Msg::Notify(n) => self.toast = Some((n, now)),
            Msg::Ping {} => out.push(Out { to: Some(origin), msg: Msg::Pong { pending: self.requests.len() } }),
            Msg::Screenshot {} => self.want_screenshot = true,
            _ => {}
        }
        out
    }

    /// Forget all hub-provided state, keeping the device's own `device/...` screens.
    pub fn reset_remote(&mut self) {
        self.screens.retain(|id, _| id.starts_with("device/"));
        self.arrival.retain(|id| id.starts_with("device/"));
        self.tweens.retain(|(s, _), _| s.starts_with("device/"));
        self.requests.clear();
        self.sel = 0;
        self.order.clear();
        self.presets.clear();
        if !self.current.as_deref().is_some_and(|c| c.starts_with("device/")) {
            self.current = None;
        }
    }

    /// A peer went away: its unanswered requests disappear.
    pub fn peer_closed(&mut self, origin: u64) {
        let was_front = self.requests.front().is_some_and(|p| p.origin == origin);
        self.requests.retain(|p| p.origin != origin);
        if was_front {
            self.sel = 0;
        }
    }

    /// Expire toasts etc. Call once per loop.
    pub fn tick(&mut self, now: Instant) {
        if let Some((n, at)) = &self.toast {
            let ttl = n.ttl_s.unwrap_or(5.0).clamp(1.0, 60.0);
            if now.saturating_duration_since(*at) > Duration::from_secs_f32(ttl) {
                self.toast = None;
            }
        }
    }

    // ------------------------------------------------------------ navigation

    pub fn show(&mut self, id: &str, dir: i32, now: Instant) -> Vec<Out> {
        if !self.screens.contains_key(id) || self.current.as_deref() == Some(id) {
            return Vec::new();
        }
        self.current = Some(id.to_string());
        self.nav_at = Some(now);
        self.nav_dir = dir;
        vec![Out { to: None, msg: Msg::Visible { screen: id.to_string() } }]
    }

    fn step(&mut self, d: i32, now: Instant) -> Vec<Out> {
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

    pub fn key(&mut self, k: Key, now: Instant) -> Vec<Out> {
        if !self.requests.is_empty() {
            return self.request_key(k, now);
        }
        let cur = self.current.clone().unwrap_or_default();
        let capture = self.screens.get(&cur).is_some_and(|s| s.knob == "capture");
        match k {
            Key::Knob(d) if capture => vec![input(&cur, "knob", "", d)],
            Key::Knob(d) => self.step(d.signum(), now),
            Key::Swipe(d) => self.step(-d.signum(), now),
            Key::Press => vec![input(&cur, "press", "", 0)],
            Key::Back => {
                let mut out = vec![input(&cur, "back", "", 0)];
                if let Some(home) = self.nav_list().into_iter().next() {
                    out.extend(self.show(&home, -1, now));
                }
                out
            }
            Key::Preset(p) => {
                let target = self.presets.get((p as usize).wrapping_sub(1)).cloned();
                match target {
                    Some(id) if self.screens.contains_key(&id) => self.show(&id, 1, now),
                    _ => vec![input(&cur, "preset", "", p as i32)],
                }
            }
            Key::Tap(x, y) => {
                let inside = |r: &[f32; 4]| x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3];
                let hit = self.screens.get(&cur).and_then(|s| {
                    layout(s).into_iter().find(|(_, r)| inside(r)).map(|(i, r)| {
                        let w = &s.widgets[i];
                        // media cards expose transport zones as "<id>#prev|toggle|next"
                        let zones = if w.style == "retro" { crate::render::retro_zones(r) } else { transport_zones(r) };
                        match (w.kind.as_str(), zones.iter().position(|z| inside(z))) {
                            ("nowplaying", Some(z)) => format!("{}#{}", w.id, ["prev", "toggle", "next"][z]),
                            _ => w.id.clone(),
                        }
                    })
                });
                match hit {
                    Some(wid) => vec![input(&cur, "tap", &wid, 0)],
                    None => Vec::new(),
                }
            }
        }
    }

    fn request_key(&mut self, k: Key, now: Instant) -> Vec<Out> {
        let n = self.request_options().len().max(1);
        match k {
            Key::Knob(d) => {
                self.sel = (self.sel as i32 + d.signum()).rem_euclid(n as i32) as usize;
                Vec::new()
            }
            Key::Press => self.decide(self.sel, "knob", now),
            Key::Back => {
                let i = self.request_options().iter().position(|o| is_negative(o)).unwrap_or(n - 1);
                self.decide(i, "back", now)
            }
            Key::Preset(p) if (1..=n as u8).contains(&p) => self.decide(p as usize - 1, &format!("button {p}"), now),
            Key::Tap(x, y) => {
                match request_buttons(n).iter().position(|r| x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3]) {
                    Some(i) => self.decide(i, "touch", now),
                    None => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }

    pub fn decide(&mut self, idx: usize, via: &str, now: Instant) -> Vec<Out> {
        let Some(p) = self.requests.pop_front() else { return Vec::new() };
        let opts = p.req.options_or_default();
        let idx = idx.min(opts.len() - 1);
        let choice = opts[idx].clone();
        self.flash = Some((choice.clone(), is_negative(&choice), now));
        self.sel = 0;
        vec![Out {
            to: Some(p.origin),
            msg: Msg::Decision(Decision { id: p.req.id, choice, index: idx, via: via.into() }),
        }]
    }

    pub fn is_negative(label: &str) -> bool {
        is_negative(label)
    }
}
