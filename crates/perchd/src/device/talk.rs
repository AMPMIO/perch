//! Push-to-talk: while Back is held, capture the Car Thing's PDM mic array with `arecord`
//! (ships with the stock OS), mix the four mics down to mono, and hand 100 ms chunks to the
//! main loop, which streams them to the hub as `audio` messages.

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

use super::Ev;

pub const RATE: u32 = 16000;
const CHANNELS: usize = 4;
const CHUNK: usize = (RATE / 10) as usize;
/// The PDM mics are quiet (room noise ~120 RMS); this lifts speech into a useful range.
const GAIN: f32 = 6.0;

pub struct Talk {
    child: Child,
    pub stream: String,
    pub screen: String,
    /// The popup being answered, if any.
    pub request: String,
    /// Double-press: keeps going until Back is pressed again.
    pub latched: bool,
    pub seq: u32,
    pub started: Instant,
    /// A call's turn: it ends itself once you stop talking.
    pub auto: bool,
    /// The room's level when nobody talks, how much speech there's been, when it was last loud.
    floor: f32,
    speech: f32,
    loud_at: Option<Instant>,
}

impl Talk {
    pub fn start(stream: String, screen: String, request: String, latched: bool, tx: Sender<Ev>) -> std::io::Result<Talk> {
        let mut child = Command::new("arecord")
            .args(["-q", "-D", "hw:0,0", "-f", "S16_LE", "-r", &RATE.to_string(), "-c", &CHANNELS.to_string(), "-t", "raw"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut out = child.stdout.take().ok_or_else(|| std::io::Error::other("no stdout"))?;
        let id = stream.clone();
        thread::spawn(move || {
            let mut buf = vec![0u8; CHUNK * CHANNELS * 2];
            let mut dc = [0f32; CHANNELS];
            while out.read_exact(&mut buf).is_ok() {
                let mut mono = Vec::with_capacity(CHUNK * 2);
                let mut sum = 0f64;
                for i in 0..CHUNK {
                    let mut acc = 0f32;
                    for (c, d) in dc.iter_mut().enumerate() {
                        let o = (i * CHANNELS + c) * 2;
                        let v = i16::from_le_bytes([buf[o], buf[o + 1]]) as f32;
                        *d = *d * 0.995 + v * 0.005; // strip DC offset
                        acc += v - *d;
                    }
                    let v = (acc / CHANNELS as f32 * GAIN).clamp(-32767.0, 32767.0);
                    sum += (v as f64) * (v as f64);
                    mono.extend_from_slice(&(v as i16).to_le_bytes());
                }
                let rms = (sum / CHUNK as f64).sqrt() as f32;
                let level = (rms / 5000.0).sqrt().min(1.0);
                if tx.send(Ev::Audio { stream: id.clone(), pcm: mono, level }).is_err() {
                    break;
                }
            }
        });
        Ok(Talk { child, stream, screen, request, latched, seq: 0, started: Instant::now(), auto: false, floor: 0.0, speech: 0.0, loud_at: None })
    }

    /// One 100 ms chunk's level, for a call's turn: louder than the room is speech.
    pub fn hear(&mut self, level: f32, now: Instant) {
        if !self.auto {
            return;
        }
        if level > (self.floor + 0.16).max(0.5) {
            self.speech += 0.1;
            self.loud_at = Some(now);
        } else {
            self.floor = if self.floor == 0.0 { level } else { self.floor * 0.9 + level * 0.1 };
        }
    }

    /// A call's turn is over: you spoke and then went quiet for a moment, or never spoke.
    fn done(&self, now: Instant) -> bool {
        if !self.auto {
            return false;
        }
        if self.speech >= 0.4 {
            self.loud_at.is_some_and(|l| now.saturating_duration_since(l) >= Duration::from_millis(1400))
        } else {
            now.saturating_duration_since(self.started) >= Duration::from_secs(12)
        }
    }

    pub fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Back-button gestures: a tap is Back (once it's clear no second tap follows), a hold
/// records until it's let go, a double-tap records until the next press. What a tap and a hold
/// then do is the Buttons page's choice (`Prefs::back_press`, `back_hold`).
#[derive(Default)]
pub struct Ptt {
    down_at: Option<Instant>,
    tap_at: Option<Instant>,
    swallow_up: bool,
    pub talk: Option<Talk>,
    pub count: u32,
    /// Holding Back does something (otherwise a press acts at once).
    pub hold: bool,
    /// Holding Back records, so a double-press keeps the mic on (and a tap waits to be sure).
    pub double: bool,
}

pub enum Act {
    Nothing,
    Back,
    Start { latch: bool },
    Stop,
    /// Stop and throw the recording away (CANCEL on the agent screen).
    Cancel,
}

const HOLD: Duration = Duration::from_millis(450);
const DOUBLE: Duration = Duration::from_millis(320);

impl Ptt {
    pub fn down(&mut self, now: Instant) -> Act {
        if self.talk.as_ref().is_some_and(|t| t.latched) {
            self.swallow_up = true;
            return Act::Stop;
        }
        if self.double && self.tap_at.take().is_some() {
            self.swallow_up = true;
            return Act::Start { latch: true };
        }
        if !self.hold && !self.double {
            // nothing to wait for
            self.swallow_up = true;
            return Act::Back;
        }
        self.down_at = Some(now);
        Act::Nothing
    }

    pub fn up(&mut self, now: Instant) -> Act {
        if std::mem::take(&mut self.swallow_up) {
            return Act::Nothing;
        }
        if self.talk.is_some() {
            return Act::Stop;
        }
        if self.down_at.take().is_some() {
            if !self.double {
                return Act::Back;
            }
            self.tap_at = Some(now);
        }
        Act::Nothing
    }

    pub fn poll(&mut self, now: Instant) -> Act {
        if self.talk.is_none() && self.hold {
            if let Some(d) = self.down_at {
                if now.saturating_duration_since(d) >= HOLD {
                    self.down_at = None;
                    return Act::Start { latch: false };
                }
            }
        }
        if let Some(t) = self.tap_at {
            if now.saturating_duration_since(t) >= DOUBLE {
                self.tap_at = None;
                return Act::Back;
            }
        }
        if let Some(t) = &self.talk {
            if t.done(now) {
                return Act::Stop;
            }
            let cap = if t.latched { 120 } else { 30 };
            if now.saturating_duration_since(t.started) > Duration::from_secs(cap) {
                return Act::Stop;
            }
        }
        Act::Nothing
    }

    /// Something is timing out soon, so the loop should wake up often.
    pub fn pending(&self) -> bool {
        self.down_at.is_some() || self.tap_at.is_some()
    }
}

impl Drop for Talk {
    fn drop(&mut self) {
        self.stop();
    }
}
