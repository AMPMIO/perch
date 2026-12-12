//! The screen builder: layout overrides (layouts.json) and pixel-exact previews rendered with
//! the same perch-ui code the Car Thing runs.

use std::time::{Duration, Instant};

use base64::Engine;
use perch_proto::overrides::{self, apply_screen, Overrides, ScreenOverride, Tile, WidgetOverride};
use perch_proto::{Hello, ImagePut, Msg, Order, Screen};
use perch_ui::render::{layout, CONTENT, GAP};
use perch_ui::{Renderer, Ui, H, W};
use serde::{Deserialize, Serialize};
use tiny_skia::Pixmap;

use crate::hubapi::Snapshot;
use crate::paths;

pub fn load_overrides() -> Overrides {
    std::fs::read_to_string(paths::layouts_json()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn save_overrides(o: &Overrides) -> Result<(), String> {
    let p = paths::layouts_json();
    std::fs::create_dir_all(p.parent().unwrap_or(&paths::config_dir())).map_err(|e| e.to_string())?;
    let mut clean = o.clone();
    clean.retain(|_, v| *v != ScreenOverride::default());
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(&clean).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

#[derive(Serialize, Clone, Debug)]
pub struct Placed {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub col: u8,
    pub row: u8,
    pub w: u8,
    pub h: u8,
    pub rect: [f32; 4],
    pub style: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct WidgetInfo {
    pub id: String,
    pub kind: String,
    pub label: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct Preview {
    pub id: String,
    pub title: String,
    pub png: String,
    pub cols: u8,
    pub rows: u8,
    pub cells: Vec<[f32; 4]>,
    pub widgets: Vec<Placed>,
    pub hidden: Vec<WidgetInfo>,
    pub unplaced: Vec<WidgetInfo>,
    pub customised: bool,
    pub content: [f32; 4],
    pub keepout: [f32; 3],
    /// Why the grid and placement can't change on this screen, when they can't.
    pub fixed: String,
    /// A screen of your own: tiles are added and removed rather than hidden.
    pub mix: bool,
}

/// A screen as its module sent it; a screen of your own as its tiles stand now.
fn screen(snap: &Snapshot, ov: &Overrides, id: &str) -> Result<Screen, String> {
    if overrides::is_mix(id) {
        let o = ov.get(id).ok_or_else(|| format!("no screen {id}"))?;
        return Ok(overrides::compose(id, o, |sid| snap.status.screens.iter().find(|s| s.id == sid), ov));
    }
    snap.status.screens.iter().find(|s| s.id == id).cloned().ok_or_else(|| format!("no screen {id}"))
}

/// Show or hide a screen in the pager. Matching what its module says clears the override.
pub fn set_shown(snap: &Snapshot, ov: &mut Overrides, id: &str, shown: bool) -> Result<(), String> {
    let raw = screen(snap, ov, id)?;
    let o = ov.entry(id.to_string()).or_default();
    o.hidden = if shown == !raw.hidden { None } else { Some(!shown) };
    Ok(())
}

/// Every screen of your own, composed (empty ones too: the builder shows them).
pub fn mixes(snap: &Snapshot, ov: &Overrides) -> Vec<Screen> {
    let mut ids: Vec<&String> = ov.keys().filter(|k| overrides::is_mix(k)).collect();
    ids.sort();
    ids.into_iter().filter_map(|id| screen(snap, ov, id).ok()).collect()
}

/// Make a new, empty screen of your own; returns its id.
pub fn new_mix(ov: &mut Overrides, title: &str) -> Result<String, String> {
    let title = if title.trim().is_empty() { "My screen" } else { title.trim() };
    let slug: String = title.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>();
    let slug = slug.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    let base = if slug.is_empty() { "screen".to_string() } else { slug };
    let mut id = format!("{}{base}", overrides::MIX);
    let mut n = 2;
    while ov.contains_key(&id) {
        id = format!("{}{base}-{n}", overrides::MIX);
        n += 1;
    }
    ov.insert(id.clone(), ScreenOverride { title: if title.is_empty() { None } else { Some(title.to_string()) }, ..Default::default() });
    Ok(id)
}

#[derive(Serialize, Clone, Debug)]
pub struct SourceScreen {
    pub id: String,
    pub title: String,
    pub widgets: Vec<WidgetInfo>,
}

/// What can go on a screen of your own: every module screen's tiles that work in a grid cell.
pub fn tile_sources(snap: &Snapshot, ov: &Overrides) -> Vec<SourceScreen> {
    let order = &snap.status.order;
    let mut out: Vec<SourceScreen> = snap
        .status
        .screens
        .iter()
        .filter(|s| !s.hidden && !overrides::is_mix(&s.id))
        .map(|s| {
            let shown = shown(snap, ov, s);
            SourceScreen {
                id: s.id.clone(),
                title: if shown.title.is_empty() { s.id.clone() } else { shown.title.clone() },
                widgets: s
                    .widgets
                    .iter()
                    .filter(|w| overrides::borrowable(&w.kind))
                    .map(|w| {
                        let label = shown.widgets.iter().find(|x| x.id == w.id).map(|x| x.label.clone()).unwrap_or_else(|| w.label.clone());
                        WidgetInfo { id: w.id.clone(), kind: w.kind.clone(), label: if label.is_empty() { w.id.clone() } else { label } }
                    })
                    .collect(),
            }
        })
        .filter(|s| !s.widgets.is_empty())
        .collect();
    out.sort_by_key(|s| order.iter().position(|o| *o == s.id).unwrap_or(usize::MAX));
    out
}

fn shown(_snap: &Snapshot, ov: &Overrides, s: &Screen) -> Screen {
    ov.get(&s.id).map(|o| apply_screen(o, s)).unwrap_or_else(|| s.clone())
}

fn cells(cols: u8, rows: u8) -> (f32, f32, Vec<[f32; 4]>) {
    let [x0, y0, w, h] = CONTENT;
    let (cols, rows) = (cols.max(1) as usize, rows.max(1) as usize);
    let cw = (w - GAP * (cols - 1) as f32) / cols as f32;
    let ch = (h - GAP * (rows - 1) as f32) / rows as f32;
    let mut out = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            out.push([x0 + c as f32 * (cw + GAP), y0 + r as f32 * (ch + GAP), cw, ch]);
        }
    }
    (cw, ch, out)
}

/// Where every visible widget ended up, in grid cells.
fn placements(s: &Screen, theme: &perch_ui::theme::Theme) -> Vec<Placed> {
    let [x0, y0, _, _] = CONTENT;
    let (cw, ch, _) = cells(s.cols, s.rows);
    layout(s, theme)
        .into_iter()
        .map(|(i, r)| {
            let w = &s.widgets[i];
            let col = ((r[0] - x0) / (cw + GAP)).round().max(0.0) as u8;
            let row = ((r[1] - y0) / (ch + GAP)).round().max(0.0) as u8;
            let [sw, sh] = w.span.unwrap_or([1, 1]);
            Placed {
                id: w.id.clone(),
                kind: w.kind.clone(),
                label: if w.label.is_empty() { w.id.clone() } else { w.label.clone() },
                col,
                row,
                w: sw.max(1).min(s.cols),
                h: sh.max(1).min(s.rows),
                rect: r,
                style: w.style.clone(),
            }
        })
        .collect()
}

fn theme_of(snap: &Snapshot) -> perch_ui::theme::Theme {
    let mut t = perch_ui::theme::Theme::default();
    if let Some(th) = &snap.status.theme {
        t.apply(th);
    }
    t
}

fn unix_now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Draw `screen_id` exactly as the device would, with the user's overrides applied.
pub fn render_png(renderer: &mut Renderer, snap: &Snapshot, ov: &Overrides, screen_id: &str, outline: bool) -> Result<String, String> {
    let mut ui = Ui::new();
    let now = Instant::now();
    let hello = snap.hello.clone().unwrap_or(Hello { v: 1, role: "hub".into(), epoch: unix_now(), ..Default::default() });
    ui.apply(Msg::Hello(Hello { role: "hub".into(), ..hello }), 0, now);
    if let Some(t) = &snap.status.theme {
        ui.apply(Msg::Theme(t.clone()), 0, now);
    }
    ui.boot_at = None; // a preview shows the screen, not overhaul's boot sequence
    for (id, png) in &snap.images {
        ui.apply(Msg::ImagePut(ImagePut { id: id.clone(), png: png.clone(), ..Default::default() }), 0, now);
    }
    for s in &snap.status.screens {
        ui.apply(Msg::ScreenSet(shown(snap, ov, s)), 0, now);
    }
    for s in mixes(snap, ov) {
        ui.apply(Msg::ScreenSet(shown(snap, ov, &s)), 0, now);
    }
    ui.apply(Msg::ScreenOrder(Order { order: snap.status.order.clone(), presets: snap.status.presets.clone() }), 0, now);
    ui.current = Some(screen_id.to_string());
    ui.nav_at = None;
    ui.hub = true;
    let mut pm = Pixmap::new(W, H).ok_or("pixmap")?;
    renderer.render(&ui, &mut pm, now + Duration::from_secs(2));
    if outline {
        let [cx, cy, r] = ui.theme.keepout;
        if let Some(path) = tiny_skia::PathBuilder::from_circle(cx, cy, r) {
            perch_ui::draw::fill(&mut pm, &path, [255, 64, 160], 40);
            perch_ui::draw::stroke(&mut pm, &path, [255, 64, 160], 220, 2.0, false);
        }
    }
    let png = pm.encode_png().map_err(|e| e.to_string())?;
    Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)))
}

