//! Classic .wsz skins: kept in ~/.config/perch/skins, chosen in hub.toml `[skin] path`, which
//! the hub hot-reloads and pushes to the device.

use std::path::{Path, PathBuf};

use base64::Engine;
use perch_proto::overrides::{Overrides, ScreenOverride, WidgetOverride};
use perch_proto::{Screen, Widget};
use serde::Serialize;
use toml_edit::{value, Item, Table};

use crate::hubapi::Snapshot;
use crate::{builder, config, paths};

pub fn dir() -> PathBuf {
    paths::config_dir().join("skins")
}

#[derive(Serialize)]
pub struct SkinRow {
    pub name: String,
    pub path: String,
    pub active: bool,
    pub sheets: usize,
    pub error: String,
}

fn expand(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => paths::home().join(rest),
        None => PathBuf::from(p),
    }
}

pub fn active_path() -> Option<PathBuf> {
    let doc = config::read();
    let p = doc.get("skin").and_then(|t| t.get("path")).and_then(Item::as_str).unwrap_or("").trim().to_string();
    (!p.is_empty()).then(|| expand(&p))
}

pub fn list() -> Vec<SkinRow> {
    let active = active_path();
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir())
        .map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("wsz"))).collect())
        .unwrap_or_default();
    files.sort();
    files
        .into_iter()
        .map(|p| {
            let (sheets, error) = match perch_skin::load(&p) {
                Ok(s) => (s.sheets.len(), String::new()),
                Err(e) => (0, e),
            };
            SkinRow {
                name: p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
                active: active.as_deref() == Some(p.as_path()),
                path: p.display().to_string(),
                sheets,
                error,
            }
        })
        .collect()
}

/// A skin's name from a file name or a name: only a ".wsz" ending comes off, so dots in the
/// name stay ("base-2.91" is not "base-2").
fn safe_name(name: &str) -> String {
    let base = Path::new(name).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let stem = if base.to_ascii_lowercase().ends_with(".wsz") { base[..base.len() - 4].to_string() } else { base };
    let clean: String = stem.chars().map(|c| if c.is_alphanumeric() || " ._-".contains(c) { c } else { '_' }).collect();
    let clean = clean.trim().trim_matches('.').to_string();
    if clean.is_empty() { "skin".into() } else { clean.chars().take(60).collect() }
}

/// Validate and store a skin. Returns its name.
pub fn add(name: &str, bytes: &[u8]) -> Result<String, String> {
    let name = safe_name(name);
    perch_skin::from_bytes(&name, bytes)?;
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    std::fs::write(dir().join(format!("{name}.wsz")), bytes).map_err(|e| e.to_string())?;
    Ok(name)
}

pub fn add_path(path: &str) -> Result<String, String> {
    let p = Path::new(path);
    let bytes = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    add(&p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), &bytes)
}

/// Make `name` the active skin ("" = built-in retro look).
pub fn set_active(name: &str) -> Result<(), String> {
    let mut doc = config::read();
    if !doc.contains_table("skin") {
        doc["skin"] = Item::Table(Table::new());
    }
    let path = if name.is_empty() {
        String::new()
    } else {
        let p = dir().join(format!("{}.wsz", safe_name(name)));
        if !p.is_file() {
            return Err(format!("no skin called {name}"));
        }
        p.display().to_string()
    };
    doc["skin"]["path"] = value(path);
    config::write(&doc)
}

pub fn remove(name: &str) -> Result<(), String> {
    let p = dir().join(format!("{}.wsz", safe_name(name)));
    if active_path().as_deref() == Some(p.as_path()) {
        set_active("")?;
    }
    std::fs::remove_file(&p).map_err(|e| e.to_string())
}

/// The media screen as it would look with `name` (or the built-in retro look when "").
pub fn preview(renderer: &mut perch_ui::Renderer, snap: &Snapshot, name: &str) -> Result<String, String> {
    let mut snap = snap.clone();
    let mut theme = snap.status.theme.clone().unwrap_or_default();
    theme.skin = Some(String::new());
    snap.images.retain(|k, _| !k.starts_with("skin/"));
    if !name.is_empty() {
        let s = perch_skin::load(&dir().join(format!("{}.wsz", safe_name(name))))?;
        let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        for (sheet, png) in &s.sheets {
            snap.images.insert(format!("skin/{sheet}"), b64(png));
        }
        snap.images.insert("skin/viscolor".into(), b64(&s.viscolor_png()));
        theme.skin = Some(s.name);
    }
    snap.status.theme = Some(theme);
    // the live media card if there is one, otherwise a sample
    let id = snap.status.screens.iter().find(|s| s.widgets.iter().any(|w| w.kind == "nowplaying")).map(|s| s.id.clone());
    let id = match id {
        Some(id) => id,
        None => {
            let np = Widget {
                id: "np".into(),
                kind: "nowplaying".into(),
                label: "Spotify".into(),
                text: "Strobe".into(),
                sub: "deadmau5".into(),
                value: Some(83.0),
                max: Some(634.0),
                playing: Some(true),
                level: Some(0.6),
                ..Default::default()
            };
            snap.status.screens.push(Screen { id: "media/now".into(), title: "Now Playing".into(), cols: 1, rows: 1, widgets: vec![np], ..Default::default() });
            "media/now".into()
        }
    };
    let mut ov: Overrides = builder::load_overrides();
    let wid = snap.status.screens.iter().find(|s| s.id == id).and_then(|s| s.widgets.iter().find(|w| w.kind == "nowplaying")).map(|w| w.id.clone()).unwrap_or_default();
    let so: &mut ScreenOverride = ov.entry(id.clone()).or_default();
    so.widgets.entry(wid).or_insert_with(WidgetOverride::default).style = Some("retro".into());
    builder::render_png(renderer, &snap, &ov, &id, false)
}

#[cfg(test)]
mod tests {
    use super::safe_name;

    #[test]
    fn names_with_dots_keep_them() {
        assert_eq!(safe_name("base-2.91.wsz"), "base-2.91");
        assert_eq!(safe_name("base-2.91"), "base-2.91");
        assert_eq!(safe_name("/Users/x/Downloads/Base 2.91.WSZ"), "Base 2.91");
        assert_eq!(safe_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_name(""), "skin");
    }
}
