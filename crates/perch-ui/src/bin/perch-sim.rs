//! perch-sim — render Perch frames on any desktop.
//!
//! Reads a JSON-lines script: ordinary protocol messages plus simulator directives:
//!   {"type":"sim.key","key":"knob","value":1}      knob | press | back | preset | tap | swipe
//!   {"type":"sim.touch","x":400,"y":200}           a finger down (or moving); no x: lifted
//!   {"type":"sim.wait","secs":0.5}                 advance the simulated clock
//!   {"type":"sim.render","out":"docs/img/x.png"}   write the current frame
//! `image.put` may use `"path"` to a local PNG.
//!
//!   perch-sim examples/showcase.jsonl

use std::time::{Duration, Instant};

use perch_proto::Msg;
use perch_ui::{Key, Renderer, Ui, H, W};
use serde_json::Value;
use tiny_skia::Pixmap;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(script) = args.get(1) else {
        eprintln!("usage: perch-sim <script.jsonl>");
        std::process::exit(2);
    };
    let src = std::fs::read_to_string(script).expect("read script");
    let mut ui = Ui::new();
    let mut r = Renderer::new();
    let mut pm = Pixmap::new(W, H).unwrap();
    let mut now = Instant::now();
    ui.started = now;

    for (n, line) in src.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        let v: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("line {}: {e}", n + 1);
                continue;
            }
        };
        let ty = v.get("type").and_then(Value::as_str).unwrap_or("");
        match ty {
            "sim.wait" => now += Duration::from_secs_f64(v.get("secs").and_then(Value::as_f64).unwrap_or(1.0)),
            // the device's own Notification Center and Settings screens
            "sim.local" => ui.install_local(now),
            // a built-in theme by name, as the hub would send it
            "sim.theme" => {
                let name = v.get("name").and_then(Value::as_str).unwrap_or("perch");
                match perch_ui::themes::builtin(name) {
                    Some(t) => {
                        let _ = ui.apply(Msg::Theme(t), 1, now);
                    }
                    None => eprintln!("line {}: no theme {name}", n + 1),
                }
            }
            "sim.show" => {
                let _ = ui.show(v.get("id").and_then(Value::as_str).unwrap_or(""), 1, now);
                ui.nav_at = None;
            }
            // a finger on the screen (x, y) or lifted (no x): for drags in progress
            "sim.touch" => {
                let at = v.get("x").and_then(Value::as_f64).zip(v.get("y").and_then(Value::as_f64)).map(|(x, y)| (x as f32, y as f32));
                if ui.touch.is_none() && at.is_some() {
                    ui.touch_from = at;
                }
                if at.is_some() {
                    ui.touch_last = at;
                }
                ui.touch = at;
            }
            "sim.key" => {
                let val = v.get("value").and_then(Value::as_f64).unwrap_or(0.0);
                let key = match v.get("key").and_then(Value::as_str).unwrap_or("") {
                    "knob" => Key::Knob(val as i32),
                    "press" => Key::Press,
                    "back" => Key::Back,
                    "preset" => Key::Preset(val as u8),
                    "swipe" => Key::Swipe(val as i32),
                    "swipev" => Key::SwipeV(val as i32),
                    "tap" => Key::Tap(
                        v.get("x").and_then(Value::as_f64).unwrap_or(0.0) as f32,
                        v.get("y").and_then(Value::as_f64).unwrap_or(0.0) as f32,
                    ),
                    other => {
                        eprintln!("line {}: unknown key {other}", n + 1);
                        continue;
                    }
                };
                for o in ui.key(key, now) {
                    println!("-> {}", o.msg.to_line().trim());
                }
            }
            "sim.render" => {
                let out = v.get("out").and_then(Value::as_str).unwrap_or("perch-sim.png");
                let t0 = Instant::now();
                r.render(&ui, &mut pm, now);
                let ms = t0.elapsed().as_secs_f32() * 1000.0;
                if std::env::var("PERCH_SIM_KEEPOUT").is_ok() {
                    // outline where the Car Thing's knob covers the panel
                    let [cx, cy, rad] = ui.theme.keepout;
                    if let Some(path) = tiny_skia::PathBuilder::from_circle(cx, cy, rad) {
                        perch_ui::draw::stroke(&mut pm, &path, [255, 40, 200], 255, 2.0, false);
                    }
                }
                if let Some(dir) = std::path::Path::new(out).parent().filter(|d| !d.as_os_str().is_empty()) {
                    let _ = std::fs::create_dir_all(dir);
                }
                pm.save_png(out).expect("save png");
                println!("rendered {out} ({ms:.1} ms)");
            }
            _ => match Msg::parse(line) {
                Ok(Msg::ImagePut(mut ip)) if ip.png.is_empty() && !ip.path.is_empty() => {
                    match std::fs::read(&ip.path) {
                        Ok(bytes) => {
                            if let Err(e) = ui.images.put_png(&ip.id, &bytes) {
                                eprintln!("line {}: image {}: {e}", n + 1, ip.path);
                            }
                        }
                        Err(e) => eprintln!("line {}: {}: {e}", n + 1, ip.path),
                    }
                    ip.path.clear();
                }
                Ok(msg) => {
                    for o in ui.apply(msg, 1, now) {
                        println!("-> {}", o.msg.to_line().trim());
                    }
                }
                Err(e) => eprintln!("line {}: {e}", n + 1),
            },
        }
        let _ = ui.tick(now);
    }
}
