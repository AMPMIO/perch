//! The music as the thing it once came on: a record, a cassette, a tape on reels, a CD, a
//! MiniDisc. Each fills the screen as the object itself, drawn in code. The cover goes where a
//! label would be, the colours come from the cover, the controls are that machine's own, and how
//! far the song has got shows on the medium (the tonearm, the tape on the reels, the counter),
//! never on a bar. No scrubbing: play, pause, back to the start, on to the next.
//!
//! Original drawings: no makers, no logos.

use std::cell::RefCell;
use std::f32::consts::{PI, TAU};
use std::hash::{Hash, Hasher};
use std::time::Instant;

use perch_proto::Widget;
use tiny_skia::{BlendMode, Color, FillRule, LineCap, PathBuilder, Pixmap, Stroke, Transform};

use crate::draw::*;
use crate::fx;
use crate::gfx::*;
use crate::np::{active, tx, tx_center, Track};
use crate::state::Ui;
use crate::text::{Fonts, FILE};
use crate::theme::{mix, Rgb};
use crate::{H, W};

pub const FORMATS: [&str; 5] = ["vinyl", "cassette", "reel", "cd", "minidisc"];

pub fn is(style: &str) -> bool {
    FORMATS.contains(&style)
}

const WHITE: Rgb = [255, 255, 255];
const BLACK: Rgb = [0, 0, 0];
/// Archivo Narrow Bold: the legends silk-screened on panels and moulded into keys.
const LEG: usize = FILE | 10;
/// Inter Tight: small technical print.
const TECH: usize = FILE | 13;
const TECH_B: usize = FILE | 14;

