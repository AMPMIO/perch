//! evdev input: knob (rotary), buttons (gpio-keys), touchscreen (tlsc6x) -> perch_ui::Key.
//! One blocking reader thread per device node.

use std::fs::File;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::sync::mpsc::Sender;
use std::thread;

use perch_ui::Key;

use super::Ev;

const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
const EV_ABS: u16 = 3;

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Keys,
    Knob,
    Touch,
    Other,
}

/// EVIOCGABS: (min, max) of an absolute axis.
fn absinfo(f: &File, code: u32) -> Option<(i32, i32)> {
    let mut info = [0i32; 6];
    let req: u64 = (2u64 << 30) | (24u64 << 16) | ((b'E' as u64) << 8) | (0x40 + code as u64);
    let r = unsafe { libc::ioctl(f.as_raw_fd(), req as _, info.as_mut_ptr()) };
    if r < 0 || info[2] <= info[1] { None } else { Some((info[1], info[2])) }
}

pub fn spawn_all(tx: Sender<Ev>, rot: u32) {
    for i in 0..16 {
        let Ok(name) = std::fs::read_to_string(format!("/sys/class/input/event{i}/device/name")) else { continue };
        let name = name.trim().to_lowercase();
        let role = if name.contains("tlsc") || name.contains("touch") {
            Role::Touch
        } else if name.contains("rotary") {
            Role::Knob
        } else if name.contains("gpio-keys") {
            Role::Keys
        } else {
            Role::Other
        };
        if role == Role::Other {
            continue;
        }
        let path = format!("/dev/input/event{i}");
        eprintln!("perchd: input {path} '{name}'");
        let tx = tx.clone();
        thread::spawn(move || {
            if let Err(e) = read_loop(&path, role, tx, rot) {
                eprintln!("perchd: {path}: {e}");
            }
        });
    }
}

fn read_loop(path: &str, role: Role, tx: Sender<Ev>, rot: u32) -> std::io::Result<()> {
    let mut f = File::open(path)?;
    let (ax, ay) = if role == Role::Touch {
        (
            absinfo(&f, 53).or_else(|| absinfo(&f, 0)).unwrap_or((0, 480)),
            absinfo(&f, 54).or_else(|| absinfo(&f, 1)).unwrap_or((0, 800)),
        )
    } else {
        ((0, 1), (0, 1))
    };
    // Touch panel is native portrait (480x800) like the display; map to logical landscape.
    let map = |rx: i32, ry: i32| -> (f32, f32) {
        let px = (rx - ax.0) as f32 / (ax.1 - ax.0).max(1) as f32 * 480.0;
        let py = (ry - ay.0) as f32 / (ay.1 - ay.0).max(1) as f32 * 800.0;
        match rot {
            1 => (py, 480.0 - px),
            3 => (800.0 - py, px),
            _ => (px, py),
        }
    };
    let mut raw = (0i32, 0i32);
    let mut down = false;
    let mut start: Option<(f32, f32)> = None;
    let mut last = (0f32, 0f32);
    let mut buf = [0u8; 24]; // struct input_event on aarch64
    loop {
        f.read_exact(&mut buf)?;
        let typ = u16::from_ne_bytes([buf[16], buf[17]]);
        let code = u16::from_ne_bytes([buf[18], buf[19]]);
        let value = i32::from_ne_bytes([buf[20], buf[21], buf[22], buf[23]]);
        let send = |e: Ev| tx.send(e).is_ok();
        let ok = match (role, typ) {
            (Role::Knob, EV_REL) => send(Ev::Key(Key::Knob(value.signum()))),
            // Back is held for push-to-talk, so the loop decides on release what it meant.
            (Role::Keys, EV_KEY) if code == 1 && value != 2 => send(Ev::Back(value == 1)),
            // The top buttons go down and up separately: the one chosen for the quick menu is
            // held to open it, so the loop decides what a press meant.
            (Role::Keys, EV_KEY) if (2..=5).contains(&code) && value != 2 => send(Ev::Preset((code - 1) as u8, value == 1)),
            // Button 5: the top-right one above the knob ("mute" in the device tree, KEY_M).
            (Role::Keys, EV_KEY) if code == 50 && value != 2 => send(Ev::Preset(5, value == 1)),
            (Role::Keys, EV_KEY) if value == 1 => match code {
                28 => send(Ev::Key(Key::Press)),
                other => {
                    eprintln!("perchd: unmapped key {other}");
                    true
                }
            },
            (Role::Touch, EV_ABS) => {
                match code {
                    0 | 53 => raw.0 = value,
                    1 | 54 => raw.1 = value,
                    57 if value < 0 => down = false, // ABS_MT_TRACKING_ID = -1: lift
                    57 => down = true,
                    _ => {}
                }
                true
            }
            (Role::Touch, EV_KEY) if code == 330 => {
                down = value == 1;
                true
            }
            (Role::Touch, EV_SYN) if code == 0 => {
                if down {
                    last = map(raw.0, raw.1);
                    if start.is_none() {
                        start = Some(last);
                    }
                    send(Ev::Touch(Some(last)))
                } else if let Some(s) = start.take() {
                    let (dx, dy) = (last.0 - s.0, last.1 - s.1);
                    let k = if dx.abs() > 70.0 && dx.abs() > dy.abs() * 1.3 {
                        Key::Swipe(if dx < 0.0 { -1 } else { 1 })
                    } else if dy.abs() > 70.0 && dy.abs() > dx.abs() * 1.3 {
                        Key::SwipeV(if dy < 0.0 { -1 } else { 1 })
                    } else {
                        Key::Tap(s.0, s.1)
                    };
                    send(Ev::Touch(None)) && send(Ev::Key(k))
                } else {
                    true
                }
            }
            _ => true,
        };
        if !ok {
            return Ok(());
        }
    }
}
