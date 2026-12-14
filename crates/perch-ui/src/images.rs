//! Decoded images (album art, icons), keyed by id, with a small LRU and a dominant colour
//! per image so screens can tint themselves to the artwork.

use std::collections::{HashMap, VecDeque};

use base64::Engine;
use tiny_skia::Pixmap;

use crate::theme::Rgb;

pub struct Img {
    pub pm: Pixmap,
    pub dominant: Rgb,
}

pub struct Images {
    map: HashMap<String, Img>,
    lru: VecDeque<String>,
    cap: usize,
}

impl Default for Images {
    fn default() -> Self {
        Images { map: HashMap::new(), lru: VecDeque::new(), cap: 32 }
    }
}

impl Images {
    pub fn put_png_b64(&mut self, id: &str, b64: &str) -> Result<(), String> {
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|e| e.to_string())?;
        self.put_png(id, &bytes)
    }

    /// A video frame: JPEG, decoded straight to a pixmap (no dominant colour, it changes anyway).
    pub fn put_jpeg(&mut self, id: &str, bytes: &[u8]) -> Result<(), String> {
        use zune_core::colorspace::ColorSpace;
        use zune_core::options::DecoderOptions;
        let opts = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
        let mut dec = zune_jpeg::JpegDecoder::new_with_options(bytes, opts);
        let rgba = dec.decode().map_err(|e| format!("{e:?}"))?;
        let (w, h) = dec.dimensions().ok_or("jpeg without size")?;
        let size = tiny_skia::IntSize::from_wh(w as u32, h as u32).ok_or("empty jpeg")?;
        let pm = Pixmap::from_vec(rgba, size).ok_or("jpeg size mismatch")?;
        if !self.map.contains_key(id) {
            self.lru.push_back(id.to_string());
        }
        self.map.insert(id.to_string(), Img { pm, dominant: [0, 0, 0] });
        while self.lru.len() > self.cap {
            if let Some(old) = self.lru.pop_front() {
                self.map.remove(&old);
            }
        }
        Ok(())
    }

    /// Forget an image (a photo taken out of the frame).
    pub fn remove(&mut self, id: &str) {
        self.map.remove(id);
        self.lru.retain(|x| x != id);
    }

    pub fn put_png(&mut self, id: &str, bytes: &[u8]) -> Result<(), String> {
        let pm = Pixmap::decode_png(bytes).map_err(|e| e.to_string())?;
        let dominant = dominant(&pm);
        self.lru.retain(|x| x != id);
        self.lru.push_back(id.to_string());
        self.map.insert(id.to_string(), Img { pm, dominant });
        while self.lru.len() > self.cap {
            if let Some(old) = self.lru.pop_front() {
                self.map.remove(&old);
            }
        }
        Ok(())
    }

    /// Ids of every image held.
    pub fn ids(&self) -> Vec<String> {
        self.map.keys().cloned().collect()
    }

    pub fn get(&self, id: &str) -> Option<&Img> {
        self.map.get(id)
    }
}

/// Saturation-weighted average colour, lifted so it reads on a dark background.
fn dominant(pm: &Pixmap) -> Rgb {
    let d = pm.data();
    let (mut r, mut g, mut b, mut wsum) = (0f32, 0f32, 0f32, 0f32);
    let step = ((d.len() / 4) / 4096).max(1) * 4;
    let mut i = 0;
    while i + 3 < d.len() {
        let (pr, pg, pb) = (d[i] as f32, d[i + 1] as f32, d[i + 2] as f32);
        let mx = pr.max(pg).max(pb);
        let mn = pr.min(pg).min(pb);
        let sat = if mx > 0.0 { (mx - mn) / mx } else { 0.0 };
        let w = 0.05 + sat * sat * (mx / 255.0);
        r += pr * w;
        g += pg * w;
        b += pb * w;
        wsum += w;
        i += step;
    }
    if wsum <= 0.0 {
        return [200, 200, 210];
    }
    let mut c = [r / wsum, g / wsum, b / wsum];
    let mx = c[0].max(c[1]).max(c[2]).max(1.0);
    if mx < 170.0 {
        let k = 170.0 / mx;
        c = c.map(|v| (v * k).min(255.0));
    }
    c.map(|v| v as u8)
}
