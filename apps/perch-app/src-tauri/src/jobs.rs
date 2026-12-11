//! Long-running commands (backups, installs, downloads) stream their output to the window as
//! `job` events: `{id, line}` per line and `{id, done: true, ok}` at the end.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::thread;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::paths;

#[derive(Serialize, Clone)]
pub struct JobEvent {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    pub done: bool,
    pub ok: bool,
}

pub fn emit(app: &AppHandle, id: &str, line: &str) {
    let _ = app.emit("job", JobEvent { id: id.into(), line: Some(line.into()), done: false, ok: true });
}

pub fn finish(app: &AppHandle, id: &str, ok: bool) {
    let _ = app.emit("job", JobEvent { id: id.into(), line: None, done: true, ok });
}

/// Run `program args...` in the background, streaming stdout+stderr lines.
pub fn spawn(app: AppHandle, id: String, program: String, args: Vec<String>, envs: Vec<(String, String)>) {
    thread::spawn(move || {
        emit(&app, &id, &format!("$ {} {}", program.rsplit('/').next().unwrap_or(&program), args.join(" ")));
        let mut cmd = Command::new(&program);
        cmd.args(&args)
            .env("PATH", paths::child_path())
            .env("HOMEBREW_NO_AUTO_UPDATE", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (k, v) in envs {
            cmd.env(k, v);
        }
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                emit(&app, &id, &format!("couldn't start {program}: {e}"));
                finish(&app, &id, false);
                return;
            }
        };
        let err = child.stderr.take().map(|e| {
            let (app, id) = (app.clone(), id.clone());
            thread::spawn(move || {
                for l in BufReader::new(e).lines().map_while(Result::ok) {
                    emit(&app, &id, &l);
                }
            })
        });
        if let Some(out) = child.stdout.take() {
            for l in BufReader::new(out).lines().map_while(Result::ok) {
                emit(&app, &id, &l);
            }
        }
        if let Some(t) = err {
            let _ = t.join();
        }
        let ok = child.wait().map(|s| s.success()).unwrap_or(false);
        finish(&app, &id, ok);
    });
}

/// Run a command to completion and return trimmed stdout (for quick probes).
pub fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program)
        .args(args)
        .env("PATH", paths::child_path())
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}
