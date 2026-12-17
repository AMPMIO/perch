//! The router. Single-threaded: every source, the device link and the API feed one channel.
//!
//! * Screens and images are namespaced by source name (`sysmon/main`), so modules can't collide.
//! * The hub keeps the full picture (screens, images, pending requests) and replays it whenever
//!   the device (re)connects, so perchd can stay stateless and reboot freely.
//! * Requests get device-unique ids; decisions are routed back to the asking source with its
//!   original id. A source that disconnects has its open requests cancelled on the device.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use perch_proto::overrides;
use perch_proto::{Decision, Hello, ImagePut, Input, Msg, Notify, Order, Request, Screen, Settings, SourceInfo, Status, Voice, PROTOCOL_VERSION};
use serde_json::Value;

use crate::config::Config;
use crate::images;
use crate::layouts::Layouts;

pub enum Ev {
    SourceUp { src: u64, name: String, kind: &'static str, tx: Sender<Msg> },
    FromSource { src: u64, msg: Msg },
    SourceDown { src: u64 },
    DeviceUp(Sender<Msg>),
    FromDevice(Msg),
    DeviceDown,
    /// Periodic housekeeping (layout hot-reload).
    Tick,
    /// A push-to-talk transcript (or error) is ready.
    Voice(Voice),
}

struct Source {
    name: String,
    kind: &'static str,
    tx: Sender<Msg>,
}

/// One push-to-talk, and where its words are going.
struct Talk {
    route: Route,
    screen: String,
    request: String,
    /// The agent it's for (a button held for one), if any.
    to: String,
    pcm: Vec<u8>,
    rate: u32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Route {
    /// Answer the open popup (the device previews, then sends the reply).
    Reply,
    /// Hold the dictation app's shortcut; it does the listening.
    Hotkey,
    /// Transcribe and paste into the app in front.
    Paste,
    /// Hand the words to the module that owns the screen (music commands, ...).
    Module,
    /// A quick note from the quick menu: transcribe and save it.
    Note,
}

struct Pending {
    src: u64,
    orig: String,
    req: Request,
    /// Arrival order, so lists of what's waiting read oldest first.
    seq: u64,
}

pub struct Hub {
    cfg: Config,
    base: PathBuf,
    device: Option<Sender<Msg>>,
    sources: HashMap<u64, Source>,
    screens: HashMap<String, Screen>,
    arrival: Vec<String>,
    images: HashMap<String, String>,
    image_lru: VecDeque<String>,
    pending: HashMap<String, Pending>,
    visible: String,
    seq: u64,
    layouts: Layouts,
    tx: Sender<Ev>,
    /// Push-to-talk streams in progress.
    talks: HashMap<String, Talk>,
    /// The Mac's screen is locked (standby follows it).
    locked: bool,
    /// The Mac's appearance when we last looked (None: not watching).
    dark: Option<bool>,
    /// The last quick note, so the device can take it back.
    last_note: Option<(String, crate::notes::Saved)>,
    /// hub.toml and when we last read it: order, presets, theme and voice reload live.
    cfg_file: Option<(PathBuf, Option<std::time::SystemTime>)>,
    /// Sprite sheets of the active skin as (image id, base64 PNG); replayed on reconnect.
    skin: Vec<(String, String)>,
    /// Recent notifications (oldest first), replayed quietly when the device reconnects so its
    /// Notification Center survives a perchd restart.
    recent: VecDeque<Notify>,
    /// Makes notification ids unique across hub runs.
    run_id: u64,
    /// The device's preferences as it last reported them (for the Mac app).
    device_settings: Option<Settings>,
    /// A module's voice call on this screen: the music stays paused between its turns.
    call: Option<String>,
    /// Screens of your own (`mix/…`) last sent to the device, so removed ones can be taken away.
    mixes_sent: HashSet<String>,
}

const RECENT_MAX: usize = 50;

fn now_epoch() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

pub fn hello() -> Msg {
    let epoch = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    Msg::Hello(Hello { v: PROTOCOL_VERSION, role: "hub".into(), name: "perch-hub".into(), epoch, tz_offset_min: tz_offset_min() })
}

fn tz_offset_min() -> i32 {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        (tm.tm_gmtoff / 60) as i32
    }
}

fn sanitize(name: &str) -> String {
    let s: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(32).collect();
    if s.is_empty() { "client".into() } else { s }
}

/// Namespace an id under `name/` unless it already is.
fn ns(name: &str, id: &str) -> String {
    if id.starts_with(&format!("{name}/")) { id.to_string() } else { format!("{name}/{id}") }
}

/// Image references may point into other namespaces explicitly ("other/art").
fn ns_image(name: &str, id: &str) -> String {
    if id.is_empty() || id.contains('/') { id.to_string() } else { format!("{name}/{id}") }
}

impl Hub {
    pub fn new(cfg: Config, base: PathBuf, layouts: Layouts, tx: Sender<Ev>) -> Self {
        Hub {
            cfg,
            base,
            device: None,
            sources: HashMap::new(),
            screens: HashMap::new(),
            arrival: Vec::new(),
            images: HashMap::new(),
            image_lru: VecDeque::new(),
            pending: HashMap::new(),
            visible: String::new(),
            seq: 0,
            layouts,
            tx,
            talks: HashMap::new(),
            last_note: None,
            locked: false,
            dark: None,
            skin: Vec::new(),
            recent: VecDeque::new(),
            run_id: now_epoch() as u64,
            device_settings: None,
            call: None,
            mixes_sent: HashSet::new(),
            cfg_file: crate::config::default_path().map(|p| {
                let m = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
                (p, m)
            }),
        }
    }

