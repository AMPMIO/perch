//! One-click connections to Claude: the Perch MCP server for Claude Desktop and Claude Code,
//! and Claude Code's permission/notification hooks. Each edit backs up the file it changes.

use std::path::PathBuf;

use serde::Serialize;
use serde_json::{json, Value};

use crate::jobs::run;
use crate::paths;

fn desktop_config() -> PathBuf {
    paths::home().join("Library/Application Support/Claude/claude_desktop_config.json")
}

fn code_settings() -> PathBuf {
    paths::home().join(".claude/settings.json")
}

fn mcp_script() -> PathBuf {
    paths::root().join("modules/mcp/perch_mcp.py")
}

fn hook_script() -> PathBuf {
    paths::root().join("modules/claude-code/perch-hook.py")
}

/// A missing file reads as `{}`; a file that exists but isn't valid JSON is an error, so we
/// never overwrite something we couldn't parse.
fn read_json(p: &PathBuf) -> Result<Value, String> {
    match std::fs::read_to_string(p) {
        Err(_) => Ok(json!({})),
        Ok(t) if t.trim().is_empty() => Ok(json!({})),
        Ok(t) => serde_json::from_str(&t).map_err(|e| format!("{} isn't valid JSON ({e}); not touching it", p.display())),
    }
}

fn write_json(p: &PathBuf, v: &Value) -> Result<(), String> {
    if p.is_file() {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let bak = p.with_extension(format!("json.perch-backup-{stamp}"));
        std::fs::copy(p, &bak).map_err(|e| format!("backup {}: {e}", bak.display()))?;
    }
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, text + "\n").map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, p).map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct ClaudeState {
    pub desktop_installed: bool,
    pub desktop: bool,
    pub code_cli: String,
    pub code: bool,
    pub hooks: bool,
}

pub fn state() -> ClaudeState {
    let d = read_json(&desktop_config()).unwrap_or_default();
    let cli = paths::find_tool("claude").map(|p| p.display().to_string()).unwrap_or_default();
    let code = !cli.is_empty() && run(&cli, &["mcp", "get", "perch"]).is_ok();
    let hooks = std::fs::read_to_string(code_settings()).is_ok_and(|t| t.contains("perch-hook.py"));
    ClaudeState {
        desktop_installed: desktop_config().parent().is_some_and(|p| p.is_dir()),
        desktop: d.pointer("/mcpServers/perch").is_some(),
        code_cli: cli,
        code,
        hooks,
    }
}

fn server_entry() -> Value {
    json!({ "command": paths::python().display().to_string(), "args": [mcp_script().display().to_string()] })
}

/// Add (or remove) Perch in Claude Desktop's MCP servers. Claude Desktop needs a restart.
pub fn desktop(on: bool) -> Result<(), String> {
    let p = desktop_config();
    let mut v = read_json(&p)?;
    if !v.is_object() {
        return Err("claude_desktop_config.json isn't a JSON object; not touching it".into());
    }
    let servers = v.as_object_mut().ok_or("config")?.entry("mcpServers").or_insert_with(|| json!({}));
    let servers = servers.as_object_mut().ok_or("mcpServers isn't an object; not touching it")?;
    if on {
        servers.insert("perch".into(), server_entry());
    } else {
        servers.remove("perch");
    }
    write_json(&p, &v)
}

/// Register (or remove) Perch as a user-scope MCP server in Claude Code.
pub fn code(on: bool) -> Result<(), String> {
    let cli = paths::find_tool("claude").ok_or("the claude CLI isn't on this Mac")?;
    let cli = cli.display().to_string();
    let _ = run(&cli, &["mcp", "remove", "--scope", "user", "perch"]);
    if !on {
        return Ok(());
    }
    let py = paths::python().display().to_string();
    let script = mcp_script().display().to_string();
    run(&cli, &["mcp", "add", "--scope", "user", "perch", "--", &py, &script]).map(|_| ())
}

/// Add (or remove) the Perch hook for Claude Code's permission prompts and notifications.
pub fn hooks(on: bool) -> Result<(), String> {
    let p = code_settings();
    let mut v = read_json(&p)?;
    let obj = v.as_object_mut().ok_or("settings.json isn't a JSON object; not touching it")?;
    let hooks = obj.entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().ok_or("hooks isn't an object; not touching it")?;
    let cmd = format!("{} '{}'", paths::python().display(), hook_script().display());
    for (event, timeout) in [("PermissionRequest", 130), ("Notification", 10)] {
        let list = hooks.entry(event).or_insert_with(|| json!([]));
        let arr = list.as_array_mut().ok_or(format!("hooks.{event} isn't a list"))?;
        // drop any earlier Perch entry, then add ours
        arr.retain(|m| !m.to_string().contains("perch-hook.py"));
        if on {
            arr.push(json!({ "hooks": [{ "type": "command", "timeout": timeout, "command": cmd }] }));
        }
    }
    hooks.retain(|_, l| l.as_array().is_none_or(|a| !a.is_empty()));
    write_json(&p, &v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hooks_and_desktop_round_trip() {
        let home = std::env::temp_dir().join(format!("perch-connect-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".claude")).unwrap();
        std::fs::write(home.join(".claude/settings.json"), r#"{"model":"opus","hooks":{"Stop":[{"hooks":[{"type":"command","command":"say done"}]}]}}"#).unwrap();
        std::env::set_var("HOME", &home);

        hooks(true).unwrap();
        hooks(true).unwrap(); // idempotent
        let v = read_json(&code_settings()).unwrap();
        assert_eq!(v["model"], "opus");
        assert_eq!(v["hooks"]["Stop"].as_array().unwrap().len(), 1);
        assert_eq!(v["hooks"]["PermissionRequest"].as_array().unwrap().len(), 1);
        hooks(false).unwrap();
        let v = read_json(&code_settings()).unwrap();
        assert!(v["hooks"].get("PermissionRequest").is_none());
        assert_eq!(v["hooks"]["Stop"].as_array().unwrap().len(), 1);

        std::fs::create_dir_all(desktop_config().parent().unwrap()).unwrap();
        std::fs::write(desktop_config(), r#"{"mcpServers":{"other":{"command":"x"}},"globalShortcut":""}"#).unwrap();
        desktop(true).unwrap();
        let v = read_json(&desktop_config()).unwrap();
        assert!(v.pointer("/mcpServers/other").is_some() && v.pointer("/mcpServers/perch").is_some());
        desktop(false).unwrap();
        assert!(read_json(&desktop_config()).unwrap().pointer("/mcpServers/perch").is_none());

        std::fs::write(desktop_config(), "{ not json").unwrap();
        assert!(desktop(true).is_err());
        assert_eq!(std::fs::read_to_string(desktop_config()).unwrap(), "{ not json");
        let _ = std::fs::remove_dir_all(&home);
    }
}
