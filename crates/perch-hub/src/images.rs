//! Normalise any image a module sends (png/jpeg/webp/gif/bmp; bytes or a path) into a
//! downscaled PNG the device can decode cheaply.

use std::io::Cursor;
use std::path::Path;

use base64::Engine;
use image::{imageops::FilterType, DynamicImage, ImageFormat};
use perch_proto::ImagePut;

pub fn normalize(ip: &ImagePut, base: &Path) -> Result<String, String> {
    let b64 = base64::engine::general_purpose::STANDARD;
    let bytes = if !ip.png.is_empty() {
        b64.decode(ip.png.trim()).map_err(|e| e.to_string())?
    } else if !ip.data.is_empty() {
        b64.decode(ip.data.trim()).map_err(|e| e.to_string())?
    } else if !ip.path.is_empty() {
        let p = Path::new(&ip.path);
        let p = if p.is_absolute() { p.to_path_buf() } else { base.join(p) };
        std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?
    } else {
        return Err("needs png, data or path".into());
    };
    let max = ip.max.unwrap_or(320).clamp(16, 800);
    let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
    let img = if img.width() > max || img.height() > max { img.resize(max, max, FilterType::Triangle) } else { img };
    let img = DynamicImage::ImageRgb8(img.to_rgb8());
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(b64.encode(out.into_inner()))
}