    pub fn run(mut self, rx: Receiver<Ev>) {
        self.load_skin();
        // Shortcut and paste routes need Accessibility: ask up front so perch-hub shows up in
        // System Settings before the first push-to-talk, not in the middle of one.
        let vc = &self.cfg.voice;
        if vc.enabled && vc.target != "perch" && !crate::keys::trusted(false) {
            eprintln!("perch-hub: needs Accessibility to press the dictation shortcut / paste; asking macOS");
            crate::keys::trusted(true);
        }
        for ev in rx {
            self.handle(ev);
        }
    }

    fn to_device(&self, m: Msg) {
        if let Some(d) = &self.device {
            let _ = d.send(m);
        }
    }

    fn reply(&self, src: u64, m: Msg) {
        if let Some(s) = self.sources.get(&src) {
            let _ = s.tx.send(m);
        }
    }

    /// Translate a full screen id into what `src` should see (local id inside its namespace).
    fn local_for(&self, src: &Source, full: &str) -> String {
        full.strip_prefix(&format!("{}/", src.name)).unwrap_or(full).to_string()
    }

    /// The screen `src` should consider visible: on a screen of your own, the screen its tiles
    /// come from (so it keeps them up to date), otherwise whatever is showing.
    fn visible_for(&self, src: &Source) -> String {
        let mut shown = self.visible.clone();
        if overrides::is_mix(&self.visible) {
            if let Some(o) = self.layouts.map.get(&self.visible) {
                let mine = format!("{}/", src.name);
                if let Some(t) = o.tiles.iter().find(|t| t.from.starts_with(&mine)) {
                    shown = t.from.clone();
                }
            }
        }
        self.local_for(src, &shown)
    }

    /// Screens of your own (`mix/…` in layouts.json), composed from the tiles' screens as they
    /// stand and with their own overrides applied. Empty ones stay off the device.
    fn mix_screens(&self) -> Vec<Screen> {
        let mut ids: Vec<&String> = self.layouts.map.keys().filter(|k| overrides::is_mix(k)).collect();
        ids.sort();
        ids.into_iter()
            .filter_map(|id| {
                let o = &self.layouts.map[id];
                if o.tiles.is_empty() {
                    return None;
                }
                let s = overrides::compose(id, o, |sid| self.screens.get(sid), &self.layouts.map);
                Some(overrides::apply_screen(o, &s))
            })
            .collect()
    }

    /// Send the mixes (all of them, or those borrowing from screen `from`) and take away mixes
    /// that no longer exist.
    fn send_mixes(&mut self, from: Option<&str>) {
        let shown = self.mix_screens();
        for s in &shown {
            let uses = from.map_or(true, |f| self.layouts.map.get(&s.id).is_some_and(|o| o.tiles.iter().any(|t| t.from == f)));
            if uses {
                self.to_device(Msg::ScreenSet(s.clone()));
            }
        }
        if from.is_none() {
            let now: HashSet<String> = shown.into_iter().map(|s| s.id).collect();
            for gone in self.mixes_sent.difference(&now) {
                self.to_device(Msg::ScreenRemove { id: gone.clone() });
            }
            self.mixes_sent = now;
        }
    }

    fn handle(&mut self, ev: Ev) {
        match ev {
            Ev::SourceUp { src, name, kind, tx } => {
                if kind != "client" {
                    eprintln!("perch-hub: source {name} ({kind}) up");
                }
                let _ = tx.send(hello());
                let source = Source { name, kind, tx };
                if !self.visible.is_empty() {
                    let _ = source.tx.send(Msg::Visible { screen: self.visible_for(&source) });
                }
                self.sources.insert(src, source);
            }
            Ev::SourceDown { src } => {
                let gone: Vec<String> = self.pending.iter().filter(|(_, p)| p.src == src).map(|(k, _)| k.clone()).collect();
                for id in gone {
                    self.pending.remove(&id);
                    self.to_device(Msg::Cancel { id });
                }
                if let Some(s) = self.sources.remove(&src) {
                    if s.kind != "client" {
                        eprintln!("perch-hub: source {} down", s.name);
                    }
                }
            }
            Ev::FromSource { src, msg } => self.from_source(src, msg),
            Ev::DeviceUp(tx) => {
                self.device = Some(tx);
                self.sync_device();
                self.mixes_sent.clear();
                self.send_mixes(None);
                if self.locked {
                    self.to_device(Msg::Standby { on: true });
                }
            }
            Ev::DeviceDown => self.device = None,
            Ev::Tick => {
                let locked = crate::lock::screen_locked();
                if locked != self.locked {
                    self.locked = locked;
                    eprintln!("perch-hub: Mac {}", if locked { "locked" } else { "unlocked" });
                    self.to_device(Msg::Standby { on: locked });
                }
                self.reload_config();
                self.watch_appearance();
                if self.layouts.reload_if_changed() {
                    for id in &self.arrival {
                        if let Some(s) = self.screens.get(id) {
                            self.to_device(Msg::ScreenSet(self.layouts.apply_screen(s)));
                        }
                    }
                    self.send_mixes(None);
                }
            }
            Ev::FromDevice(msg) => self.from_device(msg),
            Ev::Voice(v) => self.voice(v),
        }
    }

