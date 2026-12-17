//! # perch-proto
//!
//! The Perch wire format, shared by `perchd` (the device), `perch-hub` (the host) and
//! modules written in any language.
//!
//! Every message is one JSON object on one line, tagged by `"type"`. Unknown fields are
//! ignored. Unknown `type`s fail to parse; receivers log and skip them, so the protocol can
//! grow without breaking older peers.
//!
//! Topology: `module(s) <-> perch-hub <-> perchd`. Modules talk to the hub over stdio (when
//! the hub spawns them) or TCP (`HUB_PORT`, for scripts and hooks). The hub talks to the device
//! over TCP (`DEVICE_PORT`, usually tunnelled through `adb forward`).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub mod overrides;
pub mod themes;

pub const PROTOCOL_VERSION: u32 = 1;
/// perchd listens here (on the device).
pub const DEVICE_PORT: u16 = 7777;
/// perch-hub's local API for scripts, hooks and ad-hoc clients.
pub const HUB_PORT: u16 = 7780;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "type")]
pub enum Msg {
    /// First message on any link. Hub -> device carries the clock.
    #[serde(rename = "hello")]
    Hello(Hello),
    /// Colour tokens. Any subset; missing tokens keep their current value.
    #[serde(rename = "theme")]
    Theme(Theme),
    /// Create or replace a screen.
    #[serde(rename = "screen.set")]
    ScreenSet(Screen),
    /// Merge fields into widgets of an existing screen (by widget id).
    #[serde(rename = "screen.patch")]
    ScreenPatch(Patch),
    #[serde(rename = "screen.remove")]
    ScreenRemove { id: String },
    /// Navigation order and the four preset buttons.
    #[serde(rename = "screen.order")]
    ScreenOrder(Order),
    /// Bring a screen to the front.
    #[serde(rename = "screen.show")]
    ScreenShow { id: String },
    /// Upload an image (album art, icons...). Widgets reference it by id.
    #[serde(rename = "image.put")]
    ImagePut(ImagePut),
    /// One video frame (JPEG, base64) for the `video` widgets whose `image` is `id`. Not kept:
    /// the device shows the latest and drops frames it can't keep up with.
    #[serde(rename = "frame")]
    Frame { id: String, jpg: String },
    /// Ask the human. Modal; answered with a `decision`.
    #[serde(rename = "request")]
    Request(Request),
    #[serde(rename = "cancel")]
    Cancel { id: String },
    /// A notification: a banner on the device, kept in its Notification Center.
    #[serde(rename = "notify")]
    Notify(Notify),
    /// Device preferences (brightness, idle, do not disturb...). Device -> hub: the full set,
    /// on connect and whenever it changes. Hub/client -> device: any subset to change.
    #[serde(rename = "settings")]
    Settings(Settings),
    /// Device -> requester: the human chose.
    #[serde(rename = "decision")]
    Decision(Decision),
    /// Device -> screen owner: knob / press / tap / preset on a screen.
    #[serde(rename = "input")]
    Input(Input),
    /// Device -> everyone: this screen is now on the display.
    #[serde(rename = "visible")]
    Visible { screen: String },
    /// Module -> hub: press a shortcut ("cmd+shift+m") and/or type text in the app in front,
    /// with the hub's Accessibility permission (so modules don't each need it).
    #[serde(rename = "keys")]
    Keys {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        combo: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        text: String,
    },
    /// Hub -> device: the Mac locked (`on`) or unlocked. The device goes to standby if the
    /// user wants that, and comes back when it unlocks.
    #[serde(rename = "standby")]
    Standby { on: bool },
    #[serde(rename = "ping")]
    Ping {},
    #[serde(rename = "pong")]
    Pong {
        #[serde(default)]
        pending: usize,
    },
    /// Ask the device to save a PNG of the current frame.
    #[serde(rename = "screenshot")]
    Screenshot {},
    /// Device -> hub: a chunk of microphone audio (push-to-talk). Mono S16LE PCM, base64.
    #[serde(rename = "audio")]
    Audio(Audio),
    /// Hub -> device and hub -> module: what was said in a push-to-talk stream.
    #[serde(rename = "voice")]
    Voice(Voice),
    /// Hub -> modules: the microphone went live / quiet (media pauses and resumes).
    #[serde(rename = "mic")]
    Mic {
        on: bool,
    },
    /// Module -> device: open the Car Thing's mic for `screen`, as if TALK were tapped (a call
    /// asking for your next turn). `auto`: it stops by itself when you stop talking, and after
    /// twelve seconds of nothing.
    /// `stop`: the call is over: close the mic if it's open for it, and let music play again
    /// (during a call it stays paused between turns).
    #[serde(rename = "listen")]
    Listen {
        #[serde(default)]
        screen: String,
        #[serde(default)]
        auto: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        stop: bool,
    },
    /// Client -> hub: ask for a snapshot (the configurator app uses this). The hub answers with
    /// a filled-in `status`, preceded by `image.put` for every image when `images` is set.
    #[serde(rename = "status")]
    Status(Status),
    #[serde(rename = "log")]
    Log {
        #[serde(default)]
        level: String,
        msg: String,
    },
}

