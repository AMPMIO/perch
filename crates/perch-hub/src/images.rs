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
    let img = upright(&bytes)?;
    let img = if ip.cover {
        cover(img)
    } else {
        let max = ip.max.unwrap_or(320).clamp(16, 800);
        if img.width() > max || img.height() > max { img.resize(max, max, FilterType::Triangle) } else { img }
    };
    let img = DynamicImage::ImageRgb8(img.to_rgb8());
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(b64.encode(out.into_inner()))
}

/// Decode, turned the way the camera meant (phones store portraits sideways and say so in the
/// EXIF orientation tag).
fn upright(bytes: &[u8]) -> Result<DynamicImage, String> {
    use image::{ImageDecoder, ImageReader};
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    let mut dec = reader.into_decoder().map_err(|e| e.to_string())?;
    let orientation = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(dec).map_err(|e| e.to_string())?;
    img.apply_orientation(orientation);
    Ok(img)
}

/// The Car Thing's screen.
const SCREEN: (u32, u32) = (800, 480);
/// How much taller than the screen a photo may stay, so the photo frame has room to pan.
const PAN: u32 = 640;

/// A photo for the whole screen: scaled to cover it (never up), then cropped to at most
/// 800 x 640, or 1067 wide for a panorama. Portraits keep a band around the upper middle,
/// where faces usually are.
fn cover(img: DynamicImage) -> DynamicImage {
    let (w, h) = (img.width().max(1), img.height().max(1));
    let k = (SCREEN.0 as f32 / w as f32).max(SCREEN.1 as f32 / h as f32).min(1.0);
    let img = if k < 1.0 {
        img.resize_exact(((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1), FilterType::Triangle)
    } else {
        img
    };
    let (w, h) = (img.width(), img.height());
    let (cw, ch) = (w.min(SCREEN.0 * 4 / 3), h.min(PAN));
    let x = (w - cw) / 2;
    let y = ((h - ch) as f32 * 0.4) as u32;
    img.crop_imm(x, y, cw, ch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_portrait_covers_the_screen_upright() {
        // a 600 x 800 portrait: as wide as the screen, cropped to 640 tall
        let img = DynamicImage::new_rgb8(1200, 1600);
        let out = cover(img);
        assert_eq!((out.width(), out.height()), (800, 640));
        // a landscape 4:3 fills the width and keeps its 600 rows
        let out = cover(DynamicImage::new_rgb8(4032, 3024));
        assert_eq!((out.width(), out.height()), (800, 600));
        // small pictures are never blown up
        let out = cover(DynamicImage::new_rgb8(400, 300));
        assert_eq!((out.width(), out.height()), (400, 300));
    }

    /// PERCH_TEST_PHOTO=<a phone portrait stored sideways> cargo test -p perch-hub upright
    #[test]
    fn upright_follows_the_exif_orientation() {
        let Ok(p) = std::env::var("PERCH_TEST_PHOTO") else { return };
        let img = upright(&std::fs::read(p).unwrap()).unwrap();
        assert!(img.height() > img.width(), "{}x{}", img.width(), img.height());
    }
}
