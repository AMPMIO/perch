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
//!
//! A key under `mix/` is a screen of your own, built from other screens' tiles:
//! ```json
//! { "mix/desk": { "title": "Desk", "cols": 3, "rows": 2,
//!     "tiles": [ { "from": "sysmon/main", "widget": "cpu" },
//!                { "from": "work/focus", "widget": "focus" } ],
//!     "widgets": { "sysmon/main#cpu": { "at": [0, 0] } } } }
//! ```
//! Each tile keeps following its module: the hub copies the widget's updates over (its id on
//! the mix is `<screen>#<widget>`) and sends taps on it back to the module it came from.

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
    /// Shown in the pager or not, whatever its module says (true hides a module's screen,
    /// false shows one its module keeps hidden). Its module keeps running either way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub widgets: HashMap<String, WidgetOverride>,
    /// Only on `mix/` screens: the tiles, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tiles: Vec<Tile>,
}

/// One borrowed tile: widget `widget` of screen `from` (full ids).
#[derive(Deserialize, Serialize, Default, Clone, Debug, PartialEq)]
pub struct Tile {
    pub from: String,
    pub widget: String,
}

/// Screens of your own live under this prefix.
pub const MIX: &str = "mix/";

pub fn is_mix(id: &str) -> bool {
    id.starts_with(MIX)
}

/// A tile's widget id on a mix screen.
pub fn tile_id(from: &str, widget: &str) -> String {
    format!("{from}#{widget}")
}

/// The source screen and widget behind a tile id on a mix screen.
pub fn split_tile(id: &str) -> Option<(&str, &str)> {
    id.rsplit_once('#')
}

/// Kinds that can't be borrowed: made for the whole screen, or fed by a stream to one screen.
pub fn borrowable(kind: &str) -> bool {
    !whole_screen(kind) && kind != "video"
}

/// A mix screen as its tiles stand now, before its own overrides (apply those with
/// `apply_screen`, like any screen). `find` gives a source screen as its module sent it; a
/// missing one leaves a placeholder saying so.
pub fn compose<'a>(id: &str, o: &ScreenOverride, find: impl Fn(&str) -> Option<&'a Screen>, all: &Overrides) -> Screen {
    let name = id.strip_prefix(MIX).unwrap_or(id);
    let mut widgets = Vec::new();
    for t in &o.tiles {
        let tid = tile_id(&t.from, &t.widget);
        let found = find(&t.from).and_then(|s| s.widgets.iter().find(|w| w.id == t.widget));
        let mut w = match found {
            Some(src) if borrowable(&src.kind) => src.clone(),
            Some(_) => continue,
            None => crate::Widget {
                kind: "stat".into(),
                label: t.widget.clone(),
                text: "–".into(),
                sub: format!("{} isn't running", t.from.split('/').next().unwrap_or("")),
                ..Default::default()
            },
        };
        w.id = tid;
        w.at = None;
        w.span = None;
        // the name and style you gave it on its own screen come along
        if let Some(so) = all.get(&t.from).and_then(|so| so.widgets.get(&t.widget)) {
            if let Some(st) = &so.style {
                w.style = st.clone();
            }
            if let Some(l) = &so.label {
                w.label = l.clone();
            }
        }
        widgets.push(w);
    }
    Screen {
        id: id.to_string(),
        title: if name.is_empty() { "My screen".into() } else { name.replace('-', " ") },
        cols: 3,
        rows: 2,
        knob: String::new(),
        hidden: false,
        swipe: String::new(),
        voice: false,
        back: String::new(),
        widgets,
    }
}

