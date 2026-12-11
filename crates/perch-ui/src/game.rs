//! The easter egg: Breakout, with the knob as the paddle. Press About seven times in the Car
//! Thing's Settings (or `perch show device/game`). Press launches and pauses, Back leaves.

use std::time::Instant;

use tiny_skia::Pixmap;

use crate::draw::*;
use crate::state::Ui;
use crate::text::{Fonts, BOLD, SANS};
use crate::{H, W};

pub const GAME: &str = "device/game";

const LEFT: f32 = 20.0;
const RIGHT: f32 = 700.0; // the knob covers the top right, so the field stops short of it
const TOP: f32 = 64.0;
const PADDLE_Y: f32 = 446.0;
const PADDLE_W: f32 = 112.0;
const BALL_R: f32 = 7.0;
const COLS: usize = 10;
const ROWS: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Ready,
    Playing,
    Paused,
    Over,
}

#[derive(Clone, Debug)]
pub struct Game {
    pub phase: Phase,
    pub paddle: f32,
    pub target: f32,
    pub ball: (f32, f32),
    pub vel: (f32, f32),
    pub bricks: Vec<bool>,
    pub score: u32,
    pub lives: u32,
    pub level: u32,
    pub last: Instant,
    pub best_before: u32,
}

impl Game {
    pub fn new(best: u32, now: Instant) -> Game {
        let mid = (LEFT + RIGHT) / 2.0;
        Game { phase: Phase::Ready, paddle: mid, target: mid, ball: (mid, PADDLE_Y - BALL_R - 2.0), vel: (0.0, 0.0), bricks: vec![true; COLS * ROWS], score: 0, lives: 3, level: 1, last: now, best_before: best }
    }

    fn speed(&self) -> f32 {
        360.0 + 40.0 * (self.level as f32 - 1.0)
    }

    fn launch(&mut self) {
        let s = self.speed();
        self.vel = (s * 0.45, -s * 0.89);
        self.phase = Phase::Playing;
    }

    fn brick_rect(i: usize) -> [f32; 4] {
        let (c, r) = (i % COLS, i / COLS);
        let bw = (RIGHT - LEFT - 6.0 * (COLS as f32 - 1.0)) / COLS as f32;
        [LEFT + c as f32 * (bw + 6.0), TOP + 30.0 + r as f32 * 24.0, bw, 18.0]
    }

    /// Advance the world to `now`. Returns true when the game just ended.
    pub fn step(&mut self, now: Instant) -> bool {
        let dt = now.saturating_duration_since(self.last).as_secs_f32().min(0.05);
        self.last = now;
        self.paddle += (self.target - self.paddle) * (1.0 - (-dt * 18.0).exp());
        if self.phase != Phase::Playing {
            if self.phase == Phase::Ready {
                self.ball = (self.paddle, PADDLE_Y - BALL_R - 2.0);
            }
            return false;
        }
        // small sub-steps so the ball can't tunnel through a brick
        let n = 4;
        for _ in 0..n {
            let (mut x, mut y) = self.ball;
            let (mut vx, mut vy) = self.vel;
            x += vx * dt / n as f32;
            y += vy * dt / n as f32;
            if x < LEFT + BALL_R {
                x = LEFT + BALL_R;
                vx = vx.abs();
            }
            if x > RIGHT - BALL_R {
                x = RIGHT - BALL_R;
                vx = -vx.abs();
            }
            if y < TOP + BALL_R {
                y = TOP + BALL_R;
                vy = vy.abs();
            }
            // the paddle: where it hits sets the angle
            if vy > 0.0 && y + BALL_R >= PADDLE_Y && y + BALL_R <= PADDLE_Y + 14.0 && (x - self.paddle).abs() <= PADDLE_W / 2.0 + BALL_R {
                let k = ((x - self.paddle) / (PADDLE_W / 2.0)).clamp(-1.0, 1.0);
                let s = self.speed();
                let a = k * 1.05; // radians off vertical
                vx = s * a.sin();
                vy = -s * a.cos();
                y = PADDLE_Y - BALL_R;
            }
            for i in 0..self.bricks.len() {
                if !self.bricks[i] {
                    continue;
                }
                let [bx, by, bw, bh] = Game::brick_rect(i);
                if x + BALL_R > bx && x - BALL_R < bx + bw && y + BALL_R > by && y - BALL_R < by + bh {
                    self.bricks[i] = false;
                    self.score += 10 * (ROWS - i / COLS) as u32;
                    let over_x = (x - (bx + bw / 2.0)).abs() / (bw / 2.0);
                    let over_y = (y - (by + bh / 2.0)).abs() / (bh / 2.0);
                    if over_x > over_y {
                        vx = -vx;
                    } else {
                        vy = -vy;
                    }
                    break;
                }
            }
            self.ball = (x, y);
            self.vel = (vx, vy);
            if y > H as f32 + 20.0 {
                self.lives = self.lives.saturating_sub(1);
                if self.lives == 0 {
                    self.phase = Phase::Over;
                    return true;
                }
                self.phase = Phase::Ready;
                return false;
            }
        }
        if self.bricks.iter().all(|b| !b) {
            self.level += 1;
            self.bricks = vec![true; COLS * ROWS];
            self.phase = Phase::Ready;
        }
        false
    }
}

