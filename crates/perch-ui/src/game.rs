//! The easter egg: TUBE RUNNER, a tube shooter made for the knob. You ride the rim of a tube;
//! things crawl up its lanes from the far end. Turn the knob to circle the rim, press to fire
//! down your lane, a top button for one smart bomb per level, Back to pause or leave. Clear a
//! wave and you warp to the next, in a new shape. Press About seven times in the Car Thing's
//! Settings (or `perch show device/game`).

use std::f32::consts::TAU;
use std::time::Instant;

use tiny_skia::Pixmap;

use crate::draw::*;
use crate::state::Ui;
use crate::text::{Fonts, BOLD, SANS};
use crate::theme::Rgb;
use crate::{H, W};

pub const GAME: &str = "device/game";

/// Lanes around the tube.
pub const LANES: usize = 16;
/// The tube's centre and size: left of the knob, the full height.
const CX: f32 = 300.0;
const CY: f32 = 248.0;
const R: f32 = 196.0;
/// How small the far end is.
const FAR: f32 = 0.14;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Ready,
    Playing,
    Paused,
    Warp,
    Dying,
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Crawls straight up its lane.
    Crawler,
    /// Hops to the next lane now and then.
    Flipper,
    /// Fast and straight.
    Dart,
}

#[derive(Clone, Debug)]
pub struct Enemy {
    pub kind: Kind,
    pub lane: usize,
    /// 0 = the far end, 1 = the rim.
    pub z: f32,
    pub next_hop: f32,
}

#[derive(Clone, Debug)]
pub struct Game {
    pub phase: Phase,
    pub lane: usize,
    pub shots: Vec<(usize, f32)>,
    pub enemies: Vec<Enemy>,
    pub score: u32,
    pub lives: u32,
    pub level: u32,
    pub to_spawn: u32,
    pub spawn_in: f32,
    pub bomb: bool,
    /// Seconds into the current warp or death.
    pub t: f32,
    /// A flash when the bomb goes off.
    pub zap: f32,
    pub last: Instant,
    seed: u32,
}

/// The rim's shape for a level: point `i` of `LANES`, on a unit scale.
fn rim(level: u32, i: usize) -> (f32, f32) {
    let i = i % LANES;
    let a = i as f32 / LANES as f32 * TAU - TAU / 4.0;
    let r = match (level.max(1) - 1) % 5 {
        0 => 1.0,                                                                       // circle
        1 => (TAU / 16.0).cos() / (((a + TAU / 4.0).rem_euclid(TAU / 8.0)) - TAU / 16.0).cos(), // octagon
        2 => 0.86 / a.cos().abs().max(a.sin().abs()),                                    // square
        3 => if i % 2 == 0 { 1.0 } else { 0.62 },                                       // star
        _ => 0.86 + 0.14 * (4.0 * a).cos(),                                             // flower
    };
    (a.cos() * r, a.sin() * r)
}

fn scale(z: f32) -> f32 {
    // 1 at the rim, FAR at the far end, closing in faster towards the far end like a real tube
    1.0 / (1.0 + (1.0 / FAR - 1.0) * (1.0 - z.clamp(0.0, 1.6)))
}

/// Screen position of lane edge `i` at depth `z`.
fn edge(level: u32, i: usize, z: f32) -> (f32, f32) {
    let (x, y) = rim(level, i);
    let s = scale(z);
    (CX + x * R * s, CY + y * R * s)
}

/// The middle of lane `l` at depth `z`.
fn mid(level: u32, l: usize, z: f32) -> (f32, f32) {
    let (a, b) = (edge(level, l, z), edge(level, l + 1, z));
    ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
}

impl Game {
    pub fn new(now: Instant) -> Game {
        let seed = 0x9e37_79b9 ^ (now.elapsed().subsec_nanos() | 1);
        let mut g = Game { phase: Phase::Ready, lane: LANES / 4 * 3, shots: Vec::new(), enemies: Vec::new(), score: 0, lives: 3, level: 1, to_spawn: 0, spawn_in: 1.0, bomb: true, t: 0.0, zap: 0.0, last: now, seed };
        g.start_level();
        g
    }

