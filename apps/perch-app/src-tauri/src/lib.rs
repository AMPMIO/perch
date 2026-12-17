//! Perch for macOS: a window (and menu-bar icon) for setting up the Car Thing, choosing modules,
//! arranging screens with pixel-exact previews, and connecting accounts. Everything it changes
//! lives in ordinary files (~/.config/perch/hub.toml, layouts.json) that perch-hub hot-reloads,
//! so the hub keeps working with or without the app.

mod agents;
mod builder;
mod deck;
mod config;
mod connect;
mod hubapi;
mod jobs;
mod looks;
mod paths;
mod privacy;
mod skins;
mod system;

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, RunEvent, State, WindowEvent};

struct AppState {
    renderer: Mutex<perch_ui::Renderer>,
    snap: Mutex<Option<(Instant, hubapi::Snapshot)>>,
}

/// A fresh-enough hub snapshot (with images), shared by the builder calls.
fn snapshot(state: &AppState, max_age: Duration) -> Result<hubapi::Snapshot, String> {
    let mut g = state.snap.lock().map_err(|e| e.to_string())?;
    if let Some((at, s)) = g.as_ref() {
        if at.elapsed() < max_age {
            return Ok(s.clone());
        }
    }
    let s = hubapi::snapshot(true)?;
    *g = Some((Instant::now(), s.clone()));
    Ok(s)
}

#[derive(Serialize)]
struct Overview {
    hub: system::HubState,
    connected: bool,
    device: bool,
    version: String,
    visible: String,
    sources: Vec<String>,
    screens: usize,
    error: String,
    root: String,
}

#[tauri::command(async)]
fn overview() -> Overview {
    let hub = system::hub_state();
    let (snap, error) = match hubapi::snapshot(false) {
        Ok(s) => (Some(s), String::new()),
        Err(e) => (None, e),
    };
    let st = snap.map(|s| s.status).unwrap_or_default();
    Overview {
        hub,
        connected: error.is_empty(),
        device: st.device,
        version: st.version,
        visible: st.visible,
        sources: st.sources.iter().filter(|s| s.kind != "client").map(|s| s.name.clone()).collect(),
        screens: st.screens.len(),
        error,
        root: paths::root().display().to_string(),
    }
}

/// Recent conversations on the Bots screen and how busy Herdr is, for the Overview.
#[tauri::command(async)]
fn agents_now() -> agents::AgentsNow {
    agents::now()
}

/// Show a screen on the Car Thing now.
#[tauri::command(async)]
fn show_screen(id: String) -> Result<(), String> {
    hubapi::post(&[perch_proto::Msg::ScreenShow { id }])
}

/// Questions from agents that are waiting for an answer, oldest first.
#[tauri::command(async)]
fn waiting() -> Result<Vec<perch_proto::Request>, String> {
    Ok(hubapi::snapshot(false)?.status.requests)
}

/// Answer one from the Mac; the asker hears it and the Car Thing lets it go.
#[tauri::command(async)]
fn answer(id: String, index: usize, choice: String) -> Result<(), String> {
    hubapi::post(&[perch_proto::Msg::Decision(perch_proto::Decision { id, choice, index, via: "mac".into(), text: String::new() })])
}

#[derive(Serialize)]
struct ScreenRow {
    id: String,
    title: String,
    owner: String,
    /// Kept out of the pager (by you, or by its module).
    hidden: bool,
    /// Its module keeps it hidden unless you show it (data for something else, like standby).
    module_hidden: bool,
    customised: bool,
}

/// The agents on the Bots screen, by the names a button can be held for.
#[tauri::command(async)]
fn bot_names(state: State<'_, AppState>) -> Vec<String> {
    let Ok(snap) = snapshot(&state, Duration::ZERO) else { return Vec::new() };
    snap.status
        .screens
        .iter()
        .filter(|s| s.id == "bots/main")
        .flat_map(|s| s.widgets.iter())
        .filter(|w| w.kind == "bot")
        .flat_map(|w| w.items.iter().map(|i| i.label.clone()))
        .filter(|n| !n.is_empty())
        .collect()
}

#[tauri::command(async)]
fn screens(state: State<'_, AppState>) -> Result<Vec<ScreenRow>, String> {
    let snap = snapshot(&state, Duration::ZERO)?;
    let ov = builder::load_overrides();
    let mut rows: Vec<ScreenRow> = snap
        .status
        .screens
        .iter()
        .map(|s| {
            let o = ov.get(&s.id);
            ScreenRow {
                id: s.id.clone(),
                title: o.and_then(|o| o.title.clone()).unwrap_or_else(|| if s.title.is_empty() { s.id.clone() } else { s.title.clone() }),
                owner: s.id.split('/').next().unwrap_or("").to_string(),
                hidden: o.and_then(|o| o.hidden).unwrap_or(s.hidden),
                module_hidden: s.hidden,
                customised: o.is_some_and(|o| o.cols.is_some() || o.rows.is_some() || !o.widgets.is_empty()),
            }
        })
        .collect();
    for s in builder::mixes(&snap, &ov) {
        let o = ov.get(&s.id);
        rows.push(ScreenRow {
            title: o.and_then(|o| o.title.clone()).unwrap_or_else(|| if s.title.is_empty() { s.id.clone() } else { s.title.clone() }),
            owner: "mix".into(),
            hidden: o.and_then(|o| o.hidden).unwrap_or(false),
            module_hidden: false,
            customised: false,
            id: s.id,
        });
    }
    let order = &snap.status.order;
    rows.sort_by_key(|r| (r.hidden, order.iter().position(|o| *o == r.id).unwrap_or(usize::MAX)));
    Ok(rows)
}

