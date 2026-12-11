//! User layout overrides: the user's arrangement, kept separate from what modules send.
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

use perch_proto::{Patch, Screen};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Deserialize, Serialize, Default, Clone, Debug)]
pub struct ScreenOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cols: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub widgets: HashMap<String, WidgetOverride>,
}

#[derive(Deserialize, Serialize, Default, Clone, Debug)]
pub struct WidgetOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[u8; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<[u8; 2]>,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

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
        let Some(o) = self.map.get(&s.id) else { return s.clone() };
        let mut out = s.clone();
        if let Some(c) = o.cols {
            out.cols = c.clamp(1, 8);
        }
        if let Some(r) = o.rows {
            out.rows = r.clamp(1, 6);
        }
        if let Some(t) = &o.title {
            out.title = t.clone();
        }
        out.widgets.retain(|w| !o.widgets.get(&w.id).is_some_and(|wo| wo.hidden));
        for w in &mut out.widgets {
            if let Some(wo) = o.widgets.get(&w.id) {
                if wo.at.is_some() {
                    w.at = wo.at;
                }
                if wo.span.is_some() {
                    w.span = wo.span;
                }
                if let Some(st) = &wo.style {
                    w.style = st.clone();
                }
                if let Some(l) = &wo.label {
                    w.label = l.clone();
                }
            }
        }
        out
    }

    /// Patches must not resurrect hidden widgets (the device appends unknown ids) or undo
    /// placement/style the user chose.
    pub fn apply_patch(&self, p: &Patch) -> Patch {
        let Some(o) = self.map.get(&p.screen) else { return p.clone() };
        let mut out = p.clone();
        out.widgets.retain(|w| {
            let id = w.get("id").and_then(Value::as_str).unwrap_or("");
            !o.widgets.get(id).is_some_and(|wo| wo.hidden)
        });
        for w in &mut out.widgets {
            let id = w.get("id").and_then(Value::as_str).unwrap_or("").to_string();
            if let Some(wo) = o.widgets.get(&id) {
                if wo.at.is_some() {
                    w.remove("at");
                }
                if wo.span.is_some() {
                    w.remove("span");
                }
                if let Some(st) = &wo.style {
                    w.insert("style".into(), Value::String(st.clone()));
                }
                if let Some(l) = &wo.label {
                    w.insert("label".into(), Value::String(l.clone()));
                }
            }
        }
        if o.title.is_some() {
            out.title = None;
        }
        out
    }
}
