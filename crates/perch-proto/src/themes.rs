//! Built-in themes. Each is a complete `theme` message (it names itself, so the device starts
//! from its defaults), and the hub sends one by name: `[theme] name = "hexfield"` in hub.toml,
//! with any other keys there applied on top. Your own go in ~/.config/perch/themes/<name>.toml.

use crate::Theme;

pub struct Builtin {
    pub id: &'static str,
    pub title: &'static str,
    pub about: &'static str,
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

fn perch() -> Theme {
    Theme {
        radius: Some(16.0),
        panel: s("card"),
        deco: s(""),
        gauge: s("ring"),
        alert: s("card"),
        display: s("bold"),
        codes: Some(false),
        caps: Some(false),
        motion: s("slide"),
        ..colours("perch", "#08090c", "#13151b", "#1f222b", "#262934", "#eeeef4", "#8e93a4", "#545868", "#ffa838", "#48de8e", "#ffca48", "#ee5858")
    }
}

/// An original anime mecha-terminal look: tall condensed type, hazard orange, signal green and
/// violet on black, hex grid, system codes on every panel, alarms for questions.
fn hexfield() -> Theme {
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
        ..colours("hexfield", "#050307", "#0c0812", "#1c1426", "#33264a", "#f4efe4", "#b3a7c9", "#5f5476", "#ff7a1a", "#3cff8f", "#ffd21a", "#ff2e3b")
    }
}

/// Overhaul mode: not a palette but a fully designed command centre, the same for everyone. Its
/// own chrome, a boot sequence, alarms that take the screen, and everything always moving.
fn overhaul() -> Theme {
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
        ..colours("overhaul", "#030102", "#0b0507", "#1d0b0d", "#4a1a16", "#ffeedd", "#ffa23a", "#7d3b22", "#ff5a1f", "#3dff74", "#ffcf1a", "#ff1f33")
    }
}

/// A night-shift terminal: lime on navy-black, frames, mono type, scanlines.
fn relay() -> Theme {
    Theme {
        radius: Some(0.0),
        panel: s("frame"),
        deco: s("scanlines"),
        gauge: s("segments"),
        alert: s("alarm"),
        display: s("mono"),
        codes: Some(true),
        caps: Some(true),
        motion: s("glitch"),
        ..colours("relay", "#03040a", "#0a0f1c", "#121a2c", "#1b2438", "#e8e8e8", "#75859e", "#3c4a63", "#c5ff1a", "#c5ff1a", "#ffe600", "#ff2e2e")
    }
}

/// A green CRT: phosphor on black, scanlines, segmented gauges.
fn phosphor() -> Theme {
    Theme {
        radius: Some(2.0),
        panel: s("frame"),
        deco: s("scanlines"),
        gauge: s("segments"),
        alert: s("card"),
        display: s("mono"),
        codes: Some(false),
        caps: Some(true),
        motion: s("glitch"),
        ..colours("phosphor", "#020a04", "#04140a", "#0a2614", "#0f3a1e", "#8dffa8", "#45c56a", "#1f6b35", "#b6ff6a", "#8dffa8", "#e6ff5c", "#ff6a5c")
    }
}

/// Black ink on warm paper, no motion beyond what's needed.
fn paper() -> Theme {
    Theme {
        radius: Some(8.0),
        panel: s("card"),
        deco: s(""),
        gauge: s("ring"),
        alert: s("card"),
        display: s("bold"),
        codes: Some(false),
        caps: Some(false),
        motion: s("fade"),
        ..colours("paper", "#efebe2", "#fbf9f4", "#e2ddd1", "#d4cdbd", "#1b1a17", "#5f5a50", "#a19a8b", "#d1361f", "#2e7d32", "#b26a00", "#c62828")
    }
}

