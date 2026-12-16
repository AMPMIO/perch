//! hub.toml, edited in place with toml_edit so comments and hand edits survive, plus the
//! module catalog (`modules/*/module.json`).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use toml_edit::{value, Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table};

use crate::paths;

pub fn read() -> DocumentMut {
    std::fs::read_to_string(paths::hub_toml()).ok().and_then(|t| t.parse::<DocumentMut>().ok()).unwrap_or_default()
}

pub fn write(doc: &DocumentMut) -> Result<(), String> {
    let p = paths::hub_toml();
    std::fs::create_dir_all(paths::config_dir()).map_err(|e| e.to_string())?;
    let tmp = p.with_extension("toml.tmp");
    std::fs::write(&tmp, doc.to_string()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

fn strings(doc: &DocumentMut, key: &str) -> Vec<String> {
    doc.get(key).and_then(Item::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default()
}

fn set_strings(doc: &mut DocumentMut, key: &str, v: &[String]) {
    let mut a = Array::new();
    for s in v {
        a.push(s.as_str());
    }
    doc[key] = value(a);
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Settings {
    pub order: Vec<String>,
    pub presets: Vec<String>,
    pub accent: String,
    /// The theme by name ("object" when hub.toml names none; retired names map to their replacements).
    pub theme: String,
    pub sysmon: bool,
    pub voice: bool,
    /// `[appearance]`: Daylight and Nightfall follow the Mac's light and dark appearance.
    pub follow_mac: bool,
    /// `[appearance]`: the warm filter comes on with the Mac's dark mode.
    pub warm_with_dark: bool,
}

pub fn settings() -> Settings {
    let doc = read();
    Settings {
        order: strings(&doc, "order"),
        presets: strings(&doc, "presets"),
        accent: doc.get("theme").and_then(|t| t.get("accent")).and_then(Item::as_str).unwrap_or("").to_string(),
        theme: {
            let name = doc.get("theme").and_then(|t| t.get("name")).and_then(Item::as_str).filter(|s| !s.is_empty()).unwrap_or("object");
            if perch_proto::themes::BUILTIN.iter().all(|b| b.id != name) && custom_theme(name).is_some() {
                name.to_string()
            } else {
                perch_proto::themes::current_id(name).to_string()
            }
        },
        sysmon: doc.get("sysmon").and_then(|t| t.get("enabled")).and_then(Item::as_bool).unwrap_or(true),
        voice: doc.get("voice").and_then(|t| t.get("enabled")).and_then(Item::as_bool).unwrap_or(true),
        follow_mac: doc.get("appearance").and_then(|t| t.get("follow_mac")).and_then(Item::as_bool).unwrap_or(false),
        warm_with_dark: doc.get("appearance").and_then(|t| t.get("warm_with_dark")).and_then(Item::as_bool).unwrap_or(false),
    }
}

/// `[appearance]` switches; `None` leaves one as it is.
pub fn set_appearance(follow_mac: Option<bool>, warm_with_dark: Option<bool>) -> Result<(), String> {
    let mut doc = read();
    let t = table(&mut doc, "appearance");
    if let Some(v) = follow_mac {
        t["follow_mac"] = value(v);
    }
    if let Some(v) = warm_with_dark {
        t["warm_with_dark"] = value(v);
    }
    write(&doc)
}

fn table<'a>(doc: &'a mut DocumentMut, key: &str) -> &'a mut Table {
    if !doc.contains_table(key) {
        doc[key] = Item::Table(Table::new());
    }
    doc[key].as_table_mut().expect("table")
}

pub fn set_order(order: Vec<String>, presets: Vec<String>) -> Result<(), String> {
    let mut doc = read();
    set_strings(&mut doc, "order", &order);
    set_strings(&mut doc, "presets", &presets);
    write(&doc)
}

pub fn set_accent(hex: &str) -> Result<(), String> {
    let mut doc = read();
    let t = table(&mut doc, "theme");
    if hex.is_empty() {
        t.remove("accent");
    } else {
        t["accent"] = value(hex);
    }
    write(&doc)
}

/// Pick a theme by name. Its own accent wins: an accent picked for the old theme goes.
pub fn set_theme(name: &str) -> Result<(), String> {
    let mut doc = read();
    let t = table(&mut doc, "theme");
    t["name"] = value(name);
    t.remove("accent");
    t.remove("before_impact");
    write(&doc)
}

/// Start or end Second Impact. Starting remembers the theme you had (`before_impact` in
/// `[theme]`); ending puts it back. Returns the theme now in use.
pub fn second_impact(on: bool) -> Result<String, String> {
    let mut doc = read();
    let t = table(&mut doc, "theme");
    let cur = t.get("name").and_then(Item::as_str).unwrap_or("object").to_string();
    let next = if on {
        if perch_proto::themes::current_id(&cur) != "secondimpact" {
            t["before_impact"] = value(cur.as_str());
        }
        "secondimpact".to_string()
    } else {
        let back = t.get("before_impact").and_then(Item::as_str).filter(|s| !s.is_empty()).unwrap_or("object").to_string();
        t.remove("before_impact");
        back
    };
    t["name"] = value(next.as_str());
    write(&doc)?;
    Ok(next)
}

#[derive(Serialize, Clone, Debug)]
pub struct ThemeRow {
    pub id: String,
    pub title: String,
    pub about: String,
    pub custom: bool,
}

/// Your own themes: ~/.config/perch/themes/<name>.toml.
pub fn custom_theme(name: &str) -> Option<perch_proto::Theme> {
    let p = paths::config_dir().join("themes").join(format!("{name}.toml"));
    toml::from_str(&std::fs::read_to_string(p).ok()?).ok()
}

pub fn themes() -> Vec<ThemeRow> {
    let mut rows: Vec<ThemeRow> = perch_proto::themes::BUILTIN
        .iter()
        .filter(|b| !b.hidden)
        .map(|b| ThemeRow { id: b.id.into(), title: b.title.into(), about: b.about.into(), custom: false })
        .collect();
    let mut mine: Vec<String> = std::fs::read_dir(paths::config_dir().join("themes"))
        .map(|d| d.flatten().filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".toml")).map(String::from)).collect())
        .unwrap_or_default();
    mine.sort();
    for id in mine {
        if rows.iter().any(|r| r.id == id) || perch_proto::themes::BUILTIN.iter().any(|b| b.id == id) {
            continue;
        }
        rows.push(ThemeRow { title: id.clone(), about: format!("Yours: themes/{id}.toml"), id, custom: true });
    }
    rows
}