/// Show or hide a screen on the Car Thing (in the pager); its module keeps running.
#[tauri::command(async)]
fn set_screen_shown(state: State<'_, AppState>, id: String, shown: bool) -> Result<(), String> {
    let snap = snapshot(&state, Duration::from_millis(1500))?;
    let mut ov = builder::load_overrides();
    builder::set_shown(&snap, &mut ov, &id, shown)?;
    builder::save_overrides(&ov)
}

/// A new screen of your own, empty; returns its id.
#[tauri::command(async)]
fn new_mix(title: String) -> Result<String, String> {
    let mut ov = builder::load_overrides();
    let id = builder::new_mix(&mut ov, &title)?;
    builder::save_overrides(&ov)?;
    Ok(id)
}

/// Every module screen's tiles that can go on a screen of your own.
#[tauri::command(async)]
fn tile_sources(state: State<'_, AppState>) -> Result<Vec<builder::SourceScreen>, String> {
    let snap = snapshot(&state, Duration::from_millis(1500))?;
    Ok(builder::tile_sources(&snap, &builder::load_overrides()))
}

#[tauri::command(async)]
fn preview(state: State<'_, AppState>, id: String, outline: bool) -> Result<builder::Preview, String> {
    let snap = snapshot(&state, Duration::from_millis(1500))?;
    let ov = builder::load_overrides();
    let mut r = state.renderer.lock().map_err(|e| e.to_string())?;
    builder::preview(&mut r, &snap, &ov, &id, outline)
}

#[tauri::command(async)]
fn edit_layout(state: State<'_, AppState>, id: String, edit: builder::Edit, outline: bool) -> Result<builder::Preview, String> {
    let snap = snapshot(&state, Duration::from_secs(5))?;
    let mut ov = builder::load_overrides();
    builder::edit(&snap, &mut ov, &id, edit)?;
    builder::save_overrides(&ov)?;
    let mut r = state.renderer.lock().map_err(|e| e.to_string())?;
    builder::preview(&mut r, &snap, &ov, &id, outline)
}

/// What the Car Thing is showing right now.
#[tauri::command(async)]
fn live(state: State<'_, AppState>, outline: bool) -> Result<String, String> {
    let snap = snapshot(&state, Duration::from_millis(900))?;
    let ov = builder::load_overrides();
    let id = if snap.status.visible.is_empty() {
        snap.status.screens.first().map(|s| s.id.clone()).unwrap_or_default()
    } else {
        snap.status.visible.clone()
    };
    let mut r = state.renderer.lock().map_err(|e| e.to_string())?;
    builder::render_png(&mut r, &snap, &ov, &id, outline)
}

#[tauri::command]
fn settings() -> config::Settings {
    config::settings()
}

#[tauri::command]
fn set_order(order: Vec<String>, presets: Vec<String>) -> Result<(), String> {
    config::set_order(order, presets)
}

#[tauri::command]
fn set_accent(hex: String) -> Result<(), String> {
    config::set_accent(&hex)
}

#[tauri::command(async)]
fn connections() -> agents::Connections {
    agents::connections()
}

#[tauri::command(async)]
fn remote_add(name: String, kind: String, host: String) -> Result<(), String> {
    agents::remote_add(&name, &kind, &host)?;
    system::hub_restart()?;
    Ok(())
}

#[tauri::command(async)]
fn remote_remove(name: String) -> Result<(), String> {
    agents::remote_remove(&name)?;
    system::hub_restart()?;
    Ok(())
}

#[tauri::command(async)]
fn remote_check(host: String, kind: String) -> String {
    agents::remote_check(&host, &kind)
}

#[tauri::command(async)]
fn set_herdr(on: bool) -> Result<(), String> {
    agents::set_herdr(on)?;
    system::hub_restart()?;
    Ok(())
}

#[tauri::command(async)]
fn set_grokbots(names: Vec<String>) -> Result<(), String> {
    agents::set_grokbots(names)?;
    system::hub_restart()?;
    Ok(())
}