    fn rand(&mut self) -> f32 {
        // xorshift: plenty for where things come from
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed % 10_000) as f32 / 10_000.0
    }

    fn start_level(&mut self) {
        self.to_spawn = 8 + 4 * self.level;
        self.spawn_in = 1.2;
        self.enemies.clear();
        self.shots.clear();
        self.bomb = true;
    }

    fn fire(&mut self) {
        if self.shots.len() < 6 {
            self.shots.push((self.lane, 1.0));
        }
    }

    fn smart_bomb(&mut self) {
        if self.bomb && self.phase == Phase::Playing {
            self.bomb = false;
            self.score += 50 * self.enemies.len() as u32;
            self.enemies.clear();
            self.zap = 0.5;
        }
    }

    /// Advance to `now`. Returns true when the game just ended.
    pub fn step(&mut self, now: Instant) -> bool {
        let dt = now.saturating_duration_since(self.last).as_secs_f32().min(0.05);
        self.last = now;
        self.zap = (self.zap - dt).max(0.0);
        match self.phase {
            Phase::Warp => {
                self.t += dt;
                if self.t > 1.4 {
                    self.level += 1;
                    self.start_level();
                    self.phase = Phase::Playing;
                }
                return false;
            }
            Phase::Dying => {
                self.t += dt;
                if self.t > 1.2 {
                    if self.lives == 0 {
                        self.phase = Phase::Over;
                        return true;
                    }
                    self.enemies.retain(|e| e.z < 0.5);
                    self.shots.clear();
                    self.phase = Phase::Playing;
                }
                return false;
            }
            Phase::Playing => {}
            _ => return false,
        }
        let lv = self.level as f32;
        // new arrivals at the far end
        self.spawn_in -= dt;
        if self.to_spawn > 0 && self.spawn_in <= 0.0 {
            self.to_spawn -= 1;
            self.spawn_in = (1.3 - 0.08 * lv).max(0.4) * (0.6 + self.rand() * 0.8);
            let roll = self.rand();
            let kind = if roll < 0.15 + 0.03 * lv { Kind::Dart } else if roll < 0.55 { Kind::Flipper } else { Kind::Crawler };
            let lane = (self.rand() * LANES as f32) as usize % LANES;
            let hop = 0.8 + self.rand() * 1.2;
            self.enemies.push(Enemy { kind, lane, z: 0.0, next_hop: hop });
        }
        // shots go down the tube
        for s in &mut self.shots {
            s.1 -= dt * 2.4;
        }
        self.shots.retain(|s| s.1 > 0.0);
        // enemies come up it; flippers hop; on the rim they hunt you along it
        let player = self.lane;
        let mut hops = 0u32;
        for e in &mut self.enemies {
            let speed = match e.kind {
                Kind::Crawler => 0.16 + 0.02 * lv,
                Kind::Flipper => 0.19 + 0.025 * lv,
                Kind::Dart => 0.34 + 0.03 * lv,
            };
            if e.z < 1.0 {
                e.z = (e.z + speed * dt).min(1.0);
                if e.kind == Kind::Flipper {
                    e.next_hop -= dt;
                    if e.next_hop <= 0.0 {
                        e.next_hop = 1.1;
                        hops += 1;
                        e.lane = (e.lane + if hops % 2 == 0 { 1 } else { LANES - 1 }) % LANES;
                    }
                }
            } else {
                e.next_hop -= dt;
                if e.next_hop <= 0.0 {
                    e.next_hop = (0.55 - 0.03 * lv).max(0.25);
                    let fwd = (player + LANES - e.lane) % LANES;
                    if fwd != 0 {
                        e.lane = if fwd <= LANES / 2 { (e.lane + 1) % LANES } else { (e.lane + LANES - 1) % LANES };
                    }
                }
            }
        }
        // hits
        let mut i = 0;
        while i < self.shots.len() {
            let (sl, sz) = self.shots[i];
            if let Some(k) = self.enemies.iter().position(|e| e.lane == sl && (e.z - sz).abs() < 0.07) {
                let e = self.enemies.remove(k);
                self.score += match e.kind {
                    Kind::Crawler => 100,
                    Kind::Flipper => 150,
                    Kind::Dart => 250,
                };
                self.shots.remove(i);
            } else {
                i += 1;
            }
        }
        // caught on the rim
        if self.enemies.iter().any(|e| e.z >= 1.0 && e.lane == self.lane) {
            self.lives = self.lives.saturating_sub(1);
            self.phase = Phase::Dying;
            self.t = 0.0;
            return false;
        }
        if self.to_spawn == 0 && self.enemies.is_empty() {
            self.score += 500 * self.level;
            self.phase = Phase::Warp;
            self.t = 0.0;
        }
        false
    }
}

impl Ui {
    pub fn game_open(&mut self, now: Instant) {
        self.close_radial();
        self.game = Some(Game::new(now));
    }

