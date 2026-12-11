//! Screen brightness and saved preferences.
//!
//! With automatic brightness on, the stock light-sensor daemon (`sp-als-backlight`, supervisord
//! program `backlight`) keeps doing what it always did. Otherwise perchd stops it for this boot
//! and sets the panel itself: the chosen level, 10% when idle, or off. Nothing here changes the
//! system's configuration; after a reboot the daemon starts as usual until perchd decides.

use std::process::Command;
use std::time::{Duration, Instant};

use perch_proto::Settings;
use perch_ui::state::Prefs;

const SYS: &str = "/sys/class/backlight/aml-bl/brightness";
const DIR: &str = "/var/lib/perch";
const FILE: &str = "/var/lib/perch/settings.json";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Normal,
    Dim,
    Off,
}

/// Percent (5..=100) to the panel's 0..=255, with a curve so low settings stay usable at night.
pub fn raw(pct: u8) -> u32 {
    (((pct.clamp(1, 100) as f32) / 100.0).powf(1.6) * 255.0).round().max(6.0) as u32
}

pub fn pct_from_raw(raw: u32) -> u8 {
    ((raw.min(255) as f32 / 255.0).powf(1.0 / 1.6) * 100.0).round().clamp(5.0, 100.0) as u8
}

pub fn read_raw() -> Option<u32> {
    std::fs::read_to_string(SYS).ok()?.trim().parse().ok()
}

pub fn load() -> Option<Settings> {
    serde_json::from_str(&std::fs::read_to_string(FILE).ok()?).ok()
}

pub fn save(s: &Settings) {
    let _ = std::fs::create_dir_all(DIR);
    let tmp = format!("{FILE}.tmp");
    if let Ok(text) = serde_json::to_string_pretty(s) {
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, FILE);
        }
    }
}

pub struct Backlight {
    /// Is the stock daemon (meant to be) running?
    daemon: Option<bool>,
    written: Option<u32>,
    /// Right after stopping the daemon it may still write once; keep re-asserting until then.
    settle_until: Option<Instant>,
    pub level: Level,
}

impl Backlight {
    pub fn new() -> Self {
        Backlight { daemon: None, written: None, settle_until: None, level: Level::Normal }
    }

    pub fn apply(&mut self, prefs: &Prefs, level: Level, now: Instant) {
        self.level = level;
        let daemon = prefs.auto_brightness && level == Level::Normal;
        if self.daemon != Some(daemon) {
            self.daemon = Some(daemon);
            let action = if daemon { "start" } else { "stop" };
            // supervisorctl takes a few hundred ms; don't hold up a frame for it
            std::thread::spawn(move || {
                let _ = Command::new("supervisorctl").args([action, "backlight"]).output();
            });
            self.written = None;
            if !daemon {
                self.settle_until = Some(now + Duration::from_secs(2));
            }
        }
        if daemon {
            return;
        }
        let v = match level {
            Level::Normal => raw(prefs.brightness),
            Level::Dim => raw(prefs.brightness).min(raw(10)),
            Level::Off => 0,
        };
        let settling = self.settle_until.is_some_and(|t| now < t);
        if self.written != Some(v) || settling {
            if std::fs::write(SYS, v.to_string()).is_ok() {
                self.written = Some(v);
            }
        }
        if !settling {
            self.settle_until = None;
        }
    }
}

/// Which level the screen should be at after `idle` without input.
pub fn level_for(prefs: &Prefs, idle: Duration) -> Level {
    let mins = |m: u32| Duration::from_secs(m as u64 * 60);
    if prefs.off_after_min > 0 && idle >= mins(prefs.off_after_min) {
        Level::Off
    } else if prefs.dim_after_min > 0 && idle >= mins(prefs.dim_after_min) {
        Level::Dim
    } else {
        Level::Normal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_round_trips() {
        assert_eq!(raw(100), 255);
        assert!(raw(5) >= 6);
        for p in [10u8, 30, 50, 80, 95] {
            let back = pct_from_raw(raw(p));
            assert!((back as i32 - p as i32).abs() <= 1, "{p} -> {} -> {back}", raw(p));
        }
    }

    #[test]
    fn idle_levels() {
        let p = Prefs { dim_after_min: 1, off_after_min: 15, ..Prefs::default() };
        assert_eq!(level_for(&p, Duration::from_secs(30)), Level::Normal);
        assert_eq!(level_for(&p, Duration::from_secs(61)), Level::Dim);
        assert_eq!(level_for(&p, Duration::from_secs(16 * 60)), Level::Off);
        assert_eq!(level_for(&Prefs::default(), Duration::from_secs(99_999)), Level::Normal);
    }
}
