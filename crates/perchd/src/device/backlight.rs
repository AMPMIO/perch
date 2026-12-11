//! Screen brightness and saved preferences.
//!
//! The panel's scale runs backwards: 1 is full brightness and 255 is nearly dark, while 0 switches
//! the backlight off altogether (the driver treats it as power-off). perchd sets it itself
//! (the chosen level, Perch's own automatic level from the light sensor, a dim level when idle,
//! or off) and stops the stock light-sensor daemon (`sp-als-backlight`, supervisord program
//! `backlight`) for this boot: on this panel it turns a dim room nearly black. Nothing here
//! changes the system's configuration; after a reboot the daemon starts as usual until perchd
//! takes over, and `scripts/device.sh restore` starts it again.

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
    /// Dark while the quick menu's brightness dial sits on Off: the screen still takes input.
    Dark,
}

/// The panel value that turns the light off: the driver powers the backlight down at 0.
pub const OFF_RAW: u32 = 0;
/// Full brightness (the scale runs backwards from here; 0 would be off).
const BRIGHTEST: f32 = 1.0;
/// How much light 5% still gives (fraction of full), so the lowest setting stays readable.
const FLOOR: f32 = 0.16;
/// Light curve: equal steps of the dial look like equal steps to the eye.
const GAMMA: f32 = 1.6;

/// Percent (5..=100) to the panel's value (1 = brightest, 255 = nearly dark; never 0, which is off).
pub fn raw(pct: u8) -> u32 {
    let t = ((pct.clamp(5, 100) as f32 - 5.0) / 95.0).powf(GAMMA);
    let light = FLOOR + (1.0 - FLOOR) * t;
    (BRIGHTEST + (1.0 - light) * (255.0 - BRIGHTEST)).round() as u32
}

pub fn pct_from_raw(raw: u32) -> u8 {
    let light = 1.0 - (raw.clamp(1, 255) as f32 - BRIGHTEST) / (255.0 - BRIGHTEST);
    let t = ((light - FLOOR) / (1.0 - FLOOR)).max(0.0).powf(1.0 / GAMMA);
    (5.0 + 95.0 * t).round().clamp(5.0, 100.0) as u8
}

/// Automatic brightness for a light reading: never below 30% (a dark room stays readable),
/// full brightness in daylight.
pub fn auto_pct(lux: f32) -> f32 {
    (30.0 + 23.0 * (1.0 + lux.max(0.0)).log10()).clamp(30.0, 100.0)
}

fn read_lux() -> Option<f32> {
    std::fs::read_to_string("/sys/bus/iio/devices/iio:device0/in_illuminance0_input").ok()?.trim().parse().ok()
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
    /// Has the stock daemon been stopped for this boot?
    daemon_stopped: bool,
    written: Option<u32>,
    /// Right after stopping the daemon it may still write once; keep re-asserting until then.
    settle_until: Option<Instant>,
    pub level: Level,
    /// Automatic brightness: where it is now (it glides), and when the sensor was last read.
    auto_now: Option<f32>,
    lux_at: Option<Instant>,
}

impl Backlight {
    pub fn new() -> Self {
        Backlight { daemon_stopped: false, written: None, settle_until: None, level: Level::Normal, auto_now: None, lux_at: None }
    }

    /// Automatic brightness right now, in percent: read the sensor every 1.5 s and glide.
    fn auto_level(&mut self, now: Instant) -> u8 {
        if self.lux_at.map_or(true, |t| now.saturating_duration_since(t) >= Duration::from_millis(1500)) {
            self.lux_at = Some(now);
            let target = auto_pct(read_lux().unwrap_or(0.0));
            self.auto_now = Some(match self.auto_now {
                Some(cur) => cur + (target - cur) * 0.35,
                None => target,
            });
        }
        self.auto_now.unwrap_or(60.0).round() as u8
    }

    pub fn apply(&mut self, prefs: &Prefs, level: Level, now: Instant) {
        self.level = level;
        if !self.daemon_stopped {
            self.daemon_stopped = true;
            // supervisorctl takes a few hundred ms; don't hold up a frame for it
            std::thread::spawn(|| {
                let _ = Command::new("supervisorctl").args(["stop", "backlight"]).output();
            });
            self.written = None;
            self.settle_until = Some(now + Duration::from_secs(2));
        }
        let normal = if prefs.auto_brightness { raw(self.auto_level(now)) } else { raw(prefs.brightness) };
        let v = match level {
            Level::Normal => normal,
            // dimmer means a higher value on this panel (0 is off, not dim)
            Level::Dim => normal.max(raw(5)),
            Level::Off | Level::Dark => OFF_RAW,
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
    fn curve_runs_backwards_and_round_trips() {
        assert_eq!(raw(100), 1);
        assert_eq!(OFF_RAW, 0);
        assert!(raw(5) <= 255 && raw(5) > raw(50) && raw(50) > raw(95) && raw(95) > raw(100));
        for p in 5..=100u8 {
            assert_ne!(raw(p), OFF_RAW, "{p}% must never switch the light off");
        }
        for p in [5u8, 10, 30, 50, 80, 95, 100] {
            let back = pct_from_raw(raw(p));
            assert!((back as i32 - p as i32).abs() <= 1, "{p} -> {} -> {back}", raw(p));
        }
    }

    #[test]
    fn auto_stays_readable() {
        assert_eq!(auto_pct(0.0), 30.0);
        assert!((40.0..50.0).contains(&auto_pct(3.0)));
        assert_eq!(auto_pct(50_000.0), 100.0);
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