    /// Keys while playing. Returns true when the key was the game's.
    pub fn game_key(&mut self, k: crate::state::Key, now: Instant) -> bool {
        use crate::state::Key;
        if self.radial.is_some() {
            self.close_radial();
        }
        let Some(g) = self.game.as_mut() else { return false };
        match k {
            Key::Knob(d) => {
                if matches!(g.phase, Phase::Playing | Phase::Ready | Phase::Warp) {
                    g.lane = (g.lane + if d > 0 { 1 } else { LANES - 1 }) % LANES;
                }
            }
            // a tap: go to that lane and fire
            Key::Tap(x, y) => {
                let a = (y - CY).atan2(x - CX) + TAU / 4.0;
                g.lane = ((a.rem_euclid(TAU) / TAU * LANES as f32) as usize) % LANES;
                if g.phase == Phase::Playing {
                    g.fire();
                }
            }
            Key::Press => match g.phase {
                Phase::Ready => g.phase = Phase::Playing,
                Phase::Playing => g.fire(),
                Phase::Paused => g.phase = Phase::Playing,
                Phase::Over => *g = Game::new(now),
                _ => {}
            },
            Key::Preset(_) => g.smart_bomb(),
            Key::Back => {
                if g.phase == Phase::Playing {
                    g.phase = Phase::Paused;
                } else {
                    self.game = None;
                }
            }
            _ => {}
        }
        true
    }

    pub fn game_tick(&mut self, now: Instant) {
        let Some(g) = self.game.as_mut() else { return };
        let ended = g.step(now);
        let score = g.score;
        if ended && score > self.prefs.game_best {
            self.prefs.game_best = score;
            self.prefs_dirty = true;
            self.flash = Some((format!("New best: {score}"), false, now));
        }
    }
}

/// A path twice: wide and faint, then thin and bright, for the vector-screen glow.
fn glow_path(pm: &mut Pixmap, pts: &[(f32, f32)], c: Rgb, width: f32) {
    if let Some(p) = polyline(pts) {
        stroke(pm, &p, c, 60, width * 3.0, true);
        stroke(pm, &p, c, 255, width, true);
    }
}

