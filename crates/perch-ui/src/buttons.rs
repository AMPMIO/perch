//! What the Car Thing's buttons can do besides open a screen: the actions the Buttons page offers
//! for a press or a hold of any of the five top buttons and of Back.
//!
//! An action is a word ("menu", "note", "playpause"...), "talk:<agent>" (talk to that agent, from
//! any screen), "prev"/"next" (page like the knob), or a screen id. The ones that record (talk,
//! note, an agent) record while a button is held and stop when it's let go; pressed, they record
//! until the next press, like the quick menu's Dictate.

use std::time::Instant;

use crate::radial::Item;
use crate::state::{Key, Out, Ui};

/// Every action by id. Besides these: "talk:<agent>", and any screen id.
pub const ACTIONS: [&str; 18] = [
    "menu", "back", "talk", "note", "dictate", "warm", "quiet", "dnd", "inbox", "standby", "nowplaying", "playpause", "nexttrack", "prevtrack",
    "screenoff", "settings", "prev", "next",
];

/// The agent in "talk:<agent>".
pub fn agent(a: &str) -> Option<&str> {
    a.strip_prefix("talk:").map(str::trim).filter(|s| !s.is_empty())
}

pub fn is_action(a: &str) -> bool {
    ACTIONS.contains(&a) || agent(a).is_some()
}

/// Actions that record your voice: held, they record until let go.
pub fn records(a: &str) -> bool {
    matches!(a, "talk" | "note" | "dictate") || agent(a).is_some()
}

/// An action as it's kept: trimmed, and not absurdly long.
pub fn clean(a: &str) -> String {
    a.trim().chars().take(96).collect()
}

impl Ui {
    /// Back means Back here, whatever it's set to: in the quick menu, a question, standby, the
    /// game, a note just saved, a reply being read out.
    pub fn back_is_back(&self) -> bool {
        self.radial.is_some() || self.look_pick.is_some() || !self.requests.is_empty() || self.standby.is_some() || self.game.is_some() || self.note.is_some()
    }

    /// Aim the next recording: a quick note, an agent, or (anything else) the screen you're on.
    pub fn aim(&mut self, a: &str) {
        self.note_next = a == "note";
        self.talk_to = agent(a).map(str::to_string);
    }

    /// Do `a` once: a button pressed, or held for something that doesn't record.
    pub fn act(&mut self, a: &str, now: Instant) -> Vec<Out> {
        match a {
            "" => Vec::new(),
            "back" => self.key(Key::Back, now),
            "menu" => {
                if self.radial.is_some() {
                    self.close_radial();
                } else {
                    self.open_radial(now);
                }
                Vec::new()
            }
            "prev" => self.step(-1, now),
            "next" => self.step(1, now),
            "talk" | "dictate" => {
                self.aim("");
                self.want_dictate = true;
                Vec::new()
            }
            "note" => {
                self.want_note = true;
                Vec::new()
            }
            "dnd" => {
                let on = self.notify_level() < 2;
                self.set_notify_level(if on { 3 } else { 0 }, now);
                self.flash = Some((if on { "Do not disturb" } else { "Notifications on" }.into(), false, now));
                Vec::new()
            }
            "playpause" | "nexttrack" | "prevtrack" => {
                let key = match a {
                    "playpause" => "toggle",
                    "nexttrack" => "next",
                    _ => "prev",
                };
                match crate::mini::media(self, key) {
                    Some(out) => out,
                    None => {
                        self.flash = Some(("Nothing playing".into(), true, now));
                        Vec::new()
                    }
                }
            }
            a if agent(a).is_some() => {
                self.want_talk = agent(a).map(str::to_string);
                Vec::new()
            }
            id => match Item::from_id(id) {
                Some(item) if !matches!(item, Item::Brightness | Item::Notifications) => self.run_item(item, now),
                _ if self.screens.contains_key(id) => self.show(id, 1, now),
                _ => Vec::new(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use perch_proto::Settings;

    #[test]
    fn holds_and_the_old_menu_button() {
        let mut ui = Ui::new();
        assert_eq!(ui.prefs.menu_button(), 5);
        assert_eq!(ui.prefs.back_hold, "talk");
        // the old field moves the quick menu
        ui.prefs.merge(&Settings { menu_button: Some(2), ..Default::default() });
        assert_eq!(ui.prefs.holds[1], "menu");
        assert_eq!(ui.prefs.holds[4], "");
        // the new one sets them all, and wins
        ui.prefs.merge(&Settings { holds: Some(vec!["talk:Grok Bot".into(), "".into(), "note".into()]), menu_button: Some(5), ..Default::default() });
        assert_eq!(ui.prefs.holds, ["talk:Grok Bot".to_string(), String::new(), "note".into(), String::new(), String::new()]);
        assert_eq!(ui.prefs.menu_button(), 0);
        let s = ui.prefs.to_settings();
        assert_eq!(s.menu_button, Some(0));
        assert_eq!(s.holds.as_ref().map(|h| h.len()), Some(5));
    }

    #[test]
    fn actions() {
        assert!(is_action("menu") && is_action("talk:Atlas") && !is_action("talk:") && !is_action("media/now"));
        assert!(records("note") && records("talk:Atlas") && !records("menu"));
        let mut ui = Ui::new();
        let now = Instant::now();
        ui.act("menu", now);
        assert!(ui.radial.is_some());
        ui.act("menu", now);
        assert!(ui.radial.is_none());
        ui.act("talk:Atlas", now);
        assert_eq!(ui.want_talk.as_deref(), Some("Atlas"));
        ui.act("note", now);
        assert!(ui.want_note);
        ui.aim("talk:Atlas");
        assert_eq!(ui.talk_to.as_deref(), Some("Atlas"));
        assert!(!ui.note_next);
    }

    #[test]
    fn banner_prefs() {
        let mut ui = Ui::new();
        ui.prefs.merge(&Settings { banner_text: Some(250), banner_size: Some("huge".into()), banner_font: Some("serif".into()), banner_secs: Some(1.0), ..Default::default() });
        assert_eq!(ui.prefs.banner.text, 180);
        assert_eq!(ui.prefs.banner.size, "standard");
        assert_eq!(ui.prefs.banner.font, "serif");
        assert_eq!(ui.prefs.banner.secs, 2.0);
    }
}