impl Msg {
    /// Encode as one JSON line (with trailing newline).
    pub fn to_line(&self) -> String {
        let mut s = serde_json::to_string(self).expect("Msg always serialises");
        s.push('\n');
        s
    }

    pub fn parse(line: &str) -> Result<Msg, serde_json::Error> {
        serde_json::from_str(line.trim())
    }
}

fn is_empty(s: &str) -> bool {
    s.is_empty()
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Hello {
    #[serde(default)]
    pub v: u32,
    /// "hub" | "device" | "module" | "client"
    #[serde(default, skip_serializing_if = "is_empty")]
    pub role: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub name: String,
    /// Unix time in seconds (hub -> device sets the device clock).
    #[serde(default)]
    pub epoch: f64,
    #[serde(default)]
    pub tz_offset_min: i32,
}

/// Colour tokens as `#rrggbb`. All optional.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Theme {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raised: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dim: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ok: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warn: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub err: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
    /// Keep-out circle `[cx, cy, r]` in logical pixels for hardware that overlaps the panel
    /// (the Car Thing's knob sits over the top-right corner). Layout avoids it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keepout: Option<[f32; 3]>,
    /// Name of the classic skin the retro player should use ("" = built-in look). The hub sends
    /// its sprite sheets as `skin/<sheet>` images first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<String>,
    /// A theme by name: the device starts from its defaults and applies the rest of this message,
    /// so switching themes leaves nothing of the last one behind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Panels: "card" (filled, rounded), "frame" (outline with corner brackets) or "flat".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel: Option<String>,
    /// Background layer: "" | "scanlines" | "grid" | "hex" | "dots".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deco: Option<String>,
    /// Gauges: "ring" or "segments".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gauge: Option<String>,
    /// Questions from agents: "card" or "alarm" (full-screen, hazard stripes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert: Option<String>,
    /// Font for titles and big numbers: "bold", "condensed", "narrow" or "mono".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    /// Small system codes on every panel label ("3F // CPU") and ruler ticks on frames.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codes: Option<bool>,
    /// Screen titles in capitals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caps: Option<bool>,
    /// How screens change: "slide" | "fade" | "wipe" | "glitch" | "none".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<String>,
    /// "overhaul": the fully designed command-centre look (its own chrome, boot sequence and
    /// alarms, always animating). Only the built-in theme of that name sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// Type family for everything on screen: "manrope", "archivo", "figtree", "vt323", "inter"
    /// or "" (DejaVu). Glyphs a family lacks fall back to DejaVu.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// How the big screens are laid out: "object", "sleeve", "tiles", "radio", "swiss" or ""
    /// (the classic card). Now Playing and the agent call screen follow it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
}

impl Theme {
    /// Every field `o` sets replaces this one's.
    pub fn overlay(&mut self, o: &Theme) {
        macro_rules! take {
            ($($f:ident),*) => { $( if o.$f.is_some() { self.$f = o.$f.clone(); } )* };
        }
        take!(bg, surface, raised, line, text, dim, faint, accent, ok, warn, err, radius, keepout, skin, name, panel, deco, gauge, alert, display, codes, caps, motion, mode, font, layout);
    }
}

fn d_cols() -> u8 {
    3
}
fn d_rows() -> u8 {
    2
}

/// A screen is a grid of widgets. Modules describe it; the device lays it out and draws it.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Screen {
    pub id: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub title: String,
    #[serde(default = "d_cols")]
    pub cols: u8,
    #[serde(default = "d_rows")]
    pub rows: u8,
    /// "nav" (default): the knob pages between screens.
    /// "capture": knob turns/presses go to the screen's owner (e.g. volume).
    #[serde(default, skip_serializing_if = "is_empty")]
    pub knob: String,
    /// Hidden screens stay out of the pager and swipe rotation; they're opened with
    /// `screen.show` and Back returns to wherever the user came from.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// "capture": left/right swipes go to the screen's owner (`input` kind `swipe`, value +1 =
    /// next) instead of paging between screens.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub swipe: String,
    /// Push-to-talk on this screen sends the words to its owner (a `voice` message), whatever
    /// the hub's voice target is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub voice: bool,
    /// "capture": Back stays on this screen and comes to its owner (`input` kind `back`), to go
    /// up a level inside it; send the screen again without it to let Back leave.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub back: String,
    #[serde(default)]
    pub widgets: Vec<Widget>,
}

