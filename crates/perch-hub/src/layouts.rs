//! Loads and hot-reloads the user's layout overrides (format and logic: perch_proto::overrides).
//!
//! `~/.config/perch/layouts.json` (hot-reloaded):
//! ```json
//! { "sysmon/main": { "cols": 4, "rows": 2,
//!     "widgets": { "mem":   { "at": [1, 0] },
//!                  "cores": { "hidden": true },
//!                  "top":   { "at": [3, 0], "span": [1, 2] } } } }
//! ```
//! Modules keep sending their own defaults; the hub applies the overrides on the way to the
//! device, so a module update never undoes a user's layout. This is the file the configurator
//! app edits.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::SystemTime;

use perch_proto::overrides::{self, ScreenOverride};
use perch_proto::{Patch, Screen};

pub struct Layouts {
    path: PathBuf,
    mtime: Option<SystemTime>,
    pub map: HashMap<String, ScreenOverride>,
}

impl Layouts {
    pub fn new(path: PathBuf) -> Self {
        let mut l = Layouts { path, mtime: None, map: HashMap::new() };
        l.reload_if_changed();
        l
    }

    /// Re-read the file if it changed. Returns true when the overrides changed.
    pub fn reload_if_changed(&mut self) -> bool {
        let mtime = std::fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        if mtime == self.mtime {
            return false;
        }
        self.mtime = mtime;
        let map = match std::fs::read_to_string(&self.path) {
            Ok(text) => match serde_json::from_str::<HashMap<String, ScreenOverride>>(&text) {
                Ok(m) => m,
                Err(e) => {
                    eprintln!("perch-hub: {}: {e} (keeping previous layouts)", self.path.display());
                    return false;
                }
            },
            Err(_) => HashMap::new(),
        };
        eprintln!("perch-hub: layouts: {} screen override(s) from {}", map.len(), self.path.display());
        self.map = map;
        true
    }

    pub fn apply_screen(&self, s: &Screen) -> Screen {
        match self.map.get(&s.id) {
            Some(o) => overrides::apply_screen(o, s),
            None => s.clone(),
        }
    }

    pub fn apply_patch(&self, p: &Patch) -> Patch {
        match self.map.get(&p.screen) {
            Some(o) => overrides::apply_patch(o, p),
            None => p.clone(),
        }
    }
}
