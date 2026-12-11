//! Protocol server: newline-delimited JSON over TCP. Each connection is a peer (normally one:
//! perch-hub, through `adb forward`). Replies go to one peer; broadcasts to all.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;

use perch_proto::{Hello, Msg, PROTOCOL_VERSION};

use super::Ev;

#[derive(Clone, Default)]
pub struct Peers(Arc<Mutex<HashMap<u64, TcpStream>>>);

impl Peers {
    pub fn send(&self, to: Option<u64>, msg: &Msg) {
        let line = msg.to_line();
        let mut map = self.0.lock().unwrap();
        let mut dead = Vec::new();
        for (id, s) in map.iter_mut() {
            if to.is_some_and(|t| t != *id) {
                continue;
            }
            if s.write_all(line.as_bytes()).is_err() {
                dead.push(*id);
            }
        }
        for id in dead {
            map.remove(&id);
        }
    }

    pub fn count(&self) -> usize {
        self.0.lock().unwrap().len()
    }
}

pub fn serve(port: u16, tx: Sender<Ev>, peers: Peers) {
    thread::spawn(move || {
        let l = match TcpListener::bind(("0.0.0.0", port)) {
            Ok(l) => l,
            Err(e) => return eprintln!("perchd: bind :{port} failed: {e}"),
        };
        eprintln!("perchd: listening on :{port}");
        let mut next = 1u64;
        for s in l.incoming().flatten() {
            let id = next;
            next += 1;
            let _ = s.set_nodelay(true);
            let Ok(mut w) = s.try_clone() else { continue };
            let hello = Msg::Hello(Hello {
                v: PROTOCOL_VERSION,
                role: "device".into(),
                name: "superbird".into(),
                ..Default::default()
            });
            let _ = w.write_all(hello.to_line().as_bytes());
            peers.0.lock().unwrap().insert(id, w);
            let tx = tx.clone();
            let peers = peers.clone();
            thread::spawn(move || {
                for line in BufReader::new(s).lines() {
                    let Ok(line) = line else { break };
                    if line.trim().is_empty() {
                        continue;
                    }
                    match Msg::parse(&line) {
                        Ok(msg) => {
                            if tx.send(Ev::Msg { conn: id, msg }).is_err() {
                                break;
                            }
                        }
                        Err(e) => eprintln!("perchd: #{id}: skipping message ({e})"),
                    }
                }
                peers.0.lock().unwrap().remove(&id);
                let _ = tx.send(Ev::Closed { conn: id });
            });
        }
    });
}
