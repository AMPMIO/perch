//! The Privacy page: what macOS lets Perch do, and every outside service Perch can reach, with
//! whether it's on. Built from what's actually set up, not a fixed list of promises.

use serde::Serialize;

use crate::{agents, config, hubapi, system};

const PANE: &str = "x-apple.systempreferences:com.apple.preference.security?";

#[derive(Serialize)]
pub struct App {
    pub id: String,
    pub name: String,
    pub state: String,
}

#[derive(Serialize)]
pub struct Perm {
    pub id: &'static str,
    pub title: &'static str,
    pub uses: &'static str,
    /// granted, off, not_asked, denied, restricted, write_only, not_running, unknown
    pub state: String,
    pub pane: String,
    /// Automation: one row per app.
    pub apps: Vec<App>,
}

#[derive(Serialize)]
pub struct Service {
    pub id: &'static str,
    pub title: &'static str,
    pub host: &'static str,
    pub sends: &'static str,
    /// on, off, once, on_use
    pub state: &'static str,
    pub note: String,
}

#[derive(Serialize)]
pub struct Privacy {
    pub hub: bool,
    pub listen: String,
    pub local_only: bool,
    pub permissions: Vec<Perm>,
    pub services: Vec<Service>,
}

const PERMS: [(&str, &str, &str, &str); 7] = [
    ("accessibility", "Accessibility", "Privacy_Accessibility", "Pressing your dictation app’s shortcut, pasting what you said, Deck shortcuts, and Grok Bot (it reads and presses its buttons)."),
    ("screen", "Screen & System Audio Recording", "Privacy_ScreenCapture", "The Now Playing bars following the music (only the sound is used) and the Camera screen’s screen share."),
    ("camera", "Camera", "Privacy_Camera", "The Camera screen, only while it’s open."),
    ("microphone", "Microphone", "Privacy_Microphone", "Nothing by default: the Car Thing has its own mics. A module that records from this Mac would ask."),
    ("calendars", "Calendars", "Privacy_Calendars", "What’s next on the Work screens."),
    ("reminders", "Reminders", "Privacy_Reminders", "Your open reminders on the Work screens, and ticking them off."),
    ("automation", "Automation", "Privacy_Automation", "Controlling Music and Spotify, saving notes to Notes, and Deck keystrokes through System Events."),
];

fn app_name(bundle: &str) -> &str {
    match bundle {
        "com.apple.Music" => "Music",
        "com.spotify.client" => "Spotify",
        "com.apple.Notes" => "Notes",
        "com.apple.systemevents" => "System Events",
        other => other,
    }
}

fn env_set(module: &str, key: &str) -> bool {
    let on = config::modules().iter().any(|m| m.manifest.name == module && m.enabled);
    on && config::module_env(module).get(key).is_some_and(|v| !v.trim().is_empty())
}

pub fn read() -> Privacy {
    let hub = system::hub_state().running;
    let got = if hub { hubapi::permissions().unwrap_or_default() } else { Vec::new() };
    let state = |id: &str, target: &str| {
        got.iter().find(|p| p.id == id && p.target == target).map(|p| p.state.clone()).unwrap_or_else(|| "unknown".into())
    };
    let permissions = PERMS
        .iter()
        .map(|(id, title, pane, uses)| {
            let apps: Vec<App> = if *id == "automation" {
                got.iter()
                    .filter(|p| p.id == "automation")
                    .map(|p| App { id: p.target.clone(), name: app_name(&p.target).into(), state: p.state.clone() })
                    .collect()
            } else {
                Vec::new()
            };
            let st = if *id == "automation" {
                if apps.iter().any(|a| a.state == "granted") { "granted".into() } else if apps.is_empty() { "unknown".into() } else { "not_asked".into() }
            } else {
                state(id, "")
            };
            Perm { id, title, uses, state: st, pane: format!("{PANE}{pane}"), apps }
        })
        .collect();

    let doc = config::read();
    let listen = doc
        .get("api")
        .and_then(|a| a.get("bind"))
        .and_then(|b| b.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| format!("127.0.0.1:{}", perch_proto::HUB_PORT));
    let local_only = listen.starts_with("127.") || listen.starts_with("localhost") || listen.starts_with("[::1]");

    let conns = agents::connections();
    let model = system::model_path().is_file();
    let on = |b: bool| if b { "on" } else { "off" };
    let services = vec![
        Service {
            id: "weather",
            title: "Weather",
            host: "Open-Meteo (open-meteo.com)",
            sends: "The city you typed, then its coordinates, every 15 minutes. No key, no account.",
            state: on(env_set("standby", "PERCH_WEATHER_CITY")),
            note: "Set or clear the city on the Standby page.".into(),
        },
        Service {
            id: "spotify",
            title: "Spotify",
            host: "Spotify (api.spotify.com)",
            sends: "Your Spotify sign-in, to see and control what’s playing and open your library.",
            state: on(system::spotify_state().connected),
            note: "Connect or disconnect on the Music page. Music on this Mac needs nothing outside.".into(),
        },
        Service {
            id: "covers",
            title: "Spotify covers",
            host: "Spotify’s image server (i.scdn.co)",
            sends: "A request for the cover of what the Spotify app is playing (and, with Spotify connected, of the next two songs), the same pictures the app shows.",
            state: if config::modules().iter().any(|m| m.manifest.name == "media" && m.enabled) { "on_use" } else { "off" },
            note: "While the Spotify app plays and the Now Playing module is on. The Music app’s covers come from the app itself.".into(),
        },
        Service {
            id: "linear",
            title: "Linear",
            host: "Linear (api.linear.app)",
            sends: "Your Linear key, to read the issues on the Work screen.",
            state: on(env_set("work", "PERCH_LINEAR_KEY")),
            note: "Set on the Modules page (Work).".into(),
        },
        Service {
            id: "slack",
            title: "Bots through Slack",
            host: "Slack (slack.com)",
            sends: "What you say to those bots, and their replies.",
            state: on(!conns.slack.is_empty() || conns.grokbot_via == "slack"),
            note: if conns.slack.is_empty() { String::new() } else { format!("{} bot{}", conns.slack.len(), if conns.slack.len() == 1 { "" } else { "s" }) },
        },
        Service {
            id: "agents",
            title: "Your agents",
            host: "Each agent’s own service (Anthropic, xAI, …)",
            sends: "What you say to an agent goes to it, as if you’d typed it there. Perch adds nothing.",
            state: "on_use",
            note: "The agents you added on the Agents page.".into(),
        },
        Service {
            id: "model",
            title: "Speech model",
            host: "Hugging Face (huggingface.co)",
            sends: "Nothing about you: one download of the Whisper model. Speech is turned into text on this Mac.",
            state: if model { "once" } else { "off" },
            note: if model { String::new() } else { "Only if you press Download on the Voice page.".into() },
        },
        Service {
            id: "youtube",
            title: "YouTube videos",
            host: "YouTube, through yt-dlp",
            sends: "The link you hand to perch play.",
            state: "on_use",
            note: String::new(),
        },
    ];
    Privacy { hub, listen, local_only, permissions, services }
}