/// A stand-in picture for previews: a dusk sky, a low sun and two ranges of hills, drawn here
/// so there is no image to ship.
fn sample_picture(w: u32, h: u32) -> Option<Pixmap> {
    use tiny_skia::{Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Point, Rect, SpreadMode, Transform};
    let mut pm = Pixmap::new(w, h)?;
    let (fw, fh) = (w as f32, h as f32);
    let sky = LinearGradient::new(
        Point::from_xy(0.0, 0.0),
        Point::from_xy(0.0, fh * 0.75),
        vec![GradientStop::new(0.0, Color::from_rgba8(38, 42, 88, 255)), GradientStop::new(1.0, Color::from_rgba8(238, 128, 96, 255))],
        SpreadMode::Pad,
        Transform::identity(),
    )?;
    pm.fill_rect(Rect::from_xywh(0.0, 0.0, fw, fh)?, &Paint { shader: sky, ..Paint::default() }, Transform::identity(), None);
    let mut fill = |c: [u8; 3], path: Option<tiny_skia::Path>| {
        if let Some(p) = path {
            let mut paint = Paint::default();
            paint.set_color_rgba8(c[0], c[1], c[2], 255);
            paint.anti_alias = true;
            pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
        }
    };
    fill([255, 196, 108], PathBuilder::from_circle(fw * 0.42, fh * 0.52, fh.min(fw) * 0.2));
    let hills = |base: f32, amp: f32, phase: f32| {
        let mut pb = PathBuilder::new();
        pb.move_to(0.0, fh);
        for i in 0..=48 {
            let x = fw * i as f32 / 48.0;
            let y = fh * (base + amp * ((x / fw * 6.0 + phase).sin() * 0.6 + (x / fw * 13.0 + phase * 2.0).sin() * 0.25));
            pb.line_to(x, y);
        }
        pb.line_to(fw, fh);
        pb.close();
        pb.finish()
    };
    fill([44, 74, 92], hills(0.62, 0.05, 0.3));
    fill([30, 40, 70], hills(0.74, 0.04, 2.1));
    Some(pm)
}