#[tauri::command(async)]
fn slack_add(name: String, about: String, channel: String, bot_user: String, token: Option<String>) -> Result<(), String> {
    if let Some(t) = token.filter(|t| !t.trim().is_empty()) {
        agents::slack_token(&t)?;
    }
    agents::slack_add(&name, &about, &channel, &bot_user)?;
    system::hub_restart()
}

#[tauri::command(async)]
fn set_herdr_show(show: String) -> Result<(), String> {
    agents::set_herdr_show(&show)?;
    system::hub_restart()
}

#[tauri::command(async)]
fn ando_key(key: String) -> Result<(), String> {
    agents::set_ando_key(&key)?;
    system::hub_restart()
}

#[tauri::command(async)]
fn ando_agents() -> Result<Vec<agents::AndoRow>, String> {
    agents::ando_agents()
}

#[tauri::command(async)]
fn set_ando(agents: Vec<agents::AndoRow>) -> Result<(), String> {
    agents::set_ando(agents)?;
    system::hub_restart()
}

#[tauri::command(async)]
fn slack_remove(name: String) -> Result<(), String> {
    agents::slack_remove(&name)?;
    system::hub_restart()
}

#[tauri::command(async)]
fn slack_token(token: String) -> Result<(), String> {
    agents::slack_token(&token)?;
    system::hub_restart()
}

#[tauri::command(async)]
fn ssh_host_add(alias: String, address: String, user: String, port: String) -> Result<(), String> {
    agents::ssh_host_add(&alias, &address, &user, &port)
}

#[tauri::command(async)]
fn ssh_key_setup(host: String) -> Result<(), String> {
    agents::ssh_key_setup(&host)
}

#[tauri::command(async)]
fn set_grok_slack(name: String, channel: String, bot_user: String, token: Option<String>) -> Result<(), String> {
    agents::set_grok_slack(&name, &channel, &bot_user, token)?;
    system::hub_restart()?;
    Ok(())
}

#[tauri::command(async)]
fn agents(refresh: bool) -> agents::AgentsState {
    agents::state(refresh)
}

/// Add or remove an agent's face on the Bots screen; the hub restarts so the Bots module reads it.
#[tauri::command(async)]
fn set_bot(id: String, on: bool) -> Result<(), String> {
    agents::set_bot(&id, on)?;
    system::hub_restart()
}

#[tauri::command(async)]
fn edit_bots() -> Result<(), String> {
    agents::edit_bots()
}

#[tauri::command(async)]
fn agent_terminal(id: String, action: String) -> Result<(), String> {
    agents::terminal(&id, &action)
}

#[tauri::command(async)]
fn cli_install() -> Result<agents::CliState, String> {
    agents::cli_install()
}

/// The hub's recent log lines about one module.
#[tauri::command(async)]
fn module_log(name: String) -> String {
    let all = system::hub_log_tail(600);
    let lines: Vec<&str> = all.lines().filter(|l| l.contains(&format!(" {name} ")) || l.contains(&format!("{name}:")) || l.contains(&format!("({name})"))).collect();
    lines[lines.len().saturating_sub(12)..].join("\n")
}

/// Save a module's options; the hub restarts so it reads them.
#[tauri::command(async)]
fn set_module_options(name: String, options: std::collections::BTreeMap<String, String>) -> Result<(), String> {
    for (k, v) in &options {
        config::set_module_env(&name, k, v)?;
    }
    system::hub_restart()
}

#[tauri::command(async)]
fn deck_get() -> deck::Deck {
    deck::get()
}

/// Save the deck; the module picks the file up by itself (switching it on if it was off).
#[tauri::command(async)]
fn deck_set(deck: deck::Deck) -> Result<(), String> {
    deck::set(&deck)?;
    let on = config::modules().into_iter().find(|m| m.manifest.name == "deck").is_some_and(|m| m.enabled);
    if !on {
        config::set_module("deck", true)?;
        system::hub_restart()?;
    }
    Ok(())
}

#[derive(Serialize)]
struct StandbyState {
    city: String,
    photos_dir: String,
    photos: usize,
    module_on: bool,
    module_running: bool,
}

fn photos_dir() -> std::path::PathBuf {
    let env = config::module_env("standby");
    let d = env.get("PERCH_PHOTOS_DIR").cloned().unwrap_or_default();
    let d = if d.trim().is_empty() { "~/Pictures/Perch Standby".to_string() } else { d };
    match d.strip_prefix("~/") {
        Some(r) => paths::home().join(r),
        None => std::path::PathBuf::from(d),
    }
}

#[tauri::command(async)]
fn standby_state() -> StandbyState {
    let env = config::module_env("standby");
    let dir = photos_dir();
    let n = std::fs::read_dir(&dir)
        .map(|r| r.flatten().filter(|e| e.file_name().to_str().is_some_and(|f| !f.starts_with('.') && [".jpg", ".jpeg", ".png", ".heic", ".webp", ".tif", ".tiff"].iter().any(|x| f.to_lowercase().ends_with(x)))).count())
        .unwrap_or(0);
    let m = config::modules().into_iter().find(|m| m.manifest.name == "standby");
    let running = hubapi::snapshot(false).map(|s| s.status.sources.iter().any(|x| x.name == "standby")).unwrap_or(false);
    StandbyState { city: env.get("PERCH_WEATHER_CITY").cloned().unwrap_or_default(), photos_dir: dir.display().to_string(), photos: n, module_on: m.map(|m| m.enabled).unwrap_or(false), module_running: running }
}

