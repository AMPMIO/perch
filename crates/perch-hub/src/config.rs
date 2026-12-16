//! hub.toml — everything optional; sensible defaults with no file at all.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub device: DeviceCfg,
    pub api: ApiCfg,
    pub sysmon: SysmonCfg,
    /// Colour tokens sent to the device (see perch_proto::Theme).
    pub theme: perch_proto::Theme,
    /// Navigation order (full screen ids, e.g. "sysmon/main").
    pub order: Vec<String>,
    /// Screen ids for preset buttons 1..4.
    pub presets: Vec<String>,
    #[serde(rename = "module")]
    pub modules: Vec<ModuleCfg>,
    pub voice: VoiceCfg,
    /// Quick notes from the Car Thing's quick menu: where they're saved.
    pub notes: crate::notes::NotesCfg,
    pub skin: SkinCfg,
    pub notifications: NotificationsCfg,
    /// `[appearance]`: what follows the Mac's light and dark appearance.
    pub appearance: AppearanceCfg,
    /// `[theme]` as written, before the built-in it names is filled in: resolved again when
    /// the Mac's appearance changes.
    #[serde(skip)]
    pub user_theme: perch_proto::Theme,
}

/// `[appearance]` in hub.toml.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct AppearanceCfg {
    /// Daylight and Nightfall switch with the Mac's light and dark appearance.
    pub follow_mac: bool,
    /// The warm filter comes on when the Mac turns dark and goes off when it turns light.
    pub warm_with_dark: bool,
}

/// `[notifications]`: switch notifications and agent questions off for the whole hub.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct NotificationsCfg {
    /// Banners and the Notification Center (from modules, scripts, `perch notify`).
    pub enabled: bool,
    /// Agent questions (popups). Off: the hub answers them at once with `via: "off"`, so the
    /// agent asks on the computer as usual.
    pub requests: bool,
    /// A sound on the Mac when a banner comes up (the Car Thing has no speaker): "off" (the
    /// default), "reminders" (Perch's own: stand up, water, look away, focus blocks) or "all".
    pub sound: String,
    /// Which of macOS's alert sounds (/System/Library/Sounds), e.g. "Glass".
    pub sound_name: String,
}

impl Default for NotificationsCfg {
    fn default() -> Self {
        NotificationsCfg { enabled: true, requests: true, sound: "off".into(), sound_name: "Glass".into() }
    }
}

/// Classic .wsz skin for the retro player (bring your own).
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct SkinCfg {
    /// Path to a .wsz file; "" = the built-in retro look.
    pub path: String,
}

/// Push-to-talk (hold Back on the device).
#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct VoiceCfg {
    pub enabled: bool,
    /// "auto" looks for whisper-cli on PATH and in Homebrew's bin.
    pub whisper: String,
    pub model: String,
    pub language: String,
    /// Module that gets transcripts spoken on screens no module owns (e.g. sysmon).
    pub fallback: String,
    /// Where words go when no popup is open: "auto" (your dictation app's shortcut if one is
    /// set, otherwise transcribe and paste), "hotkey", "paste", or "perch" (the screen's module).
    pub target: String,
    /// A dictation app's hold-to-talk shortcut, held while Back is: e.g. "option+command".
    pub hotkey: String,
    /// The app that shortcut belongs to (Hex, Wispr Flow, superwhisper...), for display.
    pub hotkey_app: String,
    /// On the Now Playing screen, words are music commands ("play Strobe", "next").
    pub music_commands: bool,
}

impl Default for VoiceCfg {
    fn default() -> Self {
        VoiceCfg {
            enabled: true,
            whisper: "auto".into(),
            model: "~/.local/share/perch/whisper/ggml-small.en-q5_1.bin".into(),
            language: "en".into(),
            fallback: "media".into(),
            target: "auto".into(),
            hotkey: String::new(),
            hotkey_app: String::new(),
            music_commands: true,
        }
    }
}

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct DeviceCfg {
    /// Where perchd is reachable from this machine.
    pub addr: String,
    /// "auto" finds adb and runs `adb forward`; a path uses that adb; "" disables adb.
    pub adb: String,
    pub port: u16,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct ApiCfg {
    pub bind: String,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct SysmonCfg {
    pub enabled: bool,
    pub interval_ms: u64,
}

#[derive(Deserialize, Clone, Debug)]
pub struct ModuleCfg {
    pub name: String,
    pub command: Vec<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Config {
            device: DeviceCfg::default(),
            api: ApiCfg::default(),
            sysmon: SysmonCfg::default(),
            theme: perch_proto::Theme::default(),
            order: Vec::new(),
            presets: Vec::new(),
            modules: Vec::new(),
            voice: VoiceCfg::default(),
            notes: crate::notes::NotesCfg::default(),
            skin: SkinCfg::default(),
            notifications: NotificationsCfg::default(),
            appearance: AppearanceCfg::default(),
            user_theme: perch_proto::Theme::default(),
        }
    }
}

impl Default for DeviceCfg {
    fn default() -> Self {
        DeviceCfg { addr: format!("127.0.0.1:{}", perch_proto::DEVICE_PORT), adb: "auto".into(), port: perch_proto::DEVICE_PORT }
    }
}

impl Default for ApiCfg {
    fn default() -> Self {
        ApiCfg { bind: format!("127.0.0.1:{}", perch_proto::HUB_PORT) }
    }
}

impl Default for SysmonCfg {
    fn default() -> Self {
        SysmonCfg { enabled: true, interval_ms: 1000 }
    }
}

pub fn default_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("PERCH_CONFIG") {
        return Some(PathBuf::from(p));
    }
    let home = std::env::var("HOME").ok()?;
    Some(Path::new(&home).join(".config/perch/hub.toml"))
}

