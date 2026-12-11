//! The device link: keeps one live connection to perchd, reconnecting forever.
//! With adb, a connect always succeeds locally, so a link only counts as up after a pong.

use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Sender};
use std::thread;
use std::time::Duration;

use perch_proto::Msg;

use crate::config::DeviceCfg;
use crate::hub::Ev;

pub fn find_adb(setting: &str) -> Option<String> {
    if setting.is_empty() {
        return None;
    }
    if setting != "auto" {
        return Some(setting.to_string());
    }
    let mut candidates: Vec<String> = Vec::new();
    if let Ok(path) = std::env::var("PATH") {
        candidates.extend(path.split(':').map(|d| format!("{d}/adb")));
    }
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(format!("{home}/Library/Android/sdk/platform-tools/adb"));
        candidates.push(format!("{home}/Android/Sdk/platform-tools/adb"));
    }
    candidates.push("/opt/homebrew/bin/adb".into());
    candidates.push("/Applications/DeskThing.app/Contents/Resources/mac/adb".into());
    candidates.into_iter().find(|c| Path::new(c).is_file())
}

pub fn spawn(cfg: DeviceCfg, tx: Sender<Ev>) {
    thread::spawn(move || {
        let adb = find_adb(&cfg.adb);
        match &adb {
            Some(a) => eprintln!("perch-hub: adb {a}"),
            None if !cfg.adb.is_empty() => eprintln!("perch-hub: adb not found; expecting perchd at {} directly", cfg.addr),
            None => {}
        }
        let mut last_err = String::new();
        loop {
            if let Some(a) = &adb {
                let _ = Command::new(a)
                    .args(["forward", &format!("tcp:{}", cfg.port), &format!("tcp:{}", cfg.port)])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            match session(&cfg, &tx) {
                Ok(()) => last_err.clear(),
                Err(e) => {
                    if e != last_err {
                        eprintln!("perch-hub: device: {e} (retrying)");
                        last_err = e;
                    }
                }
            }
            thread::sleep(Duration::from_secs(2));
        }
    });
}

fn session(cfg: &DeviceCfg, tx: &Sender<Ev>) -> Result<(), String> {
    let addr: SocketAddr = cfg.addr.parse().map_err(|e| format!("bad addr {}: {e}", cfg.addr))?;
    let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(|e| format!("connect: {e}"))?;
    let _ = stream.set_nodelay(true);
    let mut w = stream.try_clone().map_err(|e| e.to_string())?;
    w.write_all(Msg::Ping {}.to_line().as_bytes()).map_err(|e| e.to_string())?;
    stream.set_read_timeout(Some(Duration::from_secs(3))).map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(stream);
    let mut alive = false;
    let mut line = String::new();
    for _ in 0..8 {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => match Msg::parse(&line) {
                Ok(Msg::Pong { .. }) => {
                    alive = true;
                    break;
                }
                Ok(Msg::Hello(h)) => eprintln!("perch-hub: device says hello: {} v{}", h.name, h.v),
                _ => {}
            },
        }
    }
    if !alive {
        return Err("perchd not answering".into());
    }
    reader.get_ref().set_read_timeout(None).map_err(|e| e.to_string())?;
    let (dtx, drx) = channel::<Msg>();
    let _ = tx.send(Ev::DeviceUp(dtx));
    eprintln!("perch-hub: device connected");
    let writer = thread::spawn(move || {
        for m in drx {
            if w.write_all(m.to_line().as_bytes()).is_err() {
                break;
            }
        }
        let _ = w.shutdown(Shutdown::Both);
    });
    for line in reader.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        match Msg::parse(&line) {
            Ok(m) => {
                let _ = tx.send(Ev::FromDevice(m));
            }
            Err(e) => eprintln!("perch-hub: device sent unknown message ({e})"),
        }
    }
    let _ = tx.send(Ev::DeviceDown);
    eprintln!("perch-hub: device disconnected");
    let _ = writer.join();
    Ok(())
}