impl Ui {
    pub fn game_open(&mut self, now: Instant) {
        self.close_radial();
        self.game = Some(Game::new(self.prefs.game_best, now));
    }

    /// Keys while playing. Returns true when the key was the game's.
    pub fn game_key(&mut self, k: crate::state::Key, now: Instant) -> bool {
        use crate::state::Key;
        let Some(g) = self.game.as_mut() else { return false };
        match k {
            Key::Knob(d) => g.target = (g.target + d.signum() as f32 * 34.0).clamp(LEFT + PADDLE_W / 2.0, RIGHT - PADDLE_W / 2.0),
            Key::Tap(x, _) => g.target = x.clamp(LEFT + PADDLE_W / 2.0, RIGHT - PADDLE_W / 2.0),
            Key::Press => match g.phase {
                Phase::Ready => g.launch(),
                Phase::Playing => g.phase = Phase::Paused,
                Phase::Paused => g.phase = Phase::Playing,
                Phase::Over => *g = Game::new(self.prefs.game_best, now),
            },
            Key::Back => self.game = None,
            _ => {}
        }
        true
    }

    /// Run the game's clock; keep the best score.
    pub fn game_tick(&mut self, now: Instant) {
        let Some(g) = self.game.as_mut() else { return };
        if g.step(now) && g.score > self.prefs.game_best {
            self.prefs.game_best = g.score;
            self.prefs_dirty = true;
            self.flash = Some((format!("New best: {}", g.score), false, now));
        }
    }
}

pub fn draw(f: &mut Fonts, ui: &Ui, pm: &mut Pixmap, _now: Instant) {
    let Some(g) = &ui.game else { return };
    let t = &ui.theme;
    rect(pm, 0.0, 0.0, W as f32, H as f32, t.bg, 255);
    // walls
    rect(pm, LEFT - 3.0, TOP, 3.0, H as f32 - TOP, t.line, 255);
    rect(pm, RIGHT, TOP, 3.0, H as f32 - TOP, t.line, 255);
    rect(pm, LEFT - 3.0, TOP - 3.0, RIGHT - LEFT + 6.0, 3.0, t.line, 255);
    let rows = [t.err, t.warn, t.accent, t.ok, [90, 200, 250], [124, 156, 255]];
    for (i, alive) in g.bricks.iter().enumerate() {
        if *alive {
            let [x, y, w, h] = Game::brick_rect(i);
            fill_rrect(pm, x, y, w, h, 4.0, rows[i / COLS], 255);
        }
    }
    fill_rrect(pm, g.paddle - PADDLE_W / 2.0, PADDLE_Y, PADDLE_W, 12.0, 6.0, t.text, 255);
    circle(pm, g.ball.0, g.ball.1, BALL_R, t.text, 255);
    // score along the top, the rest beside the field
    f.draw(pm, BOLD, 22.0, &format!("{}", g.score), LEFT, 44.0, t.text);
    f.draw(pm, SANS, 15.0, &format!("level {} · {}", g.level, "● ".repeat(g.lives as usize).trim_end()), LEFT + 90.0, 42.0, t.dim);
    let best = ui.prefs.game_best.max(g.score);
    f.draw(pm, SANS, 15.0, &format!("best {best}"), RIGHT - 120.0, 42.0, t.dim);
    let (cx, cy) = ((LEFT + RIGHT) / 2.0, 300.0);
    let msg = match g.phase {
        Phase::Ready if g.score == 0 && g.level == 1 => Some(("BREAKOUT", "Turn the knob to move · press to launch · Back to leave")),
        Phase::Ready => Some(("", "Press to launch")),
        Phase::Paused => Some(("PAUSED", "Press to go on")),
        Phase::Over => Some(("GAME OVER", "Press to play again · Back to leave")),
        Phase::Playing => None,
    };
    if let Some((big, small)) = msg {
        if !big.is_empty() {
            f.centered(pm, t.display, 48.0, big, cx, cy, t.text);
        }
        f.centered(pm, SANS, 17.0, small, cx, cy + 36.0, t.dim);
    }
    let _ = W;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_ball_breaks_bricks_and_falls() {
        let t0 = Instant::now();
        let mut g = Game::new(0, t0);
        g.launch();
        let mut t = t0;
        for _ in 0..600 {
            t += Duration::from_millis(16);
            g.target = g.ball.0; // a perfect player
            g.paddle = g.ball.0;
            g.step(t);
        }
        assert!(g.score > 0, "no bricks broken");
        assert!(g.lives == 3, "a perfect paddle lost a ball");
    }
}
