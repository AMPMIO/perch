//! Now Playing's looks for the Music page: which one is on, which the Car Thing's picker offers
//! (kept in ~/.config/perch/media.json, which the Now Playing module watches).

use serde::Serialize;
use serde_json::{json, Value};

use crate::paths;

pub const ALL: [(&str, &str, &str); 11] = [
    ("modern", "The theme's own", "Now Playing as each theme draws it. Changes with the theme."),
    ("glass", "Glass", "The cover blurred behind everything, a small sharp cover, frosted keys."),
    ("waveform", "Waveform", "The song as a waveform in the cover's colours. Drag along it to scrub."),
    ("jukebox", "Jukebox", "A row of covers: what just played, what's on, what's next. Swipe for the next song."),
    ("podcast", "Podcast", "For episodes: the show's cover large, the whole title, the time left, back 15 and ahead 30."),
    ("vinyl", "Vinyl", "A record pressed in the cover's colours, your cover as its label, the arm riding in as the song plays."),
    ("cassette", "Cassette", "Your cover as the label with the tape showing through its window, the song typed on the strip, piano keys."),
    ("reel", "Reel to reel", "Metal reels with your cover on their hubs, VU meters on the music, milled keys and toggle switches."),
    ("cd", "CD", "A clear player with its board showing, your cover across the whole disc, the title stepping past on a grey LCD."),
    ("minidisc", "MiniDisc", "The cartridge tinted with the cover, a paper sticker of your cover, the song on label-maker strips."),
    ("retro", "Retro", "The classic player, or a Winamp skin you add below."),
];

#[derive(Serialize)]
pub struct Look {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    /// Offered in the picker.
    pub on: bool,
}

#[derive(Serialize)]
pub struct Looks {
    /// The one Now Playing wears.
    pub style: String,
    /// The one it wears for a podcast episode ("same": the music's).
    pub podcast: String,
    pub looks: Vec<Look>,
}

fn path() -> std::path::PathBuf {
    paths::config_dir().join("media.json")
}

fn read() -> Value {
    std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({}))
}

pub fn state() -> Looks {
    let v = read();
    let style = v.get("style").and_then(Value::as_str).unwrap_or("modern").to_string();
    let on: Option<Vec<String>> = v.get("looks").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect());
    Looks {
        style,
        podcast: v.get("podcast_style").and_then(Value::as_str).unwrap_or("podcast").to_string(),
        looks: ALL.iter().map(|(id, name, about)| Look { id, name, about, on: on.as_ref().is_none_or(|o| o.iter().any(|x| x == id)) }).collect(),
    }
}

/// Change the look and/or which looks the picker offers (the one on stays offered).
pub fn set(style: Option<String>, on: Option<Vec<String>>, podcast: Option<String>) -> Result<Looks, String> {
    let mut v = read();
    let known = |s: &str| ALL.iter().any(|(id, _, _)| *id == s);
    if let Some(s) = style.filter(|s| known(s)) {
        v["style"] = json!(s);
    }
    if let Some(s) = podcast.filter(|s| s == "same" || known(s)) {
        v["podcast_style"] = json!(s);
    }
    if let Some(mut list) = on {
        list.retain(|s| known(s));
        let cur = v.get("style").and_then(Value::as_str).unwrap_or("modern").to_string();
        if !list.contains(&cur) {
            list.push(cur);
        }
        // in the order the picker shows them
        list.sort_by_key(|s| ALL.iter().position(|(id, _, _)| id == s));
        v["looks"] = json!(list);
    }
    std::fs::create_dir_all(paths::config_dir()).map_err(|e| e.to_string())?;
    std::fs::write(path(), serde_json::to_string(&v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(state())
}