/// `[notes]`: where quick notes from the Car Thing are saved.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct NotesSettings {
    pub target: String,
    pub vault: String,
    pub folder: String,
    pub format: String,
    pub dir: String,
    pub apple_folder: String,
    pub heading: String,
}

pub fn notes() -> NotesSettings {
    let doc = read();
    let n = doc.get("notes");
    let s = |k: &str, d: &str| n.and_then(|t| t.get(k)).and_then(Item::as_str).unwrap_or(d).to_string();
    NotesSettings {
        target: s("target", "markdown"),
        vault: s("vault", ""),
        folder: s("folder", ""),
        format: s("format", ""),
        dir: s("dir", "~/Perch Notes"),
        apple_folder: s("apple_folder", "Perch"),
        heading: s("heading", ""),
    }
}

pub fn set_notes(n: &NotesSettings) -> Result<(), String> {
    let mut doc = read();
    let t = table(&mut doc, "notes");
    for (k, v) in [("target", &n.target), ("vault", &n.vault), ("folder", &n.folder), ("format", &n.format), ("dir", &n.dir), ("apple_folder", &n.apple_folder), ("heading", &n.heading)] {
        if v.trim().is_empty() && k != "target" {
            t.remove(k);
        } else {
            t[k] = value(v.trim());
        }
    }
    write(&doc)
}

#[derive(Serialize, Clone, Debug)]
pub struct Vault {
    pub path: String,
    pub name: String,
    /// The vault's own daily-notes settings.
    pub folder: String,
    pub format: String,
}