/// Strict grid, flat panels, one red.
fn swiss() -> Theme {
    Theme {
        radius: Some(0.0),
        panel: s("flat"),
        deco: s("grid"),
        gauge: s("ring"),
        alert: s("card"),
        display: s("narrow"),
        codes: Some(false),
        caps: Some(false),
        motion: s("wipe"),
        ..colours("swiss", "#f4f4f2", "#ffffff", "#e4e4e0", "#cfcfca", "#111111", "#555555", "#9a9a96", "#e30613", "#111111", "#e30613", "#e30613")
    }
}

/// Maximum contrast: white on black, yellow accent, outlines everywhere.
fn contrast() -> Theme {
    Theme {
        radius: Some(6.0),
        panel: s("frame"),
        deco: s(""),
        gauge: s("ring"),
        alert: s("alarm"),
        display: s("bold"),
        codes: Some(false),
        caps: Some(false),
        motion: s("none"),
        ..colours("contrast", "#000000", "#000000", "#2a2a2a", "#ffffff", "#ffffff", "#e6e6e6", "#a0a0a0", "#ffd400", "#3cff6e", "#ffd400", "#ff4040")
    }
}

pub const BUILTIN: [Builtin; 8] = [
    Builtin { id: "perch", title: "Perch", about: "The default: dark, amber, rounded cards", theme: perch },
    Builtin { id: "hexfield", title: "Hexfield", about: "Anime mecha terminal: condensed type, hex grid, alarms", theme: hexfield },
    Builtin { id: "relay", title: "Relay", about: "Night-shift terminal: lime on navy-black, scanlines", theme: relay },
    Builtin { id: "phosphor", title: "Phosphor", about: "Green CRT with scanlines", theme: phosphor },
    Builtin { id: "paper", title: "Paper", about: "Ink on warm paper", theme: paper },
    Builtin { id: "swiss", title: "Swiss", about: "Flat panels on a grid, one red", theme: swiss },
    Builtin { id: "contrast", title: "High contrast", about: "White on black with a yellow accent", theme: contrast },
    Builtin { id: "overhaul", title: "Overhaul", about: "Command-centre mode: boot sequence, alarms, everything moving. Not editable", theme: overhaul },
];

/// A built-in theme by id.
pub fn builtin(id: &str) -> Option<Theme> {
    BUILTIN.iter().find(|b| b.id == id).map(|b| (b.theme)())
}

/// The theme a hub sends for a `[theme]` table: `name` picks a built-in (or, through `custom`,
/// your own file), and every other key is applied on top. No name means "perch", so the
/// device always starts from a known look and nothing of an earlier theme lingers.
pub fn resolve(user: &Theme, custom: impl Fn(&str) -> Option<Theme>) -> Theme {
    let name = user.name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "perch".into());
    // only the built-in sets overhaul mode; a file can't claim it
    let mut t = builtin(&name)
        .or_else(|| custom(&name).map(|mut c| {
            c.mode = None;
            c
        }))
        .unwrap_or_else(|| (BUILTIN[0].theme)());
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
    fn overhaul_is_baked_and_only_the_builtin_sets_it() {
        let user = Theme { name: Some("overhaul".into()), accent: Some("#00ff00".into()), keepout: Some([900.0, 150.0, 170.0]), ..Default::default() };
        let t = resolve(&user, |_| None);
        assert_eq!(t.mode.as_deref(), Some("overhaul"));
        assert_eq!(t.accent.as_deref(), Some("#ff5a1f"), "its colours can't be changed");
        assert_eq!(t.keepout, Some([900.0, 150.0, 170.0]), "the knob still sits where it sits");
        // a file that says mode = "overhaul" gets the colours, not the mode
        let sneaky = |_: &str| Some(Theme { mode: Some("overhaul".into()), accent: Some("#123456".into()), ..Default::default() });
        let t = resolve(&Theme { name: Some("mine".into()), ..Default::default() }, sneaky);
        assert_eq!(t.mode, None);
        assert_eq!(t.accent.as_deref(), Some("#123456"));
        // and any other theme drops the mode
        let t = resolve(&Theme { name: Some("hexfield".into()), mode: Some("overhaul".into()), ..Default::default() }, |_| None);
        assert_eq!(t.mode, None);
    }
}
