//! The device's own screens: the Notification Center (`device/inbox`) and Settings
//! (`device/settings`). Both are ordinary `menu` screens whose rows the device writes itself,
//! so they render, scroll and take taps like any other menu.

use std::time::{Duration, Instant};

use perch_proto::{Decision, Item, Msg, Notify, Request, Screen, Settings, Widget};

use crate::state::{Key, Note, Out, Pending, Prefs, Ui, VoiceUi, INBOX, LOCAL, SETTINGS};

const INBOX_MAX: usize = 50;
/// Idle steps the Settings rows cycle through (minutes, 0 = never).
pub const DIM_STEPS: [u32; 5] = [0, 1, 5, 15, 30];
pub const OFF_STEPS: [u32; 5] = [0, 15, 30, 60, 120];

#[derive(Clone, Copy)]
enum Entry {
    Held(usize),
    Snoozed(usize),
    Note(usize),
    ClearAll,
}

fn ago(secs: u64) -> String {
    match secs {
        0..=59 => "now".into(),
        60..=3599 => format!("{}m", secs / 60),
        3600..=86_399 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86_400),
    }
}

fn mins(m: u32) -> String {
    match m {
        0 => "Never".into(),
        1..=59 => format!("{m} min"),
        _ => format!("{} h", m / 60),
    }
}

fn on_off(b: bool) -> String {
    if b { "On".into() } else { "Off".into() }
}

fn next_step(steps: &[u32], cur: u32) -> u32 {
    let i = steps.iter().position(|s| *s == cur).map_or(0, |i| i + 1);
    steps[i % steps.len()]
}

fn row(label: &str, sub: &str, value: String, tone: &str) -> Item {
    Item { label: label.into(), sub: sub.into(), value, tone: tone.into() }
}

/// Tell the hub a notification was cleared (`*` = all), so it isn't replayed later.
fn cleared(id: &str) -> Out {
    Out { to: None, msg: Msg::Decision(Decision { id: format!("note:{id}"), via: "clear".into(), ..Default::default() }) }
}

fn menu_screen(id: &str, title: &str, empty: &str) -> Screen {
    Screen {
        id: id.into(),
        title: title.into(),
        cols: 1,
        rows: 1,
        knob: String::new(),
        hidden: false,
        swipe: String::new(),
        voice: false,
        back: String::new(),
        widgets: vec![Widget { id: "m".into(), kind: "menu".into(), text: empty.into(), ..Default::default() }],
    }
}

impl Ui {
    /// Add the Notification Center and Settings screens. Call once at startup, after the
    /// device's own status screen.
    pub fn install_local(&mut self, now: Instant) {
        let inbox = menu_screen(INBOX, "Notifications", "All clear. Notifications, and questions you put off, wait here.");
        let settings = menu_screen(SETTINGS, "Settings", "");
        for s in [inbox, settings] {
            let _ = self.apply(Msg::ScreenSet(s), 0, now);
        }
        self.refresh_inbox(now);
        self.refresh_settings();
    }

    /// Unread notifications and questions waiting (put off, or held by do-not-disturb).
    pub fn badge(&self) -> (usize, usize) {
        let waiting = self.held.len() + self.snoozed.len();
        let unread = self.inbox.iter().filter(|n| !n.read).count();
        (waiting, unread)
    }

    fn local_sel(&self, screen: &str) -> usize {
        self.menus.get(&(screen.to_string(), "m".to_string())).map_or(0, |m| m.sel)
    }

    fn set_items(&mut self, screen: &str, items: Vec<Item>) {
        let n = items.len();
        if let Some(w) = self.screens.get_mut(screen).and_then(|s| s.widgets.first_mut()) {
            w.items = items;
        }
        if let Some(m) = self.menus.get_mut(&(screen.to_string(), "m".to_string())) {
            m.sel = m.sel.min(n.saturating_sub(1));
            m.top = m.top.min(m.sel);
        }
    }

    // ------------------------------------------------------------ notification center

