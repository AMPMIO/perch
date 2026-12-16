//! The look picker: Now Playing's Style key opens a wheel of the looks you switched on (in Perch
//! for Mac's Music page) round the knob. Turn it, the pick sits next to the knob; press or tap
//! to wear it; Back or a tap elsewhere leaves it.

use std::time::Instant;

use tiny_skia::Pixmap;

use crate::draw::*;
use crate::icons;
use crate::state::{Out, Ui};
use crate::text::{Fonts, FILE};
use crate::theme::mix;
use crate::{ease_out, H, W};

const SEMI: usize = FILE | 20;
const XBOLD: usize = FILE | 12;
const MED: usize = FILE | 11;

/// Places on the wheel, round the knob (degrees, counter-clockwise from 3 o'clock, y up): the
/// pick at 190, the rest 26 apart.
const PICK: f32 = 190.0;
const STEP: f32 = 26.0;
const RING: f32 = 300.0;

#[derive(Clone, Debug)]
pub struct LookPick {
    pub screen: String,
    pub widget: String,
    pub options: Vec<String>,
    pub sel: usize,
    pub at: Instant,
    spin_from: f32,
    spin_at: Instant,
}

impl LookPick {
    pub fn new(screen: &str, widget: &str, options: Vec<String>, current: &str, now: Instant) -> LookPick {
        let sel = options.iter().position(|o| o == current).unwrap_or(0);
        LookPick { screen: screen.into(), widget: widget.into(), options, sel, at: now, spin_from: sel as f32, spin_at: now }
    }

    fn spin(&self, now: Instant) -> f32 {
        let t = ease_out(now.saturating_duration_since(self.spin_at).as_secs_f32() / 0.25);
        self.spin_from + (self.sel as f32 - self.spin_from) * t
    }

    pub fn moving(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.spin_at).as_secs_f32() < 0.3 || now.saturating_duration_since(self.at).as_secs_f32() < 0.3
    }

    pub fn turn(&mut self, d: i32, now: Instant) {
        let n = self.options.len() as i32;
        let from = self.spin(now);
        self.sel = ((self.sel as i32 + d).rem_euclid(n)) as usize;
        // spin the short way round
        let mut f = from;
        while (self.sel as f32 - f) > n as f32 / 2.0 {
            f += n as f32;
        }
        while (f - self.sel as f32) > n as f32 / 2.0 {
            f -= n as f32;
        }
        self.spin_from = f;
        self.spin_at = now;
    }

    /// Wear the look: the module hears `np#look:<name>`.
    pub fn choose(&self) -> Out {
        crate::state::input_out(&self.screen, "tap", &format!("{}#look:{}", self.widget, self.options[self.sel]), 0)
    }

    /// Which option a tap at (x, y) lands on.
    pub fn hit(&self, ui: &Ui, x: f32, y: f32, now: Instant) -> Option<usize> {
        (0..self.options.len()).find(|i| {
            let (cx, cy, r) = place(ui, self, *i, now);
            (x - cx).powi(2) + (y - cy).powi(2) <= (r + 10.0).powi(2)
        })
    }
}

pub fn name(id: &str) -> &'static str {
    match id {
        "modern" => "The theme's own",
        "glass" => "Glass",
        "waveform" => "Waveform",
        "jukebox" => "Jukebox",
        "podcast" => "Podcast",
        "retro" => "Retro",
        "vinyl" => "Vinyl",
        "cassette" => "Cassette",
        "reel" => "Reel to reel",
        "cd" => "CD",
        "minidisc" => "MiniDisc",
        _ => "Look",
    }
}