    /// Follow the Mac's light and dark appearance, when something asks to: Daylight and
    /// Nightfall swap, and the warm filter comes on at dark and goes off at light. Only the
    /// moment it changes counts, so switching the filter by hand in between sticks.
    fn watch_appearance(&mut self) {
        let ap = self.cfg.appearance.clone();
        if !ap.follow_mac && !ap.warm_with_dark {
            self.dark = None;
            return;
        }
        let dark = crate::appearance::dark();
        let before = self.dark.replace(dark);
        if before == Some(dark) {
            return;
        }
        eprintln!("perch-hub: the Mac is {}", if dark { "dark" } else { "light" });
        if ap.follow_mac {
            let base = self.cfg_file.as_ref().and_then(|(p, _)| p.parent().map(std::path::Path::to_path_buf)).unwrap_or_default();
            let mut theme = crate::config::theme_for(&self.cfg.user_theme, &ap, dark, &base);
            theme.skin = self.cfg.theme.skin.clone();
            if format!("{:?}", theme) != format!("{:?}", self.cfg.theme) {
                self.cfg.theme = theme;
                self.to_device(Msg::Theme(self.cfg.theme.clone()));
            }
        }
        if ap.warm_with_dark && before.is_some() {
            self.to_device(Msg::Settings(perch_proto::Settings { warm: Some(dark), ..Default::default() }));
        }
    }

    /// Pick up edits to hub.toml that don't need a restart (order, presets, theme, voice).
    /// Module changes still need one; the configurator restarts the hub for those.
    fn reload_config(&mut self) {
        let Some((path, seen)) = &self.cfg_file else { return };
        let m = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        if &m == seen {
            return;
        }
        let path = path.clone();
        self.cfg_file = Some((path.clone(), m));
        let Ok(text) = std::fs::read_to_string(&path) else { return };
        match toml::from_str::<Config>(&text) {
            Ok(c) => {
                let skin_changed = c.skin != self.cfg.skin;
                let base = path.parent().map(std::path::Path::to_path_buf).unwrap_or_default();
                let dark = self.dark.unwrap_or_else(crate::appearance::dark);
                let mut theme = crate::config::theme_for(&c.theme, &c.appearance, dark, &base);
                theme.skin = self.cfg.theme.skin.clone();
                let theme_changed = format!("{:?}", theme) != format!("{:?}", self.cfg.theme);
                self.cfg.order = c.order;
                self.cfg.presets = c.presets;
                self.cfg.theme = theme;
                self.cfg.voice = c.voice;
                self.cfg.skin = c.skin;
                self.cfg.notifications = c.notifications;
                self.cfg.user_theme = c.theme;
                self.cfg.appearance = c.appearance;
                if skin_changed {
                    self.load_skin();
                    for (id, png) in &self.skin {
                        self.to_device(Msg::ImagePut(ImagePut { id: id.clone(), png: png.clone(), ..Default::default() }));
                    }
                }
                eprintln!("perch-hub: reloaded {}", path.display());
                if theme_changed || skin_changed {
                    self.to_device(Msg::Theme(self.cfg.theme.clone()));
                }
                self.to_device(self.order_msg());
            }
            Err(e) => eprintln!("perch-hub: {}: {e} (keeping previous settings)", path.display()),
        }
    }

    /// Unpack the configured .wsz into sprite sheets and name it in the theme.
    fn load_skin(&mut self) {
        self.skin.clear();
        let path = self.cfg.skin.path.trim().to_string();
        self.cfg.theme.skin = Some(String::new());
        if path.is_empty() {
            return;
        }
        let p = match (path.strip_prefix("~/"), std::env::var("HOME")) {
            (Some(rest), Ok(home)) => PathBuf::from(home).join(rest),
            _ => PathBuf::from(&path),
        };
        match perch_skin::load(&p) {
            Ok(s) => {
                let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
                for (name, png) in &s.sheets {
                    self.skin.push((format!("skin/{name}"), b64(png)));
                }
                self.skin.push(("skin/viscolor".into(), b64(&s.viscolor_png())));
                eprintln!("perch-hub: skin {} ({} sheets)", s.name, s.sheets.len());
                self.cfg.theme.skin = Some(s.name);
            }
            Err(e) => eprintln!("perch-hub: skin {}: {e}", p.display()),
        }
    }

