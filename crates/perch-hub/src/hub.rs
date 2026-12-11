//! The router. Single-threaded: every source, the device link and the API feed one channel.
//!
//! * Screens and images are namespaced by source name (`sysmon/main`), so modules can't collide.
//! * The hub keeps the full picture (screens, images, pending requests) and replays it whenever
//!   the device (re)connects, so perchd can stay stateless and reboot freely.
//! * Requests get device-unique ids; decisions are routed back to the asking source with its
//!   original id. A source that disconnects has its open requests cancelled on the device.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use perch_proto::{Decision, Hello, ImagePut, Input, Msg, Order, Request, Screen, SourceInfo, Status, Voice, PROTOCOL_VERSION};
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

struct Pending {
    src: u64,
    orig: String,
    req: Request,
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
    /// Push-to-talk streams being received: stream -> (pcm, rate, screen).
    audio: HashMap<String, (Vec<u8>, u32, String)>,
    /// hub.toml and when we last read it: order, presets, theme and voice reload live.
    cfg_file: Option<(PathBuf, Option<std::time::SystemTime>)>,
    /// Sprite sheets of the active skin as (image id, base64 PNG); replayed on reconnect.
    skin: Vec<(String, String)>,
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
            audio: HashMap::new(),
            skin: Vec::new(),
            cfg_file: crate::config::default_path().map(|p| {
                let m = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
                (p, m)
            }),
        }
    }

    pub fn run(mut self, rx: Receiver<Ev>) {
        self.load_skin();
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

    fn handle(&mut self, ev: Ev) {
        match ev {
            Ev::SourceUp { src, name, kind, tx } => {
                if kind != "client" {
                    eprintln!("perch-hub: source {name} ({kind}) up");
                }
                let _ = tx.send(hello());
                let source = Source { name, kind, tx };
                if !self.visible.is_empty() {
                    let _ = source.tx.send(Msg::Visible { screen: self.local_for(&source, &self.visible) });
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
            }
            Ev::DeviceDown => self.device = None,
            Ev::Tick => {
                self.reload_config();
                if self.layouts.reload_if_changed() {
                    for id in &self.arrival {
                        if let Some(s) = self.screens.get(id) {
                            self.to_device(Msg::ScreenSet(self.layouts.apply_screen(s)));
                        }
                    }
                }
            }
            Ev::FromDevice(msg) => self.from_device(msg),
            Ev::Voice(v) => self.voice(v),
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
                let mut theme = c.theme;
                theme.skin = self.cfg.theme.skin.clone();
                let theme_changed = format!("{:?}", theme) != format!("{:?}", self.cfg.theme);
                self.cfg.order = c.order;
                self.cfg.presets = c.presets;
                self.cfg.theme = theme;
                self.cfg.voice = c.voice;
                self.cfg.skin = c.skin;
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
    }

    fn from_source(&mut self, src: u64, msg: Msg) {
        let Some(source) = self.sources.get(&src) else { return };
        let name = source.name.clone();
        let kind = source.kind;
        match msg {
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
                self.screens.insert(s.id.clone(), s);
                self.to_device(Msg::ScreenSet(shown));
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
            }
            Msg::ScreenRemove { id } => {
                let id = ns(&name, &id);
                self.screens.remove(&id);
                self.arrival.retain(|x| x != &id);
                self.to_device(Msg::ScreenRemove { id });
            }
            Msg::ScreenShow { id } => self.to_device(Msg::ScreenShow { id: ns(&name, &id) }),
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
            Msg::Request(mut r) => {
                self.seq += 1;
                let orig = if r.id.is_empty() { format!("r{}", self.seq) } else { r.id.clone() };
                let dev_id = format!("{name}:{}:{orig}", self.seq);
                if r.source.is_empty() {
                    r.source = name.clone();
                }
                r.id = dev_id.clone();
                self.pending.insert(dev_id, Pending { src, orig, req: r.clone() });
                self.to_device(Msg::Request(r));
            }
            Msg::Cancel { id } => {
                let found = self.pending.iter().find(|(_, p)| p.src == src && p.orig == id).map(|(k, _)| k.clone());
                if let Some(dev_id) = found {
                    self.pending.remove(&dev_id);
                    self.to_device(Msg::Cancel { id: dev_id });
                }
            }
            Msg::Notify(n) => self.to_device(Msg::Notify(n)),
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
            Msg::Decision(d) => {
                if let Some(p) = self.pending.remove(&d.id) {
                    self.reply(p.src, Msg::Decision(Decision { id: p.orig, ..d }));
                }
            }
            Msg::Input(i) => {
                let Some((owner, _)) = i.screen.split_once('/') else { return };
                for s in self.sources.values().filter(|s| s.name == owner) {
                    let local = Input { screen: self.local_for(s, &i.screen), ..i.clone() };
                    let _ = s.tx.send(Msg::Input(local));
                }
            }
            Msg::Visible { screen } => {
                self.visible = screen.clone();
                for s in self.sources.values() {
                    let _ = s.tx.send(Msg::Visible { screen: self.local_for(s, &screen) });
                }
            }
            Msg::Audio(a) => {
                if !self.cfg.voice.enabled {
                    return;
                }
                let entry = self.audio.entry(a.stream.clone()).or_insert_with(|| (Vec::new(), a.rate, a.screen.clone()));
                if !a.pcm.is_empty() {
                    if let Ok(b) = base64::engine::general_purpose::STANDARD.decode(a.pcm.as_bytes()) {
                        // cap at 30 s of audio
                        if entry.0.len() + b.len() <= 30 * 2 * a.rate as usize {
                            entry.0.extend_from_slice(&b);
                        }
                    }
                }
                if a.end {
                    if let Some((pcm, rate, screen)) = self.audio.remove(&a.stream) {
                        crate::voice::spawn(self.cfg.voice.clone(), a.stream, screen, pcm, rate, self.tx.clone());
                    }
                }
            }
            Msg::Log { level, msg } => eprintln!("perch-hub: device {level}: {msg}"),
            _ => {}
        }
    }

    /// Show the transcript on the device and hand it to the module that owns the screen the
    /// user was looking at (or the configured fallback module).
    fn voice(&mut self, v: Voice) {
        self.to_device(Msg::Voice(v.clone()));
        if v.text.is_empty() {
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