fn about(id: &str) -> &'static str {
    match id {
        "modern" => "Now Playing as your theme draws it",
        "glass" => "The cover blurred behind frosted keys",
        "waveform" => "Scrub along the song's waveform",
        "jukebox" => "A row of covers: swipe for the next song",
        "podcast" => "Big cover, back 15 and ahead 30",
        "retro" => "The classic player, or your own skin",
        "vinyl" => "Pressed in the cover's colours, the arm riding in",
        "cassette" => "Your cover as the label, the tape winding",
        "reel" => "Metal reels, VU meters, chunky keys",
        "cd" => "A clear player, your cover on the disc",
        "minidisc" => "Your cover on the sticker, the song on label tape",
        _ => "",
    }
}

fn icon(id: &str) -> &'static str {
    match id {
        "modern" => "sparkles",
        "glass" => "square",
        "waveform" => "audio-lines",
        "jukebox" => "library-big",
        "podcast" => "podcast",
        "retro" => "radio",
        "vinyl" => "disc-3",
        "cassette" => "cassette-tape",
        "reel" => "film",
        "cd" => "disc-album",
        "minidisc" => "disc-2",
        _ => "music-2",
    }
}

/// Where option `i` sits now: centre and radius.
fn place(ui: &Ui, p: &LookPick, i: usize, now: Instant) -> (f32, f32, f32) {
    let [kx, ky, _] = ui.theme.keepout;
    let (kx, ky) = if kx > 0.0 { (kx, ky) } else { (912.0, 148.0) };
    let n = p.options.len() as f32;
    let mut off = i as f32 - p.spin(now);
    // wrap so the wheel reads as a loop
    while off > n / 2.0 {
        off -= n;
    }
    while off < -n / 2.0 {
        off += n;
    }
    let deg = PICK + off * STEP;
    let a = deg.to_radians();
    let near = (1.0 - off.abs()).max(0.0);
    (kx + RING * a.cos(), ky - RING * a.sin(), 40.0 + 14.0 * near)
}

pub fn draw(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, now: Instant) {
    let Some(p) = &ui.look_pick else { return };
    let t = &ui.theme;
    let open = ease_out(now.saturating_duration_since(p.at).as_secs_f32() / 0.2);
    rect(pm, 0.0, 0.0, W as f32, H as f32, [0, 0, 0], (200.0 * open) as u8);
    let accent = t.accent;
    // furthest first, so the pick sits on top
    let mut order: Vec<usize> = (0..p.options.len()).collect();
    order.sort_by(|a, b| {
        let d = |i: usize| (i as f32 - p.spin(now)).abs();
        d(*b).total_cmp(&d(*a))
    });
    for i in order {
        let (cx, cy, r) = place(ui, p, i, now);
        let on = i == p.sel;
        if on {
            circle(pm, cx, cy, r + 6.0, accent, (90.0 * open) as u8);
        }
        circle(pm, cx, cy, r, if on { accent } else { mix(t.raised, [255, 255, 255], 0.06) }, (255.0 * open) as u8);
        icons::centered(pm, icon(&p.options[i]), cx, cy, r * 0.75, if on { [20, 16, 12] } else { [230, 226, 220] }, (255.0 * open) as u8);
    }
    // what the pick is, on the left
    let id = &p.options[p.sel];
    let a = (255.0 * open) as u8;
    let title = name(id);
    let c = |a: u8, k: f32| -> [u8; 3] { mix([0, 0, 0], [255, 255, 255], k * a as f32 / 255.0) };
    crate::np::tx(f, pm, SEMI, 14.0, 1.6, "NOW PLAYING LOOK", 40.0, 150.0, c(a, 0.6));
    crate::np::tx(f, pm, XBOLD, 40.0, -0.8, title, 40.0, 174.0, c(a, 1.0));
    let lines = crate::np::wrap(f, MED, 17.0, 0.0, about(id), 380.0);
    for (k, l) in lines.iter().take(2).enumerate() {
        crate::np::tx(f, pm, MED, 17.0, 0.0, l, 40.0, 228.0 + k as f32 * 24.0, c(a, 0.75));
    }
    crate::np::tx(f, pm, MED, 14.0, 0.0, "Turn to pick · press or tap to wear it · Back to leave", 40.0, 420.0, c(a, 0.5));
}
