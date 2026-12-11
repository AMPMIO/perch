//! Quick notes: words spoken from the Car Thing's quick menu, transcribed on the Mac and saved
//! as a line in today's Obsidian daily note, a Markdown file per day, or Apple Notes.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// `[notes]` in hub.toml (Perch for Mac's Voice page writes it).
#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct NotesCfg {
    /// "obsidian" | "markdown" | "apple"
    pub target: String,
    /// Obsidian: the vault folder. Its daily-notes settings (folder, date format) are used
    /// unless `folder` / `format` are set here.
    pub vault: String,
    pub folder: String,
    /// Daily note name in Obsidian's (moment.js) tokens, e.g. "YYYY-MM-DD".
    pub format: String,
    /// Markdown: the folder that gets one file per day.
    pub dir: String,
    /// Apple Notes: the folder in Notes.
    pub apple_folder: String,
    /// Put new lines under this heading in the day's note (created if missing). "" = the end.
    pub heading: String,
}

impl Default for NotesCfg {
    fn default() -> Self {
        NotesCfg {
            target: "markdown".into(),
            vault: String::new(),
            folder: String::new(),
            format: String::new(),
            dir: "~/Perch Notes".into(),
            apple_folder: "Perch".into(),
            heading: String::new(),
        }
    }
}

/// Where a note went, so it can be taken back.
#[derive(Clone, Debug)]
pub enum Saved {
    File { path: PathBuf, line: String },
    Apple { title: String, line: String },
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
}

fn expand(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => home().join(rest),
        None if p == "~" => home(),
        None => PathBuf::from(p),
    }
}

/// Local time now: (year, month 1-12, day, weekday 0=Sunday, hour, minute).
fn now() -> (i32, u32, u32, u32, u32, u32) {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        (tm.tm_year + 1900, tm.tm_mon as u32 + 1, tm.tm_mday as u32, tm.tm_wday as u32, tm.tm_hour as u32, tm.tm_min as u32)
    }
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/// Today in a moment.js-style format (the tokens Obsidian's daily notes use).
pub fn today(format: &str) -> String {
    let (y, m, d, wd, _, _) = now();
    let fmt = if format.trim().is_empty() { "YYYY-MM-DD" } else { format };
    let tokens: [(&str, String); 13] = [
        ("YYYY", format!("{y:04}")),
        ("YY", format!("{:02}", y % 100)),
        ("MMMM", MONTHS[m as usize - 1].to_string()),
        ("MMM", MONTHS[m as usize - 1][..3].to_string()),
        ("MM", format!("{m:02}")),
        ("M", m.to_string()),
        ("dddd", DAYS[wd as usize].to_string()),
        ("ddd", DAYS[wd as usize][..3].to_string()),
        ("Do", format!("{d}{}", match d { 1 | 21 | 31 => "st", 2 | 22 => "nd", 3 | 23 => "rd", _ => "th" })),
        ("DD", format!("{d:02}")),
        ("D", d.to_string()),
        ("[", String::new()),
        ("]", String::new()),
    ];
    let mut out = String::new();
    let mut rest = fmt;
    let mut literal = false;
    'outer: while !rest.is_empty() {
        if literal {
            if let Some(i) = rest.find(']') {
                out.push_str(&rest[..i]);
                rest = &rest[i + 1..];
                literal = false;
            } else {
                out.push_str(rest);
                break;
            }
            continue;
        }
        if let Some(r) = rest.strip_prefix('[') {
            literal = true;
            rest = r;
            continue;
        }
        for (tok, val) in &tokens[..11] {
            if let Some(r) = rest.strip_prefix(tok) {
                out.push_str(val);
                rest = r;
                continue 'outer;
            }
        }
        let c = rest.chars().next().unwrap();
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// The vault's own daily-notes settings: (folder, format).
fn obsidian_daily(vault: &Path) -> (String, String) {
    let text = std::fs::read_to_string(vault.join(".obsidian/daily-notes.json")).unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    (s("folder"), s("format"))
}

/// The line to add: "- 14:05 the words", or a checkbox for "todo …" / "to do …".
fn line_for(text: &str) -> String {
    let (_, _, _, _, h, m) = now();
    let t = text.trim();
    let lower = t.to_lowercase();
    for p in ["todo ", "todo: ", "to do ", "to-do ", "task "] {
        if lower.starts_with(p) {
            let rest = t[p.len()..].trim_start_matches([':', ',', ' ']);
            let mut c = rest.chars();
            let rest = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
            return format!("- [ ] {rest} ({h:02}:{m:02})");
        }
    }
    format!("- {h:02}:{m:02} {t}")
}

fn append_line(path: &Path, title: &str, heading: &str, line: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let existing = std::fs::read_to_string(path).unwrap_or_default();
    if heading.trim().is_empty() {
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut s = String::new();
        if existing.is_empty() && !title.is_empty() {
            s.push_str(&format!("# {title}\n\n"));
        } else if !existing.is_empty() && !existing.ends_with('\n') {
            s.push('\n');
        }
        s.push_str(line);
        s.push('\n');
        return f.write_all(s.as_bytes()).map_err(|e| e.to_string());
    }
    // under a heading: after its last line, before the next heading
    let h = format!("## {}", heading.trim().trim_start_matches('#').trim());
    let mut lines: Vec<String> = existing.lines().map(String::from).collect();
    match lines.iter().position(|l| l.trim() == h) {
        Some(i) => {
            let mut end = lines[i + 1..].iter().position(|l| l.starts_with('#')).map(|j| i + 1 + j).unwrap_or(lines.len());
            while end > i + 1 && lines[end - 1].trim().is_empty() {
                end -= 1;
            }
            lines.insert(end, line.to_string());
        }
        None => {
            if lines.is_empty() && !title.is_empty() {
                lines.push(format!("# {title}"));
            }
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push(h);
            lines.push(line.to_string());
        }
    }
    std::fs::write(path, lines.join("\n") + "\n").map_err(|e| format!("{}: {e}", path.display()))
}

fn osa(script: &str, args: &[&str]) -> Result<String, String> {
    let out = std::process::Command::new("osascript").arg("-e").arg(script).args(args).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.contains("-1743") || err.contains("Not authorized") { "Allow perch-hub to control Notes (System Settings › Privacy & Security › Automation)".into() } else { err })
    }
}

