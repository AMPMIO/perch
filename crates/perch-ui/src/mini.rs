//! The mini player: a strip along the bottom of every other screen while music plays, so the
//! track, the time and the transport stay at hand on Work, Deck or Stats. The screen above
//! gives up the strip's height (its grid is laid out in what's left).
//!
//! Its keys reach the Now Playing module as the same taps its own screen sends
//! (`<np>#prev`, `#toggle`, `#next`, `#shuffle`, `#repeat`); the cover, or the open key, goes
//! to the full player.

use std::time::Instant;

use perch_proto::{Input, Msg, Widget};
use tiny_skia::Pixmap;

use crate::draw::*;
use crate::fx;
use crate::icons;
use crate::np::{ell, tx, tx_right};
use crate::state::{Out, Ui};
use crate::text::{Fonts, SANS, STRONG};
use crate::theme::mix;
use crate::W;

/// The strip's height: a sixth of an eighth more than an eighth of the screen, for fingertips.
pub const STRIP: f32 = 64.0;
pub const TOP: f32 = crate::H as f32 - STRIP;

/// The player it shows: the Now Playing widget that's playing (or paused on a track), and the
/// screen it's on.
pub(crate) fn source(ui: &Ui) -> Option<(&str, &Widget)> {
    let mut best: Option<(&str, &Widget, i32)> = None;
    for (sid, s) in &ui.screens {
        for w in s.widgets.iter().filter(|w| w.kind == "nowplaying" && w.style != "retro" && !w.text.is_empty()) {
            let score = if w.playing == Some(true) { 2 } else { 0 } + if sid == "media/now" { 1 } else { 0 };
            if best.as_ref().is_none_or(|b| score > b.2) {
                best = Some((sid.as_str(), w, score));
            }
        }
    }
    best.map(|(s, w, _)| (s, w))
}

/// Whether the strip is on screen `sid` right now.
pub(crate) fn shows(ui: &Ui, sid: &str) -> bool {
    if !ui.prefs.mini || ui.standby.is_some() || ui.game.is_some() {
        return false;
    }
    let Some(s) = ui.screens.get(sid) else { return false };
    // screens that are the player, or own the whole screen, keep it
    if crate::render::fullbleed(s, &ui.theme) || s.widgets.iter().any(|w| matches!(w.kind.as_str(), "nowplaying" | "video")) {
        return false;
    }
    if crate::overhaul::on(ui) {
        return false;
    }
    source(ui).is_some_and(|(np, w)| np != sid && w.playing.is_some())
}

const KEYS: [(&str, f32); 6] = [("shuffle", 448.0), ("prev", 506.0), ("toggle", 572.0), ("next", 638.0), ("repeat", 696.0), ("open", 756.0)];

/// Tap zones: the cover and title open the player, then the keys.
pub(crate) fn zones() -> Vec<(&'static str, [f32; 4])> {
    let mut v = vec![("open", [0.0, TOP, 420.0, STRIP])];
    for (n, cx) in KEYS {
        let w = if n == "toggle" { 66.0 } else { 58.0 };
        v.push((n, [cx - w / 2.0, TOP, w, STRIP]));
    }
    v
}

/// A media key from a button ("toggle", "next", "prev"), sent to the player wherever it is.
pub(crate) fn media(ui: &Ui, key: &str) -> Option<Vec<Out>> {
    let (np, wid) = source(ui).map(|(s, w)| (s.to_string(), w.id.clone())).or_else(|| {
        ui.screens.iter().find_map(|(sid, s)| s.widgets.iter().find(|w| w.kind == "nowplaying").map(|w| (sid.clone(), w.id.clone())))
    })?;
    Some(vec![Out { to: None, msg: Msg::Input(Input { screen: np, kind: "tap".into(), widget: format!("{wid}#{key}"), value: 0 }) }])
}

/// A tap on the strip: what to send (or where to go).
pub(crate) fn tap(ui: &mut Ui, x: f32, y: f32, now: Instant) -> Option<Vec<Out>> {
    let cur = ui.current.clone()?;
    if y < TOP || !shows(ui, &cur) {
        return None;
    }
    let (np, wid) = source(ui).map(|(s, w)| (s.to_string(), w.id.clone()))?;
    let hit = zones().into_iter().rev().find(|(_, z)| x >= z[0] && x <= z[0] + z[2]).map(|(n, _)| n);
    Some(match hit {
        Some("open") => ui.show(&np, 1, now),
        Some(name) => vec![Out { to: None, msg: Msg::Input(Input { screen: np, kind: "tap".into(), widget: format!("{wid}#{name}"), value: 0 }) }],
        None => Vec::new(),
    })
}

