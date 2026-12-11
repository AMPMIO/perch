//! The UI model: a pure state machine. Protocol messages and keys go in; outbound messages
//! come out. No I/O, no clocks of its own (callers pass `now`), so the device and the
//! simulator behave identically.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use perch_proto::{Decision, Input, Msg, Notify, Request, Screen};

use crate::images::Images;
use crate::render::{layout, menu_geom, menu_top, np_zones, request_buttons};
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
    Listening { at: Instant, level: f32 },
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
    pub menus: HashMap<(String, String), Menu>,
    /// Where Back goes from a hidden screen.
    pub back_to: Option<String>,
    pub voice: Option<VoiceUi>,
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
            menus: HashMap::new(),
            back_to: None,
            voice: None,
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
        match &self.voice {
            Some(VoiceUi::Listening { .. }) | Some(VoiceUi::Thinking { .. }) => return Anim::Active,
            Some(VoiceUi::Heard { at, .. }) if recent(at, 3.6) => return Anim::Active,
            _ => {}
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
                // First real screen wins over the device's own status page.
                let on_device_page = self.current.as_deref().map_or(true, |c| c.starts_with("device/"));
                if !hidden
                    && (self.current.is_none()
                        || !self.screens.contains_key(self.current.as_ref().unwrap())
                        || (on_device_page && !id.starts_with("device/")))
                {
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
            }
            Msg::ScreenRemove { id } => {
                self.screens.remove(&id);
                self.arrival.retain(|x| x != &id);
                self.tweens.retain(|(s, _), _| s != &id);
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
            Msg::Notify(n) => {
                // a module's answer to something said replaces the transcript bubble
                if matches!(self.voice, Some(VoiceUi::Heard { .. })) {
                    self.voice = None;
                }
                self.toast = Some((n, now));
            }
            Msg::Voice(v) => {
                let error = !v.error.is_empty();
                let text = if error { v.error } else { v.text };
                self.voice = if text.is_empty() { None } else { Some(VoiceUi::Heard { text, error, at: now }) };
            }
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
        self.menus.retain(|(s, _), _| s.starts_with("device/"));
        self.back_to = None;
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
        let expired = match &self.voice {
            Some(VoiceUi::Heard { at, .. }) => now.saturating_duration_since(*at) > Duration::from_secs_f32(3.6),
            Some(VoiceUi::Thinking { at }) => now.saturating_duration_since(*at) > Duration::from_secs(25),
            _ => false,
        };
        if expired {
            self.voice = None;
        }
    }

    // ------------------------------------------------------------ navigation

    pub fn show(&mut self, id: &str, dir: i32, now: Instant) -> Vec<Out> {
        if !self.screens.contains_key(id) || self.current.as_deref() == Some(id) {
            return Vec::new();
        }
        if self.is_hidden(id) && !self.current.as_deref().is_some_and(|c| self.is_hidden(c)) {
            self.back_to = self.current.clone();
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
        let (capture, knob_nav, menu) = match self.screens.get(&cur) {
            Some(s) => (
                s.knob == "capture",
                s.knob == "nav",
                s.widgets.iter().find(|w| w.kind == "menu").map(|w| w.id.clone()),
            ),
            None => (false, false, None),
        };
        match k {
            Key::Knob(d) if menu.is_some() && !knob_nav => {
                self.menu_move(&cur, menu.as_deref().unwrap_or_default(), d.signum() as i64, false);
                Vec::new()
            }
            Key::Knob(d) if capture => vec![input(&cur, "knob", "", d)],
            Key::Knob(d) => self.step(d.signum(), now),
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
                match target {
                    Some(id) if self.screens.contains_key(&id) => self.show(&id, 1, now),
                    _ => vec![input(&cur, "preset", "", p as i32)],
                }
            }
            Key::Tap(x, y) => self.tap(&cur, x, y),
        }
    }

    /// Move a menu's highlight by `delta` rows (or pages when `page`).
    fn menu_move(&mut self, screen: &str, menu: &str, delta: i64, page: bool) {
        let Some(s) = self.screens.get(screen) else { return };
        let Some((i, r)) = layout(s, &self.theme).into_iter().find(|(i, _)| s.widgets[*i].id == menu) else { return };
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

    fn tap(&mut self, cur: &str, x: f32, y: f32) -> Vec<Out> {
        let inside = |r: &[f32; 4]| x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3];
        let Some(s) = self.screens.get(cur) else { return Vec::new() };
        let Some((i, r)) = layout(s, &self.theme).into_iter().find(|(_, r)| inside(r)) else { return Vec::new() };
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
                    (true, true) => crate::skin::zones(self, &w, r),
                    (true, false) => crate::retro::zones(&w, r),
                    _ => np_zones(&w, r),
                };
                match zones.iter().find(|(_, z)| inside(z)) {
                    Some((name, z)) => {
                        let v = if matches!(*name, "seek" | "vol") { (((x - z[0]) / z[2]).clamp(0.0, 1.0) * 1000.0) as i32 } else { 0 };
                        vec![input(cur, "tap", &format!("{}#{}", w.id, name), v)]
                    }
                    None => vec![input(cur, "tap", &w.id, 0)],
                }
            }
            _ => vec![input(cur, "tap", &w.id, 0)],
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
