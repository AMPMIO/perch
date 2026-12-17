//! The Agents page: agent CLIs on this Mac, signing in and opening them in Terminal, which of
//! them have a face on the Bots screen (~/.config/perch/bots.toml), and the `perch` command.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use toml_edit::{value, Array, ArrayOfTables, DocumentMut, Item, Table};

use crate::paths;

struct Known {
    id: &'static str,
    title: &'static str,
    about: &'static str,
    bin: &'static str,
    signin: &'static str,
    install: &'static str,
    docs: &'static str,
    /// How the Bots module runs it: a kind it knows, or "acp"/"command" with a command line.
    kind: &'static str,
    command: &'static [&'static str],
}

const KNOWN: &[Known] = &[
    Known { id: "claude", title: "Claude Code", about: "Anthropic’s coding agent. Talks to you on the Bots screen and asks permission there.", bin: "claude", signin: "claude auth login", install: "npm install -g @anthropic-ai/claude-code", docs: "", kind: "claude", command: &[] },
    Known { id: "hermes", title: "Hermes", about: "Nous Research’s agent, over ACP: one live session, tool approvals on the device.", bin: "hermes", signin: "hermes setup", install: "", docs: "https://github.com/NousResearch/hermes-agent", kind: "hermes", command: &[] },
    Known { id: "grok", title: "Grok Build", about: "xAI’s coding agent CLI (grok), over ACP. Not Grok Bot: that one is below.", bin: "grok", signin: "grok login", install: "", docs: "", kind: "grok", command: &[] },
    Known { id: "gemini", title: "Gemini CLI", about: "Google’s agent, over ACP.", bin: "gemini", signin: "gemini", install: "npm install -g @google/gemini-cli", docs: "", kind: "acp", command: &["gemini", "--experimental-acp"] },
    Known { id: "codex", title: "Codex", about: "OpenAI’s coding agent, one answer per question.", bin: "codex", signin: "codex login", install: "npm install -g @openai/codex", docs: "", kind: "command", command: &["codex", "exec", "--skip-git-repo-check", "{text}"] },
];

/// The ones the Bots module shows without a bots.toml.
const DEFAULT_BOTS: [&str; 3] = ["hermes", "claude", "grok"];

#[derive(Serialize, Clone, Debug)]
pub struct AgentRow {
    pub id: String,
    pub title: String,
    pub about: String,
    /// Where it's installed ("" = not found on your PATH).
    pub path: String,
    pub version: String,
    pub signin: String,
    pub install: String,
    pub docs: String,
    /// Has a face on the Bots screen.
    pub on_bots: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct AgentsState {
    pub agents: Vec<AgentRow>,
    /// bots.toml exists (otherwise the Bots screen shows its defaults).
    pub custom: bool,
    pub bots_file: String,
    pub cli: CliState,
}

#[derive(Serialize, Clone, Debug)]
pub struct CliState {
    pub installed: bool,
    pub path: String,
    pub on_path: bool,
    /// zsh passes `perch play https://…?v=…` through without quotes (alias perch='noglob perch').
    pub noglob: bool,
}

static FOUND: Mutex<Option<(Instant, Vec<(String, String, String)>)>> = Mutex::new(None);

/// (id, path, version) for every known CLI, from one login shell (your PATH, not launchd's).
fn detect(refresh: bool) -> Vec<(String, String, String)> {
    if let Ok(g) = FOUND.lock() {
        if let Some((at, v)) = g.as_ref() {
            if !refresh && at.elapsed() < Duration::from_secs(120) {
                return v.clone();
            }
        }
    }
    let mut script = String::new();
    for k in KNOWN {
        script.push_str(&format!("p=$(command -v {b} 2>/dev/null); v=''; [ -n \"$p\" ] && v=$({b} --version 2>/dev/null </dev/null | head -1); printf '%s\\t%s\\t%s\\n' {id} \"$p\" \"$v\"\n", b = k.bin, id = k.id));
    }
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let out = run_with_timeout(Command::new(shell).args(["-ilc", &script]), Duration::from_secs(25));
    let rows: Vec<(String, String, String)> = out
        .lines()
        .filter_map(|l| {
            let mut p = l.splitn(3, '\t');
            let (id, path, ver) = (p.next()?, p.next()?, p.next().unwrap_or(""));
            KNOWN.iter().any(|k| k.id == id).then(|| (id.to_string(), path.trim().to_string(), ver.trim().to_string()))
        })
        .collect();
    if let Ok(mut g) = FOUND.lock() {
        *g = Some((Instant::now(), rows.clone()));
    }
    rows
}

fn run_with_timeout(cmd: &mut Command, limit: Duration) -> String {
    let Ok(mut child) = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { return String::new() };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                break;
            }
        }
    }
    child.wait_with_output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

