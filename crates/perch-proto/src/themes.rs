//! Built-in themes. Each is a complete `theme` message (it names itself, so the device starts
//! from its defaults), and the hub sends one by name: `[theme] name = "sleeve"` in hub.toml,
//! with any other keys there applied on top. Your own go in ~/.config/perch/themes/<name>.toml.
//!
//! Seven are listed. Second Impact is not: it's started from the bottom of the Appearance page.

use crate::Theme;

pub struct Builtin {
    pub id: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    /// Kept out of theme lists (Second Impact is an easter egg).
    pub hidden: bool,
    pub theme: fn() -> Theme,
}

fn s(v: &str) -> Option<String> {
    Some(v.to_string())
}

#[allow(clippy::too_many_arguments)]
fn colours(name: &str, bg: &str, surface: &str, raised: &str, line: &str, text: &str, dim: &str, faint: &str, accent: &str, ok: &str, warn: &str, err: &str) -> Theme {
    Theme {
        name: s(name),
        bg: s(bg),
        surface: s(surface),
        raised: s(raised),
        line: s(line),
        text: s(text),
        dim: s(dim),
        faint: s(faint),
        accent: s(accent),
        ok: s(ok),
        warn: s(warn),
        err: s(err),
        ..Theme::default()
    }
}

/// The default. Perch as a physical thing: warm graphite, raised round controls, one amber.
/// The knob's no-go zone becomes a ring that hugs it and carries progress.
fn object() -> Theme {
    Theme {
        radius: Some(22.0),
        panel: s("card"),
        deco: s(""),
        gauge: s("ring"),
        alert: s("card"),
        display: s("bold"),
        codes: Some(false),
        caps: Some(false),
        motion: s("slide"),
        font: s("manrope"),
        layout: s("object"),
        ..colours("object", "#141311", "#1e1d1a", "#2b2925", "#36332e", "#f4efe7", "#b4ada2", "#7e776d", "#ff9f2e", "#7bd88f", "#ffc857", "#ff6b5a")
    }
}

/// The artwork leads: colour from what's playing, big condensed titles, hairline rules.
fn sleeve() -> Theme {
    Theme {
        radius: Some(4.0),
        panel: s("flat"),
        deco: s(""),
        gauge: s("ring"),
        alert: s("card"),
        display: s("narrow"),
        codes: Some(false),
        caps: Some(false),
        motion: s("fade"),
        font: s("archivo"),
        layout: s("sleeve"),
        ..colours("sleeve", "#11152b", "#191f3a", "#232b4d", "#303a63", "#f6f1e8", "#aeb4d2", "#737ca3", "#ff6f5e", "#4fd1c5", "#ffc46b", "#ff6f61")
    }
}

/// Light and friendly: soft rounded tiles and plain words.
fn daylight() -> Theme {
    Theme {
        radius: Some(24.0),
        panel: s("card"),
        deco: s(""),
        gauge: s("ring"),
        alert: s("card"),
        display: s("bold"),
        codes: Some(false),
        caps: Some(false),
        motion: s("slide"),
        font: s("figtree"),
        layout: s("tiles"),
        ..colours("daylight", "#eef1f5", "#ffffff", "#e4e9f0", "#d6dde6", "#131a23", "#4d5968", "#8693a2", "#ff5a3c", "#12b886", "#f59f00", "#e03131")
    }
}

/// Daylight's night twin: the same tiles on a night ground, accents turned to their opposites.
fn nightfall() -> Theme {
    Theme {
        radius: Some(24.0),
        panel: s("card"),
        deco: s(""),
        gauge: s("ring"),
        alert: s("card"),
        display: s("bold"),
        codes: Some(false),
        caps: Some(false),
        motion: s("slide"),
        font: s("figtree"),
        layout: s("tiles"),
        ..colours("nightfall", "#0c0f1c", "#151a2c", "#1f2640", "#2a3352", "#eef0f8", "#a7afc8", "#6d7694", "#3cc9e8", "#3dd68c", "#f5b83d", "#ff6b6b")
    }
}