/// The vaults Obsidian knows about (its own list), with their daily-notes settings.
pub fn obsidian_vaults() -> Vec<Vault> {
    let list = paths::home().join("Library/Application Support/obsidian/obsidian.json");
    let v: serde_json::Value = std::fs::read_to_string(list).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let mut out: Vec<Vault> = v
        .get("vaults")
        .and_then(|x| x.as_object())
        .map(|m| {
            m.values()
                .filter_map(|e| e.get("path").and_then(|p| p.as_str()).map(String::from))
                .filter(|p| std::path::Path::new(p).is_dir())
                .map(|p| {
                    let dn: serde_json::Value = std::fs::read_to_string(std::path::Path::new(&p).join(".obsidian/daily-notes.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
                    let g = |k: &str| dn.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let name = std::path::Path::new(&p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    Vault { name, folder: g("folder"), format: g("format"), path: p }
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct VoiceSettings {
    pub enabled: bool,
    pub target: String,
    pub hotkey: String,
    pub hotkey_app: String,
    pub music_commands: bool,
}

pub fn voice() -> VoiceSettings {
    let doc = read();
    let v = doc.get("voice");
    let s = |k: &str, d: &str| v.and_then(|t| t.get(k)).and_then(Item::as_str).unwrap_or(d).to_string();
    let b = |k: &str, d: bool| v.and_then(|t| t.get(k)).and_then(Item::as_bool).unwrap_or(d);
    VoiceSettings {
        enabled: b("enabled", true),
        target: s("target", "auto"),
        hotkey: s("hotkey", ""),
        hotkey_app: s("hotkey_app", ""),
        music_commands: b("music_commands", true),
    }
}

pub fn set_voice(v: &VoiceSettings) -> Result<(), String> {
    let mut doc = read();
    let t = table(&mut doc, "voice");
    t["enabled"] = value(v.enabled);
    t["target"] = value(v.target.as_str());
    t["hotkey"] = value(v.hotkey.trim());
    t["hotkey_app"] = value(v.hotkey_app.as_str());
    t["music_commands"] = value(v.music_commands);
    write(&doc)
}

/// `[notifications]` in hub.toml: the hub-wide switches, and the Mac's sound for banners.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct NotifSettings {
    pub enabled: bool,
    pub requests: bool,
    /// "off", "reminders" (Perch's own) or "all".
    #[serde(default)]
    pub sound: String,
    #[serde(default)]
    pub sound_name: String,
    /// The alert sounds this Mac has (read only).
    #[serde(default)]
    pub sounds: Vec<String>,
}

pub fn notifications() -> NotifSettings {
    let doc = read();
    let b = |k: &str| doc.get("notifications").and_then(|t| t.get(k)).and_then(Item::as_bool).unwrap_or(true);
    let s = |k: &str, d: &str| doc.get("notifications").and_then(|t| t.get(k)).and_then(Item::as_str).unwrap_or(d).to_string();
    let mut sounds: Vec<String> = std::fs::read_dir("/System/Library/Sounds")
        .map(|d| d.flatten().filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".aiff")).map(str::to_string)).collect())
        .unwrap_or_default();
    sounds.sort();
    NotifSettings { enabled: b("enabled"), requests: b("requests"), sound: s("sound", "off"), sound_name: s("sound_name", "Glass"), sounds }
}

pub fn set_notifications(n: &NotifSettings) -> Result<(), String> {
    let mut doc = read();
    let t = table(&mut doc, "notifications");
    t["enabled"] = value(n.enabled);
    t["requests"] = value(n.requests);
    if ["off", "reminders", "all"].contains(&n.sound.as_str()) {
        t["sound"] = value(n.sound.as_str());
    }
    if !n.sound_name.is_empty() && n.sound_name.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ') {
        t["sound_name"] = value(n.sound_name.as_str());
    }
    write(&doc)
}

/// Play one of macOS's alert sounds here, to choose one.
pub fn play_sound(name: &str) -> Result<(), String> {
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ') {
        return Err("no such sound".into());
    }
    let path = format!("/System/Library/Sounds/{name}.aiff");
    std::process::Command::new("afplay").arg(&path).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Dictation apps installed on this Mac, and whether they're running.
pub fn dictation_apps() -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for (name, bundle, proc_) in [("Hex", "Hex.app", "hex"), ("Wispr Flow", "Wispr Flow.app", "Wispr Flow"), ("superwhisper", "superwhisper.app", "superwhisper")] {
        if std::path::Path::new("/Applications").join(bundle).exists() {
            let running = std::process::Command::new("pgrep").args(["-xq", proc_]).status().is_ok_and(|s| s.success());
            out.push((name.to_string(), running));
        }
    }
    out
}

pub fn set_flag(section: &str, on: bool) -> Result<(), String> {
    let mut doc = read();
    table(&mut doc, section)["enabled"] = value(on);
    write(&doc)
}

// ------------------------------------------------------------------------- modules

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Manifest {
    pub name: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// "module" (a process the hub runs) or "hook" (wired into another tool).
    #[serde(default = "d_kind")]
    pub kind: String,
    /// Script relative to the module folder, run with python3.
    #[serde(default)]
    pub script: String,
    #[serde(default)]
    pub env: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub setup: String,
    /// "agents" for modules that belong on the Agents page.
    #[serde(default)]
    pub group: String,
    #[serde(skip_deserializing)]
    pub dir: String,
}

fn d_kind() -> String {
    "module".into()
}

#[derive(Serialize, Clone, Debug)]
pub struct ModuleState {
    #[serde(flatten)]
    pub manifest: Manifest,
    pub configured: bool,
    pub enabled: bool,
}

pub fn catalog() -> Vec<Manifest> {
    let root = paths::root().join("modules");
    let mut out = Vec::new();
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&root).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    dirs.sort();
    for d in dirs {
        let Ok(text) = std::fs::read_to_string(d.join("module.json")) else { continue };
        match serde_json::from_str::<Manifest>(&text) {
            Ok(mut m) => {
                m.dir = d.display().to_string();
                out.push(m);
            }
            Err(e) => eprintln!("perch-app: {}: {e}", d.display()),
        }
    }
    out
}

fn modules_mut(doc: &mut DocumentMut) -> &mut ArrayOfTables {
    if doc.get("module").and_then(Item::as_array_of_tables).is_none() {
        doc["module"] = Item::ArrayOfTables(ArrayOfTables::new());
    }
    doc["module"].as_array_of_tables_mut().expect("module array")
}

pub fn modules() -> Vec<ModuleState> {
    let doc = read();
    let configured: Vec<(String, bool)> = doc
        .get("module")
        .and_then(Item::as_array_of_tables)
        .map(|a| {
            a.iter()
                .filter_map(|t| Some((t.get("name")?.as_str()?.to_string(), t.get("enabled").and_then(Item::as_bool).unwrap_or(true))))
                .collect()
        })
        .unwrap_or_default();
    catalog()
        .into_iter()
        .map(|m| {
            let c = configured.iter().find(|(n, _)| *n == m.name);
            ModuleState { configured: c.is_some(), enabled: c.is_some_and(|(_, e)| *e), manifest: m }
        })
        .collect()
}

/// Turn a module on or off in hub.toml, adding its `[[module]]` entry the first time.
/// A module's environment from hub.toml (falling back to its module.json defaults).
pub fn module_env(name: &str) -> std::collections::BTreeMap<String, String> {
    let mut out = catalog().into_iter().find(|m| m.name == name).map(|m| m.env).unwrap_or_default();
    let doc = read();
    if let Some(t) = doc.get("module").and_then(Item::as_array_of_tables).and_then(|a| a.iter().find(|t| t.get("name").and_then(Item::as_str) == Some(name))) {
        if let Some(env) = t.get("env").and_then(Item::as_inline_table) {
            for (k, v) in env.iter() {
                if let Some(s) = v.as_str() {
                    out.insert(k.to_string(), s.to_string());
                }
            }
        }
    }
    out
}

/// Set one environment value for a module, switching it on if it isn't in hub.toml yet.
pub fn set_module_env(name: &str, key: &str, val: &str) -> Result<(), String> {
    let present = read().get("module").and_then(Item::as_array_of_tables).is_some_and(|a| a.iter().any(|t| t.get("name").and_then(Item::as_str) == Some(name)));
    if !present {
        set_module(name, true)?;
    }
    let mut doc = read();
    let mods = modules_mut(&mut doc);
    let t = mods.iter_mut().find(|t| t.get("name").and_then(Item::as_str) == Some(name)).ok_or("module missing")?;
    if !t.contains_key("env") {
        t["env"] = value(InlineTable::new());
    }
    if let Some(env) = t["env"].as_inline_table_mut() {
        env.insert(key, val.trim().into());
    }
    write(&doc)
}

pub fn set_module(name: &str, on: bool) -> Result<(), String> {
    let m = catalog().into_iter().find(|m| m.name == name).ok_or_else(|| format!("unknown module {name}"))?;
    if m.kind != "module" {
        return Err(format!("{} isn't run by the hub", m.title));
    }
    let mut doc = read();
    let mods = modules_mut(&mut doc);
    let existing = mods.iter().position(|t| t.get("name").and_then(Item::as_str) == Some(name));
    if let Some(i) = existing {
        if let Some(t) = mods.get_mut(i) {
            t["enabled"] = value(on);
        }
    } else if on {
        let mut t = Table::new();
        t["name"] = value(name);
        let mut cmd = Array::new();
        cmd.push(paths::python().display().to_string());
        cmd.push(PathBuf::from(&m.dir).join(&m.script).display().to_string());
        t["command"] = value(cmd);
        if !m.env.is_empty() {
            let mut env = InlineTable::new();
            for (k, v) in &m.env {
                env.insert(k, v.as_str().into());
            }
            t["env"] = value(env);
        }
        t["enabled"] = value(true);
        mods.push(t);
    }
    write(&doc)
}