pub fn bots_file() -> PathBuf {
    paths::config_dir().join("bots.toml")
}

fn read_bots() -> Option<DocumentMut> {
    std::fs::read_to_string(bots_file()).ok()?.parse().ok()
}

fn matches(t: &Table, k: &Known) -> bool {
    let kind = t.get("kind").and_then(Item::as_str).unwrap_or("");
    if matches!(k.kind, "acp" | "command") {
        let first = t.get("command").and_then(Item::as_array).and_then(|a| a.get(0)).and_then(|v| v.as_str()).unwrap_or("");
        kind == k.kind && first == k.bin
    } else {
        kind == k.kind && t.get("host").is_none()
    }
}

pub fn state(refresh: bool) -> AgentsState {
    let found = detect(refresh);
    let doc = read_bots();
    let agents = KNOWN
        .iter()
        .map(|k| {
            let (path, version) = found.iter().find(|f| f.0 == k.id).map(|f| (f.1.clone(), f.2.clone())).unwrap_or_default();
            let on_bots = match &doc {
                Some(d) => d.get("bot").and_then(Item::as_array_of_tables).is_some_and(|a| a.iter().any(|t| matches(t, k))),
                None => DEFAULT_BOTS.contains(&k.id) && !path.is_empty(),
            };
            AgentRow {
                id: k.id.into(),
                title: k.title.into(),
                about: k.about.into(),
                path,
                version,
                signin: k.signin.into(),
                install: k.install.into(),
                docs: k.docs.into(),
                on_bots,
            }
        })
        .collect();
    AgentsState { agents, custom: doc.is_some(), bots_file: bots_file().display().to_string(), cli: cli_state() }
}

fn bot_table(k: &Known) -> Table {
    let mut t = Table::new();
    t["name"] = value(k.title);
    t["kind"] = value(k.kind);
    if !k.command.is_empty() {
        let mut a = Array::new();
        for c in k.command {
            a.push(*c);
        }
        t["command"] = value(a);
    }
    t
}

const HEADER: &str = "# Agents on Perch's Bots screen, in order. Perch for Mac's Agents page edits this file;\n# your own entries and keys (host, cwd, color, speak...) are kept. See modules/bots/bots.py.\n\n";

/// Add or remove an agent's face on the Bots screen. Without a bots.toml yet, it starts from
/// what the Bots screen shows by default, so nothing else changes.
pub fn set_bot(id: &str, on: bool) -> Result<(), String> {
    let k = KNOWN.iter().find(|k| k.id == id).ok_or("unknown agent")?;
    let mut doc = match read_bots() {
        Some(d) => d,
        None => {
            let found = detect(false);
            let mut d: DocumentMut = HEADER.parse().map_err(|e| format!("{e}"))?;
            let mut arr = ArrayOfTables::new();
            for kk in KNOWN.iter().filter(|kk| DEFAULT_BOTS.contains(&kk.id) && found.iter().any(|f| f.0 == kk.id && !f.1.is_empty())) {
                arr.push(bot_table(kk));
            }
            d["bot"] = Item::ArrayOfTables(arr);
            d
        }
    };
    if !doc.contains_array_of_tables("bot") {
        doc["bot"] = Item::ArrayOfTables(ArrayOfTables::new());
    }
    let arr = doc["bot"].as_array_of_tables_mut().ok_or("bots.toml: `bot` isn't a list of [[bot]] tables")?;
    if on {
        if !arr.iter().any(|t| matches(t, k)) {
            arr.push(bot_table(k));
        }
    } else {
        arr.retain(|t| !matches(t, k));
    }
    std::fs::create_dir_all(paths::config_dir()).map_err(|e| e.to_string())?;
    let p = bots_file();
    if p.exists() {
        let _ = std::fs::copy(&p, p.with_extension("toml.bak"));
    }
    std::fs::write(&p, doc.to_string()).map_err(|e| e.to_string())
}

// ------------------------------------------------------------------ other connections

