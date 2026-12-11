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
    Known { id: "grok", title: "Grok", about: "xAI’s agent CLI, over ACP.", bin: "grok", signin: "grok login", install: "", docs: "", kind: "grok", command: &[] },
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
