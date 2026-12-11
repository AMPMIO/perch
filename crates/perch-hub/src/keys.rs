//! Keyboard on the Mac: hold a dictation app's shortcut (Hex, Wispr Flow, superwhisper...)
//! while Back is held on the Car Thing, and paste transcripts into the app in front.
//!
//! macOS only lets trusted processes post key events: perch-hub needs Accessibility
//! permission (System Settings -> Privacy & Security -> Accessibility).

use std::io::Write;
use std::process::{Command, Stdio};

/// Parse "option+command", "ctrl+shift+space", "fn" into (keycode, is_modifier, flag bit).
fn parse(combo: &str) -> Result<Vec<(u16, bool, u64)>, String> {
    const CMD: u64 = 0x0010_0000;
    const OPT: u64 = 0x0008_0000;
    const CTRL: u64 = 0x0004_0000;
    const SHIFT: u64 = 0x0002_0000;
    const FN: u64 = 0x0080_0000;
    let mut out = Vec::new();
    for part in combo.split(['+', ' ', '-']).map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()) {
        let k = match part.as_str() {
            "cmd" | "command" | "⌘" => (55, true, CMD),
            "rcmd" | "rightcommand" | "right_command" => (54, true, CMD),
            "opt" | "option" | "alt" | "⌥" => (58, true, OPT),
            "ropt" | "rightoption" | "right_option" | "ralt" => (61, true, OPT),
            "ctrl" | "control" | "⌃" => (59, true, CTRL),
            "shift" | "⇧" => (56, true, SHIFT),
            "fn" | "globe" => (63, true, FN),
            "space" => (49, false, 0),
            "return" | "enter" => (36, false, 0),
            "escape" | "esc" => (53, false, 0),
            "tab" => (48, false, 0),
            "delete" | "backspace" | "del" => (51, false, 0),
            "forwarddelete" | "fdel" => (117, false, 0),
            "left" | "←" => (123, false, 0),
            "right" | "→" => (124, false, 0),
            "down" | "↓" => (125, false, 0),
            "up" | "↑" => (126, false, 0),
            "home" => (115, false, 0),
            "end" => (119, false, 0),
            "pageup" => (116, false, 0),
            "pagedown" => (121, false, 0),
            "backtick" | "`" | "grave" => (50, false, 0),
            "minus" => (27, false, 0),
            "equals" | "plus" => (24, false, 0),
            "backslash" => (42, false, 0),
            p if p.len() == 1 => {
                const MAP: &str = "asdfhgzxcv_bqweryt123465=97-80]ou[ip_lj'k;\\,/nm.";
                let c = p.chars().next().unwrap_or(' ');
                match MAP.find(c) {
                    Some(i) if c != '_' => (i as u16, false, 0),
                    _ => return Err(format!("unknown key '{p}' in shortcut")),
                }
            }
            p if p.starts_with('f') && p[1..].parse::<u8>().is_ok_and(|n| (1..=12).contains(&n)) => {
                const F: [u16; 12] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];
                (F[p[1..].parse::<usize>().unwrap_or(1) - 1], false, 0)
            }
            p => return Err(format!("unknown key '{p}' in shortcut")),
        };
        out.push(k);
    }
    if out.is_empty() {
        return Err("empty shortcut".into());
    }
    Ok(out)
}