/// For late nights: near-black ground, dim warm type and one low red, so the little screen gives
/// off as little light (and as little blue) as it can. Daylight's tiles, turned right down.
fn nocturnal() -> Theme {
    Theme {
        radius: Some(24.0),
        panel: s("card"),
        deco: s(""),
        gauge: s("ring"),
        alert: s("card"),
        display: s("bold"),
        codes: Some(false),
        caps: Some(false),
        motion: s("fade"),
        font: s("figtree"),
        layout: s("tiles"),
        ..colours("nocturnal", "#070403", "#120a08", "#1c100d", "#2a1713", "#c48d80", "#8e6157", "#5c3d36", "#c8382b", "#9b8a45", "#c97c2c", "#ff5a3c")
    }
}

/// A late-90s field radio on a green CRT: scan lines, blocky readouts, the knob as a dial.
fn phosphor() -> Theme {
    Theme {
        radius: Some(0.0),
        panel: s("frame"),
        deco: s("scanlines"),
        gauge: s("segments"),
        alert: s("card"),
        display: s("mono"),
        codes: Some(false),
        caps: Some(true),
        motion: s("glitch"),
        font: s("vt323"),
        layout: s("radio"),
        ..colours("phosphor", "#020a04", "#04140a", "#0a2412", "#1c5c2c", "#b9ffc6", "#5fd978", "#2e8a45", "#7cff8a", "#7cff8a", "#e6ff6a", "#ffb347")
    }
}

/// The International Typographic Style: white paper, black ink, one red, a strict grid.
fn swiss() -> Theme {
    Theme {
        radius: Some(0.0),
        panel: s("flat"),
        deco: s("grid"),
        gauge: s("ring"),
        alert: s("card"),
        display: s("bold"),
        codes: Some(false),
        caps: Some(false),
        motion: s("wipe"),
        font: s("inter"),
        layout: s("swiss"),
        ..colours("swiss", "#ffffff", "#f4f4f4", "#e8e8e8", "#111111", "#0a0a0a", "#4d4d4d", "#8c8c8c", "#e2231a", "#0b7a3b", "#e89b00", "#e2231a")
    }
}

/// Second Impact: not a palette but a fully designed emergency console, the same for everyone.
/// Its own chrome, a launch sequence, alarms that take the screen, everything always moving.
fn second_impact() -> Theme {
    Theme {
        radius: Some(0.0),
        panel: s("frame"),
        deco: s("hex"),
        gauge: s("segments"),
        alert: s("alarm"),
        display: s("condensed"),
        codes: Some(true),
        caps: Some(true),
        motion: s("wipe"),
        mode: s("overhaul"),
        ..colours("secondimpact", "#050505", "#0b0b0b", "#1a120c", "#4a1a16", "#f5f1e8", "#ff9a3d", "#8c6a4c", "#ff4d00", "#39ff6a", "#ffd000", "#ff1a1a")
    }
}

pub const BUILTIN: [Builtin; 8] = [
    Builtin { id: "object", title: "Object", about: "Warm graphite, raised round controls, one amber. The default", hidden: false, theme: object },
    Builtin { id: "sleeve", title: "Sleeve", about: "The artwork leads: big condensed titles, hairline rules", hidden: false, theme: sleeve },
    Builtin { id: "daylight", title: "Daylight", about: "Light, soft rounded tiles, plain words", hidden: false, theme: daylight },
    Builtin { id: "nightfall", title: "Nightfall", about: "Daylight's night twin, every accent turned to its opposite", hidden: false, theme: nightfall },
    Builtin { id: "nocturnal", title: "Nocturnal", about: "Near-black and a low red for late nights: little light, little blue", hidden: false, theme: nocturnal },
    Builtin { id: "phosphor", title: "Phosphor", about: "A green CRT field radio: scan lines, the knob as a dial", hidden: false, theme: phosphor },
    Builtin { id: "swiss", title: "Swiss", about: "White paper, black ink, one red, a strict grid", hidden: false, theme: swiss },
    Builtin { id: "secondimpact", title: "Second Impact", about: "You found it", hidden: true, theme: second_impact },
];