/// Weather city for the standby module; the hub restarts to pick it up.
#[tauri::command(async)]
fn set_weather_city(city: String) -> Result<(), String> {
    config::set_module_env("standby", "PERCH_WEATHER_CITY", &city)?;
    system::hub_restart()
}

/// Copy photos (paths from a drop, or bytes from the file picker) into the standby folder.
#[tauri::command(async)]
fn photo_add(path: Option<String>, name: Option<String>, data: Option<String>) -> Result<String, String> {
    let dir = photos_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    match (path, data) {
        (Some(p), _) => {
            let src = std::path::PathBuf::from(&p);
            let f = src.file_name().ok_or("no file name")?;
            std::fs::copy(&src, dir.join(f)).map_err(|e| e.to_string())?;
            Ok(f.to_string_lossy().into_owned())
        }
        (None, Some(b64)) => {
            let bytes = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64.as_bytes()).map_err(|e| e.to_string())?;
            let n = name.unwrap_or_else(|| "photo.jpg".into());
            let n = std::path::Path::new(&n).file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_else(|| "photo.jpg".into());
            std::fs::write(dir.join(&n), bytes).map_err(|e| e.to_string())?;
            Ok(n)
        }
        _ => Err("nothing to add".into()),
    }
}

const PHOTO_EXT: [&str; 7] = [".jpg", ".jpeg", ".png", ".heic", ".webp", ".tif", ".tiff"];

#[derive(Serialize)]
struct PhotoRow {
    name: String,
    on: bool,
    /// A small JPEG as a data URL (the webview turns it upright from its EXIF).
    thumb: String,
}