    fn order_msg(&self) -> Msg {
        Msg::ScreenOrder(Order { order: self.cfg.order.clone(), presets: self.cfg.presets.clone() })
    }

    /// Replay the whole world to a freshly connected device.
    fn sync_device(&self) {
        self.to_device(hello());
        for (id, png) in &self.skin {
            self.to_device(Msg::ImagePut(ImagePut { id: id.clone(), png: png.clone(), ..Default::default() }));
        }
        self.to_device(Msg::Theme(self.cfg.theme.clone()));
        self.to_device(self.order_msg());
        for (id, png) in &self.images {
            self.to_device(Msg::ImagePut(ImagePut { id: id.clone(), png: png.clone(), ..Default::default() }));
        }
        for id in &self.arrival {
            if let Some(s) = self.screens.get(id) {
                self.to_device(Msg::ScreenSet(self.layouts.apply_screen(s)));
            }
        }
        for (id, p) in &self.pending {
            let mut r = p.req.clone();
            r.id = id.clone();
            self.to_device(Msg::Request(r));
        }
        for n in &self.recent {
            self.to_device(Msg::Notify(Notify { quiet: true, ..n.clone() }));
        }
    }

    fn from_source(&mut self, src: u64, msg: Msg) {
        let Some(source) = self.sources.get(&src) else { return };
        let name = source.name.clone();
        let kind = source.kind;
        match msg {
            Msg::Keys { combo, text } => {
                if !combo.is_empty() {
                    let r = crate::keys::press(&combo).and_then(|_| {
                        std::thread::sleep(std::time::Duration::from_millis(30));
                        crate::keys::release(&combo)
                    });
                    if let Err(e) = r {
                        eprintln!("perch-hub: {name}: keys {combo}: {e}");
                    }
                }
                if !text.is_empty() {
                    if let Err(e) = crate::keys::paste(&text) {
                        eprintln!("perch-hub: {name}: typing: {e}");
                    }
                }
                let _ = kind;
            }
            Msg::Hello(h) => {
                if kind == "client" && !h.name.is_empty() {
                    if let Some(s) = self.sources.get_mut(&src) {
                        s.name = sanitize(&h.name);
                    }
                }
            }
            Msg::Status(q) => {
                if q.images {
                    for (id, png) in &self.images {
                        self.reply(src, Msg::ImagePut(ImagePut { id: id.clone(), png: png.clone(), ..Default::default() }));
                    }
                }
                let st = Status {
                    images: false,
                    version: env!("CARGO_PKG_VERSION").into(),
                    device: self.device.is_some(),
                    visible: self.visible.clone(),
                    sources: self.sources.values().map(|s| SourceInfo { name: s.name.clone(), kind: s.kind.into() }).collect(),
                    screens: self.arrival.iter().filter_map(|id| self.screens.get(id).cloned()).collect(),
                    order: self.cfg.order.clone(),
                    presets: self.cfg.presets.clone(),
                    theme: Some(self.cfg.theme.clone()),
                    accessibility: Some(crate::keys::trusted(false)),
                    settings: self.device_settings.clone(),
                    requests: {
                        let mut v: Vec<(u64, Request)> = self.pending.values().map(|p| (p.seq, p.req.clone())).collect();
                        v.sort_by_key(|(seq, _)| *seq);
                        v.into_iter().map(|(_, r)| r).collect()
                    },
                    perms: false,
                    permissions: if q.perms { crate::perms::check() } else { Vec::new() },
                };
                self.reply(src, Msg::Status(st));
            }
            Msg::ScreenSet(mut s) => {
                s.id = ns(&name, &s.id);
                for w in &mut s.widgets {
                    w.image = ns_image(&name, &w.image);
                }
                if !self.arrival.contains(&s.id) {
                    self.arrival.push(s.id.clone());
                }
                let shown = self.layouts.apply_screen(&s);
                let id = s.id.clone();
                self.screens.insert(s.id.clone(), s);
                self.to_device(Msg::ScreenSet(shown));
                self.send_mixes(Some(&id));
            }
            Msg::ScreenPatch(mut p) => {
                p.screen = ns(&name, &p.screen);
                for w in &mut p.widgets {
                    if let Some(Value::String(img)) = w.get_mut("image") {
                        *img = ns_image(&name, img);
                    }
                }
                if let Some(s) = self.screens.get_mut(&p.screen) {
                    s.apply(&p);
                }
                self.to_device(Msg::ScreenPatch(self.layouts.apply_patch(&p)));
                // the same update on every screen of your own that borrows these tiles
                for (mid, o) in self.layouts.map.iter().filter(|(k, _)| overrides::is_mix(k)) {
                    if let Some(mp) = overrides::mix_patch(mid, o, &p, &self.layouts.map) {
                        self.to_device(Msg::ScreenPatch(overrides::apply_patch(o, &mp)));
                    }
                }
            }
            Msg::ScreenRemove { id } => {
                let id = ns(&name, &id);
                self.screens.remove(&id);
                self.arrival.retain(|x| x != &id);
                self.to_device(Msg::ScreenRemove { id: id.clone() });
                self.send_mixes(Some(&id));
            }
            // the device's own screens (device/inbox, device/settings) keep their ids
            Msg::ScreenShow { id } if id.starts_with("device/") => self.to_device(Msg::ScreenShow { id }),
            // a full id ("media/now") shows another module's screen; a bare one is our own
            Msg::ScreenShow { id } if id.contains('/') => self.to_device(Msg::ScreenShow { id }),
            Msg::ScreenShow { id } => self.to_device(Msg::ScreenShow { id: ns(&name, &id) }),
            Msg::Settings(s) => self.to_device(Msg::Settings(s)),
            Msg::Listen { screen, auto, stop } => {
                let screen = if screen.contains('/') { screen } else { ns(&name, if screen.is_empty() { "main" } else { &screen }) };
                // a call keeps the music paused between turns; when it ends, it may play again
                if stop {
                    if self.call.take().is_some() {
                        self.mic(false);
                    }
                } else if auto {
                    self.call = Some(screen.clone());
                }
                self.to_device(Msg::Listen { screen, auto, stop });
            }
            // typed words, delivered as if spoken on a screen (default: the one showing)
            Msg::Voice(mut v) if !v.text.trim().is_empty() => {
                if v.screen.is_empty() {
                    v.screen = self.visible.clone();
                }
                v.via = "module".into();
                if v.stream.is_empty() {
                    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
                    v.stream = format!("typed-{ms}");
                }
                self.voice(v);
            }
            Msg::ImagePut(ip) if ip.drop => {
                let id = ns_image(&name, &ip.id);
                self.images.remove(&id);
                self.image_lru.retain(|x| x != &id);
                self.to_device(Msg::ImagePut(ImagePut { id, drop: true, ..Default::default() }));
            }
            Msg::ImagePut(ip) => match images::normalize(&ip, &self.base) {
                Ok(png) => {
                    let id = ns_image(&name, &ip.id);
                    self.image_lru.retain(|x| x != &id);
                    self.image_lru.push_back(id.clone());
                    self.images.insert(id.clone(), png.clone());
                    while self.image_lru.len() > 16 {
                        if let Some(old) = self.image_lru.pop_front() {
                            self.images.remove(&old);
                        }
                    }
                    self.to_device(Msg::ImagePut(ImagePut { id, png, ..Default::default() }));
                }
                Err(e) => self.reply(src, Msg::Log { level: "warn".into(), msg: format!("image.put {}: {e}", ip.id) }),
            },
            Msg::Request(r) if !self.cfg.notifications.requests => {
                // questions are switched off: answer at once so the agent asks on the computer
                self.reply(src, Msg::Decision(Decision { id: r.id, via: "off".into(), ..Default::default() }));
            }
            Msg::Request(mut r) => {
                self.seq += 1;
                let orig = if r.id.is_empty() { format!("r{}", self.seq) } else { r.id.clone() };
                let dev_id = format!("{name}:{}:{orig}", self.seq);
                if r.source.is_empty() {
                    r.source = name.clone();
                }
                r.id = dev_id.clone();
                self.pending.insert(dev_id, Pending { src, orig, req: r.clone(), seq: self.seq });
                self.to_device(Msg::Request(r));
            }
            // answered from Perch for Mac: the asker hears it, and the device lets it go
            Msg::Decision(d) if kind == "client" => {
                if let Some(p) = self.pending.remove(&d.id) {
                    self.to_device(Msg::Cancel { id: d.id.clone() });
                    let via = if d.via.is_empty() { "mac".to_string() } else { d.via.clone() };
                    crate::reqlog::record(&p.req, &d.choice, &via, &d.text);
                    self.reply(p.src, Msg::Decision(Decision { id: p.orig, via, ..d }));
                }
            }
            Msg::Cancel { id } => {
                let found = self.pending.iter().find(|(_, p)| p.src == src && p.orig == id).map(|(k, _)| k.clone());
                if let Some(dev_id) = found {
                    if let Some(p) = self.pending.remove(&dev_id) {
                        crate::reqlog::record(&p.req, "", "withdrawn", "");
                    }
                    self.to_device(Msg::Cancel { id: dev_id });
                }
            }
            // video frames go straight through, namespaced like images and never kept
            Msg::Frame { id, jpg } => self.to_device(Msg::Frame { id: ns_image(&name, &id), jpg }),
            Msg::Notify(_) if !self.cfg.notifications.enabled => {}
            Msg::Notify(mut n) => {
                self.seq += 1;
                n.id = format!("n{}-{}", self.run_id, self.seq);
                if n.source.is_empty() {
                    n.source = name.clone();
                }
                if n.at == 0.0 {
                    n.at = now_epoch();
                }
                if !n.transient {
                    self.recent.push_back(Notify { quiet: false, ..n.clone() });
                    while self.recent.len() > RECENT_MAX {
                        self.recent.pop_front();
                    }
                }
                if self.chimes(&n) {
                    crate::sound::play(&self.cfg.notifications.sound_name);
                }
                self.to_device(Msg::Notify(n));
            }
            Msg::Theme(t) => self.to_device(Msg::Theme(t)),
            Msg::Screenshot {} => self.to_device(Msg::Screenshot {}),
            Msg::Ping {} => {
                let pending = self.pending.values().filter(|p| p.src == src).count();
                self.reply(src, Msg::Pong { pending });
            }
            Msg::Log { level, msg } => eprintln!("[{name}] {level} {msg}"),
            other => eprintln!("perch-hub: {name} sent {:?}; ignored", std::mem::discriminant(&other)),
        }
    }

