//! Talks to perch-hub's local API (127.0.0.1:7780) as an ordinary client.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use perch_proto::{Hello, Msg, Status, HUB_PORT};

#[derive(Clone, Default)]
pub struct Snapshot {
    pub status: Status,
    /// Full image id -> base64 PNG.
    pub images: HashMap<String, String>,
    /// The hub's clock (epoch + timezone) for rendering previews.
    pub hello: Option<Hello>,
}

fn connect() -> Result<TcpStream, String> {
    let addr: SocketAddr = format!("127.0.0.1:{HUB_PORT}").parse().map_err(|e| format!("{e}"))?;
    let s = TcpStream::connect_timeout(&addr, Duration::from_millis(700)).map_err(|_| "perch-hub isn't running".to_string())?;
    s.set_read_timeout(Some(Duration::from_secs(4))).ok();
    Ok(s)
}

fn send(s: &mut TcpStream, m: &Msg) -> Result<(), String> {
    s.write_all(m.to_line().as_bytes()).map_err(|e| e.to_string())
}

pub fn snapshot(images: bool) -> Result<Snapshot, String> {
    let mut s = connect()?;
    send(&mut s, &Msg::Hello(Hello { v: 1, role: "client".into(), name: "perch-app".into(), ..Default::default() }))?;
    send(&mut s, &Msg::Status(Status { images, ..Default::default() }))?;
    let mut snap = Snapshot::default();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut r = BufReader::new(s);
    let mut line = String::new();
    while Instant::now() < deadline {
        line.clear();
        if r.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            break;
        }
        match Msg::parse(&line) {
            Ok(Msg::Hello(h)) => snap.hello = Some(h),
            Ok(Msg::ImagePut(ip)) if !ip.png.is_empty() => {
                snap.images.insert(ip.id, ip.png);
            }
            Ok(Msg::Status(st)) => {
                snap.status = st;
                return Ok(snap);
            }
            _ => {}
        }
    }
    Err("perch-hub didn't answer (is it an older version? restart it)".into())
}

/// What macOS lets the hub do (the hub answers for itself: permissions belong to perch-hub).
pub fn permissions() -> Result<Vec<perch_proto::Permission>, String> {
    let mut s = connect()?;
    s.set_read_timeout(Some(Duration::from_secs(8))).ok();
    send(&mut s, &Msg::Hello(Hello { v: 1, role: "client".into(), name: "perch-app".into(), ..Default::default() }))?;
    send(&mut s, &Msg::Status(Status { perms: true, ..Default::default() }))?;
    let mut r = BufReader::new(s);
    let mut line = String::new();
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        line.clear();
        if r.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            break;
        }
        if let Ok(Msg::Status(st)) = Msg::parse(&line) {
            return Ok(st.permissions);
        }
    }
    Err("perch-hub didn't answer".into())
}

/// Fire-and-forget messages as a client (e.g. a test notification).
pub fn post(msgs: &[Msg]) -> Result<(), String> {
    let mut s = connect()?;
    send(&mut s, &Msg::Hello(Hello { v: 1, role: "client".into(), name: "perch-app".into(), ..Default::default() }))?;
    for m in msgs {
        send(&mut s, m)?;
    }
    std::thread::sleep(Duration::from_millis(150));
    Ok(())
}