/// A source screen's patch as it should reach mix `mix_id`, or None when it touches none of
/// its tiles. Apply the mix's own overrides to the result with `apply_patch`.
pub fn mix_patch(mix_id: &str, o: &ScreenOverride, p: &Patch, all: &Overrides) -> Option<Patch> {
    let mut widgets = Vec::new();
    for w in &p.widgets {
        let Some(wid) = w.get("id").and_then(Value::as_str) else { continue };
        if !o.tiles.iter().any(|t| t.from == p.screen && t.widget == wid) {
            continue;
        }
        let mut m = w.clone();
        m.insert("id".into(), Value::String(tile_id(&p.screen, wid)));
        m.remove("at");
        m.remove("span");
        if let Some(so) = all.get(&p.screen).and_then(|so| so.widgets.get(wid)) {
            if let Some(st) = &so.style {
                m.insert("style".into(), Value::String(st.clone()));
            }
            if let Some(l) = &so.label {
                m.insert("label".into(), Value::String(l.clone()));
            }
        }
        widgets.push(m);
    }
    if widgets.is_empty() {
        return None;
    }
    Some(Patch { screen: mix_id.to_string(), title: None, widgets })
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
    if let Some(h) = o.hidden {
        out.hidden = h;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Widget;

    fn w(id: &str, kind: &str) -> Widget {
        Widget { id: id.into(), kind: kind.into(), label: id.to_uppercase(), at: Some([1, 1]), ..Default::default() }
    }

    #[test]
    fn mix_borrows_tiles_and_follows_their_patches() {
        let sys = Screen { id: "sysmon/main".into(), widgets: vec![w("cpu", "gauge"), w("mem", "gauge")], ..Default::default() };
        let np = Screen { id: "media/now".into(), widgets: vec![w("np", "nowplaying")], ..Default::default() };
        let mut all = Overrides::new();
        all.insert("sysmon/main".into(), ScreenOverride {
            widgets: [("cpu".to_string(), WidgetOverride { label: Some("Processor".into()), hidden: true, ..Default::default() })].into(),
            ..Default::default()
        });
        let mix = ScreenOverride {
            tiles: vec![
                Tile { from: "sysmon/main".into(), widget: "cpu".into() },
                Tile { from: "media/now".into(), widget: "np".into() },
                Tile { from: "weather/main".into(), widget: "now".into() },
            ],
            ..Default::default()
        };
        let find = |id: &str| [&sys, &np].into_iter().find(|s| s.id == id);
        let s = compose("mix/my-desk", &mix, find, &all);
        assert_eq!(s.title, "my desk");
        let ids: Vec<&str> = s.widgets.iter().map(|w| w.id.as_str()).collect();
        // the player can't be borrowed; a missing module leaves a placeholder
        assert_eq!(ids, ["sysmon/main#cpu", "weather/main#now"]);
        // hidden on its own screen doesn't hide it here; its new name comes along; placement doesn't
        assert_eq!(s.widgets[0].label, "Processor");
        assert_eq!(s.widgets[0].at, None);
        assert_eq!(s.widgets[1].sub, "weather isn't running");
        assert_eq!(split_tile("sysmon/main#cpu"), Some(("sysmon/main", "cpu")));

        let mut m = serde_json::Map::new();
        m.insert("id".into(), "cpu".into());
        m.insert("value".into(), 0.5.into());
        let mut other = serde_json::Map::new();
        other.insert("id".into(), "mem".into());
        let p = Patch { screen: "sysmon/main".into(), title: None, widgets: vec![m, other.clone()] };
        let mp = mix_patch("mix/my-desk", &mix, &p, &all).unwrap();
        assert_eq!(mp.screen, "mix/my-desk");
        assert_eq!(mp.widgets.len(), 1);
        assert_eq!(mp.widgets[0]["id"], "sysmon/main#cpu");
        assert_eq!(mp.widgets[0]["label"], "Processor");
        let none = Patch { screen: "sysmon/main".into(), title: None, widgets: vec![other] };
        assert!(mix_patch("mix/my-desk", &mix, &none, &all).is_none());
    }

    #[test]
    fn a_screen_can_be_hidden_or_shown_whatever_its_module_says() {
        let s = Screen { id: "gaming/main".into(), widgets: vec![w("cpu", "gauge")], ..Default::default() };
        let hide = ScreenOverride { hidden: Some(true), ..Default::default() };
        assert!(apply_screen(&hide, &s).hidden);
        let data = Screen { hidden: true, ..s.clone() };
        let show = ScreenOverride { hidden: Some(false), ..Default::default() };
        assert!(!apply_screen(&show, &data).hidden);
        assert!(apply_screen(&ScreenOverride::default(), &data).hidden);
    }
}