/// One widget. Which fields matter depends on `kind`; see docs/PROTOCOL.md.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Widget {
    pub id: String,
    /// stat | gauge | bar | spark | bars | list | text | clock | image | nowplaying
    #[serde(default, skip_serializing_if = "is_empty")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub label: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub sub: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Item>,
    /// A transcript, oldest first: `label` is who ("you", "bot", "tool"), `sub` what they said.
    /// A bot widget with lines draws the face on the left and the conversation on the right.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<Item>,
    /// "" | ok | warn | err | accent | dim
    #[serde(default, skip_serializing_if = "is_empty")]
    pub tone: String,
    /// Image id (from `image.put`).
    #[serde(default, skip_serializing_if = "is_empty")]
    pub image: String,
    /// Visual variant, e.g. "retro" for `nowplaying`. Unknown styles fall back to the default.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub style: String,
    /// Media: is it playing? (the device interpolates `value` = position while true)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playing: Option<bool>,
    /// 0..1 level shown as an overlay when it changes (volume).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<f32>,
    /// Grid cell [col, row]; auto-placed when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[u8; 2]>,
    /// Cell span [cols, rows]; default [1, 1].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<[u8; 2]>,
    /// `nowplaying`: shuffle state, "off" | "on" | "smart".
    #[serde(default, skip_serializing_if = "is_empty")]
    pub shuffle: String,
    /// `nowplaying`: repeat state, "off" | "one" | "all".
    #[serde(default, skip_serializing_if = "is_empty")]
    pub repeat: String,
    /// `nowplaying`: extra buttons to show: "shuffle", "repeat", "library", "style".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<String>,
    /// Now Playing: the looks you switched on, for the Style key's picker (modern, glass,
    /// waveform, jukebox, retro). Fewer than two: Style steps through them as before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub looks: Vec<String>,
    /// `menu`: tab labels across the top; `tab` is the active one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tabs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<u32>,
    /// `menu`: selected row. Setting it (or changing `items`/`tab`) moves the highlight.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sel: Option<u32>,
    /// `bot`: idle | starting | listening | thinking | talking | error (the device animates it).
    #[serde(default, skip_serializing_if = "is_empty")]
    pub state: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub label: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub sub: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub value: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub tone: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Patch {
    pub screen: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Partial widget objects; each must carry `id`. Unknown ids are appended.
    #[serde(default)]
    pub widgets: Vec<Map<String, Value>>,
}

