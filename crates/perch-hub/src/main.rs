//! perch-hub — runs on your computer (or homelab box), next to the Car Thing.
//!
//!   perch-hub [--config hub.toml]
//!
//! Links to perchd (via adb forward by default), runs modules, exposes a local API on
//! 127.0.0.1:7780 for scripts and hooks, and includes a built-in system monitor.

mod appearance;
mod config;
mod device;
mod hub;
mod notes;
mod perms;
mod reqlog;
mod images;
mod keys;
mod lock;
mod layouts;
mod sound;
mod sources;
mod sysmon;
mod voice;

use std::sync::atomic::AtomicU64;
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut cfg_path: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--config" | "-c" => {
                cfg_path = args.get(i + 1).cloned();
                i += 1;
            }
            "--automation" => {
                // the hub asking macOS about one app's Apple events, in a process it can kill
                println!("{}", perms::automation(args.get(i + 1).map(String::as_str).unwrap_or("")));
                return;
            }
            "--version" | "-V" => {
                println!("perch-hub {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--help" | "-h" => {
                println!("perch-hub [--config PATH]   (default: $PERCH_CONFIG or ~/.config/perch/hub.toml)");
                return;
            }
            other => {
                eprintln!("perch-hub: unknown argument {other}");
                std::process::exit(2);
            }
        }
        i += 1;
    }
    let (cfg, base) = match config::load(cfg_path.as_deref()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("perch-hub: {e}");
            std::process::exit(1);
        }
    };

    // settings and keys (Spotify, Slack, Linear…) live in ~/.config/perch: only you may open it
    #[cfg(unix)]
    if let Ok(home) = std::env::var("HOME") {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::path::Path::new(&home).join(".config/perch");
        if dir.is_dir() {
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
    }

    let (tx, rx) = channel();
    let ids: sources::Ids = Arc::new(AtomicU64::new(1));
    device::spawn(cfg.device.clone(), tx.clone());
    sources::spawn_api(cfg.api.bind.clone(), tx.clone(), ids.clone());
    if cfg.sysmon.enabled {
        sysmon::spawn(sources::next(&ids), Duration::from_millis(cfg.sysmon.interval_ms.max(250)), tx.clone());
    }
    for m in cfg.modules.iter().filter(|m| m.enabled && !m.command.is_empty()) {
        sources::spawn_module(m.clone(), base.clone(), sources::next(&ids), tx.clone());
    }
    let layouts_path = std::env::var("PERCH_LAYOUTS").map(std::path::PathBuf::from).unwrap_or_else(|_| {
        config::default_path().and_then(|p| p.parent().map(|d| d.join("layouts.json"))).unwrap_or_else(|| base.join("layouts.json"))
    });
    let ticker = tx.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(2));
        if ticker.send(hub::Ev::Tick).is_err() {
            break;
        }
    });
    hub::Hub::new(cfg, base, layouts::Layouts::new(layouts_path), tx).run(rx);
}