/// Which photos are on and in what order: `.perch-photos.json` in the folder, which the
/// standby module reads.
fn photo_arrangement() -> (Vec<String>, Vec<String>) {
    let v: serde_json::Value = std::fs::read_to_string(photos_dir().join(".perch-photos.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let list = |k: &str| v.get(k).and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default();
    (list("order"), list("off"))
}

/// The photos in the standby folder, in your order (new ones last), each with a thumbnail.
#[tauri::command(async)]
fn photo_list() -> Vec<PhotoRow> {
    let dir = photos_dir();
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .map(|r| r.flatten().filter_map(|e| e.file_name().to_str().map(String::from)).filter(|f| !f.starts_with('.') && PHOTO_EXT.iter().any(|x| f.to_lowercase().ends_with(x))).collect())
        .unwrap_or_default();
    let (order, off) = photo_arrangement();
    names.sort_by_key(|n| (order.iter().position(|o| o == n).unwrap_or(order.len()), n.to_lowercase()));
    let cache = paths::home().join("Library/Caches/io.ampm.perch/thumbs");
    let _ = std::fs::create_dir_all(&cache);
    names
        .into_iter()
        .map(|name| {
            let src = dir.join(&name);
            let stamp = std::fs::metadata(&src).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
            let th = cache.join(format!("{}-{stamp}.jpg", name.replace('/', "_")));
            if !th.is_file() {
                let _ = std::process::Command::new("sips").args(["-Z", "320", "-s", "format", "jpeg"]).arg(&src).arg("--out").arg(&th).output();
            }
            let thumb = std::fs::read(&th).map(|b| format!("data:image/jpeg;base64,{}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, b))).unwrap_or_default();
            PhotoRow { on: !off.contains(&name), name, thumb }
        })
        .collect()
}

/// Save the order and which are off; the standby module sends them in that order.
#[tauri::command(async)]
fn photo_arrange(order: Vec<String>, off: Vec<String>) -> Result<(), String> {
    let dir = photos_dir();
    let p = dir.join(".perch-photos.json");
    let tmp = dir.join(".perch-photos.json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(&serde_json::json!({ "order": order, "off": off })).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    // a rename touches the folder, which is what the module watches
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn open_photos() -> Result<(), String> {
    let dir = photos_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::process::Command::new("open").arg(&dir).status().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command(async)]
fn standby_preview(state: State<'_, AppState>, face: String) -> Result<String, String> {
    let snap = snapshot(&state, Duration::from_millis(1500))?;
    let mut r = state.renderer.lock().map_err(|e| e.to_string())?;
    builder::render_standby(&mut r, &snap, &face)
}

#[derive(Serialize)]
struct NotesState {
    settings: config::NotesSettings,
    vaults: Vec<config::Vault>,
}

#[tauri::command(async)]
fn notes_settings() -> NotesState {
    NotesState { settings: config::notes(), vaults: config::obsidian_vaults() }
}

#[tauri::command(async)]
fn save_notes(settings: config::NotesSettings) -> Result<(), String> {
    config::set_notes(&settings)
}

#[tauri::command]
fn themes() -> Vec<config::ThemeRow> {
    config::themes()
}

#[tauri::command]
fn set_theme(name: String) -> Result<(), String> {
    config::set_theme(&name)
}

/// Daylight/Nightfall following the Mac, and the warm filter coming on with dark mode.
#[tauri::command]
fn set_appearance(follow_mac: Option<bool>, warm_with_dark: Option<bool>) -> Result<(), String> {
    config::set_appearance(follow_mac, warm_with_dark)
}

/// The easter egg: start (or end) Second Impact on the Car Thing.
#[tauri::command]
fn second_impact(on: bool) -> Result<String, String> {
    let next = config::second_impact(on)?;
    if on {
        // Hand the theme to the hub now: it only looks at hub.toml every 2 s, and the Car
        // Thing's launch sequence starts when the theme lands, so it ran up to 2 s behind ours.
        let t = perch_proto::themes::resolve(&perch_proto::Theme { name: Some(next.clone()), ..Default::default() }, config::custom_theme);
        std::thread::spawn(move || {
            let _ = hubapi::post(&[perch_proto::Msg::Theme(t)]);
        });
    }
    Ok(next)
}

/// A theme in full (a built-in or one of yours), for the editor.
#[tauri::command]
fn theme_get(name: String) -> perch_proto::Theme {
    let pick = perch_proto::Theme { name: Some(name), ..Default::default() };
    perch_proto::themes::resolve(&pick, config::custom_theme)
}

/// Save your theme as ~/.config/perch/themes/<name>.toml and switch to it.
#[tauri::command(async)]
fn theme_save(name: String, theme: perch_proto::Theme) -> Result<String, String> {
    let slug: String = name.trim().to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>().trim_matches('-').to_string();
    if slug.is_empty() {
        return Err("Give it a name".into());
    }
    if perch_proto::themes::BUILTIN.iter().any(|b| b.id == slug) {
        return Err(format!("{slug} is a built-in theme; pick another name"));
    }
    let mut t = theme;
    t.name = None;
    t.skin = None;
    t.keepout = None;
    t.mode = None;
    let text = toml::to_string(&t).map_err(|e| e.to_string())?;
    let dir = paths::config_dir().join("themes");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{slug}.toml")), format!("# Made in Perch for Mac. Every key is optional.\n{text}")).map_err(|e| e.to_string())?;
    config::set_theme(&slug)?;
    Ok(slug)
}

/// Now Playing's looks: the one on, and which the Car Thing's picker offers.
#[tauri::command]
fn looks_state() -> looks::Looks {
    looks::state()
}

#[tauri::command]
fn set_looks(style: Option<String>, on: Option<Vec<String>>, podcast: Option<String>) -> Result<looks::Looks, String> {
    looks::set(style, on, podcast)
}

/// Now Playing in look `name`, as it is right now (the current theme).
#[tauri::command(async)]
fn look_preview(state: State<'_, AppState>, name: String) -> Result<String, String> {
    let mut snap = snapshot(&state, Duration::from_millis(1500))?;
    let ov = builder::load_overrides();
    let id = snap.status.screens.iter().find(|s| s.widgets.len() == 1 && s.widgets[0].kind == "nowplaying").map(|s| s.id.clone()).ok_or("Now Playing isn't running")?;
    for s in &mut snap.status.screens {
        for w in &mut s.widgets {
            if w.kind == "nowplaying" {
                w.style = name.clone();
            }
        }
    }
    let mut r = state.renderer.lock().map_err(|e| e.to_string())?;
    builder::render_png(&mut r, &snap, &ov, &id, false)
}

/// A theme's preview shows the theme's own Now Playing, whichever look the player is set to.
fn own_player(snap: &mut hubapi::Snapshot) {
    for s in &mut snap.status.screens {
        for w in &mut s.widgets {
            if w.kind == "nowplaying" && !w.style.is_empty() {
                w.style = "modern".into();
            }
        }
    }
}

/// The screen on the Car Thing now, in a theme that isn't saved yet (the editor's preview).
#[tauri::command(async)]
fn theme_preview_custom(state: State<'_, AppState>, theme: perch_proto::Theme) -> Result<String, String> {
    let mut snap = snapshot(&state, Duration::from_millis(1500))?;
    let ov = builder::load_overrides();
    let skin = snap.status.theme.as_ref().and_then(|t| t.skin.clone());
    let mut t = perch_proto::themes::resolve(&perch_proto::Theme { name: Some("object".into()), ..Default::default() }, |_| None);
    t.overlay(&theme);
    t.name = Some("preview".into());
    t.skin = skin;
    snap.status.theme = Some(t);
    own_player(&mut snap);
    let id = if snap.status.visible.is_empty() || snap.status.visible.starts_with("device/") {
        snap.status.order.first().or(snap.status.screens.first().map(|s| &s.id)).cloned().unwrap_or_default()
    } else {
        snap.status.visible.clone()
    };
    let mut r = state.renderer.lock().map_err(|e| e.to_string())?;
    builder::render_png(&mut r, &snap, &ov, &id, false)
}

/// The screen on the Car Thing right now, drawn in theme `name` (with no accent override).
#[tauri::command(async)]
fn theme_preview(state: State<'_, AppState>, name: String) -> Result<String, String> {
    let mut snap = snapshot(&state, Duration::from_millis(1500))?;
    let ov = builder::load_overrides();
    let skin = snap.status.theme.as_ref().and_then(|t| t.skin.clone());
    let pick = perch_proto::Theme { name: Some(name), ..Default::default() };
    let mut theme = perch_proto::themes::resolve(&pick, config::custom_theme);
    theme.skin = skin;
    snap.status.theme = Some(theme);
    own_player(&mut snap);
    let id = if snap.status.visible.is_empty() || snap.status.visible.starts_with("device/") {
        snap.status.order.first().or(snap.status.screens.first().map(|s| &s.id)).cloned().unwrap_or_default()
    } else {
        snap.status.visible.clone()
    };
    let mut r = state.renderer.lock().map_err(|e| e.to_string())?;
    builder::render_png(&mut r, &snap, &ov, &id, false)
}

#[derive(Serialize)]
struct ModuleRow {
    #[serde(flatten)]
    state: config::ModuleState,
    running: bool,
    /// Its options as hub.toml has them (module.json's defaults otherwise).
    options: std::collections::BTreeMap<String, String>,
}

#[tauri::command(async)]
fn modules() -> Vec<ModuleRow> {
    let running: Vec<String> = hubapi::snapshot(false).map(|s| s.status.sources.into_iter().map(|x| x.name).collect()).unwrap_or_default();
    config::modules()
        .into_iter()
        .map(|m| ModuleRow { running: running.contains(&m.manifest.name), options: if m.manifest.env.is_empty() { Default::default() } else { config::module_env(&m.manifest.name) }, state: m })
        .collect()
}

#[tauri::command(async)]
fn set_module(name: String, on: bool) -> Result<(), String> {
    if name == "sysmon" {
        config::set_flag("sysmon", on)?;
    } else {
        config::set_module(&name, on)?;
    }
    system::hub_restart()
}

#[tauri::command(async)]
fn set_voice(on: bool) -> Result<(), String> {
    config::set_flag("voice", on)
}

#[derive(Serialize)]
struct VoiceSetup {
    settings: config::VoiceSettings,
    apps: Vec<(String, bool)>,
    accessibility: Option<bool>,
}

#[tauri::command(async)]
fn notifications() -> config::NotifSettings {
    config::notifications()
}

#[tauri::command(async)]
fn set_notifications(settings: config::NotifSettings) -> Result<(), String> {
    config::set_notifications(&settings)
}

/// The Car Thing's own preferences (brightness, idle, do not disturb...), via the hub.
#[tauri::command(async)]
fn device_settings() -> Option<perch_proto::Settings> {
    hubapi::snapshot(false).ok().and_then(|s| s.status.settings)
}

#[tauri::command(async)]
fn set_device_settings(settings: perch_proto::Settings) -> Result<(), String> {
    hubapi::post(&[perch_proto::Msg::Settings(settings)])
}

/// A notification that stays in the Car Thing's Notification Center.
#[tauri::command(async)]
fn test_note() -> Result<(), String> {
    hubapi::post(&[perch_proto::Msg::Notify(perch_proto::Notify {
        title: "Test from Perch for Mac".into(),
        detail: "Notifications from your modules and scripts land in the Notification Center.".into(),
        tone: "ok".into(),
        source: "Perch for Mac".into(),
        ..Default::default()
    })])
}

#[tauri::command(async)]
fn voice_setup() -> VoiceSetup {
    VoiceSetup {
        settings: config::voice(),
        apps: config::dictation_apps(),
        accessibility: hubapi::snapshot(false).ok().and_then(|s| s.status.accessibility),
    }
}

#[tauri::command(async)]
fn save_voice(settings: config::VoiceSettings) -> Result<(), String> {
    config::set_voice(&settings)
}

#[tauri::command(async)]
fn claude_state() -> connect::ClaudeState {
    connect::state()
}

/// Connect Perch to Claude: "desktop" / "code" (MCP server) or "hooks" (Claude Code hooks).
#[tauri::command(async)]
fn claude_connect(target: String, on: bool) -> Result<connect::ClaudeState, String> {
    match target.as_str() {
        "desktop" => connect::desktop(on)?,
        "code" => connect::code(on)?,
        "hooks" => connect::hooks(on)?,
        other => return Err(format!("unknown target {other}")),
    }
    Ok(connect::state())
}

#[tauri::command(async)]
fn hub(action: String) -> Result<system::HubState, String> {
    match action.as_str() {
        "install" => system::hub_install()?,
        "restart" => system::hub_restart()?,
        "uninstall" => system::hub_uninstall()?,
        _ => {}
    }
    std::thread::sleep(Duration::from_millis(600));
    Ok(system::hub_state())
}

#[tauri::command(async)]
fn hub_log() -> String {
    system::hub_log_tail(80)
}

#[tauri::command(async)]
fn device() -> system::DeviceState {
    system::device_state()
}

fn sh(p: std::path::PathBuf) -> (String, Vec<String>) {
    ("/bin/sh".into(), vec![p.display().to_string()])
}

/// Start a background job; output arrives as `job` events.
#[tauri::command]
fn job(app: AppHandle, id: String, arg: Option<String>) -> Result<(), String> {
    let root = paths::root();
    let adb = system::adb().map(|p| p.display().to_string()).unwrap_or_default();
    let mut env = vec![("ADB".to_string(), adb)];
    let (prog, args) = match id.as_str() {
        "backup" => sh(root.join("scripts/device-backup.sh")),
        "install" => {
            env.push(("PERCHD_BIN".into(), paths::perchd_bin().display().to_string()));
            let (p, mut a) = sh(root.join("scripts/device.sh"));
            a.push("install".into());
            (p, a)
        }
        "uninstall" => {
            let (p, mut a) = sh(root.join("scripts/device.sh"));
            a.push("uninstall".into());
            (p, a)
        }
        "brew-adb" => ("brew".into(), vec!["install".into(), "--cask".into(), "android-platform-tools".into()]),
        "brew-whisper" => ("brew".into(), vec!["install".into(), "whisper-cpp".into()]),
        "model" => {
            let m = system::model_path();
            std::fs::create_dir_all(m.parent().unwrap_or(&paths::home())).map_err(|e| e.to_string())?;
            let part = format!("{}.part", m.display());
            let script = format!(
                "curl -fL --retry 3 -o '{part}' '{}' 2>&1 | tr '\\r' '\\n' | awk 'NR%40==1' && mv '{part}' '{}' && echo saved {}",
                system::MODEL_URL,
                m.display(),
                m.display()
            );
            ("/bin/sh".into(), vec!["-c".into(), script])
        }
        "voice-test" => {
            let script = format!(
                "say -o /tmp/perch-voice-test.aiff 'Play Strobe by deadmau5' && afconvert -f WAVE -d LEI16@16000 -c 1 /tmp/perch-voice-test.aiff /tmp/perch-voice-test.wav && whisper-cli -m '{}' -f /tmp/perch-voice-test.wav -nt -np -l en 2>/dev/null",
                system::model_path().display()
            );
            ("/bin/sh".into(), vec!["-c".into(), script])
        }
        "spotify-login" => {
            let cid = arg.unwrap_or_default();
            if cid.trim().len() < 16 || !cid.trim().chars().all(|c| c.is_ascii_alphanumeric()) {
                return Err("That doesn't look like a Spotify Client ID (32 letters and digits)".into());
            }
            (paths::python().display().to_string(), vec![system::spotify_script().display().to_string(), "login".into(), cid.trim().into()])
        }
        "spotify-status" => (paths::python().display().to_string(), vec![system::spotify_script().display().to_string(), "status".into()]),
        "spotify-logout" => (paths::python().display().to_string(), vec![system::spotify_script().display().to_string(), "logout".into()]),
        other => return Err(format!("unknown job {other}")),
    };
    jobs::spawn(app, id, prog, args, env);
    Ok(())
}

#[tauri::command(async)]
fn skins() -> Vec<skins::SkinRow> {
    skins::list()
}

/// Add a skin from a dropped file path or from bytes (file picker), then list them.
#[tauri::command(async)]
fn skin_add(path: Option<String>, name: Option<String>, data: Option<String>) -> Result<String, String> {
    match (path, data) {
        (Some(p), _) => skins::add_path(&p),
        (None, Some(b64)) => {
            let bytes = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64.as_bytes()).map_err(|e| e.to_string())?;
            skins::add(name.as_deref().unwrap_or("skin.wsz"), &bytes)
        }
        _ => Err("nothing to add".into()),
    }
}

#[tauri::command(async)]
fn skin_use(name: String) -> Result<(), String> {
    skins::set_active(&name)
}

#[tauri::command(async)]
fn skin_remove(name: String) -> Result<(), String> {
    skins::remove(&name)
}

#[tauri::command(async)]
fn skin_preview(state: State<'_, AppState>, name: String) -> Result<String, String> {
    let snap = snapshot(&state, Duration::from_secs(3)).unwrap_or_default();
    let mut r = state.renderer.lock().map_err(|e| e.to_string())?;
    skins::preview(&mut r, &snap, &name)
}

/// Page to open first (PERCH_APP_PAGE, for screenshots and deep links).
#[tauri::command]
fn start_page() -> String {
    std::env::var("PERCH_APP_PAGE").unwrap_or_else(|_| "overview".into())
}

#[tauri::command]
fn spotify() -> system::SpotifyState {
    system::spotify_state()
}

#[tauri::command]
fn voice() -> system::VoiceState {
    system::voice_state()
}

#[tauri::command(async)]
fn test_notify() -> Result<(), String> {
    hubapi::post(&[perch_proto::Msg::Notify(perch_proto::Notify {
        title: "Hello from Perch for Mac".into(),
        detail: "This is how a banner looks with your settings. A longer line like this one wraps when the banner is large.".into(),
        tone: "ok".into(),
        ttl_s: Some(5.0),
        transient: true,
        chime: true,
        ..Default::default()
    })])
}

#[tauri::command(async)]
fn play_sound(name: String) -> Result<(), String> {
    config::play_sound(&name)
}

/// The Privacy page: permissions as perch-hub has them, and every outside service and whether it's on.
#[tauri::command(async)]
fn privacy() -> privacy::Privacy {
    privacy::read()
}

/// Open a folder, file or https URL with the default handler.
#[tauri::command]
fn open(target: String) -> Result<(), String> {
    let settings_pane = target.starts_with("x-apple.systempreferences:com.apple.preference.security?");
    if !(target.starts_with("https://") || target.starts_with('/') || settings_pane) {
        return Err("refusing to open that".into());
    }
    jobs::run("open", &[&target]).map(|_| ())
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

pub fn run() {
    let app = tauri::Builder::default()
        .manage(AppState { renderer: Mutex::new(perch_ui::Renderer::new()), snap: Mutex::new(None) })
        .setup(|app| {
            let open_i = MenuItem::with_id(app, "open", "Open Perch", true, None::<&str>)?;
            let restart_i = MenuItem::with_id(app, "restart", "Restart hub", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit Perch", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&open_i, &restart_i, &sep, &quit_i])?;
            let mut tray = TrayIconBuilder::with_id("perch").tooltip("Perch").menu(&menu).show_menu_on_left_click(true);
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.on_menu_event(|app, ev| match ev.id.as_ref() {
                "open" => show_main(app),
                "restart" => {
                    let _ = system::hub_restart();
                }
                "quit" => app.exit(0),
                _ => {}
            })
            .build(app)?;
            if let (Ok(pos), Some(w)) = (std::env::var("PERCH_APP_POS"), app.get_webview_window("main")) {
                if let Some((x, y)) = pos.split_once(',') {
                    let _ = w.set_position(tauri::LogicalPosition::new(x.parse::<f64>().unwrap_or(80.0), y.parse::<f64>().unwrap_or(80.0)));
                }
            }
            Ok(())
        })
        .on_window_event(|w, ev| {
            // closing the window keeps Perch in the menu bar; the hub runs regardless
            if let WindowEvent::CloseRequested { api, .. } = ev {
                api.prevent_close();
                let _ = w.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            overview,
            privacy,
            looks_state,
            set_looks,
            look_preview,
            waiting,
            answer,
            agents_now,
            show_screen,
            screens,
            preview,
            edit_layout,
            live,
            settings,
            set_order,
            set_accent,
            themes,
            set_theme,
            second_impact,
            set_appearance,
            new_mix,
            tile_sources,
            connections,
            remote_add,
            remote_remove,
            remote_check,
            set_herdr,
            set_herdr_show,
            ando_key,
            ando_agents,
            set_ando,
            set_grokbots,
            slack_add,
            slack_remove,
            slack_token,
            ssh_host_add,
            ssh_key_setup,
            set_grok_slack,
            set_screen_shown,
            theme_get,
            theme_save,
            theme_preview_custom,
            notes_settings,
            save_notes,
            standby_state,
            deck_get,
            deck_set,
            set_module_options,
            set_weather_city,
            photo_add,
            open_photos,
            photo_list,
            photo_arrange,
            standby_preview,
            agents,
            set_bot,
            edit_bots,
            agent_terminal,
            cli_install,
            module_log,
            theme_preview,
            modules,
            set_module,
            set_voice,
            notifications,
            set_notifications,
            device_settings,
            set_device_settings,
            test_note,
            voice_setup,
            save_voice,
            claude_state,
            claude_connect,
            hub,
            hub_log,
            device,
            job,
            spotify,
            voice,
            test_notify,
            bot_names,
            play_sound,
            open,
            start_page,
            skins,
            skin_add,
            skin_use,
            skin_remove,
            skin_preview
        ])
        .build(tauri::generate_context!())
        .expect("error while building Perch");
    app.run(|app, ev| {
        if let RunEvent::Reopen { .. } = ev {
            show_main(app);
        }
    });
}