#[derive(Serialize, Clone, Debug)]
pub struct Remote {
    pub name: String,
    pub kind: String,
    pub host: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct GrokBotRow {
    pub name: String,
    pub pinned: bool,
    pub on: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct Connections {
    /// Agents on other machines (a [[bot]] with host).
    pub remote: Vec<Remote>,
    /// ssh Host aliases and Tailscale machines to pick from.
    pub hosts: Vec<String>,
    pub herdr_installed: bool,
    pub herdr_on: bool,
    pub grokbot_installed: bool,
    /// "app" or "slack" ("" = off)
    pub grokbot_via: String,
    pub grokbots: Vec<GrokBotRow>,
    /// Bots reached through Slack (any platform's bot that's a member there).
    pub slack: Vec<SlackRow>,
    pub slack_token_set: bool,
    /// Herdr sessions on the Bots screen: "busy" (working or waiting for you) or "all".
    pub herdr_show: String,
    /// Agents in your Ando workspace that are on the Bots screen.
    pub ando: Vec<AndoRow>,
    pub ando_key_set: bool,
}

#[derive(Serialize, serde::Deserialize, Clone, Debug)]
pub struct AndoRow {
    pub name: String,
    /// Its workspace membership id in Ando.
    pub agent: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct SlackRow {
    pub name: String,
    pub about: String,
    pub channel: String,
    pub bot_user: String,
}

/// A bot reached through Slack: `kind = "slack"`, or the older Grok Bot `via = "slack"`.
fn is_slack(t: &Table) -> bool {
    s(t, "kind") == "slack" || (s(t, "kind") == "grokbot" && s(t, "via") == "slack")
}

fn bot_tables(doc: &Option<DocumentMut>) -> Vec<Table> {
    doc.as_ref()
        .and_then(|d| d.get("bot"))
        .and_then(Item::as_array_of_tables)
        .map(|a| a.iter().cloned().collect())
        .unwrap_or_default()
}

fn s(t: &Table, k: &str) -> String {
    t.get(k).and_then(Item::as_str).unwrap_or("").to_string()
}

/// ssh Host aliases (no wildcards) and Tailscale machine names.
fn hosts() -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_to_string(paths::home().join(".ssh/config"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.trim().strip_prefix("Host ").or_else(|| l.trim().strip_prefix("host ")))
        .flat_map(|l| l.split_whitespace().map(str::to_string).collect::<Vec<_>>())
        .filter(|h| !h.contains('*') && !h.contains('?'))
        .collect();
    let ts = ["/Applications/Tailscale.app/Contents/MacOS/Tailscale", "/opt/homebrew/bin/tailscale", "/usr/local/bin/tailscale"]
        .into_iter()
        .find(|p| std::path::Path::new(p).exists());
    if let Some(ts) = ts {
        let json = run_with_timeout(Command::new(ts).args(["status", "--json"]), Duration::from_secs(5));
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&json) {
            for p in v.get("Peer").and_then(|p| p.as_object()).map(|o| o.values().cloned().collect::<Vec<_>>()).unwrap_or_default() {
                if let Some(n) = p.get("HostName").and_then(|n| n.as_str()) {
                    let n = n.to_lowercase().replace(' ', "-");
                    if !out.contains(&n) {
                        out.push(n);
                    }
                }
            }
        }
    }
    out
}

pub fn connections() -> Connections {
    let doc = read_bots();
    let tables = bot_tables(&doc);
    let remote = tables
        .iter()
        .filter(|t| !s(t, "host").is_empty())
        .map(|t| Remote { name: s(t, "name"), kind: s(t, "kind"), host: s(t, "host") })
        .collect();
    let herdr_installed = paths::home().join(".local/bin/herdr-core").exists();
    let herdr_on = match &doc {
        Some(_) => tables.iter().any(|t| s(t, "kind") == "herdr"),
        None => herdr_installed,
    };
    let grok = tables.iter().find(|t| s(t, "kind") == "grokbot");
    let via = grok.map(|t| { let v = s(t, "via"); if v.is_empty() { "app".to_string() } else { v } }).unwrap_or_default();
    let cached: Vec<serde_json::Value> = std::fs::read_to_string(paths::config_dir().join("grokbot-bots.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let want: Vec<String> = grok
        .and_then(|t| t.get("bots"))
        .map(|b| match b.as_str() {
            Some("all") => cached.iter().filter_map(|x| x.get("name")?.as_str().map(str::to_string)).collect(),
            Some("pinned") => cached.iter().filter(|x| x.get("pinned").and_then(|p| p.as_bool()) == Some(true)).filter_map(|x| x.get("name")?.as_str().map(str::to_string)).collect(),
            _ => b.as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default(),
        })
        .unwrap_or_default();
    let grokbots = cached
        .iter()
        .filter_map(|x| {
            let name = x.get("name")?.as_str()?.to_string();
            Some(GrokBotRow { on: via == "app" && want.contains(&name), pinned: x.get("pinned").and_then(|p| p.as_bool()).unwrap_or(false), name })
        })
        .collect();
    let slack = tables
        .iter()
        .filter(|t| is_slack(t))
        .map(|t| SlackRow {
            name: s(t, "name"),
            about: { let a = s(t, "about"); if a.is_empty() && s(t, "kind") == "grokbot" { "Grok Bot".into() } else { a } },
            channel: s(t, "channel"),
            bot_user: s(t, "bot_user"),
        })
        .collect();
    Connections {
        remote,
        hosts: hosts(),
        herdr_installed,
        herdr_on,
        grokbot_installed: std::path::Path::new("/Applications/Grok Bot.app").exists(),
        grokbot_via: via,
        grokbots,
        slack,
        slack_token_set: !crate::config::module_env("bots").get("PERCH_SLACK_TOKEN").map(String::as_str).unwrap_or("").is_empty(),
        herdr_show: tables.iter().find(|t| s(t, "kind") == "herdr").map(|t| s(t, "show")).filter(|v| v == "all").unwrap_or_else(|| "busy".into()),
        ando: tables.iter().filter(|t| s(t, "kind") == "ando").map(|t| AndoRow { name: s(t, "name"), agent: s(t, "agent") }).collect(),
        ando_key_set: !ando_key().is_empty(),
    }
}

/// Which Herdr sessions get a face: "busy" (working or waiting for you, the default) or "all".
pub fn set_herdr_show(show: &str) -> Result<(), String> {
    let mut doc = bots_doc()?;
    let arr = bots_arr(&mut doc)?;
    for t in arr.iter_mut().filter(|t| s(t, "kind") == "herdr") {
        if show == "all" {
            t["show"] = value("all");
        } else {
            t.remove("show");
        }
    }
    save_bots(&doc)
}

fn ando_key() -> String {
    crate::config::module_env("bots").get("PERCH_ANDO_KEY").cloned().unwrap_or_default()
}

/// Your Ando API key (a personal key from Ando's Developer page), kept in the Bots module's
/// options like the Slack token.
pub fn set_ando_key(key: &str) -> Result<(), String> {
    let k = key.trim();
    if !k.is_empty() && !k.starts_with("ando_") {
        return Err("That doesn't look like an Ando key (they start with ando_sk_)".into());
    }
    crate::config::set_module_env("bots", "PERCH_ANDO_KEY", k)
}

/// The agents in your Ando workspace, asked from Ando with your key.
pub fn ando_agents() -> Result<Vec<AndoRow>, String> {
    let key = ando_key();
    if key.is_empty() {
        return Err("Add your Ando key first".into());
    }
    // the key goes to curl on its stdin, not on the command line
    let mut c = Command::new("curl")
        .args(["-sS", "--max-time", "15", "-K", "-", "https://api.ando.so/v1/agents?status=active"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    {
        use std::io::Write;
        let cfg = format!("header = \"x-api-key: {}\"\nheader = \"Accept: application/json\"\n", key.replace('"', ""));
        c.stdin.take().ok_or("curl")?.write_all(cfg.as_bytes()).map_err(|e| e.to_string())?;
    }
    let out = c.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("Couldn't reach Ando: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|_| "Ando sent something unexpected".to_string())?;
    if let Some(e) = v.get("error") {
        let msg = e.get("message").and_then(|m| m.as_str()).or_else(|| e.as_str()).unwrap_or("refused");
        return Err(format!("Ando: {msg}"));
    }
    let items = v.pointer("/data/items").or_else(|| v.get("items")).and_then(|i| i.as_array()).cloned().unwrap_or_default();
    Ok(items
        .iter()
        .filter_map(|a| {
            Some(AndoRow { name: a.get("display_name")?.as_str()?.to_string(), agent: a.get("id")?.as_str()?.to_string() })
        })
        .collect())
}

/// Which Ando agents get a face on the Bots screen.
pub fn set_ando(agents: Vec<AndoRow>) -> Result<(), String> {
    let mut doc = bots_doc()?;
    let arr = bots_arr(&mut doc)?;
    arr.retain(|t| s(t, "kind") != "ando");
    for a in agents.into_iter().filter(|a| !a.agent.trim().is_empty()) {
        let mut t = Table::new();
        t["name"] = value(a.name.trim());
        t["kind"] = value("ando");
        t["agent"] = value(a.agent.trim());
        t["token_env"] = value("PERCH_ANDO_KEY");
        arr.push(t);
    }
    save_bots(&doc)
}

/// bots.toml as a document, starting from the Bots screen's defaults when it doesn't exist yet.
fn bots_doc() -> Result<DocumentMut, String> {
    if let Some(d) = read_bots() {
        return Ok(d);
    }
    let found = detect(false);
    let mut d: DocumentMut = HEADER.parse().map_err(|e| format!("{e}"))?;
    let mut arr = ArrayOfTables::new();
    for kk in KNOWN.iter().filter(|kk| DEFAULT_BOTS.contains(&kk.id) && found.iter().any(|f| f.0 == kk.id && !f.1.is_empty())) {
        arr.push(bot_table(kk));
    }
    if paths::home().join(".local/bin/herdr-core").exists() {
        let mut t = Table::new();
        t["kind"] = value("herdr");
        arr.push(t);
    }
    d["bot"] = Item::ArrayOfTables(arr);
    Ok(d)
}

fn save_bots(doc: &DocumentMut) -> Result<(), String> {
    std::fs::create_dir_all(paths::config_dir()).map_err(|e| e.to_string())?;
    let p = bots_file();
    if p.exists() {
        let _ = std::fs::copy(&p, p.with_extension("toml.bak"));
    }
    std::fs::write(&p, doc.to_string()).map_err(|e| e.to_string())
}

fn bots_arr(doc: &mut DocumentMut) -> Result<&mut ArrayOfTables, String> {
    if !doc.contains_array_of_tables("bot") {
        doc["bot"] = Item::ArrayOfTables(ArrayOfTables::new());
    }
    doc["bot"].as_array_of_tables_mut().ok_or_else(|| "bots.toml: `bot` isn't a list of [[bot]] tables".to_string())
}

/// An agent on another machine, run over ssh (Hermes or Claude Code installed there).
pub fn remote_add(name: &str, kind: &str, host: &str) -> Result<(), String> {
    let (name, host) = (name.trim(), host.trim());
    if name.is_empty() || host.is_empty() || host.starts_with('-') || host.contains(char::is_whitespace) {
        return Err("Give it a name and a machine".into());
    }
    if !matches!(kind, "hermes" | "claude") {
        return Err("Hermes or Claude Code".into());
    }
    let mut doc = bots_doc()?;
    let arr = bots_arr(&mut doc)?;
    arr.retain(|t| s(t, "name") != name);
    let mut t = Table::new();
    t["name"] = value(name);
    t["kind"] = value(kind);
    t["host"] = value(host);
    arr.push(t);
    save_bots(&doc)
}

pub fn remote_remove(name: &str) -> Result<(), String> {
    let mut doc = bots_doc()?;
    bots_arr(&mut doc)?.retain(|t| !(s(t, "name") == name && !s(t, "host").is_empty()));
    save_bots(&doc)
}

/// Can this Mac reach `host` over ssh without a password, and is the agent there? In words.
pub fn remote_check(host: &str, kind: &str) -> String {
    if host.is_empty() || host.starts_with('-') || host.contains(char::is_whitespace) {
        return "Pick a machine".into();
    }
    let bin = if kind == "claude" { "claude" } else { "hermes" };
    let script = format!(r#"export PATH="$HOME/.local/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"; command -v {bin} >/dev/null && {bin} --version 2>/dev/null | head -1 || echo MISSING"#);
    let out = Command::new("ssh")
        .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=8", "-o", "StrictHostKeyChecking=yes", host, &script])
        .stdin(Stdio::null())
        .output();
    match out {
        Err(e) => format!("Couldn't run ssh: {e}"),
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr);
            let text = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if err.contains("Permission denied") {
                format!("{host} doesn’t accept this Mac’s SSH key yet. On {host}, add the line from ~/.ssh/*.pub on this Mac to ~/.ssh/authorized_keys (and turn on Remote Login).")
            } else if err.contains("Host key verification failed") || err.contains("No ED25519 host key") {
                format!("This Mac doesn’t know {host}’s key yet: run ssh {host} once in Terminal and answer yes.")
            } else if err.contains("Could not resolve") || err.contains("timed out") || err.contains("No route") {
                format!("Can’t reach {host}: is it on and on the same network or tailnet?")
            } else if text.contains("MISSING") {
                format!("Reached {host}, but {bin} isn’t installed there (or not on its PATH).")
            } else if o.status.success() {
                format!("OK: {} on {host}", if text.is_empty() { bin.to_string() } else { text })
            } else {
                err.lines().last().unwrap_or("ssh failed").to_string()
            }
        }
    }
}

pub fn set_herdr(on: bool) -> Result<(), String> {
    let mut doc = bots_doc()?;
    let arr = bots_arr(&mut doc)?;
    arr.retain(|t| s(t, "kind") != "herdr");
    if on {
        let mut t = Table::new();
        t["kind"] = value("herdr");
        arr.push(t);
    }
    save_bots(&doc)
}

/// Which of your Grok Bots get a face, through the app ([] turns the app connection off).
pub fn set_grokbots(names: Vec<String>) -> Result<(), String> {
    let mut doc = bots_doc()?;
    let arr = bots_arr(&mut doc)?;
    arr.retain(|t| !(s(t, "kind") == "grokbot" && s(t, "via") != "slack" && s(t, "name").is_empty()));
    if !names.is_empty() {
        let mut t = Table::new();
        t["kind"] = value("grokbot");
        t["via"] = value("app");
        let mut a = Array::new();
        for n in names {
            a.push(n);
        }
        t["bots"] = value(a);
        arr.push(t);
    }
    save_bots(&doc)
}

/// A Grok Bot (or any bot) in Slack: where it is, its user id, and your token (kept in the
/// Bots module's options, not in bots.toml). An empty channel removes it.
/// A bot that answers in Slack (Grok Bot, Hermes, Claude or anything else that's a member
/// there): Perch posts in `channel`, mentioning `bot_user`, and reads its replies.
pub fn slack_add(name: &str, about: &str, channel: &str, bot_user: &str) -> Result<(), String> {
    let id = |v: &str| v.chars().all(|c| c.is_ascii_alphanumeric());
    let (name, about, channel, bot_user) = (name.trim(), about.trim(), channel.trim(), bot_user.trim());
    if name.is_empty() {
        return Err("Give it a name for the Bots screen".into());
    }
    if channel.is_empty() || !id(channel) {
        return Err("The channel or DM id, like C0123ABCD or D0123ABCD (in Slack: the channel's details, at the bottom)".into());
    }
    if !id(bot_user) {
        return Err("The bot's member id, like U0123ABCD (its profile, ⋮, Copy member ID)".into());
    }
    let mut doc = bots_doc()?;
    let arr = bots_arr(&mut doc)?;
    arr.retain(|t| !(is_slack(t) && s(t, "name") == name));
    let mut t = Table::new();
    t["name"] = value(name);
    t["kind"] = value("slack");
    if !about.is_empty() {
        t["about"] = value(about);
    }
    t["channel"] = value(channel);
    if !bot_user.is_empty() {
        t["bot_user"] = value(bot_user);
    }
    t["token_env"] = value("PERCH_SLACK_TOKEN");
    arr.push(t);
    save_bots(&doc)
}

pub fn slack_remove(name: &str) -> Result<(), String> {
    let mut doc = bots_doc()?;
    bots_arr(&mut doc)?.retain(|t| !(is_slack(t) && s(t, "name") == name));
    save_bots(&doc)
}

/// The Slack user token every Slack bot uses, kept in the Bots module's options.
pub fn slack_token(token: &str) -> Result<(), String> {
    crate::config::set_module_env("bots", "PERCH_SLACK_TOKEN", token.trim())
}

/// A machine for ssh: a `Host` entry in ~/.ssh/config with its address, user and port, so it
/// can be picked by name. The file is backed up first.
pub fn ssh_host_add(alias: &str, address: &str, user: &str, port: &str) -> Result<(), String> {
    let plain = |v: &str, extra: &[char]| !v.is_empty() && !v.starts_with('-') && v.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c) || extra.contains(&c));
    let (alias, address, user, port) = (alias.trim(), address.trim(), user.trim(), port.trim());
    if !plain(alias, &[]) {
        return Err("A short name for the machine: letters, digits, dots and dashes".into());
    }
    if !plain(address, &[':']) {
        return Err("Its address: a hostname or an IP address".into());
    }
    if !user.is_empty() && !plain(user, &[]) {
        return Err("Your user name on it (letters, digits, dots and dashes)".into());
    }
    if !port.is_empty() && port.parse::<u16>().map_or(true, |p| p == 0) {
        return Err("The port is a number (leave it empty for 22)".into());
    }
    if hosts().iter().any(|h| h == alias) {
        return Err(format!("There's already a machine called {alias}"));
    }
    let dir = paths::home().join(".ssh");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let p = dir.join("config");
    let old = std::fs::read_to_string(&p).unwrap_or_default();
    if p.exists() {
        std::fs::copy(&p, dir.join("config.perch-backup")).map_err(|e| e.to_string())?;
    }
    let mut block = format!("# added by Perch for Mac\nHost {alias}\n    HostName {address}\n");
    if !user.is_empty() {
        block += &format!("    User {user}\n");
    }
    if !port.is_empty() {
        block += &format!("    Port {port}\n");
    }
    let text = if old.trim().is_empty() { block } else { format!("{}\n\n{block}", old.trim_end()) };
    std::fs::write(&p, text).map_err(|e| e.to_string())?;
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
    Ok(())
}

/// Let a machine in your ssh config accept this Mac's key: in Terminal, make a key if there's
/// none, then ssh-copy-id (it asks for the machine's password once).
pub fn ssh_key_setup(host: &str) -> Result<(), String> {
    if !hosts().iter().any(|h| h == host) {
        return Err("Pick a machine from the list".into());
    }
    let cmd = format!("[ -f ~/.ssh/id_ed25519.pub ] || [ -f ~/.ssh/id_rsa.pub ] || ssh-keygen -t ed25519; ssh-copy-id {host}");
    let script = format!("tell application \"Terminal\"\nactivate\ndo script \"{}\"\nend tell", cmd.replace('\\', "\\\\").replace('"', "\\\""));
    let ok = Command::new("osascript").arg("-e").arg(script).status().map_err(|e| e.to_string())?.success();
    if ok { Ok(()) } else { Err("Couldn't open Terminal (macOS may ask to let Perch control Terminal)".into()) }
}

pub fn set_grok_slack(name: &str, channel: &str, bot_user: &str, token: Option<String>) -> Result<(), String> {
    let mut doc = bots_doc()?;
    let arr = bots_arr(&mut doc)?;
    arr.retain(|t| !(s(t, "kind") == "grokbot" && s(t, "via") == "slack"));
    if !channel.trim().is_empty() {
        let mut t = Table::new();
        t["name"] = value(if name.trim().is_empty() { "Grok Bot" } else { name.trim() });
        t["kind"] = value("grokbot");
        t["via"] = value("slack");
        t["channel"] = value(channel.trim());
        if !bot_user.trim().is_empty() {
            t["bot_user"] = value(bot_user.trim());
        }
        t["token_env"] = value("PERCH_SLACK_TOKEN");
        arr.push(t);
    }
    save_bots(&doc)?;
    if let Some(tok) = token.filter(|t| !t.trim().is_empty()) {
        crate::config::set_module_env("bots", "PERCH_SLACK_TOKEN", tok.trim())?;
    }
    Ok(())
}

/// Open bots.toml in your text editor, writing the current setup into it first if it's new.
pub fn edit_bots() -> Result<(), String> {
    if read_bots().is_none() {
        let found = detect(false);
        if let Some(first) = KNOWN.iter().find(|k| DEFAULT_BOTS.contains(&k.id) && found.iter().any(|f| f.0 == k.id && !f.1.is_empty())) {
            set_bot(first.id, true)?;
        } else {
            std::fs::create_dir_all(paths::config_dir()).map_err(|e| e.to_string())?;
            std::fs::write(bots_file(), HEADER).map_err(|e| e.to_string())?;
        }
    }
    Command::new("open").arg("-t").arg(bots_file()).status().map_err(|e| e.to_string())?;
    Ok(())
}

/// Run an agent's sign-in, install or the agent itself in a new Terminal window. Only the
/// commands listed above, never text from the page.
pub fn terminal(id: &str, action: &str) -> Result<(), String> {
    let k = KNOWN.iter().find(|k| k.id == id).ok_or("unknown agent")?;
    let cmd = match action {
        "signin" => k.signin,
        "install" if !k.install.is_empty() => k.install,
        "open" => k.bin,
        _ => return Err("nothing to run".into()),
    };
    let script = format!("tell application \"Terminal\"\nactivate\ndo script \"{}\"\nend tell", cmd.replace('\\', "\\\\").replace('"', "\\\""));
    let ok = Command::new("osascript").arg("-e").arg(script).status().map_err(|e| e.to_string())?.success();
    if !ok {
        return Err("Couldn't open Terminal (macOS may ask to let Perch control Terminal)".into());
    }
    if let Ok(mut g) = FOUND.lock() {
        *g = None; // installs and sign-ins change what's found
    }
    Ok(())
}

fn cli_link() -> PathBuf {
    paths::home().join(".local/bin/perch")
}

pub fn cli_state() -> CliState {
    let link = cli_link();
    let on_path = std::env::var("PATH").unwrap_or_default().split(':').any(|p| p.ends_with("/.local/bin"))
        || std::fs::read_to_string(paths::home().join(".zshrc")).unwrap_or_default().contains(".local/bin")
        || std::fs::read_to_string(paths::home().join(".zprofile")).unwrap_or_default().contains(".local/bin");
    let noglob = std::fs::read_to_string(paths::home().join(".zshrc")).unwrap_or_default().contains("noglob perch");
    CliState { installed: link.exists(), path: link.display().to_string(), on_path, noglob }
}

const ZSH_ALIAS: &str = "\n# Perch: let `perch play <url>` take links with ? and & without quotes\nalias perch='noglob perch'\n";

/// zsh reads `?` in a link as a file pattern and stops before perch runs; this alias turns
/// that off for perch alone.
fn add_zsh_alias() -> Result<(), String> {
    if !std::env::var("SHELL").unwrap_or_default().ends_with("zsh") {
        return Ok(());
    }
    let rc = paths::home().join(".zshrc");
    let text = std::fs::read_to_string(&rc).unwrap_or_default();
    if text.contains("noglob perch") {
        return Ok(());
    }
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&rc).map_err(|e| e.to_string())?;
    f.write_all(ZSH_ALIAS.as_bytes()).map_err(|e| e.to_string())
}

/// `perch` on your PATH: a link in ~/.local/bin to the CLI that ships with the app.
pub fn cli_install() -> Result<CliState, String> {
    let target = paths::root().join("sdk/python/perch_cli.py");
    if !target.is_file() {
        return Err(format!("{} is missing", target.display()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for f in ["perch_cli.py", "perch_play.py"] {
            let p = paths::root().join("sdk/python").join(f);
            if let Ok(m) = std::fs::metadata(&p) {
                let mut perm = m.permissions();
                perm.set_mode(perm.mode() | 0o755);
                let _ = std::fs::set_permissions(&p, perm);
            }
        }
        let link = cli_link();
        std::fs::create_dir_all(link.parent().unwrap()).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&target, &link).map_err(|e| e.to_string())?;
    }
    add_zsh_alias()?;
    Ok(cli_state())
}

/// Who said something last on the Bots screen.
#[derive(Serialize, Clone, Debug)]
pub struct Activity {
    pub name: String,
    /// "you" or "bot".
    pub who: String,
    pub ago_s: u64,
    pub text: String,
}

/// The Overview's agent card: recent conversations, and how busy your Herdr sessions are.
#[derive(Serialize, Clone, Debug, Default)]
pub struct AgentsNow {
    pub recent: Vec<Activity>,
    pub herdr_total: usize,
    pub herdr_working: usize,
}

pub fn now() -> AgentsNow {
    let mut out = AgentsNow::default();
    let nowts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    let state: serde_json::Value = std::fs::read_to_string(paths::config_dir().join("bots-state.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    if let Some(map) = state.as_object() {
        for (name, unit) in map {
            let Some(last) = unit.get("history").and_then(|h| h.as_array()).and_then(|h| h.last()).and_then(|e| e.as_array()) else { continue };
            let who = last.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
            let text: String = last.get(1).and_then(|v| v.as_str()).unwrap_or("").chars().take(140).collect();
            let ts = last.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0);
            out.recent.push(Activity { name: name.clone(), who, ago_s: (nowts - ts).max(0.0) as u64, text });
        }
    }
    out.recent.sort_by_key(|a| a.ago_s);
    out.recent.truncate(4);
    let hc = paths::home().join(".local/bin/herdr-core");
    if hc.exists() {
        let mut cmd = Command::new(hc);
        cmd.args(["ls", "--json"]).stdin(Stdio::null()).stderr(Stdio::null());
        if let Ok(o) = cmd.output() {
            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&o.stdout) {
                let items = v.get("terminals").and_then(|s| s.as_array()).cloned().unwrap_or_default();
                out.herdr_total = items.len();
                out.herdr_working = items.iter().filter(|s| matches!(s.get("status").and_then(|x| x.as_str()), Some("working" | "think" | "running"))).count();
            }
        }
    }
    out
}
