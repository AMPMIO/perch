//! User layout overrides: the user's arrangement, kept separate from what modules send.
//!
//! Stored as `~/.config/perch/layouts.json`, keyed by full screen id:
//! ```json
//! { "sysmon/main": { "cols": 4, "rows": 2,
//!     "widgets": { "mem":   { "at": [1, 0] },
//!                  "cores": { "hidden": true },
//!                  "top":   { "at": [3, 0], "span": [1, 2] } } } }
//! ```
//! Modules keep sending their own defaults; the hub applies the overrides on the way to the
//! device, so a module update never undoes a user's layout. The configurator app edits this
//! file and uses the same functions for its previews.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Patch, Screen};

pub type Overrides = HashMap<String, ScreenOverride>;

#[derive(Deserialize, Serialize, Default, Clone, Debug, PartialEq)]
pub struct ScreenOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cols: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub widgets: HashMap<String, WidgetOverride>,
}

#[derive(Deserialize, Serialize, Default, Clone, Debug, PartialEq)]
pub struct WidgetOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[u8; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<[u8; 2]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// Widgets designed for the whole screen (the player, a bot's face and words). Squeezed into
/// a grid cell they break, so screens holding one keep the layout their module gave them.
pub fn whole_screen(kind: &str) -> bool {
    matches!(kind, "nowplaying" | "bot")
}

/// True when the builder may change this screen's grid and placement.
pub fn layout_editable(s: &Screen) -> bool {
    !s.widgets.iter().any(|w| whole_screen(&w.kind))
}

/// The screen as the device should show it.
pub fn apply_screen(o: &ScreenOverride, s: &Screen) -> Screen {
    let mut out = s.clone();
    let editable = layout_editable(s);
    if let Some(c) = o.cols.filter(|_| editable) {
        out.cols = c.clamp(1, 8);
    }
    if let Some(r) = o.rows.filter(|_| editable) {
        out.rows = r.clamp(1, 6);
    }
    if let Some(t) = &o.title {
        out.title = t.clone();
    }
    out.widgets.retain(|w| !o.widgets.get(&w.id).is_some_and(|wo| wo.hidden));
    for w in &mut out.widgets {
        if let Some(wo) = o.widgets.get(&w.id) {
            if wo.at.is_some() && editable {
                w.at = wo.at;
            }
            if wo.span.is_some() && editable {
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
pub fn apply_patch(o: &ScreenOverride, p: &Patch) -> Patch {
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