pub fn draw(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, _now: Instant) {
    let Some(g) = &ui.game else { return };
    let t = &ui.theme;
    rect(pm, 0.0, 0.0, W as f32, H as f32, [0, 0, 0], 255);
    if g.zap > 0.0 {
        rect(pm, 0.0, 0.0, W as f32, H as f32, t.text, (g.zap * 160.0) as u8);
    }
    let lv = g.level;
    // the warp: you dive down the tube
    let dive = if g.phase == Phase::Warp { (g.t / 1.4).clamp(0.0, 1.0) * 0.6 } else { 0.0 };
    let pz = |z: f32| z + dive;
    let tube = t.accent;
    let dimmed = [tube[0] / 3, tube[1] / 3, tube[2] / 3];
    for i in 0..LANES {
        let lit = i == g.lane || i == (g.lane + 1) % LANES;
        if let Some(p) = polyline(&[edge(lv, i, pz(0.0)), edge(lv, i, pz(1.0))]) {
            stroke(pm, &p, if lit { tube } else { dimmed }, 255, 1.5, false);
        }
    }
    let ring = |z: f32| -> Vec<(f32, f32)> { (0..=LANES).map(|i| edge(lv, i, pz(z))).collect() };
    glow_path(pm, &ring(1.0), tube, 2.0);
    glow_path(pm, &ring(0.0), dimmed, 1.5);
    glow_path(pm, &[edge(lv, g.lane, pz(1.0)), edge(lv, g.lane + 1, pz(1.0))], t.warn, 3.0);
    // shots
    for (l, z) in &g.shots {
        let (x, y) = mid(lv, *l, *z);
        circle(pm, x, y, 2.0 + 4.0 * scale(*z), t.text, 255);
    }
    // what's coming up the tube
    for e in &g.enemies {
        let (a, b) = (edge(lv, e.lane, e.z), edge(lv, e.lane + 1, e.z));
        let (m, s) = (mid(lv, e.lane, e.z), scale(e.z));
        let inward = |k: f32| (m.0 + (CX - m.0) * k, m.1 + (CY - m.1) * k);
        match e.kind {
            // a bow tie across the lane
            Kind::Crawler => glow_path(pm, &[a, inward(0.12), b, inward(-0.04), a], t.err, 1.2 + s),
            // a chevron pointing at you
            Kind::Flipper => glow_path(pm, &[a, inward(0.16), b, a], t.ok, 1.2 + s),
            Kind::Dart => {
                let r = 4.0 + 10.0 * s;
                glow_path(pm, &[(m.0 - r, m.1), (m.0, m.1 - r), (m.0 + r, m.1), (m.0, m.1 + r), (m.0 - r, m.1)], [190, 120, 255], 1.2 + s);
            }
        }
    }
    // you: a claw on the rim (blinking while you're caught)
    let show_you = match g.phase {
        Phase::Over => false,
        Phase::Dying => (g.t * 10.0) as u32 % 2 == 0,
        _ => true,
    };
    if show_you {
        let (a, b) = (edge(lv, g.lane, pz(1.0)), edge(lv, g.lane + 1, pz(1.0)));
        let m = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let out = ((m.0 - CX) * 0.10, (m.1 - CY) * 0.10);
        glow_path(pm, &[a, (m.0 + out.0, m.1 + out.1), b, (m.0 - out.0 * 0.6, m.1 - out.1 * 0.6), a], t.warn, 2.5);
    }
    // the side panel, clear of the tube and the knob
    let px = 528.0;
    f.draw(pm, SANS, 14.0, "SCORE", px, 300.0, t.dim);
    f.draw(pm, BOLD, 30.0, &g.score.to_string(), px, 334.0, t.text);
    f.draw(pm, SANS, 14.0, &format!("LEVEL {}", g.level), px, 370.0, t.dim);
    f.draw(pm, SANS, 14.0, &format!("BEST {}", ui.prefs.game_best.max(g.score)), px, 392.0, t.dim);
    for k in 0..g.lives {
        let x = px + k as f32 * 24.0;
        glow_path(pm, &[(x, 428.0), (x + 9.0, 414.0), (x + 18.0, 428.0), (x + 9.0, 423.0), (x, 428.0)], t.warn, 1.5);
    }
    if g.bomb {
        f.draw(pm, SANS, 13.0, "Bomb ready · a top button", px, 456.0, t.ok);
    }
    let msg = match g.phase {
        Phase::Ready => Some(("TUBE RUNNER", "Turn the knob to circle the rim. Press to fire. A top button drops the bomb, once a level. Back pauses.")),
        Phase::Paused => Some(("PAUSED", "Press to go on. Back again to leave.")),
        Phase::Over => Some(("GAME OVER", "Press to play again. Back to leave.")),
        _ => None,
    };
    if let Some((big, small)) = msg {
        let sw = f.width(t.display, 40.0, big);
        rect(pm, CX - sw / 2.0 - 16.0, CY - 36.0, sw + 32.0, 54.0, [0, 0, 0], 210);
        f.centered(pm, t.display, 40.0, big, CX, CY + 4.0, t.text);
        for (i, l) in f.wrap(SANS, 15.0, small, 230.0).iter().enumerate() {
            f.draw(pm, SANS, 15.0, l, px, 130.0 + i as f32 * 21.0, t.dim);
        }
    }
    if g.phase == Phase::Warp {
        f.centered(pm, t.display, 30.0, &format!("LEVEL {}", g.level + 1), CX, CY + 10.0, t.text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn playing(t0: Instant) -> Game {
        let mut g = Game::new(t0);
        g.phase = Phase::Playing;
        g.to_spawn = 0;
        g.lane = 0;
        g
    }

    #[test]
    fn a_shot_clears_its_lane_and_the_wave_warps() {
        let t0 = Instant::now();
        let mut g = playing(t0);
        g.enemies.push(Enemy { kind: Kind::Crawler, lane: 0, z: 0.5, next_hop: 9.0 });
        g.fire();
        let mut t = t0;
        for _ in 0..30 {
            t += Duration::from_millis(16);
            g.step(t);
        }
        assert!(g.score >= 100, "the shot missed");
        assert_eq!(g.phase, Phase::Warp);
    }

    #[test]
    fn the_rim_bites() {
        let t0 = Instant::now();
        let mut g = playing(t0);
        g.enemies.push(Enemy { kind: Kind::Crawler, lane: 0, z: 0.99, next_hop: 9.0 });
        let mut t = t0;
        for _ in 0..10 {
            t += Duration::from_millis(16);
            g.step(t);
        }
        assert_eq!(g.lives, 2);
        assert_eq!(g.phase, Phase::Dying);
    }

    #[test]
    fn every_shape_closes() {
        for lv in 1..=5 {
            let (a, b) = (rim(lv, 0), rim(lv, LANES));
            assert!((a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3, "shape {lv} doesn't close");
        }
    }
}