/// Names that used to be themes. Old configs keep working: Overhaul is Second Impact now and the
/// retired looks become the default.
pub fn current_id(id: &str) -> &str {
    match id {
        "overhaul" => "secondimpact",
        "perch" | "hexfield" | "relay" | "paper" | "contrast" => "object",
        other => other,
    }
}

/// A built-in theme by id (old ids are mapped to their replacements).
pub fn builtin(id: &str) -> Option<Theme> {
    let id = current_id(id);
    BUILTIN.iter().find(|b| b.id == id).map(|b| (b.theme)())
}

/// The theme a hub sends for a `[theme]` table: `name` picks a built-in (or, through `custom`,
/// your own file), and every other key is applied on top. No name means "object", so the
/// device always starts from a known look and nothing of an earlier theme lingers.
pub fn resolve(user: &Theme, custom: impl Fn(&str) -> Option<Theme>) -> Theme {
    let asked = user.name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "object".into());
    let is_builtin = BUILTIN.iter().any(|b| b.id == asked);
    let (name, mut t) = match (is_builtin, if is_builtin { None } else { custom(&asked) }) {
        // your own file wins over a retired name it happens to share
        (false, Some(mut c)) => {
            // only the built-in sets the Second Impact mode; a file can't claim it
            c.mode = None;
            (asked.clone(), c)
        }
        _ => match builtin(&asked) {
            Some(t) => (current_id(&asked).to_string(), t),
            None => (BUILTIN[0].id.to_string(), (BUILTIN[0].theme)()),
        },
    };
    if t.mode.as_deref() == Some("overhaul") {
        // fully baked: only where the knob sits can change (that's the device, not the look)
        if user.keepout.is_some() {
            t.keepout = user.keepout;
        }
    } else {
        t.overlay(user);
        t.mode = None;
    }
    t.name = Some(name);
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_impact_is_baked_and_only_the_builtin_sets_it() {
        let user = Theme { name: Some("secondimpact".into()), accent: Some("#00ff00".into()), keepout: Some([900.0, 150.0, 170.0]), ..Default::default() };
        let t = resolve(&user, |_| None);
        assert_eq!(t.mode.as_deref(), Some("overhaul"));
        assert_eq!(t.accent.as_deref(), Some("#ff4d00"), "its colours can't be changed");
        assert_eq!(t.keepout, Some([900.0, 150.0, 170.0]), "the knob still sits where it sits");
        // a file that says mode = "overhaul" gets the colours, not the mode
        let sneaky = |_: &str| Some(Theme { mode: Some("overhaul".into()), accent: Some("#123456".into()), ..Default::default() });
        let t = resolve(&Theme { name: Some("mine".into()), ..Default::default() }, sneaky);
        assert_eq!(t.mode, None);
        assert_eq!(t.accent.as_deref(), Some("#123456"));
        // and any other theme drops the mode
        let t = resolve(&Theme { name: Some("sleeve".into()), mode: Some("overhaul".into()), ..Default::default() }, |_| None);
        assert_eq!(t.mode, None);
    }

    #[test]
    fn old_names_keep_working() {
        let t = resolve(&Theme { name: Some("overhaul".into()), ..Default::default() }, |_| None);
        assert_eq!(t.name.as_deref(), Some("secondimpact"));
        assert_eq!(t.mode.as_deref(), Some("overhaul"));
        for old in ["perch", "hexfield", "relay", "paper", "contrast", "", "nope"] {
            let t = resolve(&Theme { name: Some(old.into()), ..Default::default() }, |_| None);
            assert_eq!(t.name.as_deref(), Some("object"), "{old}");
        }
        // a theme file called "paper" is still yours
        let t = resolve(&Theme { name: Some("paper".into()), ..Default::default() }, |n| (n == "paper").then(|| Theme { accent: Some("#abcdef".into()), ..Default::default() }));
        assert_eq!(t.name.as_deref(), Some("paper"));
        assert_eq!(t.accent.as_deref(), Some("#abcdef"));
    }

    #[test]
    fn exactly_one_hidden_theme() {
        let hidden: Vec<_> = BUILTIN.iter().filter(|b| b.hidden).map(|b| b.id).collect();
        assert_eq!(hidden, ["secondimpact"]);
        assert_eq!(BUILTIN[0].id, "object");
    }
}