/// One standby face, as the Car Thing would draw it now.
pub fn render_standby(renderer: &mut Renderer, snap: &Snapshot, face: &str) -> Result<String, String> {
    let mut ui = Ui::new();
    let now = Instant::now();
    let hello = snap.hello.clone().unwrap_or(Hello { v: 1, role: "hub".into(), epoch: unix_now(), ..Default::default() });
    ui.apply(Msg::Hello(Hello { role: "hub".into(), epoch: unix_now(), ..hello }), 0, now);
    if let Some(t) = &snap.status.theme {
        ui.apply(Msg::Theme(t.clone()), 0, now);
    }
    ui.boot_at = None; // a preview shows the screen, not overhaul's boot sequence
    for (id, png) in &snap.images {
        ui.apply(Msg::ImagePut(ImagePut { id: id.clone(), png: png.clone(), ..Default::default() }), 0, now);
    }
    for s in &snap.status.screens {
        ui.apply(Msg::ScreenSet(s.clone()), 0, now);
    }
    // faces that need something to show get a sample in the preview when there's nothing now:
    // the current track's cover as if it were playing (or a drawn one), a drawn landscape photo
    let b64 = |pm: &Pixmap| pm.encode_png().ok().map(|p| base64::engine::general_purpose::STANDARD.encode(p));
    if face == "album" && ui.album().is_none() {
        let current = snap.status.screens.iter().flat_map(|s| s.widgets.iter()).find(|w| w.kind == "nowplaying" && !w.image.is_empty() && !w.text.is_empty()).cloned();
        let mut w = match current {
            Some(w) => w,
            None => {
                if let Some(png) = sample_picture(480, 480).as_ref().and_then(b64) {
                    ui.apply(Msg::ImagePut(ImagePut { id: "preview/art".into(), png, ..Default::default() }), 0, now);
                }
                perch_proto::Widget {
                    id: "np".into(),
                    kind: "nowplaying".into(),
                    text: "Low Tide".into(),
                    sub: "Halden Vale".into(),
                    image: "preview/art".into(),
                    ..Default::default()
                }
            }
        };
        w.playing = Some(true);
        ui.apply(Msg::ScreenSet(Screen { id: "preview/np".into(), widgets: vec![w], ..Default::default() }), 0, now);
    }
    if face == "photos" && ui.photo_ids().is_empty() {
        if let Some(png) = sample_picture(1200, 720).as_ref().and_then(b64) {
            ui.apply(Msg::ImagePut(ImagePut { id: "photo/sample".into(), png, ..Default::default() }), 0, now);
        }
    }
    ui.prefs.standby_faces = vec![face.to_string()];
    ui.standby_start(false, now);
    if let Some(sb) = ui.standby.as_mut() {
        sb.face_at = now - Duration::from_secs(5);
    }
    let mut pm = Pixmap::new(W, H).ok_or("pixmap")?;
    renderer.render(&ui, &mut pm, now + Duration::from_secs(3));
    let png = pm.encode_png().map_err(|e| e.to_string())?;
    Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)))
}