#[derive(Default)]
struct State {
    /// Everything that only changes with the song, drawn once.
    scene: Option<(u64, Pixmap)>,
    pal: Option<Pal>,
    /// The picture that turns (a record, a disc) for the cover on show, and its colour by radius.
    tex: Option<(u64, Pixmap, Vec<[u8; 3]>)>,
    map: Option<(&'static str, DiscMap)>,
    /// Slow movers (the tonearm) where they are now.
    layer: Option<(i64, Pixmap)>,
    /// A format's own extra layer: the cassette's window, the MiniDisc's top layer, a reel's sheen.
    aux: Option<Pixmap>,
    scratch: Option<Pixmap>,
    spins: [Spin; 2],
    marquee: f32,
    last: Option<Instant>,
    settling: bool,
}

thread_local! {
    static ST: RefCell<State> = RefCell::new(State::default());
}

/// Is something still coasting to a stop (so frames should keep coming though the music has)?
pub fn settling(now: Instant) -> bool {
    ST.with(|st| {
        let st = st.borrow();
        st.settling && st.last.is_some_and(|l| now.saturating_duration_since(l).as_secs_f32() < 0.3)
    })
}

/// Tap zones: that machine's keys. No seeking.
pub fn zones(w: &Widget) -> Vec<(&'static str, [f32; 4])> {
    let keys: &[(&str, [f32; 4])] = match w.style.as_str() {
        "cd" => &CD_KEYS,
        "cassette" => &CASSETTE_KEYS,
        "minidisc" => &MD_KEYS,
        "reel" => &REEL_KEYS,
        _ => &VINYL_KEYS,
    };
    keys.iter().filter(|(n, _)| matches!(*n, "prev" | "toggle" | "next" | "play" | "pause") || w.controls.iter().any(|c| c == n)).copied().collect()
}

fn held(ui: &Ui, z: [f32; 4]) -> bool {
    ui.touch.is_some_and(|(x, y)| x >= z[0] && x <= z[0] + z[2] && y >= z[1] && y <= z[1] + z[3])
}

fn seed_of(s: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for b in s.bytes() {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    h
}

pub(crate) fn draw(f: &mut Fonts, ui: &Ui, w: &Widget, d: &Track, pm: &mut Pixmap, now: Instant) {
    let cover = ui.images.get(&w.image).map(|i| &i.pm);
    ST.with(|st| {
        let st = &mut *st.borrow_mut();
        let dt = st.last.map_or(0.0, |l| now.saturating_duration_since(l).as_secs_f32()).min(0.25);
        st.last = Some(now);
        if d.playing {
            st.marquee += dt;
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (w.style.as_str(), cover.map(fx::image_id), d.title, d.artist, d.album, d.year, d.num).hash(&mut h);
        let key = h.finish();
        if st.scene.as_ref().is_none_or(|(k, _)| *k != key) {
            let pal = palette(cover);
            let Some(mut s) = Pixmap::new(W, H) else { return };
            st.aux = match w.style.as_str() {
                "cd" => {
                    cd_scene(f, &mut s, &pal);
                    None
                }
                "cassette" => cassette_scene(f, &mut s, cover, &pal, d),
                "minidisc" => md_scene(f, &mut s, cover, &pal, d),
                "reel" => reel_scene(f, &mut s, &pal, d),
                _ => {
                    vinyl_scene(f, &mut s, &pal, d);
                    None
                }
            };
            if w.style == "minidisc" {
                st.map = None;
            }
            st.scene = Some((key, s));
            st.pal = Some(pal);
            st.tex = None;
            st.layer = None;
            st.marquee = 0.0;
        }
        if let Some((_, s)) = &st.scene {
            if s.data().len() == pm.data().len() {
                pm.data_mut().copy_from_slice(s.data());
            }
        }
        let pal = st.pal.clone().unwrap_or_else(|| palette(None));
        match w.style.as_str() {
            "cd" => cd_live(f, ui, w, d, pm, st, &pal, cover, now),
            "cassette" => cassette_live(f, ui, w, d, pm, st, &pal, now),
            "minidisc" => md_live(f, ui, w, d, pm, st, &pal, now),
            "reel" => reel_live(f, ui, w, d, pm, st, cover, now),
            _ => vinyl_live(f, ui, w, d, pm, st, &pal, cover, now),
        }
    });
}

/// A legend printed on a panel, centred.
fn legend(f: &mut Fonts, pm: &mut Pixmap, s: &str, cx: f32, top: f32, px: f32, c: Rgb) {
    tx_center(f, pm, LEG, px, px * 0.1, s, cx, top, c);
}

// ================================================================= CD
//
// A clear-shelled portable seen from above: the board and the mechanism show through, the disc
// wears the cover edge to edge and smears into rings of colour as it spins up, the keys run down
// the left and a wide grey LCD along the bottom scrolls the song in blocky steps.

const CD_C: (i32, i32) = (444, 197);
const CD_SIZE: usize = 372;
const CD_R: f32 = 185.0;

const CD_KEYS: [(&str, [f32; 4]); 7] = [
    ("toggle", [8.0, 10.0, 118.0, 66.0]),
    ("prev", [8.0, 76.0, 118.0, 64.0]),
    ("next", [8.0, 140.0, 118.0, 64.0]),
    ("shuffle", [8.0, 204.0, 118.0, 64.0]),
    ("repeat", [8.0, 268.0, 118.0, 64.0]),
    ("library", [8.0, 332.0, 118.0, 64.0]),
    ("style", [8.0, 396.0, 118.0, 74.0]),
];

const LCD_BG: Rgb = [158, 165, 151];
const LCD_GHOST: Rgb = [148, 155, 141];
const LCD_ON: Rgb = [30, 36, 32];

/// Light lying across the lid: a broad soft band from the upper left and a thin bright one
/// beside it. (dx, dy) from the disc's centre.
fn cd_glare(dx: f32, dy: f32) -> f32 {
    let u = (dx * 0.5 + dy * 0.866) / CD_R;
    let v = (dx * 0.866 - dy * 0.5) / CD_R;
    let fade = (1.0 - v * v * 0.85).max(0.0);
    let broad = (-((u + 0.40) / 0.17).powi(2)).exp() * 0.15;
    let thin = (-((u + 0.69) / 0.03).powi(2)).exp() * 0.26;
    let low = (-((u - 0.64) / 0.09).powi(2)).exp() * 0.06;
    (broad + thin + low) * fade
}

fn key_colour(pal: &Pal) -> Rgb {
    let (h, s, v) = to_hsv(pal.accent);
    hsv(h, s.clamp(0.5, 0.88), v.clamp(0.72, 0.96))
}

fn cd_scene(f: &mut Fonts, s: &mut Pixmap, pal: &Pal) {
    let (cx, cy) = (CD_C.0 as f32, CD_C.1 as f32);
    // the desk it lies on, in a pale wash of the cover
    let desk = mix([228, 223, 212], tone(pal.dom, 1.45), 0.2);
    s.fill(Color::from_rgba8(desk[0], desk[1], desk[2], 255));
    if let Some(p) = rrect_path(0.0, 0.0, 800.0, 480.0, 0.0) {
        shfill(s, &p, rad(380.0, 180.0, 560.0, &[(0.0, WHITE, 0x38), (0.6, WHITE, 0x00), (1.0, BLACK, 0x38)]), BlendMode::SourceOver);
    }
    // the player: its shadow, then the clear shell
    fx::shadow(s, 8.0, 8.0, 784.0, 464.0, 30.0, 0.0, 7.0, 16.0, 0.0, [0, 0, 0, 0x70]);
    let shell = mix(desk, [246, 250, 252], 0.55);
    fill_rrect(s, 6.0, 6.0, 788.0, 468.0, 30.0, shell, 255);
    cd_pcb(f, s);
    cd_mech(s, pal);
    // looking through a few millimetres of plastic: a faint haze, and light caught in the wall
    fill_rrect(s, 6.0, 6.0, 788.0, 468.0, 30.0, [236, 244, 248], 0x12);
    stroke_rrect(s, 7.5, 7.5, 785.0, 465.0, 29.0, WHITE, 0xC8, 2.0);
    stroke_rrect(s, 12.5, 12.5, 775.0, 455.0, 25.0, BLACK, 0x34, 1.0);
    stroke_rrect(s, 14.0, 14.0, 772.0, 452.0, 24.0, WHITE, 0x60, 1.0);
    // the lid: a clear dome over the disc, hinged at the top
    ring(s, cx, cy, CD_R + 0.5, 198.0, [240, 248, 252], 0x20);
    for (r, c, a, w) in [(197.2, WHITE, 0xB8u8, 1.8), (193.6, BLACK, 0x30, 1.0), (192.2, WHITE, 0x50, 1.0)] {
        if let Some(p) = PathBuilder::from_circle(cx, cy, r) {
            stroke(s, &p, c, a, w, false);
        }
    }
    lighten(s, cx - 199.0, cy - 199.0, 398.0, 398.0, |x, y| {
        let (dx, dy) = (x - cx, y - cy);
        let r = (dx * dx + dy * dy).sqrt();
        if r > CD_R + 0.5 && r < 197.0 {
            cd_glare(dx, dy) * 1.4
        } else {
            0.0
        }
    });
    // the dome catching the light along its upper left
    for (r, a, w) in [(190.0, 0x38u8, 4.0), (190.5, 0x90, 1.2)] {
        if let Some(p) = arc_path(cx, cy, r, 198.0, 56.0) {
            stroke(s, &p, WHITE, a, w, true);
        }
    }
    for hx in [cx - 62.0, cx + 34.0] {
        fx::shadow(s, hx, 9.0, 28.0, 13.0, 4.0, 0.0, 1.0, 3.0, 0.0, [0, 0, 0, 0x50]);
        vg(s, hx, 9.0, 28.0, 13.0, 4.0, &[(0.0, [250, 252, 254], 0xE0), (1.0, [206, 214, 220], 0xD0)]);
        stroke_rrect(s, hx + 0.5, 9.5, 27.0, 12.0, 3.5, WHITE, 0xD0, 1.0);
    }
    line(s, &[(cx - 70.0, 15.5), (cx + 70.0, 15.5)], [150, 156, 162], 0xD0, 2.2);
    line(s, &[(cx - 70.0, 14.8), (cx + 70.0, 14.8)], WHITE, 0x90, 0.8);
    cd_lcd_frame(s);
    // a long soft reflection across the whole shell
    lighten(s, 6.0, 6.0, 788.0, 468.0, |x, y| {
        let u = (x * 0.42 + y) / 480.0;
        (-((u - 0.34) / 0.07).powi(2)).exp() * 0.05 + (-((u - 1.18) / 0.05).powi(2)).exp() * 0.035
    });
}

fn chip(f: &mut Fonts, s: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, pins: (usize, usize), text: &str) {
    let tin: Rgb = [208, 212, 206];
    for i in 0..pins.0 {
        let px = x + (i as f32 + 0.5) * w / pins.0 as f32 - 1.5;
        rect(s, px.round(), y - 4.0, 3.0, 5.0, tin, 255);
        rect(s, px.round(), y + h - 1.0, 3.0, 5.0, tin, 255);
    }
    for i in 0..pins.1 {
        let py = y + (i as f32 + 0.5) * h / pins.1 as f32 - 1.5;
        rect(s, x - 4.0, py.round(), 5.0, 3.0, tin, 255);
        rect(s, x + w - 1.0, py.round(), 5.0, 3.0, tin, 255);
    }
    fx::shadow(s, x, y, w, h, 2.0, 0.0, 2.0, 4.0, 0.0, [0, 0, 0, 0x80]);
    vg(s, x, y, w, h, 2.0, &[(0.0, [56, 57, 62], 255), (1.0, [30, 31, 34], 255)]);
    rect(s, x + 1.0, y + 1.0, w - 2.0, 1.0, WHITE, 0x30);
    circle(s, x + 5.0, y + h - 5.0, 1.6, [96, 98, 104], 255);
    if !text.is_empty() {
        tx_center(f, s, TECH, 7.5, 0.3, text, x + w / 2.0, y + h / 2.0 - 5.0, [156, 158, 164]);
    }
}

/// A two-terminal part on its pads.
fn smd(s: &mut Pixmap, x: f32, y: f32, vertical: bool, body: Rgb) {
    let (w, h) = if vertical { (5.0, 11.0) } else { (11.0, 5.0) };
    rect(s, x + 1.0, y + 1.0, w, h, BLACK, 0x60);
    rect(s, x, y, w, h, [210, 214, 208], 255);
    if vertical {
        rect(s, x, y + 2.5, w, h - 5.0, body, 255);
    } else {
        rect(s, x + 2.5, y, w - 5.0, h, body, 255);
    }
}

fn ecap(s: &mut Pixmap, cx: f32, cy: f32, r: f32) {
    fx::shadow(s, cx - r, cy - r, r * 2.0, r * 2.0, r, 1.0, 3.0, 5.0, 0.0, [0, 0, 0, 0x90]);
    circle(s, cx, cy, r, [22, 24, 34], 255);
    ball(s, cx, cy, r - 2.0, [246, 248, 250], [182, 186, 192], [112, 116, 122]);
    line(s, &[(cx - r * 0.5, cy), (cx + r * 0.5, cy)], [96, 100, 106], 0xC0, 1.0);
    line(s, &[(cx, cy - r * 0.5), (cx, cy + r * 0.5)], [96, 100, 106], 0xC0, 1.0);
    if let Some(p) = arc_path(cx, cy, r - 1.0, 110.0, 70.0) {
        stroke(s, &p, [200, 204, 214], 0xD0, 2.0, false);
    }
}

fn cd_pcb(f: &mut Fonts, s: &mut Pixmap) {
    let cu: Rgb = [92, 190, 128];
    let tin: Rgb = [208, 212, 206];
    let silk: Rgb = [226, 236, 226];
    // the board, a few millimetres in from the shell wall
    fx::shadow(s, 20.0, 20.0, 760.0, 440.0, 20.0, 0.0, 2.0, 5.0, 0.0, [0, 0, 0, 0x58]);
    vg(s, 20.0, 20.0, 760.0, 440.0, 20.0, &[(0.0, [34, 128, 80], 255), (1.0, [20, 98, 58], 255)]);
    // copper pours showing through the solder mask as lighter fields
    for (x, y, w, h) in [(30.0, 28.0, 84.0, 424.0), (646.0, 116.0, 124.0, 168.0), (134.0, 288.0, 150.0, 96.0), (598.0, 30.0, 172.0, 70.0), (134.0, 28.0, 140.0, 84.0)] {
        fill_rrect(s, x, y, w, h, 8.0, cu, 0x24);
    }
    let via = |s: &mut Pixmap, x: f32, y: f32| {
        circle(s, x, y, 3.2, tin, 255);
        circle(s, x, y, 1.3, [16, 40, 28], 255);
    };
    // a bus that runs along x, turns through 45 degrees and runs along y
    let bus = |s: &mut Pixmap, x0: f32, y0: f32, x1: f32, y1: f32, n: usize, p: f32| {
        let (dx, dy) = ((x1 - x0).signum(), (y1 - y0).signum());
        for k in 0..n {
            let (yk, xk) = (y0 + k as f32 * p * dy, x1 - k as f32 * p * dx);
            line(s, &[(x0, yk), (xk - 9.0 * dx, yk), (xk, yk + 9.0 * dy), (xk, y1)], cu, 255, 1.7);
        }
    };
    // from the key column up into the motor driver, and down to the crystal and the ribbon
    bus(s, 118.0, 34.0, 168.0, 52.0, 4, 5.0);
    bus(s, 118.0, 96.0, 150.0, 78.0, 3, 5.0);
    bus(s, 118.0, 300.0, 196.0, 326.0, 5, 5.0);
    bus(s, 118.0, 420.0, 170.0, 384.0, 4, 5.0);
    // under the disc towards the mechanism
    bus(s, 196.0, 62.0, 300.0, 120.0, 4, 5.0);
    bus(s, 232.0, 340.0, 300.0, 300.0, 3, 5.0);
    // the processor's fan-out
    bus(s, 676.0, 172.0, 628.0, 120.0, 6, 5.0);
    bus(s, 676.0, 214.0, 622.0, 290.0, 6, 5.0);
    bus(s, 720.0, 236.0, 760.0, 290.0, 3, 5.0);
    bus(s, 702.0, 156.0, 740.0, 66.0, 4, 5.0);
    // power from the battery
    line(s, &[(600.0, 292.0), (600.0, 330.0), (612.0, 342.0)], cu, 255, 4.0);
    line(s, &[(588.0, 292.0), (588.0, 350.0), (612.0, 362.0)], cu, 255, 4.0);
    for (x, y) in [(118.0, 34.0), (118.0, 39.0), (118.0, 44.0), (118.0, 49.0), (118.0, 300.0), (118.0, 305.0), (118.0, 310.0), (300.0, 120.0), (295.0, 120.0), (290.0, 120.0), (628.0, 120.0), (623.0, 120.0), (622.0, 290.0), (617.0, 290.0), (760.0, 290.0), (740.0, 66.0), (735.0, 66.0), (146.0, 132.0), (160.0, 132.0), (260.0, 300.0), (286.0, 352.0), (650.0, 300.0), (776.0, 240.0)] {
        via(s, x, y);
    }

    // left of the disc: memory, a second reservoir, lanes running down the board
    bus(s, 196.0, 150.0, 246.0, 284.0, 5, 5.0);
    bus(s, 134.0, 236.0, 160.0, 284.0, 3, 5.0);
    chip(f, s, 146.0, 186.0, 40.0, 24.0, (5, 0), "24C02");
    tx(f, s, TECH, 6.5, 0.2, "U4", 146.0, 216.0, silk);
    ecap(s, 170.0, 252.0, 10.0);
    smd(s, 200.0, 196.0, false, [26, 26, 28]);
    smd(s, 200.0, 208.0, false, [190, 156, 108]);
    bus(s, 600.0, 40.0, 644.0, 96.0, 4, 5.0);
    bus(s, 700.0, 84.0, 660.0, 112.0, 3, 5.0);
    // the screws that hold the board to the shell
    for (i, (x, y)) in [(138.0, 268.0), (588.0, 34.0), (772.0, 290.0), (132.0, 130.0)].iter().enumerate() {
        ring(s, *x, *y, 5.0, 10.0, tin, 255);
        screw(s, *x, *y, 5.5, 20.0 + 50.0 * i as f32, [176, 180, 186]);
    }

    // top left: the motor driver, a reservoir capacitor, test points
    chip(f, s, 150.0, 46.0, 46.0, 28.0, (7, 0), "PM2207");
    ecap(s, 238.0, 60.0, 14.0);
    for (i, x) in [140.0, 156.0, 172.0, 188.0, 204.0].iter().enumerate() {
        circle(s, *x, 104.0, 4.2, [214, 180, 86], 255);
        circle(s, *x - 1.0, 103.0, 1.6, [250, 232, 170], 0xC0);
        tx_center(f, s, TECH, 6.5, 0.2, &format!("TP{}", i + 1), *x, 111.0, silk);
    }
    smd(s, 206.0, 34.0, false, [26, 26, 28]);
    smd(s, 206.0, 46.0, false, [26, 26, 28]);
    smd(s, 262.0, 84.0, true, [190, 156, 108]);
    tx(f, s, TECH, 6.5, 0.2, "U3", 150.0, 80.0, silk);
    tx(f, s, TECH, 6.5, 0.2, "C12", 228.0, 80.0, silk);
    tx(f, s, TECH_B, 7.5, 0.6, "PERCH CDP-1  REV C", 134.0, 22.0, silk);

    // bottom left: the crystal, the servo chip, the ribbon to the mechanism
    fx::shadow(s, 142.0, 300.0, 34.0, 13.0, 6.0, 0.0, 2.0, 3.0, 0.0, [0, 0, 0, 0x80]);
    vg(s, 142.0, 300.0, 34.0, 13.0, 6.5, &[(0.0, [244, 246, 248], 255), (0.5, [186, 190, 196], 255), (1.0, [130, 134, 140], 255)]);
    tx(f, s, TECH, 6.5, 0.2, "Y1 16.9344", 138.0, 316.0, silk);
    chip(f, s, 196.0, 326.0, 44.0, 30.0, (6, 0), "SV110");
    smd(s, 250.0, 318.0, true, [26, 26, 28]);
    smd(s, 262.0, 318.0, true, [190, 156, 108]);
    smd(s, 250.0, 366.0, false, [26, 26, 28]);
    // the flat ribbon: kapton with copper lanes, into a white connector
    poly(s, &[(214.0, 372.0), (252.0, 372.0), (306.0, 338.0), (284.0, 316.0)], [220, 150, 60], 0xE6);
    for k in 0..6 {
        let t = (k as f32 + 0.5) / 6.0;
        line(s, &[(214.0 + 38.0 * t, 372.0), (284.0 + 22.0 * t, 316.0 + 22.0 * t)], [170, 104, 36], 0xD0, 1.2);
    }
    fx::shadow(s, 208.0, 368.0, 50.0, 12.0, 2.0, 0.0, 2.0, 3.0, 0.0, [0, 0, 0, 0x80]);
    vg(s, 208.0, 368.0, 50.0, 12.0, 2.0, &[(0.0, [248, 246, 240], 255), (1.0, [206, 204, 196], 255)]);
    rect(s, 208.0, 376.0, 50.0, 4.0, [60, 52, 48], 255);
    tx(f, s, TECH, 6.5, 0.2, "CN2", 262.0, 372.0, silk);

    // right: the processor and what feeds it
    chip(f, s, 678.0, 166.0, 58.0, 58.0, (10, 10), "PCH7310");
    tx_center(f, s, TECH, 6.5, 0.3, "2641 A", 707.0, 200.0, [130, 132, 138]);
    tx(f, s, TECH, 6.5, 0.2, "U1", 678.0, 152.0, silk);
    for (i, (x, y)) in [(654.0, 138.0), (746.0, 180.0), (746.0, 196.0), (690.0, 236.0), (706.0, 236.0)].iter().enumerate() {
        smd(s, *x, *y, i % 2 == 1, if i % 3 == 0 { [190, 156, 108] } else { [26, 26, 28] });
    }
    chip(f, s, 650.0, 44.0, 44.0, 26.0, (7, 0), "DA1543");
    tx(f, s, TECH, 6.5, 0.2, "U2", 650.0, 78.0, silk);
    ecap(s, 722.0, 56.0, 11.0);
    ecap(s, 752.0, 106.0, 9.0);
    // the phones socket on the right edge
    fx::shadow(s, 752.0, 132.0, 28.0, 36.0, 3.0, 0.0, 2.0, 4.0, 0.0, [0, 0, 0, 0x80]);
    vg(s, 752.0, 132.0, 28.0, 36.0, 3.0, &[(0.0, [52, 52, 56], 255), (1.0, [26, 26, 28], 255)]);
    hg(s, 774.0, 140.0, 10.0, 20.0, 2.0, &[(0.0, [150, 154, 160], 255), (0.5, [240, 242, 244], 255), (1.0, [120, 124, 130], 255)]);
    tx(f, s, TECH, 6.5, 0.2, "PHONES", 744.0, 121.0, silk);

    // bottom right: the cell, its leads soldered down
    let (bx, by, bw, bh) = (618.0, 300.0, 150.0, 78.0);
    fx::shadow(s, bx, by, bw, bh, 6.0, 0.0, 4.0, 9.0, 0.0, [0, 0, 0, 0x90]);
    vg(s, bx, by, bw, bh, 6.0, &[(0.0, [224, 226, 230], 255), (0.45, [184, 188, 194], 255), (1.0, [148, 152, 158], 255)]);
    modulate(s, bx, by, bw, bh, |x, y| (fbm(x as f32 * 0.05, y as f32 * 0.09, 3, 31) - 0.5) * 0.22);
    hg(s, bx, by, 14.0, bh, 4.0, &[(0.0, [150, 154, 160], 255), (1.0, [196, 200, 206], 255)]);
    for k in 0..12 {
        rect(s, bx + 2.0, by + 5.0 + k as f32 * 6.0, 10.0, 1.0, [120, 124, 130], 0xB0);
    }
    fill_rrect(s, bx + 96.0, by, 30.0, bh, 0.0, [226, 176, 36], 0xD8);
    rect(s, bx + 96.0, by, 1.0, bh, [250, 226, 140], 0x90);
    tx(f, s, TECH_B, 8.0, 0.3, "Li-ion 3.7V", bx + 22.0, by + 14.0, [70, 74, 80]);
    tx(f, s, TECH, 7.0, 0.3, "1000mAh  3.7Wh", bx + 22.0, by + 27.0, [86, 90, 96]);
    tx(f, s, TECH_B, 10.0, 0.0, "+", bx + 22.0, by + 52.0, [150, 40, 36]);
    tx(f, s, TECH_B, 10.0, 0.0, "\u{2013}", bx + 22.0, by + 62.0, [40, 40, 44]);
    for (y0, y1, c) in [(by + 30.0, 292.0f32, [196, 38, 34]), (by + 50.0, 292.0, [26, 26, 28])] {
        let x1 = if c[0] > 100 { 600.0 } else { 588.0 };
        let mut pb = PathBuilder::new();
        pb.move_to(bx + 2.0, y0);
        pb.cubic_to(bx - 14.0, y0, x1, y0 + 6.0, x1, y1);
        if let Some(p) = pb.finish() {
            let st = Stroke { width: 3.4, line_cap: LineCap::Round, ..Stroke::default() };
            s.stroke_path(&p, &paint(BLACK, 0x50), &st, Transform::from_translate(1.0, 2.0), None);
            s.stroke_path(&p, &paint(c, 255), &st, Transform::identity(), None);
            let hl = Stroke { width: 1.0, line_cap: LineCap::Round, ..Stroke::default() };
            s.stroke_path(&p, &paint(WHITE, 0x50), &hl, Transform::from_translate(-0.6, -0.8), None);
        }
        fill_rrect(s, x1 - 4.0, y1 - 5.0, 8.0, 8.0, 2.0, tin, 255);
    }
    tx(f, s, TECH, 6.5, 0.2, "BATT", 580.0, 278.0, silk);

    // each key's dome switch pads and the lane that joins them
    line(s, &[(30.0, 44.0), (30.0, 436.0)], cu, 255, 2.0);
    for (_, z) in CD_KEYS {
        let yc = z[1] + z[3] / 2.0;
        line(s, &[(30.0, yc), (44.0, yc)], cu, 255, 2.0);
        line(s, &[(104.0, yc + 6.0), (118.0, yc + 6.0)], cu, 255, 1.7);
    }
    grain(s, 20.0, 20.0, 760.0, 440.0, 0.035, 17);
}

/// The traverse under the disc, moulded in the cover's colour: the carrier round the spindle and
/// the arm that holds the sled's gears, which sticks out past the disc at the lower left.
fn cd_mech(s: &mut Pixmap, pal: &Pal) {
    let (cx, cy) = (CD_C.0 as f32, CD_C.1 as f32);
    let body = key_colour(pal);
    let rot = Transform::from_rotate_at(135.0, cx, cy);
    if let Some(arm) = rrect_path(cx - 40.0, cy - 37.0, 262.0, 74.0, 18.0).and_then(|p| p.transform(rot)) {
        s.fill_path(&arm, &paint(BLACK, 0x70), FillRule::Winding, Transform::from_translate(2.0, 5.0), None);
        fill(s, &arm, body, 255);
        shfill(s, &arm, lin(cx - 150.0, cy + 60.0, cx - 60.0, cy + 150.0, &[(0.0, WHITE, 0x38), (1.0, BLACK, 0x38)]), BlendMode::SourceOver);
        stroke(s, &arm, tone(body, 0.6), 0xC0, 1.2, false);
    }
    circle(s, cx + 2.0, cy + 4.0, 76.0, BLACK, 0x60);
    ball(s, cx, cy, 74.0, tone(body, 1.25), body, tone(body, 0.7));
    ring(s, cx, cy, 58.0, 61.0, tone(body, 0.62), 0xB0);
    // the sled's rails and gears, out where the disc doesn't cover them
    let along = |dist: f32, off: f32| (cx - 0.7071 * dist - 0.7071 * off, cy + 0.7071 * dist - 0.7071 * off);
    for off in [-24.0, 24.0] {
        let (a, b) = (along(70.0, off), along(214.0, off));
        line(s, &[a, b], [120, 124, 130], 255, 4.0);
        line(s, &[(a.0 - 0.8, a.1 - 0.8), (b.0 - 0.8, b.1 - 0.8)], [246, 248, 250], 255, 1.3);
    }
    let (gx, gy) = along(203.0, 0.0);
    circle(s, gx + 1.0, gy + 2.0, 16.0, BLACK, 0x60);
    ball(s, gx, gy, 15.0, [255, 255, 252], [232, 230, 222], [178, 176, 168]);
    for k in 0..16 {
        let t = k as f32 * TAU / 16.0;
        line(s, &[(gx + 12.0 * t.cos(), gy + 12.0 * t.sin()), (gx + 16.5 * t.cos(), gy + 16.5 * t.sin())], [214, 212, 204], 255, 2.6);
    }
    screw(s, gx, gy, 4.0, 20.0, [170, 174, 180]);
    let (hx, hy) = along(203.0, 21.0);
    ball(s, hx, hy, 8.0, [255, 255, 252], [230, 228, 220], [176, 174, 166]);
    circle(s, hx, hy, 2.2, [90, 92, 96], 255);
    // the spindle's clamp, seen through the hole in the disc
    circle(s, cx, cy, 23.5, [12, 12, 14], 255);
    ball(s, cx, cy, 20.0, [84, 86, 92], [38, 39, 43], [14, 14, 16]);
    for k in 0..3 {
        let t = k as f32 * TAU / 3.0 + 0.4;
        ball(s, cx + 13.0 * t.cos(), cy + 13.0 * t.sin(), 3.2, WHITE, [190, 194, 200], [90, 94, 100]);
    }
    ball(s, cx, cy, 5.0, WHITE, [200, 204, 210], [96, 100, 106]);
}

fn cd_lcd_frame(s: &mut Pixmap) {
    let (x, y, w, h) = (138.0, 392.0, 646.0, 76.0);
    fx::shadow(s, x, y, w, h, 4.0, 0.0, 3.0, 8.0, 0.0, [0, 0, 0, 0x90]);
    // the module's own strip of board, then the pressed-metal bezel folded over the glass
    fill_rrect(s, x, y, w, h, 3.0, [14, 64, 42], 255);
    vg(s, x + 3.0, y + 3.0, w - 6.0, h - 6.0, 3.0, &[(0.0, [72, 74, 78], 255), (0.5, [46, 48, 52], 255), (1.0, [30, 32, 35], 255)]);
    brushed(s, x + 3.0, y + 3.0, w - 6.0, h - 6.0, 0.12, 5, false);
    rect(s, x + 4.0, y + 3.0, w - 8.0, 1.0, WHITE, 0x38);
    for i in 0..9 {
        let tx_ = x + 30.0 + i as f32 * 73.0;
        rect(s, tx_, y, 12.0, 3.0, [160, 164, 170], 255);
        rect(s, tx_, y + h - 3.0, 12.0, 3.0, [120, 124, 130], 255);
    }
    let (gx, gy, gw, gh) = (150.0, 400.0, 622.0, 60.0);
    fill_rrect(s, gx - 2.0, gy - 2.0, gw + 4.0, gh + 4.0, 3.0, [10, 10, 12], 255);
    vg(s, gx, gy, gw, gh, 2.0, &[(0.0, tone(LCD_BG, 0.96), 255), (1.0, tone(LCD_BG, 1.03), 255)]);
    fx::inner(s, gx, gy, gw, gh, 2.0, 0.0, 2.0, 5.0, [0, 0, 0, 0x70]);
}

fn cd_tex(cover: Option<&Pixmap>) -> Option<(Pixmap, Vec<[u8; 3]>)> {
    let size = CD_SIZE as u32;
    let half = size as f32 / 2.0;
    let mut t = Pixmap::new(size, size)?;
    t.fill(Color::from_rgba8(206, 210, 214, 255));
    match cover {
        Some(c) => image_rrect(&mut t, c, 0.0, 0.0, size as f32, size as f32, 0.0, 1.0),
        None => rg(&mut t, half, half, half, &[(0.0, [236, 238, 240], 255), (1.0, [176, 180, 188], 255)]),
    }
    // the middle of the disc: clear plastic, then the band of bare mirror with light split into colours
    shade_px(&mut t, half - 60.0, half - 60.0, 120.0, 120.0, |x, y| {
        let (dx, dy) = (x - half, y - half);
        let r = (dx * dx + dy * dy).sqrt();
        if r < 46.0 {
            Some(([226, 232, 236], 1.0))
        } else if r < 57.0 {
            let th = dy.atan2(dx);
            let c = mix([214, 218, 224], hsv(th.to_degrees() * 2.0 + r * 9.0, 0.5, 1.0), 0.4);
            Some((c, 1.0))
        } else if r < 58.2 {
            Some(([40, 40, 44], 0.5))
        } else {
            None
        }
    });
    // what it smears into at speed: the average colour at each radius
    let mut acc = vec![[0u32; 4]; 256];
    let d = t.data();
    for j in 0..size as usize {
        for i in 0..size as usize {
            let (dx, dy) = (i as f32 + 0.5 - half, j as f32 + 0.5 - half);
            let r = ((dx * dx + dy * dy).sqrt() as usize).min(255);
            let k = (j * size as usize + i) * 4;
            acc[r][0] += d[k] as u32;
            acc[r][1] += d[k + 1] as u32;
            acc[r][2] += d[k + 2] as u32;
            acc[r][3] += 1;
        }
    }
    let lut = acc.iter().map(|a| if a[3] == 0 { [200, 200, 200] } else { [(a[0] / a[3]) as u8, (a[1] / a[3]) as u8, (a[2] / a[3]) as u8] }).collect();
    Some((t, lut))
}

fn cd_map() -> DiscMap {
    DiscMap::new(CD_SIZE, |r, th, dx, dy| {
        if r < 22.5 || r > CD_R + 0.5 {
            return (0.0, 1.0, 0.0);
        }
        let glare = cd_glare(dx, dy);
        let lit = 0.5 + 0.5 * (th + 2.3).cos();
        if r < 46.0 {
            // the clear hub: mostly see-through, the stacking ring catching the light
            let ringl = (-((r - 34.5) / 1.3).powi(2)).exp();
            let inner = (r - 22.5).min(1.0);
            return ((0.26 + 0.4 * ringl) * inner, 1.0, glare + ringl * 0.3 * lit + 0.03);
        }
        if r < 57.0 {
            // bare mirror: two streaks of light that stay put while the disc turns
            let a = (th * 2.0 - 1.1).cos().max(0.0).powi(8);
            return (1.0, 0.84, glare + a * 0.5);
        }
        let edge = (CD_R + 0.5 - r).clamp(0.0, 1.0);
        let rim = if r > CD_R - 2.5 { 0.22 * lit } else { 0.0 };
        // a glossy print: two faint fans of light, as on any disc
        let fan = (th * 2.0 - 1.1).cos().max(0.0).powi(12) * 0.09;
        (edge, 1.0 - 0.07 * (r / CD_R).powi(8), glare + rim + fan)
    })
}

#[allow(clippy::too_many_arguments)]
fn cd_live(f: &mut Fonts, ui: &Ui, w: &Widget, d: &Track, pm: &mut Pixmap, st: &mut State, pal: &Pal, cover: Option<&Pixmap>, now: Instant) {
    let id = cover.map(fx::image_id).unwrap_or(0) ^ 0xCD;
    if st.tex.as_ref().is_none_or(|(k, ..)| *k != id) {
        st.tex = cd_tex(cover).map(|(t, lut)| (id, t, lut));
    }
    if st.map.as_ref().is_none_or(|(n, _)| *n != "cd") {
        st.map = Some(("cd", cd_map()));
    }
    // it spins up over a second or so, the picture smearing into rings; stopped, the cover is back
    const FULL: f32 = 21.0;
    st.spins[0].step(now, if d.playing { FULL } else { 0.0 }, if d.playing { 17.0 } else { 24.0 });
    let (angle, omega) = (st.spins[0].angle, st.spins[0].omega);
    st.settling = !d.playing && omega > 0.0;
    let blur = smooth(2.5, 11.0, omega);
    if let (Some((_, tex, lut)), Some((_, map))) = (&st.tex, &st.map) {
        spin(pm, tex, map, CD_C.0, CD_C.1, angle, Some((lut, blur)));
    }
    // the keys
    let accent = key_colour(pal);
    for (name, z) in CD_KEYS {
        let main = matches!(name, "toggle" | "prev" | "next");
        let down = held(ui, z);
        let (kw, kh) = if main { (88.0, 48.0) } else { (88.0, 40.0) };
        let x = z[0] + (z[2] - kw) / 2.0 + 2.0;
        let y = z[1] + (z[3] - kh) / 2.0 + if down { 2.0 } else { 0.0 };
        let base: Rgb = if main { accent } else { [232, 234, 228] };
        if down {
            fx::shadow(pm, x, y, kw, kh, 11.0, 0.0, 1.0, 3.0, 0.0, [0, 0, 0, 0x80]);
        } else {
            fx::shadow(pm, x, y, kw, kh, 11.0, 0.0, 4.0, 9.0, 0.0, [0, 0, 0, 0x80]);
        }
        vg(pm, x, y, kw, kh, 11.0, &[(0.0, tone(base, if down { 0.96 } else { 1.16 }), 255), (0.5, tone(base, if down { 0.9 } else { 1.0 }), 255), (1.0, tone(base, 0.78), 255)]);
        stroke_rrect(pm, x + 0.5, y + 0.5, kw - 1.0, kh - 1.0, 10.5, tone(base, 0.5), 0xA0, 1.0);
        fill_rrect(pm, x + 8.0, y + 2.0, kw - 16.0, 1.5, 1.0, WHITE, if down { 0x30 } else { 0x80 });
        let (kx, ky) = (x + kw / 2.0, y + kh / 2.0);
        let ink = tone(base, 0.34);
        let lip = tone(base, 1.3);
        match name {
            "toggle" | "prev" | "next" => {
                glyph(pm, name, kx, ky + 1.0, 15.0, lip, 0xB0);
                glyph(pm, name, kx, ky, 15.0, ink, 255);
            }
            _ => {
                let label = match name {
                    "shuffle" => "SHUFFLE",
                    "repeat" => "REPEAT",
                    "library" => "LIBRARY",
                    _ => "MODE",
                };
                legend(f, pm, label, kx, ky - 6.0 + 1.0, 12.5, lip);
                legend(f, pm, label, kx, ky - 6.0, 12.5, ink);
            }
        }
        // a lamp on the board beside the keys that latch
        if matches!(name, "shuffle" | "repeat") {
            let c: Rgb = if name == "repeat" && w.repeat == "one" { [255, 176, 40] } else { [80, 240, 120] };
            led(pm, 121.0, z[1] + z[3] / 2.0 - 10.0, 3.0, c, active(w, name));
        }
    }
    cd_lcd(f, pm, w, d, st.marquee);
}

fn cd_lcd(f: &mut Fonts, pm: &mut Pixmap, w: &Widget, d: &Track, t: f32) {
    let (on, ghost) = (LCD_ON, LCD_GHOST);
    let y1 = 405.0;
    // playing or paused
    if d.playing {
        poly(pm, &[(162.0, y1 + 2.0), (176.0, y1 + 9.0), (162.0, y1 + 16.0)], on, 255);
    } else {
        rect(pm, 162.0, y1 + 2.0, 5.0, 14.0, on, 255);
        rect(pm, 171.0, y1 + 2.0, 5.0, 14.0, on, 255);
    }
    // which track
    tx(f, pm, TECH_B, 8.0, 0.8, "TRACK", 190.0, y1 + 5.0, on);
    let n = d.num.map(|n| n.0);
    seg7(pm, 226.0, y1, 10.0, 18.0, 2.0, n.map(|n| (n / 10 % 10) as u8), on, ghost);
    seg7(pm, 240.0, y1, 10.0, 18.0, 2.0, n.map(|n| (n % 10) as u8), on, ghost);
    // what's latched
    for (label, x, lit) in [("SHUF", 290.0, matches!(w.shuffle.as_str(), "on" | "smart")), ("RPT", 334.0, matches!(w.repeat.as_str(), "one" | "all")), ("1", 362.0, w.repeat == "one"), ("ALL", 374.0, w.repeat == "all")] {
        tx(f, pm, TECH_B, 10.0, 0.8, label, x, y1 + 4.0, if lit { on } else { ghost });
    }
    // how far in: minutes and seconds, as these players showed it
    let secs = d.pos.max(0.0) as u32;
    let (m, sec) = (secs / 60, secs % 60);
    let digits = [(m / 10 % 10 != 0).then_some((m / 10 % 10) as u8), Some((m % 10) as u8), Some((sec / 10) as u8), Some((sec % 10) as u8)];
    for (i, dg) in digits.iter().enumerate() {
        let x = 676.0 + i as f32 * 15.0 + if i >= 2 { 8.0 } else { 0.0 };
        seg7(pm, x, y1, 11.0, 18.0, 2.0, *dg, on, ghost);
    }
    rect(pm, 707.0, y1 + 5.0, 2.0, 2.0, on, 255);
    rect(pm, 707.0, y1 + 11.0, 2.0, 2.0, on, 255);
    // the cell
    stroke_rrect(pm, 748.5, y1 + 3.5, 15.0, 10.0, 1.0, on, 255, 1.0);
    rect(pm, 764.0, y1 + 6.0, 2.0, 5.0, on, 255);
    for k in 0..3 {
        rect(pm, 750.0 + k as f32 * 4.0, y1 + 5.0, 3.0, 7.0, on, 255);
    }
    // the song, stepping across a character at a time
    let mut parts = vec![d.title.to_string()];
    if !d.artist.is_empty() {
        parts.push(d.artist.to_string());
    }
    if !d.album.is_empty() {
        parts.push(if d.year.is_empty() { d.album.to_string() } else { format!("{} ({})", d.album, d.year) });
    }
    let text = ascii(&parts.join(" - "));
    const CELLS: usize = 25;
    let shown: Vec<u8> = if text.len() <= CELLS {
        text
    } else {
        let mut lp = text;
        lp.extend_from_slice(b"     ");
        let step = (t / 0.3) as usize % (lp.len() + 6);
        let k = step.saturating_sub(6);
        (0..CELLS).map(|i| lp[(k + i) % lp.len()]).collect()
    };
    lcd_row(pm, 161, 430, &shown, CELLS, 4, 3, on, ghost);
}

// ================================================================= Vinyl
//
// A turntable from above. The record is pressed in the cover's colours (marbled, splattered or
// ringed, a different pressing for every song), with the cover as its label. It turns at 33 and
// the tonearm rides in across it as the song plays.

const VC: (i32, i32) = (236, 240);
const V_SIZE: usize = 416;
const V_R: f32 = 206.0;
const V_LABEL: f32 = 68.0;
const V_PIVOT: (f32, f32) = (498.0, 110.0);
/// Where the tonearm's layer sits on the screen.
const V_ORG: (i32, i32) = (228, 0);
/// The arm's direction (degrees, screen): at rest, on the first groove, on the last.
const V_REST: f32 = 90.0;
const V_OUT: f32 = 115.3;
const V_IN: f32 = 139.0;

const VINYL_KEYS: [(&str, [f32; 4]); 7] = [
    ("shuffle", [524.0, 296.0, 66.0, 72.0]),
    ("repeat", [590.0, 296.0, 66.0, 72.0]),
    ("library", [656.0, 296.0, 66.0, 72.0]),
    ("style", [722.0, 296.0, 70.0, 72.0]),
    ("prev", [524.0, 372.0, 84.0, 104.0]),
    ("toggle", [608.0, 372.0, 96.0, 104.0]),
    ("next", [704.0, 372.0, 88.0, 104.0]),
];

/// The colour of label-maker tape nearest a cover colour.
fn tape_for(c: Rgb) -> Rgb {
    let (h, s, v) = to_hsv(c);
    if s < 0.25 || v < 0.2 {
        [26, 26, 28]
    } else if !(25.0..330.0).contains(&h) {
        [176, 32, 30]
    } else if h < 70.0 {
        [200, 124, 16]
    } else if h < 170.0 {
        [20, 108, 62]
    } else if h < 280.0 {
        [24, 66, 150]
    } else {
        [120, 36, 110]
    }
}

fn metal_button(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, down: bool) {
    circle(pm, cx, cy + 1.0, r + 4.5, BLACK, 0xC0);
    ring(pm, cx, cy, r + 1.0, r + 3.2, [78, 80, 84], 255);
    ring(pm, cx, cy, r + 2.4, r + 3.2, [120, 122, 128], 0x90);
    let rr = if down { r - 1.0 } else { r };
    if down {
        ball(pm, cx, cy + 0.6, rr, [206, 208, 212], [152, 155, 160], [92, 94, 100]);
    } else {
        ball(pm, cx, cy, rr, [252, 252, 254], [194, 197, 202], [114, 117, 123]);
    }
    // turned on a lathe: faint rings
    for k in 1..5 {
        if let Some(p) = PathBuilder::from_circle(cx, cy, rr * k as f32 / 5.0) {
            stroke(pm, &p, BLACK, 0x10, 1.0, false);
        }
    }
}

fn vinyl_scene(f: &mut Fonts, s: &mut Pixmap, pal: &Pal, d: &Track) {
    let (cx, cy) = (VC.0 as f32, VC.1 as f32);
    // the plinth: satin black, light falling from the upper left
    vg(s, 0.0, 0.0, 800.0, 480.0, 0.0, &[(0.0, [46, 47, 50], 255), (1.0, [27, 28, 30], 255)]);
    if let Some(p) = rrect_path(0.0, 0.0, 800.0, 480.0, 0.0) {
        shfill(s, &p, rad(120.0, -80.0, 780.0, &[(0.0, WHITE, 0x20), (1.0, WHITE, 0x00)]), BlendMode::SourceOver);
    }
    grain(s, 0.0, 0.0, 800.0, 480.0, 0.06, 3);
    // the platter in its well: a machined rim with strobe dots, and the mat
    circle(s, cx + 2.0, cy + 5.0, 233.0, BLACK, 0x90);
    circle(s, cx, cy, 229.5, [6, 6, 7], 255);
    shade_px(s, cx - 229.0, cy - 229.0, 458.0, 458.0, |x, y| {
        let (dx, dy) = (x - cx, y - cy);
        let r = (dx * dx + dy * dy).sqrt();
        if !(208.0..=228.0).contains(&r) {
            return None;
        }
        let th = dy.atan2(dx);
        let mut v = 0.40 + 0.42 * (th - 0.95).cos().abs().powi(3) + 0.10 * (th * 2.0 + 0.6).cos().max(0.0);
        v += (hash((r * 2.0) as i32, 0, 7) - 0.5) * 0.10;
        if (214.5..221.5).contains(&r) {
            let k = (th.rem_euclid(TAU) * 150.0 / TAU).fract();
            if k < 0.5 {
                v *= 0.42;
            }
        }
        if r > 226.0 {
            v += 0.25;
        }
        if r < 210.0 {
            v *= 0.5;
        }
        let g = (v.clamp(0.0, 1.0) * 255.0) as u8;
        let cov = ((228.0 - r).clamp(0.0, 1.0)) * ((r - 208.0).clamp(0.0, 1.0));
        Some(([g, g, (g as f32 * 1.02).min(255.0) as u8], cov))
    });
    circle(s, cx, cy, 208.5, [17, 17, 18], 255);
    // the record's shadow on the mat
    circle(s, cx + 1.5, cy + 3.5, V_R + 2.0, BLACK, 0xA0);

    // the arm's board, its rest and the cueing lever
    let (px, py) = V_PIVOT;
    circle(s, px + 2.0, py + 4.0, 44.0, BLACK, 0x70);
    rg(s, px, py, 42.0, &[(0.0, [80, 82, 86], 255), (0.8, [52, 54, 58], 255), (1.0, [34, 35, 38], 255)]);
    ring(s, px, py, 40.0, 42.0, [130, 133, 138], 0xC0);
    for k in 0..3 {
        let t = k as f32 * TAU / 3.0 + 0.5;
        screw(s, px + 33.0 * t.cos(), py + 33.0 * t.sin(), 3.0, 30.0 * k as f32, [150, 154, 160]);
    }
    let (rx, ry) = (px, py + 196.0);
    circle(s, rx + 1.5, ry + 3.0, 13.0, BLACK, 0x80);
    ball(s, rx, ry, 11.0, [90, 92, 96], [44, 45, 48], [20, 20, 22]);
    for dx in [-6.0, 6.0] {
        vg(s, rx + dx - 2.0, ry - 9.0, 4.0, 13.0, 2.0, &[(0.0, [236, 238, 240], 255), (1.0, [130, 134, 140], 255)]);
    }
    fx::shadow(s, 548.0, 150.0, 20.0, 44.0, 5.0, 0.0, 3.0, 6.0, 0.0, [0, 0, 0, 0x90]);
    vg(s, 548.0, 150.0, 20.0, 44.0, 5.0, &[(0.0, [64, 66, 70], 255), (1.0, [34, 35, 38], 255)]);
    line(s, &[(560.0, 186.0), (584.0, 160.0)], BLACK, 0x70, 6.0);
    line(s, &[(558.0, 182.0), (582.0, 156.0)], [176, 180, 186], 255, 4.5);
    line(s, &[(557.2, 181.0), (581.2, 155.0)], WHITE, 0xC0, 1.2);
    ball(s, 584.0, 154.0, 7.0, [96, 98, 102], [36, 37, 40], [12, 12, 14]);
    let silk: Rgb = [176, 178, 184];
    legend(f, s, "CUE", 558.0, 200.0, 9.0, silk);

    // what's on: two strips from the label maker, stuck on a little askew
    if let Some(t) = dymo(f, d.title, 28.0, [24, 24, 26], 218.0) {
        stick(s, &t, 536.0 + t.width() as f32 / 2.0, 232.0, -1.1);
    }
    if !d.artist.is_empty() {
        if let Some(t) = dymo(f, d.artist, 23.0, tape_for(pal.accent), 210.0) {
            stick(s, &t, 540.0 + t.width() as f32 / 2.0, 266.0, 0.7);
        }
    }

    // legends for the keys
    for (name, z) in VINYL_KEYS {
        let kx = z[0] + z[2] / 2.0;
        match name {
            "shuffle" | "repeat" | "library" | "style" => {
                let label = match name {
                    "shuffle" => "SHUFFLE",
                    "repeat" => "REPEAT",
                    "library" => "CRATE",
                    _ => "FORMAT",
                };
                legend(f, s, label, kx, z[1] + 54.0, 9.0, silk);
            }
            "toggle" => legend(f, s, "START \u{00B7} STOP", kx, z[1] + 88.0, 9.5, silk),
            "prev" => legend(f, s, "BACK", kx, z[1] + 80.0, 9.0, silk),
            _ => legend(f, s, "NEXT", kx, z[1] + 80.0, 9.0, silk),
        }
    }
    line(s, &[(528.0, 290.0), (788.0, 290.0)], [70, 72, 76], 0xC0, 1.0);
    tx(f, s, LEG, 14.0, 3.4, "PERCH", 612.0, 152.0, [120, 122, 128]);
    tx(f, s, LEG, 8.5, 1.4, "TT-33  DIRECT DRIVE", 612.0, 172.0, [120, 122, 128]);
}

/// The pressing: the cover's colours run together a different way for every song, and the cover
/// itself as the label.
fn vinyl_tex(cover: Option<&Pixmap>, pal: &Pal, seed: u32) -> Option<Pixmap> {
    let size = V_SIZE as u32;
    let half = size as f32 / 2.0;
    let hs = size / 2;
    let mut small = Pixmap::new(hs, hs)?;
    let vivid = |c: Rgb| {
        let (h, s, v) = to_hsv(c);
        hsv(h, (s * 1.25 + 0.1).min(1.0), (v * 1.12).clamp(0.4, 1.0))
    };
    // three colours that differ, liveliest first
    let far = |a: Rgb, b: Rgb| (a[0] as i32 - b[0] as i32).abs() + (a[1] as i32 - b[1] as i32).abs() + (a[2] as i32 - b[2] as i32).abs() > 90;
    let mut cols: Vec<Rgb> = vec![vivid(pal.accent)];
    for c in pal.cols.iter().copied().chain([pal.light, pal.dark]) {
        let c = vivid(c);
        if cols.len() < 3 && cols.iter().all(|k| far(*k, c)) {
            cols.push(c);
        }
    }
    while cols.len() < 3 {
        let (h, s, v) = to_hsv(cols[cols.len() - 1]);
        cols.push(hsv(h + 28.0, (s * 0.7).max(0.2), (v * 1.25).min(1.0)));
    }
    let (c0, c1, c2) = (cols[0], cols[1], cols[2]);
    let ramp = |v: f32| if v < 0.5 { mix(c0, c1, smooth(0.18, 0.5, v)) } else { mix(c1, c2, smooth(0.5, 0.82, v)) };
    let style = seed % 4;
    let data = small.data_mut();
    for j in 0..hs as usize {
        for i in 0..hs as usize {
            let (x, y) = ((i as f32 + 0.5) / hs as f32 * 2.0 - 1.0, (j as f32 + 0.5) / hs as f32 * 2.0 - 1.0);
            let r = (x * x + y * y).sqrt();
            let th = y.atan2(x);
            // a point that moves slowly along a radius and quickly round it: streaks run outwards
            let (qx, qy) = (th.cos() * (0.7 + r * 0.5), th.sin() * (0.7 + r * 0.5));
            let c = match style {
                0 => {
                    // marbled: two colours folded together by a swirl
                    let a = th + r * 2.4;
                    let (sx, sy) = (r * a.cos(), r * a.sin());
                    let q = fbm(sx * 2.3 + 7.1, sy * 2.3 + 1.3, 4, seed);
                    ramp(smooth(0.25, 0.75, fbm(sx * 1.7 + q * 3.4, sy * 1.7 - q * 2.8, 4, seed ^ 9)))
                }
                1 => {
                    // splatter: a pale base flecked with drops flung outwards
                    let base = mix(c2, WHITE, 0.35);
                    let n1 = vnoise(qx * 13.0, qy * 13.0, seed);
                    let n2 = vnoise(qx * 21.0 + 40.0, qy * 21.0, seed ^ 5);
                    let mut c = base;
                    c = mix(c, c0, smooth(0.63, 0.69, n1));
                    mix(c, c1, smooth(0.70, 0.75, n2))
                }
                2 => {
                    // colour in colour: a core of one, a body of another, cloudy where they meet
                    let t = r + (fbm(qx * 4.0, qy * 4.0, 3, seed) - 0.5) * 0.5;
                    let mut c = mix(c1, c0, smooth(0.30, 0.52, t));
                    c = mix(c, c2, smooth(0.74, 0.92, t) * 0.85);
                    c
                }
                _ => {
                    // sunburst: rays of each colour from the label out
                    ramp(smooth(0.3, 0.7, fbm(qx * 6.0, qy * 6.0, 3, seed)))
                }
            };
            // the depth of translucent vinyl: clouds of darker and lighter
            let k = 0.86 + 0.28 * fbm(x * 3.0 + 3.0, y * 3.0, 3, seed ^ 77);
            let o = (j * hs as usize + i) * 4;
            for n in 0..3 {
                data[o + n] = (c[n] as f32 * k).min(255.0) as u8;
            }
            data[o + 3] = 255;
        }
    }
    let mut t = Pixmap::new(size, size)?;
    let q = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..tiny_skia::PixmapPaint::default() };
    t.draw_pixmap(0, 0, small.as_ref(), &q, Transform::from_scale(2.0, 2.0), None);
    // the label: the cover, on paper
    match cover {
        Some(c) => fx::art(&mut t, c, half - V_LABEL, half - V_LABEL, V_LABEL * 2.0, V_LABEL * 2.0, V_LABEL),
        None => circle(&mut t, half, half, V_LABEL, [232, 226, 212], 255),
    }
    ring(&mut t, half, half, V_LABEL - 1.0, V_LABEL + 0.8, BLACK, 0x70);
    if let Some(p) = PathBuilder::from_circle(half, half, 31.0) {
        stroke(&mut t, &p, BLACK, 0x30, 1.0, false);
    }
    if let Some(p) = PathBuilder::from_circle(half, half, 32.0) {
        stroke(&mut t, &p, WHITE, 0x28, 1.0, false);
    }
    circle(&mut t, half, half, 5.0, [8, 8, 8], 255);
    Some(t)
}

fn vinyl_map() -> DiscMap {
    DiscMap::new(V_SIZE, |r, th, _, _| {
        if r > V_R + 0.5 {
            return (0.0, 1.0, 0.0);
        }
        let edge = (V_R + 0.5 - r).clamp(0.0, 1.0);
        // a bright wedge towards the lamp (upper left), a fainter one opposite, as grooves do
        let lobe = |centre: f32, width: f32| {
            let mut dth = (th - centre).rem_euclid(TAU);
            if dth > PI {
                dth -= TAU;
            }
            (-(dth / width).powi(2)).exp()
        };
        let main = lobe(-2.25, 0.17) + 0.5 * lobe(-2.25 + PI, 0.15);
        let wide = 0.32 * lobe(-2.25, 0.6) + 0.2 * lobe(-2.25 + PI, 0.5) + 0.3 * lobe(0.45, 0.10);
        if r < V_LABEL {
            return (1.0, if r > V_LABEL - 1.5 { 0.85 } else { 1.0 }, 0.03 * main);
        }
        let g = hash((r * 1.7) as i32, 0, 11);
        let g2 = hash((r * 0.9) as i32, 1, 23);
        if r < 80.0 {
            // the run-out: smooth and glossy
            return (1.0, 0.84 + 0.05 * g2, 0.30 * main + 0.10 * wide);
        }
        if r > 199.5 {
            // the lead-in and the bead at the rim
            let bead = if r > 203.5 { 0.22 * (0.35 + 0.65 * lobe(-2.25, 1.3)) } else { 0.0 };
            return (edge, 0.82, 0.2 * main + bead);
        }
        // the gaps between songs: smooth rings
        if [103.0f32, 127.5, 152.0, 176.5].iter().any(|q| (r - q).abs() < 1.3) {
            return (1.0, 0.96, 0.36 * main + 0.14 * wide);
        }
        (1.0, 0.72 + 0.2 * g, (0.62 * main + 0.18 * wide) * (0.4 + 0.8 * g2))
    })
}

/// The tonearm at `deg`, onto its own layer (pivot at V_PIVOT - V_ORG): counterweight, gimbal,
/// tube, headshell and a cartridge in the cover's colour, with the shadow they throw.
fn vinyl_arm(l: &mut Pixmap, pal: &Pal, deg: f32) {
    l.fill(Color::TRANSPARENT);
    let t = Transform::from_rotate(deg).post_translate(V_PIVOT.0 - V_ORG.0 as f32, V_PIVOT.1 - V_ORG.1 as f32);
    // the joint where the headshell meets the tube: the shell is angled in towards the grooves
    let (jx, jy) = (257.8f32, -26.2f32);
    let tj = Transform::from_rotate(25.0).post_translate(jx, jy).post_concat(t);
    let cap = |w: f32| Stroke { width: w, line_cap: LineCap::Round, ..Stroke::default() };
    let tube = polyline(&[(16.0, -1.6), (jx, jy)]);
    let weight = rrect_path(-100.0, -19.0, 60.0, 38.0, 5.0);
    let stub = rrect_path(-44.0, -5.0, 30.0, 10.0, 2.0);
    let shell = rrect_path(-6.0, -11.0, 74.0, 22.0, 3.0);
    // shadows first, thrown down and to the right
    for (dx, dy, a) in [(10.0, 15.0, 0x30u8), (8.0, 12.0, 0x38)] {
        let (st, sj) = (t.post_translate(dx, dy), tj.post_translate(dx, dy));
        if let Some(p) = &weight {
            l.fill_path(p, &paint(BLACK, a), FillRule::Winding, st, None);
        }
        if let Some(p) = &tube {
            l.stroke_path(p, &paint(BLACK, a), &cap(11.0), st, None);
        }
        if let Some(p) = &shell {
            l.fill_path(p, &paint(BLACK, a), FillRule::Winding, sj, None);
        }
        if let Some(p) = PathBuilder::from_circle(0.0, 0.0, 22.0) {
            l.fill_path(&p, &paint(BLACK, a), FillRule::Winding, st, None);
        }
    }
    let fillt = |l: &mut Pixmap, p: &Option<tiny_skia::Path>, c: Rgb, a: u8, tr: Transform| {
        if let Some(p) = p {
            l.fill_path(p, &paint(c, a), FillRule::Winding, tr, None);
        }
    };
    // the counterweight: a knurled cylinder on a stub
    fillt(l, &stub, [168, 172, 178], 255, t);
    fillt(l, &weight, [30, 31, 34], 255, t);
    fillt(l, &rrect_path(-100.0, -13.0, 60.0, 7.0, 2.0), [104, 106, 112], 0xD0, t);
    fillt(l, &rrect_path(-100.0, -16.0, 60.0, 2.0, 1.0), [150, 152, 158], 0x90, t);
    fillt(l, &rrect_path(-100.0, 10.0, 60.0, 9.0, 3.0), BLACK, 0x60, t);
    for k in 0..14 {
        fillt(l, &rrect_path(-97.0 + k as f32 * 4.0, -19.0, 1.0, 38.0, 0.0), BLACK, 0x50, t);
    }
    // the tube: a polished rod, dark below, a line of light along the top
    if let Some(p) = &tube {
        l.stroke_path(p, &paint([56, 58, 62], 255), &cap(10.5), t, None);
        l.stroke_path(p, &paint([178, 182, 188], 255), &cap(7.0), t.pre_translate(0.0, -0.8), None);
        l.stroke_path(p, &paint([252, 253, 254], 255), &cap(1.9), t.pre_translate(0.0, -2.6), None);
    }
    // the gimbal it swings on
    fillt(l, &PathBuilder::from_circle(0.0, 0.0, 24.0), [20, 20, 22], 255, t);
    if let Some(p) = PathBuilder::from_circle(0.0, 0.0, 21.0) {
        l.stroke_path(&p, &paint([182, 186, 192], 255), &cap(3.2), t, None);
        l.stroke_path(&p, &paint(WHITE, 0x90), &cap(1.0), t.pre_translate(-0.6, -0.8), None);
    }
    fillt(l, &PathBuilder::from_circle(0.0, 0.0, 13.0), [70, 72, 76], 255, t);
    fillt(l, &PathBuilder::from_circle(-2.0, -3.0, 6.0), [150, 153, 158], 255, t);
    fillt(l, &PathBuilder::from_circle(0.0, 0.0, 4.0), [18, 18, 20], 255, t);
    // the headshell, its finger lift, and the cartridge under it
    fillt(l, &rrect_path(-12.0, -6.5, 10.0, 13.0, 2.0), [188, 192, 198], 255, tj);
    fillt(l, &shell, [22, 22, 24], 255, tj);
    fillt(l, &rrect_path(-4.0, -9.0, 70.0, 6.0, 2.0), [64, 66, 70], 0xD0, tj);
    if let Some(p) = polyline(&[(60.0, -10.0), (66.0, -24.0), (78.0, -30.0)]) {
        l.stroke_path(&p, &paint([70, 72, 76], 255), &cap(4.6), tj, None);
        l.stroke_path(&p, &paint([226, 228, 232], 255), &cap(2.4), tj.pre_translate(-0.4, -0.6), None);
    }
    let (h, s, v) = to_hsv(pal.accent);
    let cart = hsv(h, s.clamp(0.55, 0.95), v.clamp(0.6, 0.95));
    fillt(l, &rrect_path(30.0, -14.0, 36.0, 28.0, 3.0), tone(cart, 0.55), 255, tj);
    fillt(l, &rrect_path(31.0, -13.0, 34.0, 20.0, 2.5), cart, 255, tj);
    fillt(l, &rrect_path(32.0, -12.0, 32.0, 3.0, 1.5), WHITE, 0x60, tj);
    for sx in [14.0, 26.0] {
        fillt(l, &PathBuilder::from_circle(sx, 0.0, 2.6), [170, 174, 180], 255, tj);
        fillt(l, &PathBuilder::from_circle(sx, 0.0, 1.0), [30, 30, 32], 255, tj);
    }
}

#[allow(clippy::too_many_arguments)]
fn vinyl_live(f: &mut Fonts, ui: &Ui, w: &Widget, d: &Track, pm: &mut Pixmap, st: &mut State, pal: &Pal, cover: Option<&Pixmap>, now: Instant) {
    let _ = f;
    let (cx, cy) = (VC.0 as f32, VC.1 as f32);
    let seed = seed_of(d.title);
    let id = cover.map(fx::image_id).unwrap_or(1) ^ ((seed as u64) << 8) ^ 0x33;
    if st.tex.as_ref().is_none_or(|(k, ..)| *k != id) {
        st.tex = vinyl_tex(cover, pal, seed).map(|t| (id, t, Vec::new()));
    }
    if st.map.as_ref().is_none_or(|(n, _)| *n != "vinyl") {
        st.map = Some(("vinyl", vinyl_map()));
    }
    // thirty-three and a third
    st.spins[0].step(now, if d.playing { 3.49 } else { 0.0 }, if d.playing { 3.0 } else { 2.2 });
    let angle = st.spins[0].angle;
    st.settling = !d.playing && st.spins[0].omega > 0.0;
    if let (Some((_, tex, _)), Some((_, map))) = (&st.tex, &st.map) {
        spin(pm, tex, map, VC.0, VC.1, angle, None);
    }
    // the spindle through the middle
    circle(pm, cx + 0.8, cy + 1.4, 5.6, BLACK, 0x80);
    ball(pm, cx, cy, 4.8, WHITE, [196, 200, 206], [96, 100, 106]);
    // the arm rides in as the song goes
    let deg = if d.live { V_OUT + (V_IN - V_OUT) * d.frac } else { V_REST };
    let q = (deg * 20.0).round() as i64;
    if st.layer.as_ref().is_none_or(|(k, _)| *k != q) {
        if let Some(mut l) = st.layer.take().map(|(_, l)| l).or_else(|| Pixmap::new(388, 452)) {
            vinyl_arm(&mut l, pal, q as f32 / 20.0);
            st.layer = Some((q, l));
        }
    }
    if let Some((_, l)) = &st.layer {
        over(pm, l, V_ORG.0, V_ORG.1);
    }
    // the keys: turned aluminium, lamps over the two that latch
    let ink: Rgb = [46, 48, 52];
    for (name, z) in VINYL_KEYS {
        let down = held(ui, z);
        let kx = z[0] + z[2] / 2.0;
        match name {
            "toggle" => {
                let ky = z[1] + 44.0;
                fx::shadow(pm, kx - 36.0, ky - 36.0, 72.0, 72.0, 36.0, 0.0, 4.0, 8.0, 0.0, [0, 0, 0, 0x90]);
                metal_button(pm, kx, ky, 34.0, down);
                glyph(pm, "toggle", kx, ky, 17.0, ink, 255);
            }
            "prev" | "next" => {
                let ky = z[1] + 46.0;
                fx::shadow(pm, kx - 25.0, ky - 25.0, 50.0, 50.0, 25.0, 0.0, 3.0, 6.0, 0.0, [0, 0, 0, 0x90]);
                metal_button(pm, kx, ky, 23.0, down);
                glyph(pm, name, kx, ky, 12.0, ink, 255);
            }
            _ => {
                let ky = z[1] + 34.0;
                metal_button(pm, kx, ky, 14.0, down);
                if matches!(name, "shuffle" | "repeat") {
                    let c: Rgb = if name == "repeat" && w.repeat == "one" { [255, 176, 40] } else { [90, 240, 120] };
                    led(pm, kx, z[1] + 9.0, 3.0, c, active(w, name));
                }
            }
        }
    }
}

// ================================================================= Cassette
//
// A cassette in the well of a shoebox recorder, seen from above. The shell is moulded in a deep
// tone of the cover; the label is the cover, with the write-on strip typed up and the window cut
// out of it so the hubs and the tape show. The tape winds from the left hub to the right as the
// song plays. Piano keys along the front, a counter, a speaker and two slide switches beside.

/// The shell (100.4 x 63.8 mm at 5.74 px a millimetre).
const CS: [f32; 4] = [30.0, 18.0, 576.0, 366.0];
const C_HUBS: [(f32, f32); 2] = [(196.0, 187.0), (440.0, 187.0)];
/// The window is a stadium round both hubs, this far from the line between them.
const C_WIN: f32 = 48.0;
/// Where the window's layer sits, and its size.
const C_BOX: (i32, i32, u32, u32) = (144, 135, 348, 104);
/// The tape pack on a hub: empty and full.
const C_PACK: (f32, f32) = (46.0, 118.0);

const CASSETTE_KEYS: [(&str, [f32; 4]); 8] = [
    ("prev", [24.0, 392.0, 116.0, 86.0]),
    ("play", [140.0, 392.0, 116.0, 86.0]),
    ("next", [256.0, 392.0, 116.0, 86.0]),
    ("toggle", [372.0, 392.0, 116.0, 86.0]),
    ("library", [488.0, 392.0, 126.0, 86.0]),
    ("shuffle", [622.0, 238.0, 170.0, 64.0]),
    ("repeat", [622.0, 302.0, 170.0, 64.0]),
    ("style", [622.0, 392.0, 170.0, 86.0]),
];

/// How much of a pixel is inside the window.
fn c_window(x: f32, y: f32) -> f32 {
    let (ax, bx, cy) = (C_HUBS[0].0, C_HUBS[1].0, C_HUBS[0].1);
    let dx = if x < ax { ax - x } else if x > bx { x - bx } else { 0.0 };
    (C_WIN + 0.5 - (dx * dx + (y - cy).powi(2)).sqrt()).clamp(0.0, 1.0)
}

/// A deep, plastic tone of the cover for a moulded shell (charcoal for a grey cover).
fn shell_colour(pal: &Pal) -> Rgb {
    let (h, s, v) = to_hsv(pal.accent);
    if s < 0.22 {
        [44, 45, 49]
    } else {
        hsv(h, (s * 0.85).min(0.7), (v * 0.62).clamp(0.26, 0.5))
    }
}

/// Fine dark texture for a moulded plastic body with a little light from the upper left.
fn plastic_body(s: &mut Pixmap, seed: u32) {
    vg(s, 0.0, 0.0, 800.0, 480.0, 0.0, &[(0.0, [44, 45, 48], 255), (1.0, [25, 26, 28], 255)]);
    if let Some(p) = rrect_path(0.0, 0.0, 800.0, 480.0, 0.0) {
        shfill(s, &p, rad(100.0, -60.0, 760.0, &[(0.0, WHITE, 0x1C), (1.0, WHITE, 0x00)]), BlendMode::SourceOver);
    }
    grain(s, 0.0, 0.0, 800.0, 480.0, 0.09, seed);
}

/// A hole through moulded plastic: dark, a rim of light on the far edge.
fn hole(s: &mut Pixmap, cx: f32, cy: f32, r: f32) {
    circle(s, cx, cy, r, [7, 7, 8], 255);
    if let Some(p) = arc_path(cx, cy, r - 0.5, 20.0, 140.0) {
        stroke(s, &p, WHITE, 0x30, 1.2, false);
    }
    if let Some(p) = arc_path(cx, cy, r + 0.5, 200.0, 140.0) {
        stroke(s, &p, BLACK, 0x60, 1.2, false);
    }
}

fn cassette_scene(f: &mut Fonts, s: &mut Pixmap, cover: Option<&Pixmap>, pal: &Pal, d: &Track) -> Option<Pixmap> {
    let [x0, y0, w, h] = CS;
    plastic_body(s, 13);
    // the well it sits in
    fill_rrect(s, 20.0, 8.0, 596.0, 380.0, 18.0, [10, 10, 11], 255);
    fx::inner(s, 20.0, 8.0, 596.0, 380.0, 18.0, 0.0, 5.0, 12.0, [0, 0, 0, 0xD0]);
    stroke_rrect(s, 19.5, 7.5, 597.0, 381.0, 18.5, WHITE, 0x1C, 1.0);
    // the shell
    let shell = shell_colour(pal);
    fx::shadow(s, x0, y0, w, h, 14.0, 0.0, 6.0, 12.0, 0.0, [0, 0, 0, 0xB0]);
    vg(s, x0, y0, w, h, 14.0, &[(0.0, tone(shell, 1.22), 255), (0.5, shell, 255), (1.0, tone(shell, 0.78), 255)]);
    // the raised part at the bottom where the heads go in
    let trap = [(142.0, 292.0), (494.0, 292.0), (534.0, 384.0), (102.0, 384.0)];
    poly(s, &trap, tone(shell, 1.1), 255);
    line(s, &[(143.0, 292.5), (493.0, 292.5)], WHITE, 0x48, 1.0);
    line(s, &[(142.0, 292.0), (102.0, 384.0)], WHITE, 0x20, 1.0);
    line(s, &[(494.0, 292.0), (534.0, 384.0)], BLACK, 0x50, 1.2);
    grain(s, x0, y0, w, h, 0.06, 29);
    stroke_rrect(s, x0 + 0.5, y0 + 0.5, w - 1.0, h - 1.0, 13.5, WHITE, 0x48, 1.0);
    stroke_rrect(s, x0 + 5.5, y0 + 5.5, w - 11.0, h - 11.0, 9.0, BLACK, 0x48, 1.0);
    stroke_rrect(s, x0 + 6.5, y0 + 6.5, w - 13.0, h - 13.0, 8.0, WHITE, 0x16, 1.0);
    // holes and openings in the raised part
    hole(s, 226.0, 338.0, 11.0);
    hole(s, 410.0, 338.0, 11.0);
    hole(s, 166.0, 350.0, 6.5);
    hole(s, 470.0, 350.0, 6.5);
    for (ox, ow) in [(190.0, 44.0), (286.0, 64.0), (402.0, 44.0)] {
        fill_rrect(s, ox, 366.0, ow, 22.0, 3.0, [8, 8, 9], 255);
        rect(s, ox, 374.0, ow, 3.0, [92, 58, 38], 255);
        rect(s, ox, 374.0, ow, 1.0, [150, 104, 72], 255);
    }
    // the pressure pad behind the tape
    fill_rrect(s, 306.0, 377.0, 24.0, 7.0, 1.0, [196, 150, 90], 255);
    fill_rrect(s, 311.0, 370.0, 14.0, 5.0, 1.0, [214, 204, 180], 255);
    for (i, (sx, sy)) in [(x0 + 17.0, y0 + 17.0), (x0 + w - 17.0, y0 + 17.0), (x0 + 17.0, y0 + h - 17.0), (x0 + w - 17.0, y0 + h - 17.0), (318.0, 316.0)].iter().enumerate() {
        screw(s, *sx, *sy, 5.0, 25.0 + 37.0 * i as f32, [150, 154, 160]);
    }

    // the label: paper, the cover printed on it, a write-on strip along the top, the window cut out
    let (lx, ly, lw, lh) = (62.0, 35.0, 512.0, 244.0);
    let strip = 48.0;
    let stadium = rrect_path(C_HUBS[0].0 - C_WIN, C_HUBS[0].1 - C_WIN, C_HUBS[1].0 - C_HUBS[0].0 + 2.0 * C_WIN, 2.0 * C_WIN, C_WIN);
    let cut = |r: Option<tiny_skia::Path>| {
        let (r, st) = (r?, stadium.as_ref()?);
        let mut pb = PathBuilder::new();
        pb.push_path(&r);
        pb.push_path(st);
        pb.finish()
    };
    let paper: Rgb = [246, 241, 228];
    fx::shadow(s, lx, ly, lw, lh, 6.0, 0.0, 1.0, 2.0, 0.0, [0, 0, 0, 0x60]);
    if let Some(p) = cut(rrect_path(lx, ly, lw, lh, 6.0)) {
        s.fill_path(&p, &paint(paper, 255), FillRule::EvenOdd, Transform::identity(), None);
    }
    if let Some(p) = cut(rrect_path(lx, ly + strip, lw, lh - strip, 5.0)) {
        match cover {
            Some(c) => art_in(s, c, &p, lx, ly, lw, lh),
            None => s.fill_path(&p, &paint(tone(pal.dom, 1.1), 255), FillRule::EvenOdd, Transform::identity(), None),
        }
    }
    rect(s, lx, ly, lw, strip, paper, 255);
    // typed on the strip: side, song, who by
    let ink: Rgb = [30, 34, 72];
    stroke_rrect(s, lx + 9.5, ly + 8.5, 28.0, 32.0, 3.0, ink, 0xE0, 1.6);
    tx_center(f, s, TECH_B, 24.0, 0.0, "A", lx + 23.5, ly + 11.0, ink);
    let mono = FILE | 2;
    let title = crate::np::ell(f, mono, 17.0, 0.0, d.title, lw - 150.0);
    tx(f, s, mono, 17.0, 0.0, &title, lx + 50.0, ly + 5.0, ink);
    rect(s, lx + 48.0, ly + 25.0, lw - 140.0, 1.0, [120, 140, 190], 0xB0);
    let by = [d.artist, d.album].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join("  /  ");
    let by = crate::np::ell(f, mono, 12.5, 0.0, &by, lw - 150.0);
    tx(f, s, mono, 12.5, 0.0, &by, lx + 50.0, ly + 28.0, mix(ink, paper, 0.2));
    rect(s, lx + 48.0, ly + 44.0, lw - 140.0, 1.0, [120, 140, 190], 0xB0);
    crate::np::tx_right(f, s, LEG, 26.0, 0.0, "90", lx + lw - 12.0, ly + 6.0, [200, 60, 40]);
    crate::np::tx_right(f, s, TECH, 7.0, 0.6, "TYPE I \u{00B7} NORMAL", lx + lw - 12.0, ly + 35.0, mix(ink, paper, 0.35));
    // small print along the foot of the label
    rect(s, lx, ly + lh - 17.0, lw, 17.0, paper, 0xEA);
    let foot = if d.year.is_empty() { "PERCH C-90".to_string() } else { format!("PERCH C-90   \u{00B7}   {}", d.year) };
    tx(f, s, TECH_B, 7.5, 0.8, &foot, lx + 12.0, ly + lh - 13.0, mix(ink, paper, 0.25));
    crate::np::tx_right(f, s, TECH, 7.5, 0.8, "IEC I  \u{00B7}  120 \u{00B5}s EQ  \u{00B7}  LOW NOISE", lx + lw - 12.0, ly + lh - 13.0, mix(ink, paper, 0.25));
    // paper: a little tooth, a soft sheen, a dark edge
    grain(s, lx, ly, lw, lh, 0.035, 41);
    lighten(s, lx, ly, lw, lh, |x, y| {
        let u = (x - lx) * 0.5 + (y - ly);
        (-((u - 70.0) / 46.0).powi(2)).exp() * 0.07
    });
    stroke_rrect(s, lx + 0.5, ly + 0.5, lw - 1.0, lh - 1.0, 5.5, BLACK, 0x38, 1.0);
    // the window's moulded rim
    if let Some(p) = &stadium {
        stroke(s, p, tone(shell, 0.5), 255, 4.0, false);
        s.stroke_path(p, &paint(WHITE, 0x40), &Stroke { width: 1.0, ..Stroke::default() }, Transform::from_translate(0.0, 2.2), None);
    }

    // beside the well: the counter, the speaker, two slide switches
    fill_rrect(s, 634.0, 18.0, 98.0, 40.0, 5.0, [8, 8, 9], 255);
    fx::inner(s, 634.0, 18.0, 98.0, 40.0, 5.0, 0.0, 2.0, 4.0, [0, 0, 0, 0xC0]);
    stroke_rrect(s, 633.5, 17.5, 99.0, 41.0, 5.5, WHITE, 0x22, 1.0);
    let silk: Rgb = [178, 180, 186];
    tx(f, s, LEG, 8.5, 1.0, "TAPE COUNTER", 636.0, 62.0, silk);
    shade_px(s, 632.0, 82.0, 158.0, 146.0, |x, y| {
        // perforations on a staggered grid
        let row = ((y - 82.0) / 7.0).floor();
        let ox = if row as i32 % 2 == 0 { 0.0 } else { 3.5 };
        let (gx, gy) = (((x - 632.0 - ox) / 7.0).floor() * 7.0 + 3.5 + ox + 632.0, row * 7.0 + 3.5 + 82.0);
        let dd = ((x - gx).powi(2) + (y - gy).powi(2)).sqrt();
        if dd < 2.4 {
            Some(([5, 5, 6], (2.4 - dd).clamp(0.0, 1.0)))
        } else if dd < 3.3 && y > gy {
            Some((WHITE, 0.07))
        } else {
            None
        }
    });
    for (name, label, marks) in [("shuffle", "SHUFFLE", &["OFF", "ON"][..]), ("repeat", "REPEAT", &["OFF", "1", "ALL"][..])] {
        let z = CASSETTE_KEYS.iter().find(|k| k.0 == name).map(|k| k.1).unwrap_or([0.0; 4]);
        let (sx, sy, sw) = (z[0] + 70.0, z[1] + 24.0, 86.0);
        tx(f, s, LEG, 10.0, 1.0, label, z[0] + 8.0, z[1] + 27.0, silk);
        fill_rrect(s, sx, sy, sw, 18.0, 4.0, [6, 6, 7], 255);
        fx::inner(s, sx, sy, sw, 18.0, 4.0, 0.0, 2.0, 3.0, [0, 0, 0, 0xD0]);
        stroke_rrect(s, sx - 0.5, sy - 0.5, sw + 1.0, 19.0, 4.5, WHITE, 0x20, 1.0);
        for (i, m) in marks.iter().enumerate() {
            let mx = sx + 15.0 + i as f32 * (sw - 30.0) / (marks.len() - 1) as f32;
            legend(f, s, m, mx, sy - 13.0, 8.0, silk);
        }
    }
    // the key bed
    fill_rrect(s, 22.0, 394.0, 592.0, 90.0, 6.0, [7, 7, 8], 255);
    fx::inner(s, 22.0, 394.0, 592.0, 90.0, 6.0, 0.0, 4.0, 8.0, [0, 0, 0, 0xE0]);

    // the window's layer: the label round the cut-out, and the clear plastic over the tape
    let (bx, by, bw, bh) = C_BOX;
    let mut glass = Pixmap::new(bw, bh)?;
    vg(&mut glass, 0.0, 0.0, bw as f32, 16.0, 0.0, &[(0.0, BLACK, 0x80), (1.0, BLACK, 0x00)]);
    poly(&mut glass, &[(52.0, 0.0), (128.0, 0.0), (76.0, bh as f32), (0.0, bh as f32)], WHITE, 0x1C);
    poly(&mut glass, &[(150.0, 0.0), (168.0, 0.0), (116.0, bh as f32), (98.0, bh as f32)], WHITE, 0x12);
    for k in 0..9 {
        let tx_ = 110.0 + k as f32 * 16.0;
        rect(&mut glass, tx_, bh as f32 - 16.0, 1.0, if k % 4 == 0 { 9.0 } else { 5.0 }, WHITE, 0x90);
    }
    let mut frame = Pixmap::new(bw, bh)?;
    {
        let (sd, gd, fd) = (s.data(), glass.data(), frame.data_mut());
        for j in 0..bh as usize {
            for i in 0..bw as usize {
                let cov = c_window(bx as f32 + i as f32 + 0.5, by as f32 + j as f32 + 0.5);
                let si = ((by as usize + j) * 800 + bx as usize + i) * 4;
                let o = (j * bw as usize + i) * 4;
                for k in 0..4 {
                    fd[o + k] = (sd[si + k] as f32 * (1.0 - cov) + gd[o + k] as f32 * cov) as u8;
                }
            }
        }
    }
    Some(frame)
}

/// The tape wound on a hub.
fn tape_pack(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, r_hub: f32) {
    circle(pm, cx, cy, r, [50, 31, 22], 255);
    let mut rr = r_hub + 8.0;
    let mut k = 0;
    while rr < r - 2.0 {
        if let Some(p) = PathBuilder::from_circle(cx, cy, rr) {
            stroke(pm, &p, if k % 2 == 0 { [104, 70, 48] } else { [28, 16, 11] }, 0x30, 1.0, false);
        }
        rr += 9.0;
        k += 1;
    }
    if let Some(p) = PathBuilder::from_circle(cx, cy, r - 0.8) {
        stroke(pm, &p, [112, 76, 54], 0xB0, 1.3, false);
    }
    if let Some(p) = arc_path(cx, cy, (r_hub + r) / 2.0, 205.0, 50.0) {
        stroke(pm, &p, WHITE, 0x14, (r - r_hub) * 0.8, false);
    }
}

/// A cassette hub: the white core with its six teeth, turned to `angle`.
fn cassette_hub(pm: &mut Pixmap, cx: f32, cy: f32, angle: f32) {
    ball(pm, cx, cy, 42.0, [255, 255, 252], [234, 231, 222], [170, 166, 156]);
    if let Some(p) = PathBuilder::from_circle(cx, cy, 41.5) {
        stroke(pm, &p, [120, 116, 108], 0x90, 1.0, false);
    }
    circle(pm, cx, cy, 20.5, [150, 146, 138], 255);
    circle(pm, cx, cy, 19.0, [12, 12, 14], 255);
    // the deck's spindle in the hole
    ball(pm, cx, cy, 10.0, [120, 122, 128], [62, 63, 68], [24, 24, 27]);
    for k in 0..6 {
        let a = angle + k as f32 * TAU / 6.0;
        let at = |r: f32, da: f32| (cx + r * (a + da).cos(), cy + r * (a + da).sin());
        poly(pm, &[at(19.8, -0.2), at(19.8, 0.2), at(12.0, 0.12), at(12.0, -0.12)], [238, 235, 226], 255);
    }
    // a mark on the core so you can see it turn
    let (mx, my) = (cx + 31.0 * angle.cos(), cy + 31.0 * angle.sin());
    circle(pm, mx, my, 2.6, [176, 172, 162], 255);
}

/// One piano key from above: the top face, and the front lip that shows until it's pressed.
#[allow(clippy::too_many_arguments)]
fn piano_key(f: &mut Fonts, pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, kind: &str, label: &str, down: bool, mark: Rgb) {
    let (sink, lip) = if down { (6.0, 5.0) } else { (0.0, 13.0) };
    let th = h - 13.0;
    let ty = y + sink;
    let k = if down { 0.8 } else { 1.0 };
    vg(pm, x, ty + th - 2.0, w, lip + 2.0, 3.0, &[(0.0, tone([40, 41, 44], k), 255), (1.0, [12, 12, 13], 255)]);
    vg(pm, x, ty, w, th, 4.0, &[(0.0, tone([98, 100, 104], k), 255), (0.07, tone([66, 67, 71], k), 255), (0.85, tone([44, 45, 48], k), 255), (1.0, tone([60, 61, 65], k), 255)]);
    rect(pm, x + 5.0, ty + 1.0, w - 10.0, 1.0, WHITE, if down { 0x14 } else { 0x48 });
    // a shallow dish for the fingertip
    if let Some(p) = rrect_path(x + 10.0, ty + 8.0, w - 20.0, th - 16.0, 8.0) {
        shfill(pm, &p, lin(x, ty + 8.0, x, ty + th - 8.0, &[(0.0, BLACK, 0x30), (1.0, WHITE, 0x10)]), BlendMode::SourceOver);
    }
    let cx = x + w / 2.0;
    glyph(pm, kind, cx, ty + th * 0.40, 15.0, mark, 255);
    legend(f, pm, label, cx, ty + th - 19.0, 9.5, [206, 208, 212]);
}

/// A slide switch's thumb at `pos` (0..1) along a slot from x, `w` wide.
fn slide_thumb(pm: &mut Pixmap, x: f32, y: f32, w: f32, pos: f32) {
    let tx_ = x + 2.0 + pos.clamp(0.0, 1.0) * (w - 30.0);
    fx::shadow(pm, tx_, y - 3.0, 26.0, 24.0, 3.0, 0.0, 2.0, 4.0, 0.0, [0, 0, 0, 0xA0]);
    vg(pm, tx_, y - 3.0, 26.0, 24.0, 3.0, &[(0.0, [250, 250, 252], 255), (0.4, [190, 193, 198], 255), (1.0, [112, 115, 121], 255)]);
    for k in 0..4 {
        rect(pm, tx_ + 5.0 + k as f32 * 5.0, y, 1.5, 18.0, BLACK, 0x60);
        rect(pm, tx_ + 6.5 + k as f32 * 5.0, y, 1.0, 18.0, WHITE, 0x60);
    }
}

#[allow(clippy::too_many_arguments)]
fn cassette_live(f: &mut Fonts, ui: &Ui, w: &Widget, d: &Track, pm: &mut Pixmap, st: &mut State, pal: &Pal, now: Instant) {
    let (r0, r1) = C_PACK;
    let fr = if d.live { d.frac } else { 0.0 };
    let pack = |t: f32| (r0 * r0 + t * (r1 * r1 - r0 * r0)).sqrt();
    let (rs, rt) = (pack(1.0 - fr), pack(fr));
    // the tape runs at one speed, so a hub turns faster as its pack shrinks
    let v = if d.playing { 74.0 } else { 0.0 };
    st.spins[0].step(now, v / rs, 7.0);
    st.spins[1].step(now, v / rt, 7.0);
    st.settling = !d.playing && (st.spins[0].omega > 0.0 || st.spins[1].omega > 0.0);
    // inside the window, on its own small canvas so the packs stay behind the label
    let (bx, by, bw, bh) = C_BOX;
    if st.scratch.as_ref().is_none_or(|s| s.width() != bw || s.height() != bh) {
        st.scratch = Pixmap::new(bw, bh);
    }
    if let Some(sc) = st.scratch.as_mut() {
        sc.fill(Color::from_rgba8(30, 27, 26, 255));
        // the slip sheet behind the tape
        rect(sc, 0.0, 0.0, bw as f32, bh as f32, [58, 54, 52], 0x70);
        for (i, (hx, hy)) in C_HUBS.iter().enumerate() {
            let (cx, cy) = (hx - bx as f32, hy - by as f32);
            tape_pack(sc, cx, cy, if i == 0 { rs } else { rt }, 42.0);
            cassette_hub(sc, cx, cy, st.spins[i].angle);
        }
        over(pm, sc, bx, by);
    }
    if let Some(a) = &st.aux {
        over(pm, a, bx, by);
    }
    // the counter: three wheels
    let n = (d.pos.max(0.0) / 2.0) as u32 % 1000;
    for (i, dg) in [n / 100, n / 10 % 10, n % 10].iter().enumerate() {
        let x = 642.0 + i as f32 * 28.0;
        vg(pm, x, 23.0, 25.0, 30.0, 1.0, &[(0.0, [120, 120, 116], 255), (0.3, [246, 246, 240], 255), (0.7, [246, 246, 240], 255), (1.0, [120, 120, 116], 255)]);
        tx_center(f, pm, FILE | 2, 19.0, 0.0, &dg.to_string(), x + 12.5, 28.0, [18, 18, 20]);
    }
    led(pm, 760.0, 38.0, 4.0, [255, 60, 44], d.playing);
    // the slide switches
    for (name, pos) in [("shuffle", if active(w, "shuffle") { 1.0 } else { 0.0 }), ("repeat", match w.repeat.as_str() {
        "one" => 0.5,
        "all" => 1.0,
        _ => 0.0,
    })] {
        let z = CASSETTE_KEYS.iter().find(|k| k.0 == name).map(|k| k.1).unwrap_or([0.0; 4]);
        slide_thumb(pm, z[0] + 70.0, z[1] + 24.0, 86.0, pos);
    }
    // the piano keys: PLAY stays down while it plays, PAUSE while it's paused
    let accent = key_colour(pal);
    let white: Rgb = [236, 236, 232];
    for (name, z) in CASSETTE_KEYS {
        let touched = held(ui, z);
        let (x, y, kw, kh) = (z[0] + 6.0, z[1] + 6.0, z[2] - 12.0, z[3] - 10.0);
        match name {
            "prev" => piano_key(f, pm, x, y, kw, kh, "prev", "REW", touched, white),
            "play" => piano_key(f, pm, x, y, kw, kh, "play", "PLAY", touched || d.playing, accent),
            "next" => piano_key(f, pm, x, y, kw, kh, "next", "F.FWD", touched, white),
            "toggle" => piano_key(f, pm, x, y, kw, kh, "pause", "PAUSE", touched || (d.live && !d.playing), white),
            "library" => piano_key(f, pm, x, y, kw - 4.0, kh, "eject", "STOP / EJECT", touched, white),
            "style" => {
                // a wide soft key on the side panel
                let (sx, sy, sw, sh) = (z[0] + 14.0, z[1] + 14.0, z[2] - 28.0, 52.0);
                fill_rrect(pm, sx - 3.0, sy - 3.0, sw + 6.0, sh + 8.0, 9.0, [6, 6, 7], 255);
                let off = if touched { 3.0 } else { 0.0 };
                vg(pm, sx, sy + off, sw, sh, 7.0, &[(0.0, [224, 60, 40], 255), (0.5, [190, 40, 28], 255), (1.0, [140, 26, 18], 255)]);
                fill_rrect(pm, sx + 8.0, sy + off + 2.0, sw - 16.0, 1.5, 1.0, WHITE, if touched { 0x30 } else { 0x70 });
                legend(f, pm, "FORMAT", sx + sw / 2.0, sy + off + 19.0, 13.0, [255, 232, 220]);
            }
            _ => {}
        }
    }
}

// ================================================================= MiniDisc
//
// The cartridge, large, on the brushed top of a deck. Its shell is clear plastic tinted with
// the cover's colour, the disc inside catching light in rainbows that turn while it plays. A
// paper sticker of the cover fills the label area, the song is on strips from a label maker,
// and the shutter is brushed metal. The deck's keys and a small time display sit to the right.

const MD: [f32; 4] = [18.0, 14.0, 479.0, 452.0];
const MD_C: (i32, i32) = (257, 240);
const MD_SIZE: usize = 428;
const MD_R: f32 = 212.0;
const MD_LABEL: [f32; 4] = [54.0, 74.0, 243.0, 354.0];
const MD_SHUT: [f32; 4] = [310.0, 184.0, 187.0, 132.0];

const MD_KEYS: [(&str, [f32; 4]); 7] = [
    ("prev", [512.0, 128.0, 76.0, 132.0]),
    ("toggle", [588.0, 128.0, 80.0, 132.0]),
    ("next", [668.0, 128.0, 78.0, 132.0]),
    ("shuffle", [512.0, 268.0, 140.0, 72.0]),
    ("repeat", [652.0, 268.0, 140.0, 72.0]),
    ("library", [512.0, 344.0, 140.0, 72.0]),
    ("style", [652.0, 344.0, 140.0, 72.0]),
];

fn md_tint(pal: &Pal) -> Rgb {
    let (h, s, v) = to_hsv(pal.accent);
    hsv(h, s.clamp(0.55, 0.9), v.clamp(0.5, 0.78))
}

fn md_glare(x: f32, y: f32) -> f32 {
    let u = (x * 0.55 + y) / 480.0;
    (-((u - 0.36) / 0.085).powi(2)).exp() * 0.13 + (-((u - 0.52) / 0.02).powi(2)).exp() * 0.10 + (-((u - 1.02) / 0.06).powi(2)).exp() * 0.05
}

/// Brushed aluminium over a rounded rect.
#[allow(clippy::too_many_arguments)]
fn aluminium(s: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, light: Rgb, dark: Rgb, seed: u32) {
    vg(s, x, y, w, h, r, &[(0.0, light, 255), (0.5, mix(light, dark, 0.45), 255), (1.0, dark, 255)]);
    brushed(s, x, y, w, h, 0.10, seed, false);
}

fn md_scene(f: &mut Fonts, s: &mut Pixmap, cover: Option<&Pixmap>, pal: &Pal, d: &Track) -> Option<Pixmap> {
    let [x0, y0, w, h] = MD;
    let (cx, cy) = (MD_C.0 as f32, MD_C.1 as f32);
    // the deck: brushed aluminium, a groove between the well and the controls
    vg(s, 0.0, 0.0, 800.0, 480.0, 0.0, &[(0.0, [206, 209, 214], 255), (1.0, [150, 154, 160], 255)]);
    brushed(s, 0.0, 0.0, 800.0, 480.0, 0.09, 61, false);
    rect(s, 504.0, 0.0, 1.0, 480.0, BLACK, 0x70);
    rect(s, 505.0, 0.0, 1.0, 480.0, WHITE, 0x70);
    // the cartridge: shadow, then clear plastic tinted with the cover, dark inside
    let tint = md_tint(pal);
    fx::shadow(s, x0, y0, w, h, 12.0, 0.0, 7.0, 14.0, 0.0, [0, 0, 0, 0xA0]);
    vg(s, x0, y0, w, h, 12.0, &[(0.0, tone(tint, 0.62), 255), (1.0, tone(tint, 0.38), 255)]);
    // moulded inside: the ring the disc sits in, ribs to the corners
    for (r, a) in [(219.0, 0x50u8), (223.0, 0x28)] {
        if let Some(p) = PathBuilder::from_circle(cx, cy, r) {
            stroke(s, &p, tone(tint, 1.5), a, 1.5, false);
        }
    }
    for (ax, ay) in [(x0 + 6.0, y0 + 6.0), (x0 + w - 6.0, y0 + 6.0), (x0 + 6.0, y0 + h - 6.0), (x0 + w - 6.0, y0 + h - 6.0)] {
        let (dx, dy) = (cx - ax, cy - ay);
        let l = (dx * dx + dy * dy).sqrt();
        line(s, &[(ax, ay), (ax + dx * (1.0 - 221.0 / l), ay + dy * (1.0 - 221.0 / l))], tone(tint, 1.5), 0x40, 1.5);
    }

    // everything that lies over the disc goes on its own layer, so the turning disc stays under
    let mut top = Pixmap::new(W, H)?;
    {
        let t = &mut top;
        // the wall of the shell catching light
        stroke_rrect(t, x0 + 1.0, y0 + 1.0, w - 2.0, h - 2.0, 11.0, tone(tint, 1.7), 0xB0, 2.0);
        stroke_rrect(t, x0 + 4.5, y0 + 4.5, w - 9.0, h - 9.0, 8.0, BLACK, 0x40, 1.0);
        // printed on the shell
        let ink = mix(tint, WHITE, 0.86);
        tx(f, t, TECH_B, 19.0, 4.0, "PERCH", x0 + 22.0, y0 + 20.0, ink);
        crate::np::tx_right(f, t, TECH, 11.5, 0.3, "insert this end", x0 + w - 34.0, y0 + 20.0, ink);
        poly(t, &[(x0 + w - 28.0, y0 + 32.0), (x0 + w - 21.0, y0 + 21.0), (x0 + w - 14.0, y0 + 32.0)], ink, 255);
        // the write-protect tab, bottom left
        fill_rrect(t, x0 + 10.0, y0 + h - 22.0, 26.0, 12.0, 2.0, [6, 6, 8], 0xE0);
        fill_rrect(t, x0 + 11.0, y0 + h - 21.0, 12.0, 10.0, 1.5, tone(tint, 1.2), 255);

        // the shutter: brushed metal, a finger dimple, the playing time
        let [sx, sy, sw, sh] = MD_SHUT;
        fx::shadow(t, sx, sy, sw, sh, 5.0, 0.0, 3.0, 7.0, 0.0, [0, 0, 0, 0x90]);
        aluminium(t, sx, sy, sw, sh, 5.0, [226, 229, 233], [156, 160, 166], 67);
        rect(t, sx + 3.0, sy + 1.0, sw - 6.0, 1.0, WHITE, 0xA0);
        rect(t, sx + 3.0, sy + sh - 2.0, sw - 6.0, 1.0, BLACK, 0x50);
        rect(t, sx + 22.0, sy + 4.0, 1.0, sh - 8.0, BLACK, 0x38);
        rect(t, sx + 23.0, sy + 4.0, 1.0, sh - 8.0, WHITE, 0x50);
        ball(t, sx + 11.5, sy + sh / 2.0, 5.0, [120, 124, 130], [170, 174, 180], [236, 238, 240]);
        let dk: Rgb = [58, 60, 66];
        crate::np::tx_right(f, t, TECH_B, 44.0, -1.0, "80", sx + sw - 18.0, sy + 34.0, dk);
        tx(f, t, TECH_B, 10.0, 1.4, "DIGITAL AUDIO DISC", sx + 34.0, sy + 16.0, dk);
        tx(f, t, TECH, 9.0, 1.2, "RECORDABLE", sx + 34.0, sy + 100.0, dk);
        tx(f, t, TECH, 9.0, 1.2, "MIN", sx + sw - 80.0, sy + 100.0, dk);

        // the sticker: the cover on paper, put on by hand
        let [lx, ly, lw, lh] = MD_LABEL;
        if let Some(mut lab) = Pixmap::new(lw as u32 + 4, lh as u32 + 4) {
            fill_rrect(&mut lab, 2.0, 2.0, lw, lh, 6.0, [250, 249, 244], 255);
            if let Some(p) = rrect_path(7.0, 7.0, lw - 10.0, lh - 10.0, 2.5) {
                match cover {
                    Some(c) => art_in(&mut lab, c, &p, 7.0, 7.0, lw - 10.0, lh - 10.0),
                    None => fill(&mut lab, &p, tone(pal.dom, 1.1), 255),
                }
            }
            grain(&mut lab, 0.0, 0.0, lw + 4.0, lh + 4.0, 0.035, 71);
            lighten(&mut lab, 2.0, 2.0, lw, lh, |x, y| (-(((x * 0.5 + y) - 120.0) / 60.0).powi(2)).exp() * 0.08);
            stroke_rrect(&mut lab, 2.5, 2.5, lw - 1.0, lh - 1.0, 5.5, BLACK, 0x30, 1.0);
            stick(t, &lab, lx + lw / 2.0, ly + lh / 2.0, -0.6);
        }

        // from the label maker: the song above the shutter, who and what below
        let room = 172.0;
        let lines = crate::np::wrap(f, TECH_B, 17.0, 0.2, d.title, room - 22.0);
        let mut yy = if lines.len() > 1 { 96.0 } else { 118.0 };
        for (i, l) in lines.iter().take(2).enumerate() {
            if let Some(p) = ptouch(f, l, 30.0, room) {
                stick(t, &p, sx + 6.0 + p.width() as f32 / 2.0, yy, if i == 0 { 1.1 } else { -0.6 });
            }
            yy += 36.0;
        }
        let mut yy = sy + sh + 34.0;
        let album = if d.year.is_empty() { d.album.to_string() } else if d.album.is_empty() { d.year.to_string() } else { format!("{} \u{00B7} {}", d.album, d.year) };
        for (i, l) in [d.artist.to_string(), album].iter().filter(|l| !l.is_empty()).enumerate() {
            if let Some(p) = ptouch(f, l, 26.0, room) {
                stick(t, &p, sx + 6.0 + p.width() as f32 / 2.0, yy, if i == 0 { -0.9 } else { 0.7 });
            }
            yy += 34.0;
        }
    }
    over(s, &top, 0, 0);

    // the deck's side: a small display, legends for the keys
    let silk: Rgb = [58, 60, 66];
    fx::shadow(s, 524.0, 22.0, 208.0, 76.0, 6.0, 0.0, 1.0, 2.0, 0.0, [255, 255, 255, 0x70]);
    fill_rrect(s, 524.0, 22.0, 208.0, 76.0, 6.0, [14, 14, 16], 255);
    vg(s, 532.0, 30.0, 192.0, 60.0, 2.0, &[(0.0, tone(LCD_BG, 0.96), 255), (1.0, tone(LCD_BG, 1.03), 255)]);
    fx::inner(s, 532.0, 30.0, 192.0, 60.0, 2.0, 0.0, 2.0, 5.0, [0, 0, 0, 0x70]);
    for (name, z) in MD_KEYS {
        let kx = z[0] + z[2] / 2.0;
        match name {
            "toggle" => legend(f, s, "PLAY \u{00B7} PAUSE", kx, z[1] + 112.0, 9.5, silk),
            "prev" => legend(f, s, "\u{25C2} AMS", kx, z[1] + 100.0, 9.5, silk),
            "next" => legend(f, s, "AMS \u{25B8}", kx, z[1] + 100.0, 9.5, silk),
            _ => {}
        }
    }
    tx(f, s, LEG, 10.0, 2.0, "PERCH  MD-80   DIGITAL RECORDING", 524.0, 444.0, silk);
    line(s, &[(524.0, 432.0), (786.0, 432.0)], BLACK, 0x40, 1.0);
    line(s, &[(524.0, 433.0), (786.0, 433.0)], WHITE, 0x60, 1.0);
    Some(top)
}

/// The disc inside the shell, as the tinted plastic shows it: a dark mirror that splits light
/// into wedges of colour, the metal clamp plate in the middle.
fn md_tex(pal: &Pal) -> Option<Pixmap> {
    let size = MD_SIZE as u32;
    let half = size as f32 / 2.0;
    let mut t = Pixmap::new(size, size)?;
    let tint = md_tint(pal);
    let through = |c: Rgb| -> Rgb {
        // seen through tinted plastic
        let k = mix(WHITE, tint, 0.6);
        [(c[0] as u32 * k[0] as u32 / 255) as u8, (c[1] as u32 * k[1] as u32 / 255) as u8, (c[2] as u32 * k[2] as u32 / 255) as u8]
    };
    let data = t.data_mut();
    for j in 0..size as usize {
        for i in 0..size as usize {
            let (dx, dy) = (i as f32 + 0.5 - half, j as f32 + 0.5 - half);
            let r = (dx * dx + dy * dy).sqrt();
            let th = dy.atan2(dx);
            let c: Rgb = if r < 13.0 {
                [10, 10, 12]
            } else if r < 54.0 {
                // the clamp plate: turned steel
                let v = 0.62 + 0.3 * (th * 2.0 + 0.6).cos().abs().powi(2) + (hash((r * 1.5) as i32, 0, 5) - 0.5) * 0.08;
                let g = (v.clamp(0.0, 1.0) * 255.0) as u8;
                through([g, g, g])
            } else if r < 96.0 {
                // clear plastic inside the recording
                let ringl = if (r - 62.0).abs() < 1.2 || (r - 90.0).abs() < 1.0 { 1.4 } else { 1.0 };
                tone(through([70, 72, 84]), ringl)
            } else if r < 204.0 {
                // the recording layer: wedges of spectrum, dark mirror between
                let wedge = (0.5 + 0.5 * (th * 3.0).cos()).powf(1.6);
                let hue = th.to_degrees() * 3.0 + r * 0.9;
                let c = hsv(hue, 0.85, 0.35 + 0.65 * wedge);
                let fine = 0.92 + 0.16 * hash((r * 2.0) as i32, 0, 9);
                through(tone(mix([44, 40, 62], c, 0.25 + 0.75 * wedge), fine))
            } else {
                through([52, 54, 64])
            };
            let o = (j * size as usize + i) * 4;
            data[o] = c[0];
            data[o + 1] = c[1];
            data[o + 2] = c[2];
            data[o + 3] = 255;
        }
    }
    Some(t)
}

/// Where the disc shows: inside the shell, not under the sticker, the shutter, the strips or the
/// print (`top`'s alpha), with the gloss of the shell lying over it.
fn md_map(top: &Pixmap) -> DiscMap {
    let half = MD_SIZE as f32 / 2.0;
    let td = top.data();
    DiscMap::new(MD_SIZE, |r, _, dx, dy| {
        if r > MD_R + 0.5 {
            return (0.0, 1.0, 0.0);
        }
        let (x, y) = (MD_C.0 as f32 + dx, MD_C.1 as f32 + dy);
        let _ = half;
        if x < MD[0] + 3.0 || x > MD[0] + MD[2] - 3.0 || y < MD[1] + 3.0 || y > MD[1] + MD[3] - 3.0 {
            return (0.0, 1.0, 0.0);
        }
        let (xi, yi) = (x as usize, y as usize);
        let ta = if xi < W as usize && yi < H as usize { td[(yi * W as usize + xi) * 4 + 3] as f32 / 255.0 } else { 0.0 };
        let edge = (MD_R + 0.5 - r).clamp(0.0, 1.0);
        (edge * (1.0 - ta), 1.0, md_glare(x, y))
    })
}

/// A pill-shaped deck key in satin metal with its name on it.
#[allow(clippy::too_many_arguments)]
fn pill_key(f: &mut Fonts, pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, label: &str, down: bool, lamp: Option<(Rgb, bool)>) {
    fill_rrect(pm, x - 2.5, y - 2.5, w + 5.0, h + 5.0, h / 2.0 + 2.5, [70, 72, 78], 255);
    fill_rrect(pm, x - 1.5, y - 1.5, w + 3.0, h + 3.0, h / 2.0 + 1.5, [16, 16, 18], 255);
    let (hi, lo) = if down { ([182, 185, 190], [128, 131, 137]) } else { ([250, 250, 252], [160, 163, 169]) };
    let off = if down { 1.0 } else { 0.0 };
    vg(pm, x, y + off, w, h - off, h / 2.0, &[(0.0, hi, 255), (0.5, mix(hi, lo, 0.5), 255), (1.0, lo, 255)]);
    fill_rrect(pm, x + h * 0.4, y + off + 1.5, w - h * 0.8, 1.2, 0.6, WHITE, if down { 0x40 } else { 0xC0 });
    let lx = x + w / 2.0 + if lamp.is_some() { 7.0 } else { 0.0 };
    legend(f, pm, label, lx, y + off + h / 2.0 - 6.0, 11.5, [44, 46, 52]);
    if let Some((c, on)) = lamp {
        led(pm, x + 17.0, y + off + h / 2.0, 3.4, c, on);
    }
}

#[allow(clippy::too_many_arguments)]
fn md_live(f: &mut Fonts, ui: &Ui, w: &Widget, d: &Track, pm: &mut Pixmap, st: &mut State, pal: &Pal, now: Instant) {
    let id = ((pal.accent[0] as u64) << 16 | (pal.accent[1] as u64) << 8 | pal.accent[2] as u64) ^ 0x4D44_0000_0000;
    if st.tex.as_ref().is_none_or(|(k, ..)| *k != id) {
        st.tex = md_tex(pal).map(|t| (id, t, Vec::new()));
    }
    if st.map.as_ref().is_none_or(|(n, _)| *n != "minidisc") {
        if let Some(top) = &st.aux {
            st.map = Some(("minidisc", md_map(top)));
        }
    }
    st.spins[0].step(now, if d.playing { 2.6 } else { 0.0 }, 3.2);
    st.settling = !d.playing && st.spins[0].omega > 0.0;
    let angle = st.spins[0].angle;
    if let (Some((_, tex, _)), Some((_, map))) = (&st.tex, &st.map) {
        spin(pm, tex, map, MD_C.0, MD_C.1, angle, None);
    }
    // the display: playing or paused, the track, minutes and seconds
    let (on, ghost) = (LCD_ON, LCD_GHOST);
    if d.playing {
        poly(pm, &[(542.0, 38.0), (554.0, 45.0), (542.0, 52.0)], on, 255);
    } else {
        rect(pm, 542.0, 38.0, 4.0, 14.0, on, 255);
        rect(pm, 550.0, 38.0, 4.0, 14.0, on, 255);
    }
    tx(f, pm, TECH_B, 8.0, 0.8, "TRACK", 542.0, 62.0, on);
    let n = d.num.map(|n| n.0);
    seg7(pm, 542.0, 72.0, 8.0, 14.0, 2.0, n.map(|n| (n / 10 % 10) as u8), on, ghost);
    seg7(pm, 553.0, 72.0, 8.0, 14.0, 2.0, n.map(|n| (n % 10) as u8), on, ghost);
    for (label, x, lit) in [("SHUF", 580.0, matches!(w.shuffle.as_str(), "on" | "smart")), ("RPT", 580.0, matches!(w.repeat.as_str(), "one" | "all")), ("1", 604.0, w.repeat == "one")] {
        let y = if label == "SHUF" { 62.0 } else { 75.0 };
        tx(f, pm, TECH_B, 8.5, 0.6, label, x, y, if lit { on } else { ghost });
    }
    let secs = d.pos.max(0.0) as u32;
    let (m, sec) = (secs / 60, secs % 60);
    let digits = [(m / 10 % 10 != 0).then_some((m / 10 % 10) as u8), Some((m % 10) as u8), Some((sec / 10) as u8), Some((sec % 10) as u8)];
    for (i, dg) in digits.iter().enumerate() {
        let x = 622.0 + i as f32 * 23.0 + if i >= 2 { 9.0 } else { 0.0 };
        seg7(pm, x, 40.0, 18.0, 40.0, 4.0, *dg, on, ghost);
    }
    rect(pm, 669.0, 52.0, 4.0, 4.0, on, 255);
    rect(pm, 669.0, 66.0, 4.0, 4.0, on, 255);
    // the keys
    let ink: Rgb = [44, 46, 52];
    for (name, z) in MD_KEYS {
        let down = held(ui, z);
        let kx = z[0] + z[2] / 2.0;
        match name {
            "toggle" => {
                let ky = z[1] + 58.0;
                fx::shadow(pm, kx - 38.0, ky - 38.0, 76.0, 76.0, 38.0, 0.0, 3.0, 7.0, 0.0, [0, 0, 0, 0x70]);
                metal_button(pm, kx, ky, 35.0, down);
                glyph(pm, "toggle", kx, ky, 17.0, ink, 255);
            }
            "prev" | "next" => {
                let ky = z[1] + 58.0;
                fx::shadow(pm, kx - 26.0, ky - 26.0, 52.0, 52.0, 26.0, 0.0, 2.0, 5.0, 0.0, [0, 0, 0, 0x70]);
                metal_button(pm, kx, ky, 24.0, down);
                glyph(pm, name, kx, ky, 12.0, ink, 255);
            }
            "shuffle" => pill_key(f, pm, z[0] + 10.0, z[1] + 14.0, z[2] - 20.0, 44.0, "SHUFFLE", down, Some(([90, 240, 120], active(w, "shuffle")))),
            "repeat" => pill_key(f, pm, z[0] + 10.0, z[1] + 14.0, z[2] - 20.0, 44.0, "REPEAT", down, Some((if w.repeat == "one" { [255, 176, 40] } else { [90, 240, 120] }, active(w, "repeat")))),
            "library" => pill_key(f, pm, z[0] + 10.0, z[1] + 14.0, z[2] - 20.0, 44.0, "DISC", down, None),
            _ => pill_key(f, pm, z[0] + 10.0, z[1] + 14.0, z[2] - 20.0, 44.0, "FORMAT", down, None),
        }
    }
}

// ================================================================= Reel to reel
//
// The face of an open-reel deck. Two metal reels turn, the cover on their hubs; the tape runs
// from one down past the heads and up to the other, and the pack on each shows how far the song
// has got. Below: two VU meters on the music, chunky metal transport keys, toggle switches.

const R_REELS: [(i32, i32); 2] = [(172, 130), (480, 130)];
const R_SIZE: u32 = 244;
const R_R: f32 = 120.0;
const R_PACK: (f32, f32) = (50.0, 104.0);

const REEL_KEYS: [(&str, [f32; 4]); 8] = [
    ("prev", [304.0, 306.0, 76.0, 94.0]),
    ("play", [380.0, 306.0, 76.0, 94.0]),
    ("next", [456.0, 306.0, 76.0, 94.0]),
    ("pause", [532.0, 306.0, 76.0, 94.0]),
    ("shuffle", [612.0, 304.0, 90.0, 98.0]),
    ("repeat", [702.0, 304.0, 90.0, 98.0]),
    ("library", [612.0, 404.0, 90.0, 72.0]),
    ("style", [702.0, 404.0, 90.0, 72.0]),
];

const VU: [[f32; 4]; 2] = [[22.0, 314.0, 132.0, 80.0], [162.0, 314.0, 132.0, 80.0]];

/// A reel's front flange: spun aluminium with three windows, the cover on the hub. Transparent
/// where the windows are, so the tape shows through as it turns.
fn reel_tex(cover: Option<&Pixmap>) -> Option<Pixmap> {
    let half = R_SIZE as f32 / 2.0;
    let mut t = Pixmap::new(R_SIZE, R_SIZE)?;
    shade_px(&mut t, 0.0, 0.0, R_SIZE as f32, R_SIZE as f32, |x, y| {
        let (dx, dy) = (x - half, y - half);
        let r = (dx * dx + dy * dy).sqrt();
        if r > R_R + 0.5 {
            return None;
        }
        let th = dy.atan2(dx);
        // three windows: rounded slots between the hub and the rim
        let mut win: f32 = 0.0;
        for k in 0..3 {
            let mut da = (th - (k as f32 * TAU / 3.0 + 0.5)).rem_euclid(TAU);
            if da > PI {
                da -= TAU;
            }
            let u = (r - 77.0) / 27.0;
            let v = da * r / (r * 0.74);
            let e = u.powi(4) + v.powi(4);
            win = win.max(smooth(1.06, 0.94, e));
        }
        let edge = (R_R + 0.5 - r).clamp(0.0, 1.0) * (1.0 - win);
        // spun metal: fine circular grain, a bevel at the rim and round the windows
        let mut v = 0.80 + (hash((r * 2.2) as i32, 0, 3) - 0.5) * 0.07 + (vnoise(th * 30.0, r * 0.08, 8) - 0.5) * 0.05;
        if r > R_R - 3.0 {
            v += 0.12;
        } else if r > R_R - 6.0 {
            v -= 0.12;
        }
        if win > 0.02 {
            v -= 0.25;
        }
        let g = (v.clamp(0.0, 1.0) * 255.0) as u8;
        Some(([g, g, (g as f32 * 1.02).min(255.0) as u8], edge))
    });
    // the hub: the cover as its label, the three-slot centre the spindle holds
    match cover {
        Some(c) => fx::art(&mut t, c, half - 43.0, half - 43.0, 86.0, 86.0, 43.0),
        None => circle(&mut t, half, half, 43.0, [226, 220, 206], 255),
    }
    ring(&mut t, half, half, 42.0, 44.5, [60, 62, 66], 0xD0);
    ball(&mut t, half, half, 17.0, [250, 250, 252], [186, 190, 196], [110, 114, 120]);
    ring(&mut t, half, half, 16.0, 17.5, [50, 52, 56], 0xE0);
    for k in 0..3 {
        let a = k as f32 * TAU / 3.0 + 0.5;
        line(&mut t, &[(half + 6.0 * a.cos(), half + 6.0 * a.sin()), (half + 14.0 * a.cos(), half + 14.0 * a.sin())], [20, 20, 22], 255, 3.4);
    }
    circle(&mut t, half, half, 5.0, [14, 14, 16], 255);
    Some(t)
}

/// Light lying on a reel: two soft wedges that stay put while it turns.
fn reel_sheen() -> Option<Pixmap> {
    let half = R_SIZE as f32 / 2.0;
    let mut t = Pixmap::new(R_SIZE, R_SIZE)?;
    shade_px(&mut t, 0.0, 0.0, R_SIZE as f32, R_SIZE as f32, |x, y| {
        let (dx, dy) = (x - half, y - half);
        let r = (dx * dx + dy * dy).sqrt();
        if r > R_R - 0.5 || r < 18.0 {
            return None;
        }
        let th = dy.atan2(dx);
        let lobe = |c: f32, w: f32| {
            let mut da = (th - c).rem_euclid(TAU);
            if da > PI {
                da -= TAU;
            }
            (-(da / w).powi(2)).exp()
        };
        let v = 0.30 * lobe(-2.2, 0.28) + 0.16 * lobe(-2.2 + PI, 0.24) + 0.10 * lobe(0.3, 0.2);
        (v > 0.01).then_some((WHITE, v))
    });
    Some(t)
}

fn vu_face(f: &mut Fonts, s: &mut Pixmap, m: [f32; 4]) {
    let [x, y, w, h] = m;
    fx::shadow(s, x, y, w, h, 5.0, 0.0, 1.0, 2.0, 0.0, [255, 255, 255, 0x28]);
    fill_rrect(s, x, y, w, h, 5.0, [8, 8, 9], 255);
    let (fx0, fy0, fw, fh) = (x + 6.0, y + 6.0, w - 12.0, h - 12.0);
    vg(s, fx0, fy0, fw, fh, 2.0, &[(0.0, [246, 226, 170], 255), (1.0, [255, 244, 206], 255)]);
    if let Some(p) = rrect_path(fx0, fy0, fw, fh, 2.0) {
        shfill(s, &p, rad(fx0 + fw / 2.0, fy0 + fh + 10.0, fw * 0.75, &[(0.0, [255, 250, 220], 0xC0), (1.0, [255, 250, 220], 0x00)]), BlendMode::SourceOver);
    }
    let (px, py) = (fx0 + fw / 2.0, fy0 + fh + 16.0);
    let ra = fh - 4.0;
    let ink: Rgb = [30, 26, 22];
    if let Some(p) = arc_path(px, py, ra, -130.0, 58.0) {
        stroke(s, &p, ink, 255, 1.4, false);
    }
    if let Some(p) = arc_path(px, py, ra + 1.5, -72.0, 22.0) {
        stroke(s, &p, [196, 40, 30], 255, 4.0, false);
    }
    for (i, db) in ["20", "10", "7", "5", "3", "1", "0", "1", "2", "3"].iter().enumerate() {
        let a = (-130.0 + i as f32 * 80.0 / 9.0).to_radians();
        let c = if i >= 6 { [196, 40, 30] } else { ink };
        line(s, &[(px + ra * a.cos(), py + ra * a.sin()), (px + (ra + 6.0) * a.cos(), py + (ra + 6.0) * a.sin())], c, 255, 1.2);
        tx_center(f, s, TECH, 6.5, 0.0, db, px + (ra + 12.0) * a.cos(), py + (ra + 12.0) * a.sin() - 4.0, c);
    }
    tx_center(f, s, TECH_B, 11.0, 0.5, "VU", px, fy0 + fh - 22.0, ink);
    fx::inner(s, fx0, fy0, fw, fh, 2.0, 0.0, 2.0, 5.0, [0, 0, 0, 0x60]);
}

fn vu_needle(pm: &mut Pixmap, m: [f32; 4], level: f32) {
    let [x, y, w, h] = m;
    let (fx0, fy0, fw, fh) = (x + 6.0, y + 6.0, w - 12.0, h - 12.0);
    let (px, py) = (fx0 + fw / 2.0, fy0 + fh + 16.0);
    let a = (-130.0 + 80.0 * level.clamp(0.0, 1.0)).to_radians();
    // only the part of the needle that's over the face
    let r0 = (py - (fy0 + fh - 1.0)) / (-a.sin()).max(0.2);
    let r1 = fh + 3.0;
    line(pm, &[(px + r0 * a.cos() + 1.5, py + r0 * a.sin() + 2.0), (px + r1 * a.cos() + 1.5, py + r1 * a.sin() + 2.0)], BLACK, 0x30, 2.0);
    line(pm, &[(px + r0 * a.cos(), py + r0 * a.sin()), (px + r1 * a.cos(), py + r1 * a.sin())], [24, 20, 18], 255, 1.5);
    // the glass
    vg(pm, fx0, fy0, fw, fh * 0.4, 2.0, &[(0.0, WHITE, 0x38), (1.0, WHITE, 0x00)]);
}

/// A bat-handle toggle: `pos` 1 up, 0 centre, -1 down.
fn bat_switch(pm: &mut Pixmap, cx: f32, cy: f32, pos: f32) {
    // the hex nut and the collar
    let hex: Vec<(f32, f32)> = (0..6).map(|k| (cx + 15.0 * (k as f32 * TAU / 6.0).cos(), cy + 15.0 * (k as f32 * TAU / 6.0).sin())).collect();
    circle(pm, cx + 1.0, cy + 2.5, 16.0, BLACK, 0x90);
    poly(pm, &hex, [150, 154, 160], 255);
    if let Some(p) = polyline(&hex) {
        shfill(pm, &p, lin(cx - 15.0, cy - 15.0, cx + 15.0, cy + 15.0, &[(0.0, WHITE, 0xA0), (0.5, WHITE, 0x00), (1.0, BLACK, 0x70)]), BlendMode::SourceOver);
    }
    ball(pm, cx, cy, 9.0, [110, 112, 118], [58, 60, 64], [22, 22, 24]);
    // the lever, leaning towards you where it's thrown
    let (tx_, ty) = (cx, cy - 25.0 * pos);
    line(pm, &[(cx + 3.0, cy + 4.0), (tx_ + 4.0, ty + 6.0)], BLACK, 0x60, 9.0);
    line(pm, &[(cx, cy), (tx_, ty)], [120, 124, 130], 255, 8.0);
    line(pm, &[(cx - 1.4, cy), (tx_ - 1.4, ty)], [236, 238, 242], 255, 3.0);
    ball(pm, tx_, ty, 7.5, WHITE, [206, 209, 214], [112, 116, 122]);
}

/// A transport key milled from aluminium.
#[allow(clippy::too_many_arguments)]
fn metal_key(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, kind: &str, down: bool) {
    fill_rrect(pm, x - 3.0, y - 3.0, w + 6.0, h + 8.0, 5.0, [4, 4, 5], 255);
    let off = if down { 4.0 } else { 0.0 };
    let k = if down { 0.84 } else { 1.0 };
    if !down {
        vg(pm, x, y + h - 4.0, w, 8.0, 2.0, &[(0.0, [96, 99, 105], 255), (1.0, [52, 54, 58], 255)]);
    }
    vg(pm, x, y + off, w, h, 3.0, &[(0.0, tone([246, 247, 249], k), 255), (0.1, tone([212, 215, 220], k), 255), (0.8, tone([170, 174, 180], k), 255), (1.0, tone([136, 140, 146], k), 255)]);
    for i in 0..7 {
        rect(pm, x + 3.0, y + off + 6.0 + i as f32 * 9.0, w - 6.0, 1.0, if i % 2 == 0 { WHITE } else { BLACK }, 0x12);
    }
    rect(pm, x + 2.0, y + off + 1.0, w - 4.0, 1.0, WHITE, 0xB0);
    stroke_rrect(pm, x + 0.5, y + off + 0.5, w - 1.0, h - 1.0, 2.5, [70, 72, 78], 0x90, 1.0);
    glyph(pm, kind, x + w / 2.0, y + off + h / 2.0 + 1.0, 17.0, WHITE, 0x90);
    glyph(pm, kind, x + w / 2.0, y + off + h / 2.0, 17.0, [36, 38, 44], 255);
}

fn reel_scene(f: &mut Fonts, s: &mut Pixmap, pal: &Pal, d: &Track) -> Option<Pixmap> {
    // the faceplate: brushed aluminium above, black below
    vg(s, 0.0, 0.0, 800.0, 300.0, 0.0, &[(0.0, [214, 217, 222], 255), (1.0, [168, 172, 178], 255)]);
    brushed(s, 0.0, 0.0, 800.0, 300.0, 0.10, 73, false);
    vg(s, 0.0, 300.0, 800.0, 180.0, 0.0, &[(0.0, [40, 41, 44], 255), (1.0, [22, 23, 25], 255)]);
    grain(s, 0.0, 300.0, 800.0, 180.0, 0.07, 79);
    rect(s, 0.0, 298.0, 800.0, 1.0, WHITE, 0x90);
    rect(s, 0.0, 299.0, 800.0, 2.0, BLACK, 0xA0);
    // the reel tables and the shadow each reel throws
    for (cx, cy) in R_REELS {
        let (cx, cy) = (cx as f32, cy as f32);
        circle(s, cx + 3.0, cy + 7.0, R_R + 3.0, BLACK, 0x48);
        circle(s, cx + 2.0, cy + 4.0, R_R + 1.0, BLACK, 0x40);
        ball(s, cx, cy, 40.0, [90, 92, 96], [50, 52, 56], [24, 25, 27]);
    }
    // the head block between them: a cover, three heads, the capstan and its pinch roller
    fx::shadow(s, 250.0, 250.0, 152.0, 44.0, 6.0, 0.0, 4.0, 8.0, 0.0, [0, 0, 0, 0x80]);
    vg(s, 250.0, 250.0, 152.0, 44.0, 6.0, &[(0.0, [70, 72, 76], 255), (1.0, [34, 35, 38], 255)]);
    rect(s, 254.0, 251.0, 144.0, 1.0, WHITE, 0x40);
    for hx in [282.0, 314.0, 346.0] {
        fx::shadow(s, hx, 257.0, 18.0, 24.0, 4.0, 0.0, 2.0, 3.0, 0.0, [0, 0, 0, 0x90]);
        hg(s, hx, 257.0, 18.0, 24.0, 4.0, &[(0.0, [120, 124, 130], 255), (0.4, [250, 251, 253], 255), (1.0, [130, 134, 140], 255)]);
        rect(s, hx + 8.5, 259.0, 1.0, 20.0, [30, 30, 34], 0xE0);
    }
    circle(s, 381.0, 282.0, 12.0, BLACK, 0x80);
    ball(s, 380.0, 280.0, 11.0, [70, 70, 74], [28, 28, 30], [8, 8, 9]);
    ball(s, 380.0, 280.0, 3.6, [220, 222, 226], [150, 154, 160], [80, 84, 90]);
    ball(s, 380.0, 262.5, 4.5, WHITE, [200, 204, 210], [100, 104, 110]);
    for gx in [228.0, 424.0] {
        circle(s, gx + 1.5, 262.0, 10.0, BLACK, 0x60);
        ball(s, gx, 259.0, 9.0, WHITE, [198, 202, 208], [104, 108, 114]);
        circle(s, gx, 259.0, 2.5, [50, 52, 56], 255);
    }
    // a counter and the maker's plate on the right of the faceplate
    fill_rrect(s, 612.0, 244.0, 92.0, 36.0, 4.0, [8, 8, 9], 255);
    fx::inner(s, 612.0, 244.0, 92.0, 36.0, 4.0, 0.0, 2.0, 4.0, [0, 0, 0, 0xC0]);
    let etch: Rgb = [66, 68, 74];
    tx(f, s, LEG, 8.5, 1.2, "TAPE COUNTER", 614.0, 232.0, etch);
    tx(f, s, LEG, 15.0, 3.0, "PERCH", 614.0, 196.0, etch);
    tx(f, s, LEG, 8.5, 1.4, "RT-7  STEREO TAPE DECK", 614.0, 214.0, etch);
    for (sx, sy) in [(14.0, 14.0), (786.0, 286.0), (14.0, 286.0), (326.0, 14.0)] {
        screw(s, sx, sy, 5.0, sx + sy, [170, 174, 180]);
    }

    // below: the meters, legends, and the song on label tape
    let silk: Rgb = [176, 178, 184];
    for m in VU {
        vu_face(f, s, m);
    }
    for (name, z) in REEL_KEYS {
        let kx = z[0] + z[2] / 2.0;
        match name {
            "shuffle" => {
                legend(f, s, "SHUFFLE", kx, z[1] + 4.0, 9.0, silk);
                legend(f, s, "ON", kx + 30.0, z[1] + 22.0, 8.0, silk);
                legend(f, s, "OFF", kx + 30.0, z[1] + 72.0, 8.0, silk);
            }
            "repeat" => {
                legend(f, s, "REPEAT", kx, z[1] + 4.0, 9.0, silk);
                legend(f, s, "ALL", kx + 30.0, z[1] + 22.0, 8.0, silk);
                legend(f, s, "1", kx + 30.0, z[1] + 47.0, 8.0, silk);
                legend(f, s, "OFF", kx + 30.0, z[1] + 72.0, 8.0, silk);
            }
            "library" => legend(f, s, "REELS", kx, z[1] + 54.0, 9.0, silk),
            "style" => legend(f, s, "FORMAT", kx, z[1] + 54.0, 9.0, silk),
            _ => {}
        }
    }
    if let Some(t) = dymo(f, d.title, 28.0, [24, 24, 26], 300.0) {
        let tw_ = t.width() as f32;
        stick(s, &t, 26.0 + tw_ / 2.0, 424.0, -0.8);
        if !d.artist.is_empty() {
            if let Some(a) = dymo(f, d.artist, 24.0, tape_for(pal.accent), 270.0) {
                let aw = a.width() as f32;
                if 26.0 + tw_ + 14.0 + aw < 596.0 {
                    stick(s, &a, 26.0 + tw_ + 14.0 + aw / 2.0, 426.0, 0.9);
                } else {
                    stick(s, &a, 30.0 + aw / 2.0, 456.0, 0.6);
                }
            }
        }
    }
    reel_sheen()
}

#[allow(clippy::too_many_arguments)]
fn reel_live(f: &mut Fonts, ui: &Ui, w: &Widget, d: &Track, pm: &mut Pixmap, st: &mut State, cover: Option<&Pixmap>, now: Instant) {
    let id = cover.map(fx::image_id).unwrap_or(2) ^ 0x7EE1;
    if st.tex.as_ref().is_none_or(|(k, ..)| *k != id) {
        st.tex = reel_tex(cover).map(|t| (id, t, Vec::new()));
    }
    let (r0, r1) = R_PACK;
    let fr = if d.live { d.frac } else { 0.0 };
    let pack = |t: f32| (r0 * r0 + t * (r1 * r1 - r0 * r0)).sqrt();
    let radii = [pack(1.0 - fr), pack(fr)];
    let v = if d.playing { 150.0 } else { 0.0 };
    st.spins[0].step(now, v / radii[0], 5.0);
    st.spins[1].step(now, v / radii[1], 5.0);
    st.settling = !d.playing && (st.spins[0].omega > 0.0 || st.spins[1].omega > 0.0);
    // the tape: off the left pack, round a guide, past the heads, round the other guide, onto the right
    let tape: Rgb = [70, 44, 30];
    let guides = [(228.0f32, 259.0f32), (424.0, 259.0)];
    for i in 0..2 {
        let (cx, cy) = (R_REELS[i].0 as f32, R_REELS[i].1 as f32);
        let (gx, gy) = guides[i];
        let (dx, dy) = (gx - cx, gy - cy);
        let dist = (dx * dx + dy * dy).sqrt();
        let base = dy.atan2(dx);
        let off = (radii[i] / dist).clamp(-1.0, 1.0).acos();
        // leave the pack on its outer side
        let a = if i == 0 { base + off } else { base - off };
        let (tx_, ty) = (cx + radii[i] * a.cos(), cy + radii[i] * a.sin());
        let ge = if i == 0 { (gx - 8.6, gy + 2.0) } else { (gx + 8.6, gy + 2.0) };
        line(pm, &[(tx_, ty), ge], tape, 255, 2.4);
        line(pm, &[(tx_ - 0.6, ty - 0.6), (ge.0 - 0.6, ge.1 - 0.6)], [150, 104, 72], 0xA0, 0.8);
    }
    line(pm, &[(228.0, 268.0), (424.0, 268.0)], tape, 255, 2.4);
    line(pm, &[(228.0, 267.2), (424.0, 267.2)], [150, 104, 72], 0xA0, 0.8);
    // the packs, then the flanges turning over them, then the light on the metal
    for i in 0..2 {
        let (cx, cy) = R_REELS[i];
        tape_pack(pm, cx as f32, cy as f32, radii[i], 42.0);
        if let Some((_, tex, _)) = &st.tex {
            spin_over(pm, tex, cx, cy, st.spins[i].angle);
        }
        if let Some(sheen) = &st.aux {
            over(pm, sheen, cx - R_SIZE as i32 / 2, cy - R_SIZE as i32 / 2);
        }
    }
    // the counter
    let n = (d.pos.max(0.0) * 1.5) as u32 % 1000;
    for (i, dg) in [n / 100, n / 10 % 10, n % 10].iter().enumerate() {
        let x = 619.0 + i as f32 * 27.0;
        vg(pm, x, 249.0, 24.0, 26.0, 1.0, &[(0.0, [120, 120, 116], 255), (0.3, [246, 246, 240], 255), (0.7, [246, 246, 240], 255), (1.0, [120, 120, 116], 255)]);
        tx_center(f, pm, FILE | 2, 17.0, 0.0, &dg.to_string(), x + 12.0, 253.0, [18, 18, 20]);
    }
    // the meters ride the music
    for (i, m) in VU.iter().enumerate() {
        let lv = if !d.playing {
            0.0
        } else if w.values.is_empty() {
            let t = now.saturating_duration_since(ui.started).as_secs_f32();
            0.5 + 0.22 * (t * 7.0 + i as f32 * 1.7).sin() + 0.12 * (t * 13.0 + i as f32).sin()
        } else {
            let n = 8;
            let pick = if i == 0 { [0, 1, 2, 4] } else { [1, 3, 5, 6] };
            (pick.iter().map(|b| crate::render::band(&w.values, *b, n)).sum::<f32>() / 4.0 * 1.25).min(1.0)
        };
        vu_needle(pm, *m, lv);
    }
    // keys and switches
    for (name, z) in REEL_KEYS {
        let touched = held(ui, z);
        let kx = z[0] + z[2] / 2.0;
        match name {
            "prev" | "play" | "next" | "pause" => {
                let latched = match name {
                    "play" => d.playing,
                    "pause" => d.live && !d.playing,
                    _ => false,
                };
                let kind = if name == "pause" { "stop" } else { name };
                metal_key(pm, z[0] + 5.0, z[1] + 20.0, z[2] - 10.0, 62.0, kind, touched || latched);
                let lamp: Option<Rgb> = match name {
                    "play" => Some([90, 240, 120]),
                    "pause" => Some([255, 176, 40]),
                    _ => None,
                };
                if let Some(c) = lamp {
                    led(pm, kx, z[1] + 9.0, 3.4, c, latched);
                }
            }
            "shuffle" => bat_switch(pm, kx - 8.0, z[1] + 56.0, if active(w, "shuffle") { 1.0 } else { -1.0 }),
            "repeat" => bat_switch(pm, kx - 8.0, z[1] + 56.0, match w.repeat.as_str() {
                "all" => 1.0,
                "one" => 0.0,
                _ => -1.0,
            }),
            _ => {
                let ky = z[1] + 28.0;
                fx::shadow(pm, kx - 20.0, ky - 20.0, 40.0, 40.0, 20.0, 0.0, 3.0, 6.0, 0.0, [0, 0, 0, 0x90]);
                metal_button(pm, kx, ky, 18.0, touched);
            }
        }
    }
}