const APPLE_ADD: &str = r#"on run argv
  set fname to item 1 of argv
  set title to item 2 of argv
  set ln to item 3 of argv
  tell application "Notes"
    if not (exists folder fname) then make new folder with properties {name:fname}
    set f to folder fname
    if exists note title of f then
      set n to note title of f
      set body of n to (body of n) & "<div>" & ln & "</div>"
    else
      make new note at f with properties {name:title, body:"<h1>" & title & "</h1><div>" & ln & "</div>"}
    end if
  end tell
  return "ok"
end run"#;

const APPLE_UNDO: &str = r#"on run argv
  set fname to item 1 of argv
  set title to item 2 of argv
  set ln to item 3 of argv
  tell application "Notes"
    set n to note title of folder fname
    set b to body of n
  end tell
  set AppleScript's text item delimiters to ("<div>" & ln & "</div>")
  set parts to text items of b
  if (count of parts) < 2 then return "gone"
  set AppleScript's text item delimiters to ""
  set kept to (items 1 thru -2 of parts as text) & (item -1 of parts)
  tell application "Notes" to set body of note title of folder fname to kept
  return "ok"
end run"#;

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Save a note. Returns where it went (for the device) and how to take it back.
pub fn save(cfg: &NotesCfg, text: &str) -> Result<(String, Saved), String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Nothing to save".into());
    }
    let line = line_for(text);
    match cfg.target.as_str() {
        "obsidian" => {
            if cfg.vault.trim().is_empty() {
                return Err("Pick an Obsidian vault in Perch for Mac › Voice › Quick note".into());
            }
            let vault = expand(&cfg.vault);
            if !vault.is_dir() {
                return Err(format!("No vault at {}", vault.display()));
            }
            let (vf, vfmt) = obsidian_daily(&vault);
            let folder = if cfg.folder.trim().is_empty() { vf } else { cfg.folder.clone() };
            let fmt = if cfg.format.trim().is_empty() { vfmt } else { cfg.format.clone() };
            let name = today(&fmt);
            let path = vault.join(folder.trim_matches('/')).join(format!("{name}.md"));
            append_line(&path, "", &cfg.heading, &line)?;
            let vname = vault.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            Ok((format!("{vname} · {name}"), Saved::File { path, line }))
        }
        "apple" => {
            let folder = if cfg.apple_folder.trim().is_empty() { "Perch".to_string() } else { cfg.apple_folder.clone() };
            let title = format!("Quick notes {}", today("D MMM YYYY"));
            let html = html_escape(&line.trim_start_matches("- ").replace("[ ] ", "☐ "));
            osa(APPLE_ADD, &[&folder, &title, &html])?;
            Ok((format!("Apple Notes · {folder}"), Saved::Apple { title: format!("{folder}\u{0}{title}"), line: html }))
        }
        _ => {
            let dir = expand(if cfg.dir.trim().is_empty() { "~/Perch Notes" } else { &cfg.dir });
            let name = today("YYYY-MM-DD");
            let path = dir.join(format!("{name}.md"));
            append_line(&path, &today("dddd, D MMMM YYYY"), &cfg.heading, &line)?;
            Ok((format!("{} · {name}", dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()), Saved::File { path, line }))
        }
    }
}

/// Take a note back out (the last copy of its line).
pub fn undo(s: &Saved) -> Result<(), String> {
    match s {
        Saved::File { path, line } => {
            let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            let mut lines: Vec<&str> = text.lines().collect();
            let Some(i) = lines.iter().rposition(|l| l == line) else { return Err("It's no longer there".into()) };
            lines.remove(i);
            std::fs::write(path, lines.join("\n") + "\n").map_err(|e| e.to_string())
        }
        Saved::Apple { title, line } => {
            let (folder, title) = title.split_once('\u{0}').unwrap_or(("Perch", title));
            osa(APPLE_UNDO, &[folder, title, line]).map(|_| ())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_lines() {
        let t = today("YYYY-MM-DD");
        assert_eq!(t.len(), 10);
        assert_eq!(today("[Daily] YYYY").len(), 6 + 4);
        assert!(line_for("todo buy milk").starts_with("- [ ] Buy milk ("));
        assert!(line_for("call the landlord").contains(" call the landlord"));
    }

    #[test]
    fn append_and_undo_under_a_heading() {
        let dir = std::env::temp_dir().join(format!("perch-notes-{}", std::process::id()));
        let p = dir.join("n.md");
        let _ = std::fs::remove_dir_all(&dir);
        append_line(&p, "", "Inbox", "- one").unwrap();
        append_line(&p, "", "Inbox", "- two").unwrap();
        std::fs::write(&p, std::fs::read_to_string(&p).unwrap() + "\n## Later\n- x\n").unwrap();
        append_line(&p, "", "Inbox", "- three").unwrap();
        let s = std::fs::read_to_string(&p).unwrap();
        assert!(s.contains("## Inbox\n- one\n- two\n- three\n\n## Later"), "{s}");
        undo(&Saved::File { path: p.clone(), line: "- two".into() }).unwrap();
        assert!(!std::fs::read_to_string(&p).unwrap().contains("- two"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
