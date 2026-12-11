//! Push-to-talk transcription. The device streams mono 16-bit PCM while Back is held; when
//! the stream ends we write a WAV and run whisper.cpp's `whisper-cli` on it, locally.
//!
//!   brew install whisper-cpp
//!   scripts/macos/get-whisper-model.sh      (downloads ggml-small.en-q5_1.bin, ~180 MB)

use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Instant;

use perch_proto::Voice;

use crate::config::VoiceCfg;
use crate::hub::Ev;

fn expand(p: &str) -> PathBuf {
    match (p.strip_prefix("~/"), std::env::var("HOME")) {
        (Some(rest), Ok(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(p),
    }
}

fn find_whisper(cfg: &VoiceCfg) -> Option<PathBuf> {
    if !cfg.whisper.is_empty() && cfg.whisper != "auto" {
        return Some(expand(&cfg.whisper));
    }
    let path = std::env::var("PATH").unwrap_or_default();
    let mut dirs: Vec<PathBuf> = path.split(':').map(PathBuf::from).collect();
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    for d in dirs {
        for name in ["whisper-cli", "whisper-cpp"] {
            let p = d.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn wav(pcm: &[u8], rate: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(44 + pcm.len());
    let le32 = |v: u32| v.to_le_bytes();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&le32(36 + pcm.len() as u32));
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&le32(16));
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&le32(rate));
    out.extend_from_slice(&le32(rate * 2));
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&le32(pcm.len() as u32));
    out.extend_from_slice(pcm);
    out
}

/// Scale quiet recordings up towards full range (at most 8x).
fn normalise(pcm: &mut [u8]) {
    let peak = pcm.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]).unsigned_abs()).max().unwrap_or(0) as f32;
    if peak < 1.0 {
        return;
    }
    let g = (29000.0 / peak).min(8.0);
    if g <= 1.05 {
        return;
    }
    for c in pcm.chunks_exact_mut(2) {
        let v = (i16::from_le_bytes([c[0], c[1]]) as f32 * g).clamp(-32767.0, 32767.0) as i16;
        c.copy_from_slice(&v.to_le_bytes());
    }
}

fn clean(text: &str) -> String {
    let mut s = String::new();
    for line in text.lines() {
        let l = line.trim();
        // whisper marks silence/noise as [BLANK_AUDIO], (music), *coughs* ...
        if l.is_empty() || (l.starts_with('[') && l.ends_with(']')) || (l.starts_with('(') && l.ends_with(')')) {
            continue;
        }
        if !s.is_empty() {
            s.push(' ');
        }
        s.push_str(l);
    }
    s.trim().trim_matches('"').to_string()
}

pub fn transcribe(cfg: &VoiceCfg, stream: &str, mut pcm: Vec<u8>, rate: u32) -> Result<String, String> {
    if pcm.len() < (rate as usize) * 2 * 3 / 10 {
        return Err("Too short — hold Back while you talk".into());
    }
    let bin = find_whisper(cfg).ok_or("Speech needs whisper.cpp: brew install whisper-cpp")?;
    let model = expand(&cfg.model);
    if !model.is_file() {
        return Err(format!("Whisper model missing: {}", model.display()));
    }
    normalise(&mut pcm);
    let path = std::env::temp_dir().join(format!("perch-voice-{stream}.wav"));
    std::fs::write(&path, wav(&pcm, rate)).map_err(|e| e.to_string())?;
    let out = Command::new(&bin)
        .arg("-m")
        .arg(&model)
        .arg("-f")
        .arg(&path)
        .args(["-nt", "-np", "-l", &cfg.language, "-t", "4"])
        .output()
        .map_err(|e| format!("{}: {e}", bin.display()));
    let _ = std::fs::remove_file(&path);
    let out = out?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("whisper failed: {}", err.lines().last().unwrap_or("")));
    }
    let text = clean(&String::from_utf8_lossy(&out.stdout));
    if text.is_empty() {
        Err("Didn't catch that".into())
    } else {
        Ok(text)
    }
}

/// Transcribe off the router thread; the result comes back as `Ev::Voice` carrying `base`'s
/// routing (request / via) with the text or error filled in.
pub fn spawn(cfg: VoiceCfg, base: Voice, pcm: Vec<u8>, rate: u32, tx: Sender<Ev>) {
    thread::spawn(move || {
        let t0 = Instant::now();
        let secs = pcm.len() as f32 / 2.0 / rate as f32;
        let res = transcribe(&cfg, &base.stream, pcm, rate);
        eprintln!("perch-hub: voice {} ({}): {secs:.1}s audio -> {:?} in {:.2}s", base.stream, base.via, res, t0.elapsed().as_secs_f32());
        let v = match res {
            Ok(text) => Voice { text, ..base },
            Err(error) => Voice { error, ..base },
        };
        let _ = tx.send(Ev::Voice(v));
    });
}