/// Load config. Returns the config and the directory relative paths resolve against.
pub fn load(explicit: Option<&str>) -> Result<(Config, PathBuf), String> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let path = explicit.map(PathBuf::from).or_else(default_path);
    match path {
        Some(p) if p.exists() => {
            let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            let mut cfg: Config = toml::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
            let base = p.parent().map(Path::to_path_buf).unwrap_or(cwd);
            cfg.user_theme = cfg.theme.clone();
            cfg.theme = theme_for(&cfg.user_theme, &cfg.appearance, crate::appearance::dark(), &base);
            eprintln!("perch-hub: config {}", p.display());
            Ok((cfg, base))
        }
        Some(p) if explicit.is_some() => Err(format!("{}: not found", p.display())),
        _ => {
            eprintln!("perch-hub: no config file, using defaults");
            let mut cfg = Config::default();
            cfg.theme = theme_for(&cfg.user_theme, &cfg.appearance, crate::appearance::dark(), &cwd);
            Ok((cfg, cwd))
        }
    }
}

/// The theme to send: `[theme] name` picks a built-in (or `themes/<name>.toml` next to
/// hub.toml), and every other key in `[theme]` is applied on top. No name means "object", so
/// the device always starts from a known look and nothing of an earlier theme lingers.
/// The theme to send now: `[theme]`, with Daylight or Nightfall swapped for the other when
/// `[appearance] follow_mac` is on and the Mac's appearance says so.
pub fn theme_for(user: &perch_proto::Theme, ap: &AppearanceCfg, dark: bool, base: &Path) -> perch_proto::Theme {
    let mut u = user.clone();
    let name = perch_proto::themes::current_id(u.name.as_deref().unwrap_or("")).to_string();
    if let Some(n) = crate::appearance::pick(&name, ap.follow_mac, dark) {
        u.name = Some(n.into());
    }
    resolve_theme(&u, base)
}

pub fn resolve_theme(user: &perch_proto::Theme, base: &Path) -> perch_proto::Theme {
    perch_proto::themes::resolve(user, |name| {
        let p = base.join("themes").join(format!("{name}.toml"));
        let Ok(text) = std::fs::read_to_string(&p) else {
            eprintln!("perch-hub: no theme called {name:?}; using the default with your overrides");
            return None;
        };
        toml::from_str::<perch_proto::Theme>(&text).map_err(|e| eprintln!("perch-hub: {}: {e}", p.display())).ok()
    })
}

#[cfg(test)]
mod theme_tests {
    use super::*;

    #[test]
    fn named_themes_resolve_and_overrides_win() {
        let user: perch_proto::Theme = toml::from_str("name = \"sleeve\"\naccent = \"#123456\"").unwrap();
        let t = resolve_theme(&user, Path::new("/nonexistent"));
        assert_eq!(t.name.as_deref(), Some("sleeve"));
        assert_eq!(t.accent.as_deref(), Some("#123456"));
        assert_eq!(t.panel.as_deref(), Some("flat"));
        // no name: the default, so nothing of an earlier theme lingers on the device
        let t = resolve_theme(&perch_proto::Theme::default(), Path::new("/nonexistent"));
        assert_eq!(t.name.as_deref(), Some("object"));
        assert_eq!(t.panel.as_deref(), Some("card"));
    }

    #[test]
    fn the_example_theme_file_parses() {
        let t: perch_proto::Theme = toml::from_str(include_str!("../../../examples/themes/mine.toml")).unwrap();
        assert_eq!(t.display.as_deref(), Some("condensed"));
        assert_eq!(t.codes, Some(true));
    }
}