    fn from_device(&mut self, msg: Msg) {
        match msg {
            Msg::Settings(s) => self.device_settings = Some(s),
            // "Open" on a notification from the device's Notification Center
            Msg::Decision(d) if d.id.starts_with("note:") => {
                let id = &d.id["note:".len()..];
                if d.via == "clear" {
                    if id == "*" {
                        self.recent.clear();
                    } else {
                        self.recent.retain(|n| n.id != id);
                    }
                    return;
                }
                let target = self.recent.iter().find(|n| n.id == id).map(|n| n.open.clone()).unwrap_or_default();
                if d.via == "open" && !target.is_empty() {
                    if let Err(e) = crate::keys::open(&target) {
                        eprintln!("perch-hub: open {target}: {e}");
                    }
                }
            }
            Msg::Decision(d) => {
                if d.via == "open" {
                    if let Some(p) = self.pending.get(&d.id) {
                        let target = p.req.open.clone();
                        if !target.is_empty() && !target.starts_with("herdr:") {
                            if let Err(e) = crate::keys::open(&target) {
                                eprintln!("perch-hub: open {target}: {e}");
                            }
                        }
                    }
                }
                if let Some(p) = self.pending.remove(&d.id) {
                    crate::reqlog::record(&p.req, &d.choice, &d.via, &d.text);
                    self.reply(p.src, Msg::Decision(Decision { id: p.orig, ..d }));
                }
            }
            Msg::Input(i) if i.screen == "device/note" && i.kind == "undo" => {
                if let Some((stream, saved)) = self.last_note.take() {
                    if stream == i.widget {
                        match crate::notes::undo(&saved) {
                            Ok(()) => eprintln!("perch-hub: note {stream} taken back"),
                            Err(e) => eprintln!("perch-hub: note undo: {e}"),
                        }
                    }
                }
            }
            Msg::Input(mut i) => {
                // a tile on a screen of your own: back to the screen and widget it came from
                if overrides::is_mix(&i.screen) {
                    let Some((from, wid)) = overrides::split_tile(&i.widget) else { return };
                    let (from, wid) = (from.to_string(), wid.to_string());
                    i.screen = from;
                    i.widget = wid;
                }
                let Some((owner, _)) = i.screen.split_once('/') else { return };
                for s in self.sources.values().filter(|s| s.name == owner) {
                    let local = Input { screen: self.local_for(s, &i.screen), ..i.clone() };
                    let _ = s.tx.send(Msg::Input(local));
                }
            }
            Msg::Visible { screen } => {
                self.visible = screen;
                for s in self.sources.values() {
                    let _ = s.tx.send(Msg::Visible { screen: self.visible_for(s) });
                }
            }
            Msg::Audio(a) => {
                if !self.cfg.voice.enabled {
                    return;
                }
                if !self.talks.contains_key(&a.stream) {
                    self.talk_start(&a);
                }
                if !a.pcm.is_empty() {
                    if let (Some(t), Ok(b)) = (self.talks.get_mut(&a.stream), base64::engine::general_purpose::STANDARD.decode(a.pcm.as_bytes())) {
                        // the dictation app listens with its own mic; cap the rest at 2 minutes
                        if t.route != Route::Hotkey && t.pcm.len() + b.len() <= 120 * 2 * a.rate as usize {
                            t.pcm.extend_from_slice(&b);
                        }
                    }
                }
                if a.end && a.mode == "cancel" {
                    self.talk_cancel(&a.stream);
                } else if a.end {
                    self.talk_end(&a.stream);
                }
            }
            Msg::Log { level, msg } => eprintln!("perch-hub: device {level}: {msg}"),
            _ => {}
        }
    }