    /// When a notification stamped `epoch` (unix seconds) happened, on our monotonic clock.
    fn instant_of(&self, epoch: f64, now: Instant) -> Instant {
        let Some((e0, at0, _)) = self.clock else { return now };
        if epoch <= 0.0 {
            return now;
        }
        let now_e = e0 + now.saturating_duration_since(at0).as_secs_f64();
        let back = (now_e - epoch).max(0.0);
        now.checked_sub(Duration::from_secs_f64(back)).unwrap_or(self.started)
    }

    /// A `notify` arrived: banner (unless quiet or do-not-disturb) and keep it (unless transient).
    pub(crate) fn add_note(&mut self, mut n: Notify, now: Instant) {
        if !n.quiet && matches!(self.voice, Some(VoiceUi::Heard { .. })) {
            // a module's answer to something said replaces the transcript bubble
            self.voice = None;
        }
        if !n.transient {
            if n.id.is_empty() {
                self.note_seq += 1;
                n.id = format!("d{}", self.note_seq);
            }
            if self.inbox.iter().any(|x| x.id == n.id) {
                return; // a replay of one we already have
            }
            let at = self.instant_of(n.at, now);
            let read = n.quiet || self.current.as_deref() == Some(INBOX);
            self.inbox.push_front(Note { id: n.id.clone(), n: n.clone(), at, read });
            self.inbox.truncate(INBOX_MAX);
        }
        let important = matches!(n.tone.as_str(), "warn" | "err");
        if !n.quiet && !self.prefs.dnd && (important || !self.prefs.important_only) {
            self.toast = Some((n, now));
            self.last_active = now;
        }
        self.refresh_inbox(now);
    }

    fn inbox_entries(&self) -> Vec<Entry> {
        let mut e: Vec<Entry> = (0..self.held.len()).map(Entry::Held).collect();
        e.extend((0..self.snoozed.len()).map(Entry::Snoozed));
        e.extend((0..self.inbox.len()).map(Entry::Note));
        if !self.inbox.is_empty() {
            e.push(Entry::ClearAll);
        }
        e
    }

