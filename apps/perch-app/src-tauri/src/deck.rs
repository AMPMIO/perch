//! The Deck page: ~/.config/perch/deck.toml as JSON for the editor, and back.

use serde::{Deserialize, Serialize};
use toml_edit::{value, Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table};

use crate::paths;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Button {
    pub label: String,
    #[serde(default)]
    pub glyph: String,
    #[serde(default)]
    pub color: String,
    pub action: String,
    #[serde(default)]
    pub value: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Page {
    pub name: String,
    pub button: Vec<Button>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Deck {
    pub cols: u8,
    pub rows: u8,
    pub follow_apps: bool,
    pub page: Vec<Page>,
    /// Built-in app pages (read-only here): name and the apps they follow.
    #[serde(default)]
    pub presets: Vec<(String, Vec<String>)>,
    /// deck.toml exists (otherwise this is the starter deck).
    #[serde(default)]
    pub saved: bool,
}

fn file() -> std::path::PathBuf {
    paths::config_dir().join("deck.toml")
}

fn s(t: &dyn toml_edit::TableLike, k: &str) -> String {
    t.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string()
}

fn starter() -> Vec<Page> {
    let b = |label: &str, glyph: &str, color: &str, action: &str, value: &str| Button { label: label.into(), glyph: glyph.into(), color: color.into(), action: action.into(), value: value.into() };
    vec![Page {
        name: "Deck".into(),
        button: vec![
            b("Mic", "MIC", "#ee5858", "mic", ""),
            b("Play / pause", "▶", "", "media", "playpause"),
            b("Next", "▶▶", "", "media", "next"),
            b("Volume up", "+", "", "media", "volup"),
            b("Screenshot", "⌘⇧5", "", "keys", "cmd+shift+5"),
            b("Lock", "LOCK", "#8e93a4", "keys", "ctrl+cmd+q"),
            b("Bots", "AI", "#7c9cff", "screen", "bots/main"),
            b("Volume down", "−", "", "media", "voldown"),
        ],
    }]
}

pub fn get() -> Deck {
    let presets: Vec<(String, Vec<String>)> = std::fs::read_to_string(paths::root().join("modules/deck/presets.toml"))
        .ok()
        .and_then(|t| t.parse::<DocumentMut>().ok())
        .and_then(|d| {
            d.get("page").and_then(Item::as_array_of_tables).map(|a| {
                a.iter()
                    .map(|t| {
                        let apps = t.get("app").and_then(Item::as_array).map(|x| x.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
                        (s(t, "name"), apps)
                    })
                    .collect()
            })
        })
        .unwrap_or_default();
    let Some(doc) = std::fs::read_to_string(file()).ok().and_then(|t| t.parse::<DocumentMut>().ok()) else {
        return Deck { cols: 4, rows: 2, follow_apps: true, page: starter(), presets, saved: false };
    };
    let pages: Vec<Page> = doc
        .get("page")
        .and_then(Item::as_array_of_tables)
        .map(|a| {
            a.iter()
                .map(|t| {
                    let mut buttons = Vec::new();
                    if let Some(arr) = t.get("button").and_then(Item::as_array_of_tables) {
                        for b in arr.iter() {
                            buttons.push(Button { label: s(b, "label"), glyph: s(b, "glyph"), color: s(b, "color"), action: s(b, "action"), value: s(b, "value") });
                        }
                    } else if let Some(arr) = t.get("button").and_then(Item::as_array) {
                        for b in arr.iter().filter_map(|v| v.as_inline_table()) {
                            buttons.push(Button { label: s(b, "label"), glyph: s(b, "glyph"), color: s(b, "color"), action: s(b, "action"), value: s(b, "value") });
                        }
                    }
                    Page { name: s(t, "name"), button: buttons }
                })
                .collect()
        })
        .unwrap_or_default();
    let int = |k: &str, d: i64| doc.get(k).and_then(Item::as_integer).unwrap_or(d);
    Deck {
        cols: int("cols", 4).clamp(1, 6) as u8,
        rows: int("rows", 2).clamp(1, 4) as u8,
        follow_apps: doc.get("follow_apps").and_then(Item::as_bool).unwrap_or(true),
        page: if pages.is_empty() { starter() } else { pages },
        presets,
        saved: true,
    }
}

const HEADER: &str = "# Perch Deck: pages of buttons on the Car Thing. Perch for Mac's Deck page writes this file;\n# hand edits are fine (actions: keys type open shell shortcut applescript media mic page screen prompt).\n\n";

pub fn set(d: &Deck) -> Result<(), String> {
    let text = to_toml(d)?;
    std::fs::create_dir_all(paths::config_dir()).map_err(|e| e.to_string())?;
    let p = file();
    if p.exists() {
        let _ = std::fs::copy(&p, p.with_extension("toml.bak"));
    }
    std::fs::write(&p, text).map_err(|e| e.to_string())
}

pub fn to_toml(d: &Deck) -> Result<String, String> {
    let mut doc: DocumentMut = HEADER.parse().map_err(|e| format!("{e}"))?;
    doc["cols"] = value(d.cols.clamp(1, 6) as i64);
    doc["rows"] = value(d.rows.clamp(1, 4) as i64);
    doc["follow_apps"] = value(d.follow_apps);
    let mut pages = ArrayOfTables::new();
    for p in &d.page {
        let mut t = Table::new();
        t["name"] = value(p.name.trim());
        let mut arr = Array::new();
        for b in &p.button {
            let mut it = InlineTable::new();
            it.insert("label", b.label.trim().into());
            if !b.glyph.trim().is_empty() {
                it.insert("glyph", b.glyph.trim().into());
            }
            if !b.color.trim().is_empty() {
                it.insert("color", b.color.trim().into());
            }
            it.insert("action", b.action.trim().into());
            if !b.value.is_empty() {
                it.insert("value", b.value.as_str().into());
            }
            arr.push(it);
        }
        arr.set_trailing_comma(true);
        for v in arr.iter_mut() {
            v.decor_mut().set_prefix("\n  ");
        }
        arr.set_trailing("\n");
        t["button"] = value(arr);
        pages.push(t);
    }
    doc["page"] = Item::ArrayOfTables(pages);
    Ok(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deck_toml_reads_back() {
        let d = Deck { cols: 4, rows: 2, follow_apps: true, page: starter(), presets: vec![], saved: true };
        let t = to_toml(&d).unwrap();
        let v: toml::Value = toml::from_str(&t).unwrap();
        let b = &v["page"][0]["button"];
        assert_eq!(b.as_array().unwrap().len(), 8);
        assert_eq!(b[4]["value"].as_str(), Some("cmd+shift+5"));
        assert_eq!(v["cols"].as_integer(), Some(4));
    }
}
