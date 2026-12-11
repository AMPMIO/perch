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
    pub sysmon: bool,
    pub voice: bool,
}

pub fn settings() -> Settings {
    let doc = read();
    Settings {
        order: strings(&doc, "order"),
        presets: strings(&doc, "presets"),
        accent: doc.get("theme").and_then(|t| t.get("accent")).and_then(Item::as_str).unwrap_or("").to_string(),
        sysmon: doc.get("sysmon").and_then(|t| t.get("enabled")).and_then(Item::as_bool).unwrap_or(true),
        voice: doc.get("voice").and_then(|t| t.get("enabled")).and_then(Item::as_bool).unwrap_or(true),
    }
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