    /// Rewrite the Notification Center's rows (ages, badges, new arrivals).
    pub fn refresh_inbox(&mut self, now: Instant) {
        self.inbox_at = now;
        let age = |t: &Instant| ago(now.saturating_duration_since(*t).as_secs());
        let src = |s: &str| if s.is_empty() { "Agent".to_string() } else { s.to_string() };
        let items: Vec<Item> = self
            .inbox_entries()
            .into_iter()
            .map(|e| match e {
                Entry::Held(i) => {
                    let p = &self.held[i];
                    row(&p.req.title, &format!("{} · waiting for you", src(&p.req.source)), age(&p.at), "accent")
                }
                Entry::Snoozed(i) => {
                    let (p, back) = &self.snoozed[i];
                    let m = back.saturating_duration_since(now).as_secs().div_ceil(60);
                    row(&p.req.title, &format!("{} · back in {m} min", src(&p.req.source)), age(&p.at), "accent")
                }
                Entry::Note(i) => {
                    let note = &self.inbox[i];
                    let sub = [note.n.source.as_str(), note.n.detail.as_str()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
                    let tone = if note.read { "" } else if note.n.tone.is_empty() { "accent" } else { note.n.tone.as_str() };
                    row(&note.n.title, &sub, age(&note.at), tone)
                }
                Entry::ClearAll => row("Clear all", "", String::new(), ""),
            })
            .collect();
        let center = self.prefs.center;
        if let Some(s) = self.screens.get_mut(INBOX) {
            s.hidden = !center;
        }
        self.set_items(INBOX, items);
        if !center && self.current.as_deref() == Some(INBOX) {
            self.current = self.nav_list().into_iter().next();
        }
    }

    pub(crate) fn mark_read(&mut self, now: Instant) {
        if self.inbox.iter().any(|n| !n.read) {
            self.inbox.iter_mut().for_each(|n| n.read = true);
            self.refresh_inbox(now);
        }
    }

    fn inbox_select(&mut self, row: usize, now: Instant) -> Vec<Out> {
        let Some(e) = self.inbox_entries().get(row).copied() else { return Vec::new() };
        match e {
            Entry::Held(i) => {
                let p = self.held.remove(i);
                self.reopen(p, now);
            }
            Entry::Snoozed(i) => {
                let (p, _) = self.snoozed.remove(i);
                self.reopen(p, now);
            }
            Entry::Note(i) => self.open_note(i, now),
            Entry::ClearAll => {
                self.inbox.clear();
                self.flash = Some(("Cleared".into(), false, now));
                self.refresh_inbox(now);
                return vec![cleared("*")];
            }
        }
        Vec::new()
    }

    /// A tap on the banner: the notification in full, with Open / Clear / Keep.
    pub(crate) fn open_toast(&mut self, now: Instant) {
        let Some((n, _)) = self.toast.take() else { return };
        match self.inbox.iter().position(|x| x.id == n.id) {
            Some(i) => self.open_note(i, now),
            // a transient one: not kept, but still worth reading in full
            None => {
                self.inbox.push_front(Note { id: n.id.clone(), n, at: now, read: true });
                self.open_note(0, now);
                self.inbox.pop_front();
            }
        }
    }

    /// Show inbox entry `i` as a popup.
    fn open_note(&mut self, i: usize, now: Instant) {
        {
            {
                let note = self.inbox[i].clone();
                self.inbox[i].read = true;
                let n = &note.n;
                let mut options: Vec<String> = Vec::new();
                if !n.open.is_empty() {
                    options.push("Open".into());
                }
                options.extend(["Clear".to_string(), "Keep".to_string()]);
                let detail = if n.detail.is_empty() { format!("{} ago", ago(now.saturating_duration_since(note.at).as_secs())) } else { n.detail.clone() };
                let req = Request {
                    id: format!("note:{}", note.id),
                    source: if n.source.is_empty() { "Notification".into() } else { n.source.clone() },
                    title: n.title.clone(),
                    detail,
                    options,
                    tone: n.tone.clone(),
                    open: n.open.clone(),
                    no_voice: true,
                };
                self.reset_popup();
                self.requests.push_front(Pending { req, origin: LOCAL, at: now });
                self.refresh_inbox(now);
            }
        }
    }

    /// Bring a waiting question back up as a popup.
    fn reopen(&mut self, p: Pending, now: Instant) {
        self.reset_popup();
        self.requests.push_front(Pending { at: now, ..p });
        self.refresh_inbox(now);
    }

    /// A popup the device opened itself (a notification) was answered.
    pub(crate) fn local_decision(&mut self, p: Pending, choice: &str, via: &str, now: Instant) -> Vec<Out> {
        let id = p.req.id.strip_prefix("note:").unwrap_or_default().to_string();
        if via == "open" || choice == "Open" {
            self.flash = Some(("Opening".into(), false, now));
            // the hub looks the notification up and opens its target on the computer
            return vec![Out { to: None, msg: Msg::Decision(Decision { id: p.req.id, via: "open".into(), ..Default::default() }) }];
        }
        if choice == "Clear" {
            self.inbox.retain(|n| n.id != id);
            self.flash = Some(("Cleared".into(), false, now));
            self.refresh_inbox(now);
            return vec![cleared(&id)];
        }
        Vec::new()
    }

    // ------------------------------------------------------------ settings

    /// Change preferences (from the Settings screen, the hub or the saved file).
    pub fn set_prefs(&mut self, s: &Settings, now: Instant) {
        let before = self.prefs.clone();
        if self.prefs.merge(s) {
            self.prefs_changed(&before, now);
        }
    }

    pub(crate) fn prefs_changed(&mut self, before: &Prefs, now: Instant) {
        self.prefs_dirty = true;
        // questions held back by do-not-disturb come up once it's off (or there's no center)
        if (before.dnd && !self.prefs.dnd) || (before.center && !self.prefs.center) {
            for p in std::mem::take(&mut self.held) {
                if self.requests.is_empty() {
                    self.reset_popup();
                }
                self.requests.push_back(Pending { at: now, ..p });
            }
        }
        if self.prefs.auto_brightness {
            self.editing = false;
        }
        self.refresh_inbox(now);
        self.refresh_settings();
    }

    fn level_name(&self) -> String {
        match self.notify_level() {
            0 => "All".into(),
            1 => "Important".into(),
            2 => self.dnd_until.and_then(|t| self.clock_hm(t)).map(|t| format!("Quiet to {t}")).unwrap_or_else(|| "Quiet".into()),
            _ => "Off".into(),
        }
    }

    pub fn refresh_settings(&mut self) {
        let p = self.prefs.clone();
        let bright = if p.auto_brightness {
            "Auto".to_string()
        } else if self.editing {
            format!("‹ {}% ›", p.brightness)
        } else {
            format!("{}%", p.brightness)
        };
        let bsub = if self.editing {
            "Turn the knob, press when done"
        } else if p.auto_brightness {
            "Set by the light sensor · press to set it yourself"
        } else {
            "Press, then turn the knob"
        };
        let about = if self.about.is_empty() { "Perch".to_string() } else { self.about.clone() };
        let items = vec![
            row("Brightness", bsub, bright, if self.editing { "accent" } else { "" }),
            row("Automatic brightness", "Uses the Car Thing's light sensor", on_off(p.auto_brightness), ""),
            row("Warm filter", "Less blue and softer contrast, for late hours", on_off(p.warm), if p.warm { "accent" } else { "" }),
            row("Dim when idle", "Drops to 10% until you touch it", mins(p.dim_after_min), ""),
            row("Screen off when idle", "Any button or touch wakes it", mins(p.off_after_min), ""),
            row("Standby when idle", "Clocks, weather, photos · knob flips, anything else wakes", mins(p.standby_after_min), ""),
            row("Notifications", "All · Important only (questions, warnings, errors) · Do not disturb", self.level_name(), if p.dnd { "accent" } else { "" }),
            row("Notification Center", "The Notifications screen and the badge up top", on_off(p.center), ""),
            row("Knob direction", "Which way scrolls forward", if p.knob_reverse { "Reversed".into() } else { "Normal".into() }, ""),
            row("Mini player", "The track and its keys along the bottom of other screens", on_off(p.mini), ""),
            row("About", &about, format!("v{}", env!("CARGO_PKG_VERSION")), ""),
            row("Restart Perch", "Restarts the screen app on the Car Thing", String::new(), ""),
        ];
        self.set_items(SETTINGS, items);
    }

    fn settings_select(&mut self, row: usize, now: Instant) -> Vec<Out> {
        let before = self.prefs.clone();
        let p = &mut self.prefs;
        match row {
            0 => {
                if p.auto_brightness {
                    p.auto_brightness = false;
                    self.editing = true;
                } else {
                    self.editing = !self.editing;
                }
            }
            1 => p.auto_brightness = !p.auto_brightness,
            2 => p.warm = !p.warm,
            3 => p.dim_after_min = next_step(&DIM_STEPS, p.dim_after_min),
            4 => p.off_after_min = next_step(&OFF_STEPS, p.off_after_min),
            5 => p.standby_after_min = next_step(&[0, 2, 5, 10, 15, 30], p.standby_after_min),
            6 => {
                // All -> Important only -> Do not disturb -> All
                let next = match self.notify_level() {
                    0 => 1,
                    1 => 3,
                    _ => 0,
                };
                self.set_notify_level(next, now);
                return Vec::new();
            }
            7 => p.center = !p.center,
            8 => p.knob_reverse = !p.knob_reverse,
            9 => p.mini = !p.mini,
            10 => {
                // seven presses on About, quickly
                let (n, at) = self.about_taps;
                let n = if now.saturating_duration_since(at).as_secs_f32() < 2.0 { n + 1 } else { 1 };
                self.about_taps = (n, now);
                if n >= 7 {
                    self.about_taps = (0, now);
                    self.game_open(now);
                }
                return Vec::new();
            }
            11 => {
                self.want_restart = true;
                self.flash = Some(("Restarting".into(), false, now));
                return Vec::new();
            }
            _ => {}
        }
        if self.prefs != before {
            self.prefs_changed(&before, now);
        } else {
            self.refresh_settings();
        }
        Vec::new()
    }

    // ------------------------------------------------------------ keys

    /// Keys on the device's own screens. `None` = not ours, use the normal handling.
    pub(crate) fn local_key(&mut self, cur: &str, k: Key, now: Instant) -> Option<Vec<Out>> {
        if cur != INBOX && cur != SETTINGS {
            return None;
        }
        let tapped_row = |ui: &mut Ui, x: f32, y: f32| -> Option<usize> {
            ui.tap(cur, x, y).into_iter().find_map(|o| match o.msg {
                Msg::Input(i) if i.kind == "select" => Some(i.value.max(0) as usize),
                _ => None,
            })
        };
        if cur == INBOX {
            return match k {
                Key::Press => Some(self.inbox_select(self.local_sel(INBOX), now)),
                Key::Tap(x, y) if y >= crate::render::HEADER_H => Some(tapped_row(self, x, y).map(|r| self.inbox_select(r, now)).unwrap_or_default()),
                _ => None,
            };
        }
        match k {
            Key::Knob(d) if self.editing => {
                let b = (self.prefs.brightness as i32 + d.signum() * 5).clamp(5, 100) as u8;
                if b != self.prefs.brightness {
                    let before = self.prefs.clone();
                    self.prefs.brightness = b;
                    self.prefs_changed(&before, now);
                }
                Some(Vec::new())
            }
            Key::Back if self.editing => {
                self.editing = false;
                self.refresh_settings();
                Some(Vec::new())
            }
            Key::Press => Some(self.settings_select(self.local_sel(SETTINGS), now)),
            Key::Tap(x, y) if y >= crate::render::HEADER_H => Some(tapped_row(self, x, y).map(|r| self.settings_select(r, now)).unwrap_or_default()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use perch_proto::Request;

    fn note(id: &str, title: &str) -> Msg {
        Msg::Notify(Notify { id: id.into(), title: title.into(), source: "homelab".into(), ..Default::default() })
    }

    fn screen(id: &str) -> Msg {
        Msg::ScreenSet(Screen { id: id.into(), ..Default::default() })
    }

    fn order(first: &str) -> Msg {
        Msg::ScreenOrder(perch_proto::Order { order: vec![first.into()], ..Default::default() })
    }

    #[test]
    fn preset_buttons_can_page() {
        let now = Instant::now();
        let mut ui = Ui::new();
        ui.apply(Msg::ScreenOrder(perch_proto::Order { order: vec!["a/1".into(), "b/1".into(), "c/1".into()], presets: vec!["prev".into(), "c/1".into(), String::new(), "next".into()] }), 1, now);
        for id in ["a/1", "b/1", "c/1"] {
            ui.apply(screen(id), 1, now);
        }
        assert_eq!(ui.current.as_deref(), Some("a/1"));
        ui.key(Key::Preset(4), now);
        assert_eq!(ui.current.as_deref(), Some("b/1"));
        ui.key(Key::Preset(1), now);
        ui.key(Key::Preset(1), now); // wraps round to the last one
        assert_eq!(ui.current.as_deref(), Some("c/1"));
        ui.key(Key::Preset(2), now);
        assert_eq!(ui.current.as_deref(), Some("c/1"));
    }

    #[test]
    fn reconnect_goes_back_not_to_the_quickest() {
        let now = Instant::now();
        let mut ui = Ui::new();
        ui.apply(order("sysmon/main"), 1, now);
        ui.apply(screen("camera/view"), 1, now); // quickest module: shown for a moment
        assert_eq!(ui.current.as_deref(), Some("camera/view"));
        ui.apply(screen("sysmon/main"), 1, now); // the first in `order` takes over
        assert_eq!(ui.current.as_deref(), Some("sysmon/main"));
        ui.apply(screen("media/now"), 1, now);
        ui.show("media/now", 1, now); // you pick a screen
        ui.reset_remote(); // hub restarts
        ui.apply(order("sysmon/main"), 1, now);
        ui.apply(screen("camera/view"), 1, now);
        ui.apply(screen("sysmon/main"), 1, now);
        assert_eq!(ui.current.as_deref(), Some("sysmon/main"));
        ui.apply(screen("media/now"), 1, now); // the one you were on comes back
        assert_eq!(ui.current.as_deref(), Some("media/now"));
        ui.apply(screen("other/x"), 1, now); // and stays
        assert_eq!(ui.current.as_deref(), Some("media/now"));
    }

    #[test]
    fn inbox_dnd_and_clear() {
        let now = Instant::now();
        let mut ui = Ui::new();
        ui.apply(Msg::ScreenSet(Screen { id: "sysmon/main".into(), ..Default::default() }), 1, now);
        ui.install_local(now);
        ui.apply(note("a", "Backup done"), 1, now);
        ui.apply(note("a", "Backup done"), 1, now); // replay: ignored
        ui.apply(Msg::Notify(Notify { title: "Playing".into(), transient: true, ..Default::default() }), 1, now);
        assert_eq!(ui.inbox.len(), 1);
        assert!(ui.toast.is_some());
        assert_eq!(ui.badge(), (0, 1));

        // do not disturb: the question waits in the center, no popup, no banner
        ui.set_prefs(&Settings { dnd: Some(true), ..Default::default() }, now);
        ui.toast = None;
        ui.apply(Msg::Request(Request { id: "q".into(), title: "Ship it?".into(), ..Default::default() }), 1, now);
        ui.apply(note("b", "Disk warm"), 1, now);
        assert!(ui.requests.is_empty() && ui.held.len() == 1 && ui.toast.is_none());
        let rows = &ui.screens[INBOX].widgets[0].items;
        assert_eq!(rows.len(), 4); // question, two notes, clear all
        assert_eq!(rows[0].label, "Ship it?");

        // opening the center marks everything read; the question still counts as waiting
        ui.show(INBOX, 1, now);
        assert_eq!(ui.badge(), (1, 0));

        // dnd off: the held question pops up
        ui.set_prefs(&Settings { dnd: Some(false), ..Default::default() }, now);
        assert_eq!(ui.requests.len(), 1);
        ui.key(Key::Back, now); // dismiss it

        // clear all tells the hub
        let last = ui.screens[INBOX].widgets[0].items.len() - 1;
        for _ in 0..last {
            ui.key(Key::Knob(-1), now); // counter-clockwise moves down a list
        }
        let out = ui.key(Key::Press, now);
        assert!(ui.inbox.is_empty());
        assert!(matches!(&out[..], [Out { msg: Msg::Decision(d), .. }] if d.id == "note:*" && d.via == "clear"));
    }

    #[test]
    fn settings_screen_brightness() {
        let now = Instant::now();
        let mut ui = Ui::new();
        ui.install_local(now);
        ui.show(SETTINGS, 1, now);
        assert!(ui.prefs.auto_brightness);
        ui.key(Key::Press, now); // brightness row: switch to manual + edit
        assert!(!ui.prefs.auto_brightness && ui.editing);
        let b = ui.prefs.brightness;
        ui.key(Key::Knob(-1), now);
        assert_eq!(ui.prefs.brightness, b - 5);
        ui.key(Key::Back, now); // done editing, still on Settings
        assert!(!ui.editing && ui.current.as_deref() == Some(SETTINGS));
        assert!(ui.prefs_dirty);
    }
}