    /// Does this banner ring the Mac's alert sound? Only if that's on, for the kind it's on for,
    /// and only when the Car Thing will show the banner (not in Do not disturb, and not a quiet
    /// one while it shows important ones only).
    fn chimes(&self, n: &Notify) -> bool {
        let c = &self.cfg.notifications;
        let wanted = match c.sound.as_str() {
            "all" => true,
            "reminders" => n.chime,
            _ => false,
        };
        let s = self.device_settings.clone().unwrap_or_default();
        let important = matches!(n.tone.as_str(), "warn" | "err" | "error");
        wanted && !n.quiet && s.dnd != Some(true) && (s.important_only != Some(true) || important)
    }

    fn mic(&self, on: bool) {
        for s in self.sources.values().filter(|s| s.kind == "module") {
            let _ = s.tx.send(Msg::Mic { on });
        }
    }

    /// The first sign of a push-to-talk: decide where the words go, pause the music, and press
    /// the dictation app's shortcut if that's the route.
    fn talk_start(&mut self, a: &perch_proto::Audio) {
        let vc = &self.cfg.voice;
        let owner = a.screen.split_once('/').map(|(o, _)| o).unwrap_or("");
        let app_hotkey = !vc.hotkey.trim().is_empty();
        let route = if a.screen == "device/note" {
            Route::Note
        } else if !a.to.is_empty() {
            // a button held for an agent: straight to it, on the Bots screen
            if !self.screens.contains_key(&a.screen) {
                self.to_device(Msg::Voice(Voice { stream: a.stream.clone(), error: "The Bots screen isn't running (Perch for Mac, Modules)".into(), ..Default::default() }));
            }
            Route::Module
        } else if !a.request.is_empty() {
            Route::Reply
        } else if owner == "media" && vc.music_commands {
            Route::Module
        } else if self.screens.get(&a.screen).is_some_and(|s| s.voice) {
            // the screen asked for the words itself (a bot, a search box)
            Route::Module
        } else {
            match vc.target.as_str() {
                "perch" => Route::Module,
                "paste" => Route::Paste,
                "hotkey" if app_hotkey => Route::Hotkey,
                "auto" if app_hotkey => Route::Hotkey,
                _ => Route::Paste,
            }
        };
        eprintln!("perch-hub: talk {} on {} -> {route:?}", a.stream, a.screen);
        self.mic(true);
        if route == Route::Hotkey {
            if let Err(e) = crate::keys::press(&self.cfg.voice.hotkey) {
                eprintln!("perch-hub: shortcut {}: {e}", self.cfg.voice.hotkey);
                self.to_device(Msg::Voice(Voice { stream: a.stream.clone(), error: e, ..Default::default() }));
            }
        }
        self.talks.insert(a.stream.clone(), Talk { route, screen: a.screen.clone(), request: a.request.clone(), to: a.to.clone(), pcm: Vec::new(), rate: a.rate });
    }