pub fn preview(renderer: &mut Renderer, snap: &Snapshot, ov: &Overrides, id: &str, outline: bool) -> Result<Preview, String> {
    let raw = screen(snap, ov, id)?;
    let raw = &raw;
    let s = shown(snap, ov, raw);
    let theme = theme_of(snap);
    let placed = placements(&s, &theme);
    let o = ov.get(id);
    let info = |w: &perch_proto::Widget| WidgetInfo {
        id: w.id.clone(),
        kind: w.kind.clone(),
        label: if w.label.is_empty() { w.id.clone() } else { w.label.clone() },
    };
    let hidden = raw.widgets.iter().filter(|w| o.is_some_and(|o| o.widgets.get(&w.id).is_some_and(|x| x.hidden))).map(info).collect();
    let unplaced = s.widgets.iter().filter(|w| !placed.iter().any(|p| p.id == w.id)).map(info).collect();
    let (_, _, cells) = cells(s.cols, s.rows);
    Ok(Preview {
        id: id.to_string(),
        title: if s.title.is_empty() { id.to_string() } else { s.title.clone() },
        png: render_png(renderer, snap, ov, id, outline)?,
        cols: s.cols,
        rows: s.rows,
        cells,
        widgets: placed,
        hidden,
        unplaced,
        customised: o.is_some_and(|o| {
            if overrides::is_mix(id) {
                o.cols.is_some() || o.rows.is_some() || !o.widgets.is_empty()
            } else {
                *o != ScreenOverride::default()
            }
        }),
        content: CONTENT,
        keepout: theme.keepout,
        fixed: fixed_reason(raw),
        mix: overrides::is_mix(id),
    })
}

