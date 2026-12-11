//! Classic Winamp 2.x skins (`.wsz`, a zip of BMPs) for Perch's retro player.
//!
//! Perch ships no skins (they're other people's artwork); users bring their own. This crate
//! pulls the sprite sheets the retro player draws from out of a skin and re-encodes them as
//! PNG, which is what the device accepts. Sprite coordinates are the well-known classic layout
//! (see perch-ui's `skin.rs`).

use std::io::{Cursor, Read};
use std::path::Path;

use image::{ImageFormat, RgbImage};

/// Sheets the retro player uses. `main` is required; the rest fall back to the skin's
/// background showing through.
pub const SHEETS: [&str; 10] = ["main", "titlebar", "cbuttons", "numbers", "nums_ex", "text", "posbar", "volume", "playpaus", "monoster"];
const EXTRA: [&str; 1] = ["shufrep"];

pub struct Skin {
    /// File name without extension.
    pub name: String,
    /// (sheet name, PNG bytes)
    pub sheets: Vec<(String, Vec<u8>)>,
    /// The 24 visualiser colours from viscolor.txt (defaults when missing).
    pub viscolor: Vec<[u8; 3]>,
}

impl Skin {
    pub fn sheet(&self, name: &str) -> Option<&[u8]> {
        self.sheets.iter().find(|(n, _)| n == name).map(|(_, b)| b.as_slice())
    }

    /// viscolor as a 24x1 PNG, so it can travel like any other image.
    pub fn viscolor_png(&self) -> Vec<u8> {
        let mut img = RgbImage::new(24, 1);
        for (i, c) in self.viscolor.iter().take(24).enumerate() {
            img.put_pixel(i as u32, 0, image::Rgb(*c));
        }
        let mut out = Cursor::new(Vec::new());
        let _ = img.write_to(&mut out, ImageFormat::Png);
        out.into_inner()
    }
}

/// Winamp's default visualiser palette (used when a skin has no viscolor.txt).
pub fn default_viscolor() -> Vec<[u8; 3]> {
    let mut v = vec![[0, 0, 0], [24, 33, 41]];
    let ramp: [[u8; 3]; 16] = [
        [239, 49, 16], [206, 41, 16], [214, 90, 0], [214, 102, 0], [214, 115, 0], [198, 123, 8], [222, 165, 24], [214, 181, 33],
        [189, 222, 41], [148, 222, 33], [41, 206, 16], [50, 190, 16], [57, 181, 16], [49, 156, 8], [41, 148, 0], [24, 132, 8],
    ];
    v.extend_from_slice(&ramp);
    v.extend_from_slice(&[[255, 255, 255], [214, 214, 222], [181, 189, 189], [160, 170, 175], [148, 156, 165], [150, 150, 150]]);
    v
}

fn parse_viscolor(text: &str) -> Vec<[u8; 3]> {
    let mut out = Vec::new();
    for line in text.lines() {
        let nums: Vec<u8> = line
            .split(|c: char| !c.is_ascii_digit())
            .filter(|s| !s.is_empty())
            .take(3)
            .filter_map(|s| s.parse::<u16>().ok().map(|v| v.min(255) as u8))
            .collect();
        if nums.len() == 3 {
            out.push([nums[0], nums[1], nums[2]]);
        }
        if out.len() == 24 {
            break;
        }
    }
    if out.len() < 24 {
        let d = default_viscolor();
        out.extend_from_slice(&d[out.len()..]);
    }
    out
}

fn to_png(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let mut out = Cursor::new(Vec::new());
    img.to_rgba8().write_to(&mut out, ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// Read a skin from .wsz bytes.
pub fn from_bytes(name: &str, bytes: &[u8]) -> Result<Skin, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("not a .wsz (zip) file: {e}"))?;
    let mut sheets = Vec::new();
    let mut viscolor = None;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
        if f.is_dir() || f.size() > 4 * 1024 * 1024 {
            continue;
        }
        let path = f.name().replace('\\', "/");
        let base = path.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
        let Some((stem, ext)) = base.rsplit_once('.') else { continue };
        let mut buf = Vec::new();
        if ext == "txt" && stem == "viscolor" {
            f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            viscolor = Some(parse_viscolor(&String::from_utf8_lossy(&buf)));
        } else if (ext == "bmp" || ext == "png") && (SHEETS.contains(&stem) || EXTRA.contains(&stem)) && !sheets.iter().any(|(n, _): &(String, Vec<u8>)| n == stem) {
            f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            match to_png(&buf) {
                Ok(png) => sheets.push((stem.to_string(), png)),
                Err(e) => eprintln!("perch-skin: {name}: {base}: {e}"),
            }
        }
    }
    if !sheets.iter().any(|(n, _)| n == "main") {
        return Err("no main.bmp inside: is this a classic (2.x) skin?".into());
    }
    Ok(Skin { name: name.to_string(), sheets, viscolor: viscolor.unwrap_or_else(default_viscolor) })
}

pub fn load(path: &Path) -> Result<Skin, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    from_bytes(&name, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn bmp(w: u32, h: u32) -> Vec<u8> {
        let img = RgbImage::from_pixel(w, h, image::Rgb([10, 200, 30]));
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, ImageFormat::Bmp).unwrap();
        out.into_inner()
    }

    #[test]
    fn reads_a_minimal_skin() {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let opt = zip::write::SimpleFileOptions::default();
            z.start_file("MySkin/Main.BMP", opt).unwrap();
            z.write_all(&bmp(275, 116)).unwrap();
            z.start_file("MySkin/cbuttons.bmp", opt).unwrap();
            z.write_all(&bmp(136, 36)).unwrap();
            z.start_file("viscolor.txt", opt).unwrap();
            z.write_all(b"0,0,0 // background\n1,2,3\n").unwrap();
            z.finish().unwrap();
        }
        let s = from_bytes("my", buf.get_ref()).unwrap();
        assert!(s.sheet("main").is_some() && s.sheet("cbuttons").is_some());
        assert_eq!(s.viscolor.len(), 24);
        assert_eq!(s.viscolor[1], [1, 2, 3]);
        assert!(from_bytes("x", b"nope").is_err());
    }
}
