//! Where things live. A GUI app launched from Finder gets a bare PATH, so tool lookup always
//! includes Homebrew's prefixes.

use std::path::{Path, PathBuf};

pub fn home() -> PathBuf {
    std::env::var("HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("/"))
}

pub fn config_dir() -> PathBuf {
    home().join(".config/perch")
}

pub fn hub_toml() -> PathBuf {
    std::env::var("PERCH_CONFIG").map(PathBuf::from).unwrap_or_else(|_| config_dir().join("hub.toml"))
}

pub fn layouts_json() -> PathBuf {
    std::env::var("PERCH_LAYOUTS").map(PathBuf::from).unwrap_or_else(|_| config_dir().join("layouts.json"))
}

pub fn backups_dir() -> PathBuf {
    home().join("Perch Backups")
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf))
}

/// Folder holding `modules/`, `sdk/` and `scripts/`: the app bundle's Resources, or the repo
/// checkout when running from source.
pub fn root() -> PathBuf {
    if let Ok(p) = std::env::var("PERCH_ROOT") {
        return PathBuf::from(p);
    }
    if let Some(dir) = exe_dir() {
        let res = dir.join("../Resources");
        if res.join("modules").is_dir() {
            return res.canonicalize().unwrap_or(res);
        }
        for a in dir.ancestors() {
            if a.join("modules/nowplaying-mac").is_dir() && a.join("crates").is_dir() {
                return a.to_path_buf();
            }
        }
    }
    PathBuf::from(".")
}

/// A binary shipped with the app (`Resources/bin/<name>`) or built in the checkout.
fn bundled(name: &str, dev: &str) -> PathBuf {
    let r = root();
    let b = r.join("bin").join(name);
    if b.is_file() {
        return b;
    }
    r.join(dev)
}

pub fn hub_bin() -> PathBuf {
    bundled("perch-hub", "target/release/perch-hub")
}

pub fn perchd_bin() -> PathBuf {
    bundled("perchd", "target/aarch64-unknown-linux-musl/release/perchd")
}

pub const EXTRA_PATH: &str = "/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/bin";

/// PATH for child processes: Homebrew first, then whatever we were given.
pub fn child_path() -> String {
    let cur = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin:/usr/sbin:/sbin".into());
    format!("{EXTRA_PATH}:{}:{}/.local/bin", cur, home().display())
}

pub fn find_tool(name: &str) -> Option<PathBuf> {
    for d in child_path().split(':') {
        let p = Path::new(d).join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

pub fn python() -> PathBuf {
    find_tool("python3").unwrap_or_else(|| PathBuf::from("/usr/bin/python3"))
}