#[cfg(target_os = "macos")]
mod imp {
    use core_foundation::base::TCFType;
    use core_foundation::boolean::CFBoolean;
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::string::CFString;
    use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation, CGEventType};
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn AXIsProcessTrustedWithOptions(options: core_foundation::dictionary::CFDictionaryRef) -> bool;
    }

    pub fn trusted(prompt: bool) -> bool {
        unsafe {
            if !prompt {
                return AXIsProcessTrusted();
            }
            let d = CFDictionary::from_CFType_pairs(&[(CFString::new("AXTrustedCheckOptionPrompt"), CFBoolean::true_value())]);
            AXIsProcessTrustedWithOptions(d.as_concrete_TypeRef())
        }
    }

    /// Post one key transition; modifiers go out as flags-changed events like real ones.
    pub fn post(code: u16, down: bool, modifier: bool, flags: u64) -> Result<(), String> {
        let src = CGEventSource::new(CGEventSourceStateID::HIDSystemState).map_err(|_| "no event source".to_string())?;
        let ev = CGEvent::new_keyboard_event(src, code, down).map_err(|_| "no key event".to_string())?;
        if modifier {
            ev.set_type(CGEventType::FlagsChanged);
        }
        ev.set_flags(CGEventFlags::from_bits_truncate(flags));
        ev.post(CGEventTapLocation::HID);
        Ok(())
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    pub fn trusted(_prompt: bool) -> bool {
        false
    }
    pub fn post(_code: u16, _down: bool, _modifier: bool, _flags: u64) -> Result<(), String> {
        Err("keyboard control is macOS-only".into())
    }
}

pub fn trusted(prompt: bool) -> bool {
    imp::trusted(prompt)
}

fn need_trust() -> Result<(), String> {
    if trusted(false) {
        Ok(())
    } else {
        trusted(true); // shows the system prompt (once) with perch-hub listed
        Err("perch-hub needs Accessibility permission (System Settings → Privacy & Security → Accessibility)".into())
    }
}

/// Press and keep holding a shortcut.
pub fn press(combo: &str) -> Result<(), String> {
    let keys = parse(combo)?;
    need_trust()?;
    let mut flags = 0u64;
    for (code, m, bit) in keys {
        flags |= bit;
        imp::post(code, true, m, flags)?;
    }
    Ok(())
}

/// Let go of a shortcut held with `press`.
pub fn release(combo: &str) -> Result<(), String> {
    let keys = parse(combo)?;
    let mut flags: u64 = keys.iter().map(|k| k.2).fold(0, |a, b| a | b);
    for (code, m, bit) in keys.into_iter().rev() {
        flags &= !bit;
        imp::post(code, false, m, if m { flags } else { flags | bit })?;
    }
    Ok(())
}

fn clipboard() -> Option<String> {
    Command::new("pbpaste").output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).to_string())
}

fn set_clipboard(text: &str) -> Result<(), String> {
    let mut c = Command::new("pbcopy").stdin(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    c.stdin.as_mut().ok_or("pbcopy")?.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    c.wait().map_err(|e| e.to_string())?;
    Ok(())
}

/// Type `text` into whatever app is in front (via the clipboard, which is put back after).
pub fn paste(text: &str) -> Result<(), String> {
    need_trust()?;
    let before = clipboard();
    set_clipboard(text)?;
    std::thread::sleep(std::time::Duration::from_millis(60));
    press("command+v")?;
    release("command+v")?;
    if let Some(b) = before {
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(800));
            let _ = set_clipboard(&b);
        });
    }
    Ok(())
}

/// Bring something forward on the Mac: a URL, an app bundle id, or an app name.
pub fn open(target: &str) -> Result<(), String> {
    let t = target.trim();
    let mut c = Command::new("open");
    if t.contains("://") {
        c.arg(t);
    } else if t.contains('.') && !t.contains(' ') && !t.contains('/') {
        c.args(["-b", t]);
    } else {
        c.args(["-a", t]);
    }
    let s = c.status().map_err(|e| e.to_string())?;
    if s.success() {
        Ok(())
    } else {
        Err(format!("couldn't open {t}"))
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn shortcuts() {
        assert_eq!(parse("option+command").unwrap(), vec![(58, true, 0x80000), (55, true, 0x100000)]);
        assert_eq!(parse("cmd+v").unwrap()[1], (9, false, 0));
        assert_eq!(parse("ctrl+shift+space").unwrap().len(), 3);
        assert!(parse("hyper+x").is_err());
        assert_eq!(parse("f5").unwrap(), vec![(96, false, 0)]);
    }
}