    /// CANCEL on the device: drop what was said, unpause, let go of the dictation shortcut.
    fn talk_cancel(&mut self, stream: &str) {
        let Some(t) = self.talks.remove(stream) else { return };
        if self.call.as_deref() != Some(t.screen.as_str()) {
            self.mic(false);
        }
        if t.route == Route::Hotkey {
            let _ = crate::keys::release(&self.cfg.voice.hotkey);
        }
        eprintln!("perch-hub: talk {stream} cancelled");
    }

    fn talk_end(&mut self, stream: &str) {
        let Some(t) = self.talks.remove(stream) else { return };
        if self.call.as_deref() != Some(t.screen.as_str()) {
            self.mic(false);
        }
        if t.route == Route::Hotkey {
            if let Err(e) = crate::keys::release(&self.cfg.voice.hotkey) {
                eprintln!("perch-hub: shortcut release: {e}");
            }
            let app = if self.cfg.voice.hotkey_app.is_empty() { "your dictation app".to_string() } else { self.cfg.voice.hotkey_app.clone() };
            eprintln!("perch-hub: talk {stream} handed to {app}");
            self.to_device(Msg::Voice(Voice { stream: stream.into(), via: "hotkey".into(), ..Default::default() }));
            return;
        }
        let via = match t.route {
            Route::Reply => "reply",
            Route::Paste => "pasted",
            Route::Note => "note",
            _ => "module",
        };
        let base = Voice { stream: stream.into(), screen: t.screen, request: t.request, via: via.into(), to: t.to, ..Default::default() };
        crate::voice::spawn(self.cfg.voice.clone(), base, t.pcm, t.rate, self.tx.clone());
    }

