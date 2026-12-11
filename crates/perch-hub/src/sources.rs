//! Sources: anything that produces screens, requests or toasts.
//!  * modules  — child processes speaking JSON lines on stdin/stdout, supervised and restarted
//!  * clients  — TCP connections to the local API (scripts, hooks, other agents)
//! Both speak exactly the same protocol.

use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use perch_proto::Msg;

use crate::config::ModuleCfg;
use crate::hub::Ev;

pub type Ids = Arc<AtomicU64>;

pub fn next(ids: &Ids) -> u64 {
    ids.fetch_add(1, Ordering::SeqCst)
}

pub fn spawn_module(m: ModuleCfg, base: PathBuf, src: u64, tx: Sender<Ev>) {
    thread::spawn(move || {
        let mut backoff = 1u64;
        loop {
            let resolve = |p: &str| -> PathBuf {
                let pb = Path::new(p);
                if pb.is_absolute() { pb.to_path_buf() } else { base.join(pb) }
            };
            let cwd = m.cwd.as_deref().map(resolve).unwrap_or_else(|| base.clone());
            // Resolve the program relative to the config dir when it looks like a path.
            let prog = if m.command[0].contains('/') { resolve(&m.command[0]).display().to_string() } else { m.command[0].clone() };
            let child = Command::new(&prog)
                .args(&m.command[1..])
                .envs(&m.env)
                .env("PERCH_STDIO", "1")
                .env("PERCH_MODULE", &m.name)
                .current_dir(&cwd)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn();
            let mut child = match child {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("perch-hub: module {}: cannot start {:?}: {e}", m.name, m.command);
                    thread::sleep(Duration::from_secs(backoff));
                    backoff = (backoff * 2).min(60);
                    continue;
                }
            };
            eprintln!("perch-hub: module {} started (pid {})", m.name, child.id());
            let (mtx, mrx) = channel::<Msg>();
            let _ = tx.send(Ev::SourceUp { src, name: m.name.clone(), kind: "module", tx: mtx });
            let mut stdin = child.stdin.take().expect("stdin");
            thread::spawn(move || {
                for msg in mrx {
                    if stdin.write_all(msg.to_line().as_bytes()).is_err() || stdin.flush().is_err() {
                        break;
                    }
                }
            });
            if let Some(err) = child.stderr.take() {
                let name = m.name.clone();
                thread::spawn(move || {
                    for line in BufReader::new(err).lines().map_while(Result::ok) {
                        eprintln!("[{name}] {line}");
                    }
                });
            }
            let started = std::time::Instant::now();
            if let Some(out) = child.stdout.take() {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    if line.trim().is_empty() {
                        continue;
                    }
                    match Msg::parse(&line) {
                        Ok(msg) => {
                            let _ = tx.send(Ev::FromSource { src, msg });
                        }
                        Err(e) => eprintln!("[{}] not a perch message ({e}): {}", m.name, line.chars().take(120).collect::<String>()),
                    }
                }
            }
            let status = child.wait();
            let _ = tx.send(Ev::SourceDown { src });
            eprintln!("perch-hub: module {} exited ({:?})", m.name, status.map(|s| s.code()));
            if started.elapsed() > Duration::from_secs(30) {
                backoff = 1;
            }
            thread::sleep(Duration::from_secs(backoff));
            backoff = (backoff * 2).min(60);
        }
    });
}

pub fn spawn_api(bind: String, tx: Sender<Ev>, ids: Ids) {
    thread::spawn(move || {
        let l = match TcpListener::bind(&bind) {
            Ok(l) => l,
            Err(e) => return eprintln!("perch-hub: api bind {bind} failed: {e}"),
        };
        eprintln!("perch-hub: api on {bind}");
        for s in l.incoming().flatten() {
            let src = next(&ids);
            let _ = s.set_nodelay(true);
            let Ok(mut w) = s.try_clone() else { continue };
            let (ctx, crx) = channel::<Msg>();
            let _ = tx.send(Ev::SourceUp { src, name: format!("client{src}"), kind: "client", tx: ctx });
            thread::spawn(move || {
                for msg in crx {
                    if w.write_all(msg.to_line().as_bytes()).is_err() {
                        break;
                    }
                }
                let _ = w.shutdown(Shutdown::Both);
            });
            let tx = tx.clone();
            thread::spawn(move || {
                for line in BufReader::new(s).lines().map_while(Result::ok) {
                    if line.trim().is_empty() {
                        continue;
                    }
                    match Msg::parse(&line) {
                        Ok(msg) => {
                            let _ = tx.send(Ev::FromSource { src, msg });
                        }
                        Err(e) => eprintln!("perch-hub: client{src}: bad message ({e})"),
                    }
                }
                let _ = tx.send(Ev::SourceDown { src });
            });
        }
    });
}
