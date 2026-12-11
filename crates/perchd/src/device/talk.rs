//! Push-to-talk: while Back is held, capture the Car Thing's PDM mic array with `arecord`
//! (ships with the stock OS), mix the four mics down to mono, and hand 100 ms chunks to the
//! main loop, which streams them to the hub as `audio` messages.

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Instant;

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
    pub seq: u32,
    pub started: Instant,
}

impl Talk {
    pub fn start(stream: String, screen: String, tx: Sender<Ev>) -> std::io::Result<Talk> {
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
        Ok(Talk { child, stream, screen, seq: 0, started: Instant::now() })
    }

    pub fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Talk {
    fn drop(&mut self) {
        self.stop();
    }
}