    /// A transcript is ready: answer the popup, paste it, or hand it to the screen's module.
    fn voice(&mut self, mut v: Voice) {
        if v.via == "note" && v.error.is_empty() {
            match crate::notes::save(&self.cfg.notes, &v.text) {
                Ok((where_, saved)) => {
                    eprintln!("perch-hub: note saved to {where_}");
                    v.saved = where_;
                    self.last_note = Some((v.stream.clone(), saved));
                }
                Err(e) => v.error = format!("Note not saved: {e}"),
            }
            self.to_device(Msg::Voice(v));
            return;
        }
        if v.via == "pasted" && !v.text.is_empty() {
            if let Err(e) = crate::keys::paste(&format!("{} ", v.text.trim())) {
                v.error = e;
            }
        }
        self.to_device(Msg::Voice(v.clone()));
        if v.text.is_empty() || v.via != "module" {
            return;
        }
        let owner = v.screen.split_once('/').map(|(o, _)| o.to_string()).unwrap_or_default();
        let is_module = |name: &str| self.sources.values().any(|s| s.name == name && s.kind == "module");
        let target = if is_module(&owner) { owner } else { self.cfg.voice.fallback.clone() };
        for s in self.sources.values().filter(|s| s.name == target) {
            let _ = s.tx.send(Msg::Voice(Voice { screen: self.local_for(s, &v.screen), ..v.clone() }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use perch_proto::{Patch, Widget};
    use std::sync::mpsc::channel;

    #[test]
    fn a_call_keeps_the_music_paused_between_turns() {
        let dir = std::env::temp_dir().join(format!("perch-call-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (tx, _rx) = channel();
        let mut cfg = Config::default();
        cfg.voice.enabled = true;
        let mut hub = Hub::new(cfg, dir.clone(), Layouts::new(dir.join("layouts.json")), tx);
        let (dtx, drx) = channel();
        hub.handle(Ev::DeviceUp(dtx));
        let (btx, brx) = channel();
        hub.handle(Ev::SourceUp { src: 1, name: "bots".into(), kind: "module", tx: btx });
        let (mtx, mrx) = channel();
        hub.handle(Ev::SourceUp { src: 2, name: "media".into(), kind: "module", tx: mtx });
        hub.handle(Ev::FromSource { src: 1, msg: Msg::Listen { screen: "main".into(), auto: true, stop: false } });
        // the device is asked for the mic on the Bots screen
        assert!(drx.try_iter().any(|m| matches!(m, Msg::Listen { ref screen, auto: true, .. } if screen == "bots/main")));
        let audio = |end: bool| Msg::Audio(perch_proto::Audio { stream: "t1".into(), rate: 16000, end, screen: "bots/main".into(), ..Default::default() });
        hub.handle(Ev::FromDevice(audio(false)));
        hub.handle(Ev::FromDevice(audio(true)));
        let mic: Vec<bool> = mrx.try_iter().filter_map(|m| if let Msg::Mic { on } = m { Some(on) } else { None }).collect();
        assert_eq!(mic, vec![true], "paused, and not resumed after the turn");
        hub.handle(Ev::FromSource { src: 1, msg: Msg::Listen { screen: "main".into(), auto: false, stop: true } });
        let mic: Vec<bool> = mrx.try_iter().filter_map(|m| if let Msg::Mic { on } = m { Some(on) } else { None }).collect();
        assert_eq!(mic, vec![false], "the call ended: music may play again");
        drop(brx);
    }

    #[test]
    fn screens_of_your_own_follow_their_tiles_and_send_taps_home() {
        let dir = std::env::temp_dir().join(format!("perch-mix-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lp = dir.join("layouts.json");
        std::fs::write(&lp, r#"{"mix/desk":{"title":"Desk","tiles":[{"from":"sysmon/main","widget":"cpu"}]}}"#).unwrap();
        let (tx, _rx) = channel();
        let mut hub = Hub::new(Config::default(), dir.clone(), Layouts::new(lp), tx);
        let (dtx, drx) = channel();
        hub.handle(Ev::DeviceUp(dtx));
        let (stx, srx) = channel();
        hub.handle(Ev::SourceUp { src: 1, name: "sysmon".into(), kind: "module", tx: stx });
        let w = |id: &str| Widget { id: id.into(), kind: "gauge".into(), label: id.to_uppercase(), ..Default::default() };
        hub.handle(Ev::FromSource { src: 1, msg: Msg::ScreenSet(Screen { id: "main".into(), widgets: vec![w("cpu"), w("mem")], ..Default::default() }) });
        let sets: Vec<Screen> = drx.try_iter().filter_map(|m| if let Msg::ScreenSet(s) = m { Some(s) } else { None }).collect();
        let mix = sets.iter().find(|s| s.id == "mix/desk").expect("mix sent");
        assert_eq!(mix.title, "Desk");
        assert_eq!(mix.widgets.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), ["sysmon/main#cpu"]);

        let mut m = serde_json::Map::new();
        m.insert("id".into(), "cpu".into());
        m.insert("value".into(), 0.42.into());
        hub.handle(Ev::FromSource { src: 1, msg: Msg::ScreenPatch(Patch { screen: "main".into(), title: None, widgets: vec![m] }) });
        let patches: Vec<Patch> = drx.try_iter().filter_map(|m| if let Msg::ScreenPatch(p) = m { Some(p) } else { None }).collect();
        assert!(patches.iter().any(|p| p.screen == "mix/desk" && p.widgets[0]["id"] == "sysmon/main#cpu" && p.widgets[0]["value"] == 0.42));

        let _ = srx.try_iter().count();
        hub.handle(Ev::FromDevice(Msg::Visible { screen: "mix/desk".into() }));
        hub.handle(Ev::FromDevice(Msg::Input(Input { screen: "mix/desk".into(), kind: "tap".into(), widget: "sysmon/main#cpu".into(), value: 0 })));
        let got: Vec<Msg> = srx.try_iter().collect();
        assert!(got.iter().any(|m| matches!(m, Msg::Visible { screen } if screen == "main")));
        assert!(got.iter().any(|m| matches!(m, Msg::Input(i) if i.screen == "main" && i.widget == "cpu" && i.kind == "tap")));
        let _ = std::fs::remove_dir_all(dir);
    }
}