impl Screen {
    /// Merge a patch. Returns the ids of widgets whose `value`, `playing` or `level` changed.
    pub fn apply(&mut self, p: &Patch) -> Vec<String> {
        if let Some(t) = &p.title {
            self.title = t.clone();
        }
        let mut touched = Vec::new();
        for w in &p.widgets {
            let Some(id) = w.get("id").and_then(Value::as_str) else { continue };
            let animated = ["value", "playing", "level"].iter().any(|k| w.contains_key(*k));
            if let Some(existing) = self.widgets.iter_mut().find(|x| x.id == id) {
                let mut v = serde_json::to_value(&*existing).unwrap_or(Value::Null);
                if let Value::Object(m) = &mut v {
                    for (k, val) in w {
                        m.insert(k.clone(), val.clone());
                    }
                }
                if let Ok(nw) = serde_json::from_value::<Widget>(v) {
                    *existing = nw;
                }
            } else if let Ok(nw) = serde_json::from_value::<Widget>(Value::Object(w.clone())) {
                self.widgets.push(nw);
            }
            if animated {
                touched.push(id.to_string());
            }
        }
        touched
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Order {
    #[serde(default)]
    pub order: Vec<String>,
    /// Screen ids for preset buttons 1..4.
    #[serde(default)]
    pub presets: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct ImagePut {
    pub id: String,
    /// Base64 PNG. This is what the device accepts.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub png: String,
    /// Hub only: base64 bytes of any common format (jpeg, png, webp...), normalised to `png`.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub data: String,
    /// Hub only: a file path on the hub machine, normalised to `png`.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub path: String,
    /// Hub only: max edge in pixels when normalising (default 320).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<u32>,
    /// Hub only: a photo for the whole screen. Turned upright, then scaled to cover 800 x 480
    /// and cropped around the upper middle (where faces usually are), instead of fitting `max`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cover: bool,
    /// Forget this image (on the hub and the device) instead of sending one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub drop: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Request {
    #[serde(default)]
    pub id: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub source: String,
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub detail: String,
    /// Up to four; default ["Approve", "Deny"].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub tone: String,
    /// What preset button 2 ("Open") brings to the front on the computer: a URL, an app
    /// bundle id (`com.anthropic.claudefordesktop`), an app name, or something the requester
    /// handles itself (it gets the decision with `via: "open"`).
    #[serde(default, skip_serializing_if = "is_empty")]
    pub open: String,
    /// Don't offer a spoken reply (hold or double-press Back) for this one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_voice: bool,
}

impl Request {
    pub fn options_or_default(&self) -> Vec<String> {
        if self.options.is_empty() {
            vec!["Approve".into(), "Deny".into()]
        } else {
            self.options.iter().take(4).cloned().collect()
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Decision {
    pub id: String,
    /// The option picked; empty for `dismiss`, `open` and spoken replies.
    pub choice: String,
    pub index: usize,
    /// knob | touch | voice | dismiss | open
    #[serde(default, skip_serializing_if = "is_empty")]
    pub via: String,
    /// A spoken reply, transcribed (`via: "voice"`).
    #[serde(default, skip_serializing_if = "is_empty")]
    pub text: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Notify {
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub detail: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub tone: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ttl_s: Option<f32>,
    /// Set by the hub (unique per hub run); the device uses it to skip replays it already has.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub id: String,
    /// Who sent it; the hub fills in the module name.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub source: String,
    /// When it happened (unix seconds); the hub fills it in.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub at: f64,
    /// What "Open" brings forward on the computer (URL, bundle id or app name).
    #[serde(default, skip_serializing_if = "is_empty")]
    pub open: String,
    /// Banner only: don't keep it in the Notification Center ("Playing Strobe").
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub transient: bool,
    /// Notification Center only, no banner (the hub uses this to replay history).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub quiet: bool,
    /// One of Perch's own reminders (stand up, water, look away): the hub rings the Mac's alert
    /// sound for these when that's switched on (Perch for Mac, Notifications). Off by default.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chime: bool,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// Device preferences. Every field is optional so a message can change just one.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Settings {
    /// Backlight in percent (5..=100) when automatic brightness is off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brightness: Option<u8>,
    /// Let the Car Thing's light sensor set the brightness (the stock behaviour).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_brightness: Option<bool>,
    /// Dim after this many idle minutes (0 = never).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dim_after_min: Option<u32>,
    /// Turn the screen off after this many idle minutes (0 = never). Any touch or button wakes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub off_after_min: Option<u32>,
    /// Do not disturb: no banners, and agent questions wait in the Notification Center.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dnd: Option<bool>,
    /// Banners only for agent questions, warnings and errors; the rest waits quietly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub important_only: Option<bool>,
    /// Show the Notification Center screen (and the badge in the header).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<bool>,
    /// Turn the knob the other way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub knob_reverse: Option<bool>,
    /// The quick menu's items, in order: any of brightness, notifications, quiet, inbox,
    /// dictate, nowplaying, screenoff, settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub menu: Option<Vec<String>>,
    /// The top button that opens the quick menu when held: 1-4 (presets) or 5 (top right, above
    /// the knob, the default); 0 = none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub menu_button: Option<u8>,
    /// Standby (calm full-screen faces) after this many idle minutes; 0 = never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standby_after_min: Option<u32>,
    /// Standby while the Mac is locked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standby_locked: Option<bool>,
    /// Change face every this many minutes; 0 = stay on one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standby_rotate_min: Option<u32>,
    /// Faces in order: clock, album, weather, photos, analog, words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standby_faces: Option<Vec<String>>,
    /// Best score in the hidden game.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_best: Option<u32>,
    /// The warm filter: less blue and a little less contrast over every screen, for late hours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warm: Option<bool>,
    /// The mini player along the bottom of other screens while music plays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mini: Option<bool>,
    /// What holding each top button does, buttons 1-5 in order: "" (nothing), "menu" (the quick
    /// menu), "talk:<agent>" (talk to that agent while it's held, from any screen), "note" (a
    /// quick note while it's held), another action (see the Buttons page) or a screen id. Wins
    /// over `menu_button` when a message has both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holds: Option<Vec<String>>,
    /// What a press of Back does: "back" (the default), another action, a screen id or "".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back_press: Option<String>,
    /// What holding Back does: "talk" (push-to-talk to the screen you're on, the default; a
    /// double-press keeps the mic on), "talk:<agent>", "note", "menu", another action or "".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back_hold: Option<String>,
    /// Banners: "compact", "standard" (the default) or "large" (the detail wraps).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banner_size: Option<String>,
    /// Banner text size in percent of the theme's (80-180, 100 by default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banner_text: Option<u8>,
    /// How long a banner stays, in seconds; 0 = as long as its sender asks (5 s if it doesn't say).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banner_secs: Option<f32>,
    /// Banner opacity in percent (40-100).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banner_opacity: Option<u8>,
    /// Banner typeface: "theme" (the default), "rounded", "inter", "manrope", "condensed",
    /// "serif", "mono" or "pixel".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banner_font: Option<String>,
    /// Banner colours: "theme" (the default), "dark", "light" or "tone" (the banner takes its
    /// notification's colour).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banner_colors: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Input {
    #[serde(default)]
    pub screen: String,
    /// knob | press | tap | preset | back
    pub kind: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub widget: String,
    #[serde(default)]
    pub value: i32,
}

/// Push-to-talk audio. One stream per hold; `end: true` closes it (may carry no PCM).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Audio {
    pub stream: String,
    #[serde(default)]
    pub seq: u32,
    #[serde(default = "d_rate")]
    pub rate: u32,
    /// Base64 of mono signed 16-bit little-endian samples.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub pcm: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub end: bool,
    /// Screen that was visible when the user started talking.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub screen: String,
    /// The popup (request id) the user is answering, if one was open.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub request: String,
    /// "hold" (until Back is let go), "latch" (double-press; until Back is pressed again) or, on
    /// the last chunk, "cancel" (throw it away: CANCEL on the agent screen).
    #[serde(default, skip_serializing_if = "is_empty")]
    pub mode: String,
    /// For this agent (its name on the Bots screen), whatever screen is showing: a button held
    /// to talk to it.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub to: String,
}

fn d_rate() -> u32 {
    16000
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct SourceInfo {
    pub name: String,
    pub kind: String,
}

/// Hub snapshot for configurators. Screens are as modules sent them (before layout overrides).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Status {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub images: bool,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub version: String,
    #[serde(default)]
    pub device: bool,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub visible: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<SourceInfo>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screens: Vec<Screen>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub presets: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
    /// Can the hub press keys / paste on this computer (macOS Accessibility)?
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accessibility: Option<bool>,
    /// The device's preferences, as it last reported them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
    /// Questions waiting for an answer, oldest first (ids as the device knows them). A client
    /// can answer one with a `decision`; the device's copy goes away.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requests: Vec<Request>,
    /// Asking: include `permissions` in the answer (macOS only; it takes a moment).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub perms: bool,
    /// What macOS lets the hub do (Privacy & Security), when asked with `perms`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<Permission>,
}

/// One macOS privacy permission as the hub has it. `id` is accessibility, screen, camera,
/// microphone, calendars, reminders or automation (with the app's bundle id in `target`).
/// `state` is granted, off, not_asked, denied, restricted, write_only, not_running, checking or
/// unknown.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Permission {
    pub id: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub target: String,
    pub state: String,
}

/// A transcript. `text` empty + `error` set when recognition failed.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Voice {
    #[serde(default)]
    pub stream: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub screen: String,
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub error: String,
    /// Set when this answers a popup: the device previews it, then sends it as the reply.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub request: String,
    /// Where the words went: "reply" | "pasted" | "hotkey" | "module" | "note".
    #[serde(default, skip_serializing_if = "is_empty")]
    pub via: String,
    /// A quick note: where it was saved ("Notes · 2026-12-11"); Back on the device undoes it.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub saved: String,
    /// The agent it was said to (see `Audio::to`).
    #[serde(default, skip_serializing_if = "is_empty")]
    pub to: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_patch() {
        let line = r#"{"type":"screen.set","id":"s","widgets":[{"id":"cpu","kind":"gauge","value":0.2,"text":"20%"}]}"#;
        let Msg::ScreenSet(mut s) = Msg::parse(line).unwrap() else { panic!() };
        assert_eq!(s.cols, 3);
        let p: Patch = serde_json::from_str(r#"{"screen":"s","widgets":[{"id":"cpu","value":0.5},{"id":"new","kind":"stat"}]}"#).unwrap();
        let touched = s.apply(&p);
        assert_eq!(touched, vec!["cpu".to_string()]);
        assert_eq!(s.widgets[0].value, Some(0.5));
        assert_eq!(s.widgets[0].text, "20%");
        assert_eq!(s.widgets.len(), 2);
        assert!(Msg::parse(r#"{"type":"ping"}"#).is_ok());
        assert!(Msg::parse(r#"{"type":"nope"}"#).is_err());
    }
}