#[derive(Deserialize, Debug)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Edit {
    Move { id: String, col: u8, row: u8 },
    Resize { id: String, w: u8, h: u8 },
    Hide { id: String },
    Show { id: String },
    Grid { cols: u8, rows: u8 },
    Title { title: String },
    Label { id: String, label: String },
    Style { id: String, style: String },
    Reset,
    /// Screens of your own: borrow a tile, give one back, or delete the screen.
    AddTile { from: String, widget: String },
    RemoveTile { id: String },
    Delete,
}

fn overlaps(a: (u8, u8, u8, u8), b: (u8, u8, u8, u8)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

fn fixed_reason(s: &perch_proto::Screen) -> String {
    match s.widgets.iter().find(|w| perch_proto::overrides::whole_screen(&w.kind)).map(|w| w.kind.as_str()) {
        Some("nowplaying") => "The player is made for the whole screen, so its size and place are fixed. You can still rename it and pick its style.".into(),
        Some(_) => "A bot’s face and words are made for the whole screen, so its size and place are fixed.".into(),
        None => String::new(),
    }
}

/// Apply one builder edit to the overrides for `id`.
pub fn edit(snap: &Snapshot, ov: &mut Overrides, id: &str, e: Edit) -> Result<(), String> {
    let raw = screen(snap, ov, id)?;
    let mix = overrides::is_mix(id);
    // on a screen of your own, hiding a tile gives it back
    let e = match e {
        Edit::Hide { id: wid } if mix => Edit::RemoveTile { id: wid },
        e => e,
    };
    match e {
        Edit::Reset if mix => {
            // the layout goes back to plain; the tiles and the name stay
            if let Some(o) = ov.get_mut(id) {
                *o = ScreenOverride { title: o.title.clone(), tiles: o.tiles.clone(), ..Default::default() };
            }
            return Ok(());
        }
        Edit::Reset => {
            ov.remove(id);
            return Ok(());
        }
        Edit::Delete if mix => {
            ov.remove(id);
            return Ok(());
        }
        Edit::Delete => return Err("Only screens you made can be deleted".into()),
        Edit::AddTile { from, widget } if mix => {
            let o = ov.get_mut(id).ok_or("no such screen")?;
            if !o.tiles.iter().any(|t| t.from == from && t.widget == widget) {
                o.tiles.push(Tile { from, widget });
            }
            return Ok(());
        }
        Edit::RemoveTile { id: wid } if mix => {
            let o = ov.get_mut(id).ok_or("no such screen")?;
            if let Some((from, w)) = overrides::split_tile(&wid) {
                o.tiles.retain(|t| !(t.from == from && t.widget == w));
            }
            o.widgets.remove(&wid);
            return Ok(());
        }
        Edit::AddTile { .. } | Edit::RemoveTile { .. } => return Err("Tiles are added on screens you made".into()),
        _ => {}
    }
    if matches!(e, Edit::Move { .. } | Edit::Resize { .. } | Edit::Grid { .. }) && !perch_proto::overrides::layout_editable(&raw) {
        return Err(fixed_reason(&raw));
    }
    let theme = theme_of(snap);
    let cur = shown(snap, ov, &raw);
    let placed = placements(&cur, &theme);
    let o = ov.entry(id.to_string()).or_default();
    let (cols, rows) = (cur.cols, cur.rows);
    // Pin what the user sees so the edit only moves what they touched.
    let pin = |o: &mut ScreenOverride| {
        for p in &placed {
            let w = o.widgets.entry(p.id.clone()).or_default();
            w.at = Some([p.col, p.row]);
            w.span = Some([p.w, p.h]);
        }
    };
    let rect_of = |p: &Placed| (p.col, p.row, p.w, p.h);
    match e {
        Edit::Move { id: wid, col, row } => {
            let me = placed.iter().find(|p| p.id == wid).ok_or("widget isn't on screen")?.clone();
            pin(o);
            let col = col.min(cols.saturating_sub(me.w));
            let row = row.min(rows.saturating_sub(me.h));
            let target = (col, row, me.w, me.h);
            for other in placed.iter().filter(|p| p.id != wid && overlaps(rect_of(p), target)) {
                // swap into the space we left, if it fits there; otherwise let it flow
                let to = (me.col, me.row, other.w, other.h);
                let fits = me.col + other.w <= cols && me.row + other.h <= rows && !overlaps(to, target);
                let w = o.widgets.entry(other.id.clone()).or_default();
                w.at = if fits { Some([me.col, me.row]) } else { None };
            }
            o.widgets.entry(wid).or_default().at = Some([col, row]);
        }
        Edit::Resize { id: wid, w, h } => {
            let me = placed.iter().find(|p| p.id == wid).ok_or("widget isn't on screen")?.clone();
            pin(o);
            let w = w.clamp(1, cols - me.col);
            let h = h.clamp(1, rows - me.row);
            let target = (me.col, me.row, w, h);
            for other in placed.iter().filter(|p| p.id != wid && overlaps(rect_of(p), target)) {
                o.widgets.entry(other.id.clone()).or_default().at = None;
            }
            let me_o = o.widgets.entry(wid).or_default();
            me_o.at = Some([me.col, me.row]);
            me_o.span = Some([w, h]);
        }
        Edit::Hide { id: wid } => o.widgets.entry(wid).or_default().hidden = true,
        Edit::Show { id: wid } => {
            let w = o.widgets.entry(wid).or_default();
            w.hidden = false;
            w.at = None; // flow into the first free cell
        }
        Edit::Grid { cols, rows } => {
            let (cols, rows) = (cols.clamp(1, 8), rows.clamp(1, 6));
            o.cols = if cols == raw.cols { None } else { Some(cols) };
            o.rows = if rows == raw.rows { None } else { Some(rows) };
            for w in o.widgets.values_mut() {
                if let Some([c, r]) = w.at {
                    let [sw, sh] = w.span.unwrap_or([1, 1]);
                    if c + sw.min(cols) > cols || r + sh.min(rows) > rows {
                        w.at = None;
                    }
                }
                if let Some([sw, sh]) = w.span {
                    w.span = Some([sw.min(cols), sh.min(rows)]);
                }
            }
        }
        Edit::Title { title } => o.title = if title.trim().is_empty() || title == raw.title { None } else { Some(title) },
        Edit::Label { id: wid, label } => {
            let orig = raw.widgets.iter().find(|w| w.id == wid).map(|w| w.label.clone()).unwrap_or_default();
            o.widgets.entry(wid).or_default().label = if label == orig { None } else { Some(label) };
        }
        Edit::Style { id: wid, style } => o.widgets.entry(wid).or_default().style = Some(style),
        Edit::Reset | Edit::Delete | Edit::AddTile { .. } | Edit::RemoveTile { .. } => {}
    }
    o.widgets.retain(|_, w| *w != WidgetOverride::default());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use perch_proto::{Status, Widget};

    fn snap() -> Snapshot {
        let w = |id: &str, kind: &str| Widget { id: id.into(), kind: kind.into(), label: id.into(), ..Default::default() };
        let mut net = w("net", "spark");
        net.span = Some([2, 1]);
        let s = Screen { id: "sysmon/main".into(), cols: 4, rows: 2, widgets: vec![w("cpu", "gauge"), w("cores", "bars"), w("mem", "gauge"), net, w("disk", "bar"), w("top", "list")], ..Default::default() };
        Snapshot { status: Status { screens: vec![s], ..Default::default() }, ..Default::default() }
    }

    #[test]
    fn album_and_photo_previews_show_a_sample_not_the_clock() {
        let mut r = Renderer::new();
        let s = snap();
        let clock = render_standby(&mut r, &s, "clock").unwrap();
        for face in ["album", "photos"] {
            let png = render_standby(&mut r, &s, face).unwrap();
            if let Ok(dir) = std::env::var("PERCH_DUMP") {
                let raw = base64::engine::general_purpose::STANDARD.decode(png.trim_start_matches("data:image/png;base64,")).unwrap();
                std::fs::write(format!("{dir}/standby-{face}.png"), raw).unwrap();
            }
            assert_ne!(png, clock, "{face} preview fell back to the clock");
        }
    }

    fn at(sn: &Snapshot, ov: &Overrides) -> Vec<(String, u8, u8, u8, u8)> {
        let s = shown(sn, ov, &sn.status.screens[0]);
        let mut v: Vec<_> = placements(&s, &perch_ui::theme::Theme::default()).into_iter().map(|p| (p.id, p.col, p.row, p.w, p.h)).collect();
        v.sort();
        v
    }

    #[test]
    fn the_users_sysmon_arrangement() {
        let sn = snap();
        let mut ov = Overrides::new();
        let id = "sysmon/main";
        // memory next to CPU (swaps with cores), hide cores, top list two rows tall
        edit(&sn, &mut ov, id, Edit::Move { id: "mem".into(), col: 1, row: 0 }).unwrap();
        edit(&sn, &mut ov, id, Edit::Hide { id: "cores".into() }).unwrap();
        edit(&sn, &mut ov, id, Edit::Move { id: "top".into(), col: 3, row: 0 }).unwrap();
        edit(&sn, &mut ov, id, Edit::Resize { id: "top".into(), w: 1, h: 2 }).unwrap();
        let p = at(&sn, &ov);
        let get = |n: &str| p.iter().find(|x| x.0 == n).cloned();
        assert_eq!(get("cpu").map(|x| (x.1, x.2)), Some((0, 0)));
        assert_eq!(get("mem").map(|x| (x.1, x.2)), Some((1, 0)));
        assert_eq!(get("top"), Some(("top".into(), 3, 0, 1, 2)));
        assert!(get("cores").is_none());
        // nothing overlaps and nothing fell off the grid
        assert_eq!(p.len(), 5, "{p:?}");
        let s = shown(&sn, &ov, &sn.status.screens[0]);
        assert_eq!(placements(&s, &perch_ui::theme::Theme::default()).len(), s.widgets.len());
        // reset drops the override entirely
        edit(&sn, &mut ov, id, Edit::Reset).unwrap();
        assert!(ov.get(id).is_none());
    }

    #[test]
    fn shrinking_the_grid_reflows() {
        let sn = snap();
        let mut ov = Overrides::new();
        edit(&sn, &mut ov, "sysmon/main", Edit::Move { id: "disk".into(), col: 3, row: 1 }).unwrap();
        edit(&sn, &mut ov, "sysmon/main", Edit::Grid { cols: 3, rows: 3 }).unwrap();
        let s = shown(&sn, &ov, &sn.status.screens[0]);
        assert_eq!((s.cols, s.rows), (3, 3));
        assert_eq!(placements(&s, &perch_ui::theme::Theme::default()).len(), 6);
    }
}
