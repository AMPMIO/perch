//! What agents asked and what you answered, kept in `~/.config/perch/requests.jsonl` (newest
//! last, trimmed as it grows) so an agent's Log on the device can list its requests. It stays on
//! this Mac, in the folder only you can open.

use std::io::Write;
use std::path::PathBuf;

use perch_proto::Request;

const MAX_BYTES: u64 = 256 * 1024;

fn path() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    Some(PathBuf::from(home).join(".config/perch/requests.jsonl"))
}

/// One question and how it ended: `choice` (empty when it wasn't answered) and `via` (knob,
/// touch, voice, mac, dismiss, open, withdrawn…).
pub fn record(r: &Request, choice: &str, via: &str, text: &str) {
    let Some(p) = path() else { return };
    let cut = |s: &str, n: usize| s.chars().take(n).collect::<String>();
    let line = serde_json::json!({
        "at": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        "source": r.source,
        "title": cut(&r.title, 200),
        "detail": cut(&r.detail, 800),
        "choice": choice,
        "via": via,
        "said": cut(text, 300),
    });
    if std::fs::metadata(&p).is_ok_and(|m| m.len() > MAX_BYTES) {
        // keep the newer half
        if let Ok(all) = std::fs::read_to_string(&p) {
            let lines: Vec<&str> = all.lines().collect();
            let keep = lines[lines.len() / 2..].join("\n") + "\n";
            let _ = std::fs::write(&p, keep);
        }
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "{line}");
    }
}
