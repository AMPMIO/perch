//! The Mac side: the hub's LaunchAgent, the Car Thing over adb, Spotify and speech setup.

use std::path::PathBuf;

use serde::Serialize;

use crate::jobs::run;
use crate::paths;

pub const AGENT: &str = "io.ampm.perch-hub";

fn uid() -> u32 {
    unsafe { libc::getuid() }
}

fn plist_path() -> PathBuf {
    paths::home().join(format!("Library/LaunchAgents/{AGENT}.plist"))
}

#[derive(Serialize, Default)]
pub struct HubState {
    pub installed: bool,
    pub running: bool,
    pub binary: String,
    pub binary_exists: bool,
    pub log: String,
}

pub fn hub_state() -> HubState {
    let printed = run("launchctl", &["print", &format!("gui/{}/{AGENT}", uid())]);
    let bin = paths::hub_bin();
    HubState {
        installed: plist_path().is_file(),
        running: printed.as_deref().is_ok_and(|s| s.contains("state = running")),
        binary: bin.display().to_string(),
        binary_exists: bin.is_file(),
        log: paths::home().join("Library/Logs/perch-hub.log").display().to_string(),
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Write the LaunchAgent (start at login, restart if it exits) and load it.
pub fn hub_install() -> Result<(), String> {
    let bin = paths::hub_bin();
    if !bin.is_file() {
        return Err(format!("perch-hub binary not found at {}", bin.display()));
    }
    let log = paths::home().join("Library/Logs/perch-hub.log");
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{AGENT}</string>
  <key>ProgramArguments</key><array><string>{bin}</string></array>
  <key>EnvironmentVariables</key><dict><key>PATH</key><string>{path}</string></dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>ProcessType</key><string>Interactive</string>
  <key>StandardOutPath</key><string>{log}</string>
  <key>StandardErrorPath</key><string>{log}</string>
</dict>
</plist>
"#,
        bin = xml_escape(&bin.display().to_string()),
        path = xml_escape(&paths::child_path()),
        log = xml_escape(&log.display().to_string()),
    );
    let p = plist_path();
    std::fs::create_dir_all(p.parent().unwrap_or(&paths::home())).map_err(|e| e.to_string())?;
    let _ = run("launchctl", &["bootout", &format!("gui/{}/{AGENT}", uid())]);
    std::fs::write(&p, plist).map_err(|e| e.to_string())?;
    run("launchctl", &["bootstrap", &format!("gui/{}", uid()), &p.display().to_string()]).map(|_| ())
}

pub fn hub_restart() -> Result<(), String> {
    run("launchctl", &["kickstart", "-k", &format!("gui/{}/{AGENT}", uid())]).map(|_| ())
}

pub fn hub_uninstall() -> Result<(), String> {
    let _ = run("launchctl", &["bootout", &format!("gui/{}/{AGENT}", uid())]);
    let _ = std::fs::remove_file(plist_path());
    Ok(())
}

pub fn hub_log_tail(lines: usize) -> String {
    let p = paths::home().join("Library/Logs/perch-hub.log");
    let text = std::fs::read_to_string(p).unwrap_or_default();
    let v: Vec<&str> = text.lines().collect();
    v[v.len().saturating_sub(lines)..].join("\n")
}

// ------------------------------------------------------------------------- device

#[derive(Serialize, Default)]
pub struct DeviceState {
    pub adb: String,
    pub serial: String,
    pub car_thing: bool,
    pub firmware: String,
    pub perchd_installed: bool,
    pub perchd_running: bool,
    pub backups: Vec<String>,
    pub error: String,
}

pub fn adb() -> Option<PathBuf> {
    paths::find_tool("adb")
}

pub fn device_state() -> DeviceState {
    let mut st = DeviceState::default();
    let Some(adb) = adb() else {
        st.error = "adb not found".into();
        return st;
    };
    st.adb = adb.display().to_string();
    let adb_s = st.adb.clone();
    let list = run(&adb_s, &["devices"]).unwrap_or_default();
    let serials: Vec<String> = list.lines().skip(1).filter(|l| l.ends_with("\tdevice")).map(|l| l.split('\t').next().unwrap_or("").to_string()).collect();
    let Some(serial) = serials.first().cloned() else {
        st.error = if list.contains("unauthorized") { "device unauthorized".into() } else { "no device".into() };
        return st;
    };
    st.serial = serial.clone();
    let probe = run(
        &adb_s,
        &["-s", &serial, "shell", "cat /etc/sw-versions 2>/dev/null; echo @@; [ -x /usr/bin/perchd ] && echo installed; supervisorctl status perchd 2>/dev/null"],
    )
    .unwrap_or_default()
    .replace('\r', "");
    let (fw, rest) = probe.split_once("@@").unwrap_or((&probe, ""));
    st.car_thing = fw.contains("superbird");
    st.firmware = fw.trim().replace('\n', " · ");
    st.perchd_installed = rest.contains("installed");
    st.perchd_running = rest.contains("RUNNING");
    if let Ok(rd) = std::fs::read_dir(paths::backups_dir()) {
        let mut b: Vec<String> = rd
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(&serial) && e.path().join("SHA256SUMS").is_file())
            .map(|e| e.path().display().to_string())
            .collect();
        b.sort();
        st.backups = b;
    }
    st
}

// ------------------------------------------------------------------------- spotify

#[derive(Serialize, Default)]
pub struct SpotifyState {
    pub connected: bool,
    pub client_id: String,
}

pub fn spotify_state() -> SpotifyState {
    let p = paths::config_dir().join("spotify.json");
    let v: serde_json::Value = std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    SpotifyState {
        connected: v.get("refresh_token").and_then(|x| x.as_str()).is_some_and(|s| !s.is_empty()),
        client_id: v.get("client_id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
    }
}

pub fn spotify_script() -> PathBuf {
    paths::root().join("modules/nowplaying-mac/spotify_api.py")
}

// ------------------------------------------------------------------------- voice

pub const MODEL: &str = "ggml-small.en-q5_1.bin";
pub const MODEL_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.en-q5_1.bin";

#[derive(Serialize, Default)]
pub struct VoiceState {
    pub whisper: String,
    pub model: String,
    pub model_mb: u64,
    pub brew: bool,
}

pub fn model_path() -> PathBuf {
    paths::home().join(".local/share/perch/whisper").join(MODEL)
}

pub fn voice_state() -> VoiceState {
    let m = model_path();
    VoiceState {
        whisper: paths::find_tool("whisper-cli").map(|p| p.display().to_string()).unwrap_or_default(),
        model: if m.is_file() { m.display().to_string() } else { String::new() },
        model_mb: std::fs::metadata(&m).map(|x| x.len() / 1_000_000).unwrap_or(0),
        brew: paths::find_tool("brew").is_some(),
    }
}