pub(crate) fn draw(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let Some(cur) = ui.current.as_deref() else { return };
    if !shows(ui, cur) {
        return;
    }
    let Some((sid, w)) = source(ui) else { return };
    let t = &ui.theme;
    let d = crate::np::track(ui, sid, w, now);
    let y0 = TOP;
    // the strip: the theme's surface, a hairline on top
    rect(pm, 0.0, y0, W as f32, STRIP, mix(t.surface, t.bg, 0.15), 255);
    rect(pm, 0.0, y0, W as f32, 1.0, t.line, 255);
    // a thin progress line along the top edge
    if d.dur > 0.0 {
        rect(pm, 0.0, y0, W as f32 * d.frac, 2.0, t.accent, 255);
    }

    // the cover
    let (ax, ay, a) = (12.0, y0 + 8.0, 48.0);
    let r = t.radius.clamp(0.0, 10.0);
    match ui.images.get(&w.image) {
        Some(i) => fx::art(pm, &i.pm, ax, ay, a, a, r),
        None => {
            fill_rrect(pm, ax, ay, a, a, r, t.raised, 255);
            icons::centered(pm, "music-2", ax + a / 2.0, ay + a / 2.0, 20.0, t.faint, 255);
        }
    }
    // what's playing, and where it is
    let x = 72.0;
    let maxw = 340.0;
    let title = ell(f, STRONG, 16.0, 0.0, d.title, maxw);
    tx(f, pm, STRONG, 16.0, 0.0, &title, x, y0 + 12.0, t.text);
    let time = if d.dur > 0.0 { format!("{} / {}", crate::render::fmt_time(d.pos), crate::render::fmt_time(d.dur)) } else { String::new() };
    let tw = crate::np::tw(f, SANS, 13.0, 0.0, &time);
    let artist = ell(f, SANS, 13.0, 0.0, d.artist, maxw - tw - 14.0);
    tx(f, pm, SANS, 13.0, 0.0, &artist, x, y0 + 36.0, t.dim);
    if !time.is_empty() {
        tx_right(f, pm, SANS, 13.0, 0.0, &time, x + maxw, y0 + 36.0, t.faint);
    }

    // the keys; play wears a ring that fills with the track
    let cy = y0 + STRIP / 2.0;
    for (name, cx) in KEYS {
        let on = crate::np::active(w, name);
        match name {
            "toggle" => {
                circle(pm, cx, cy, 22.0, t.accent, 255);
                if let Some(p) = arc_path(cx, cy, 27.0, -90.0, 359.9) {
                    stroke(pm, &p, t.raised, 255, 3.0, false);
                }
                if d.dur > 0.0 {
                    if let Some(p) = arc_path(cx, cy, 27.0, -90.0, 360.0 * d.frac.clamp(0.002, 1.0)) {
                        stroke(pm, &p, t.accent, 255, 3.0, true);
                    }
                }
                let ink = if t.light() { [255, 255, 255] } else { mix([0, 0, 0], t.accent, 0.1) };
                icons::centered(pm, if d.playing { "pause" } else { "play" }, cx, cy, 22.0, ink, 255);
            }
            "open" => icons::centered(pm, "chevron-up", cx, cy, 24.0, t.dim, 255),
            _ => {
                let icon = match name {
                    "shuffle" => "shuffle",
                    "prev" => "skip-back",
                    "next" => "skip-forward",
                    _ if w.repeat == "one" => "repeat-1",
                    _ => "repeat",
                };
                icons::centered(pm, icon, cx, cy, 22.0, if on { t.accent } else { t.text }, 255);
                if on {
                    circle(pm, cx, cy + 18.0, 2.5, t.accent, 255);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_are_fingertip_wide_and_dont_overlap() {
        let z = zones();
        for pair in z[1..].windows(2) {
            assert!(pair[0].1[0] + pair[0].1[2] <= pair[1].1[0] + 0.5, "{pair:?}");
        }
        for (_, r) in &z[1..] {
            assert!(r[2] >= 56.0 && r[3] >= 64.0);
            assert!(r[0] + r[2] <= W as f32);
        }
    }
}
