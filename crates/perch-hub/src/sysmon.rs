//! Built-in module: an iStat-style system monitor for the machine running the hub.
//! Updates every `interval` while its screen is visible, 4x slower otherwise.
//! Knob press toggles the process list between CPU and memory.

use std::collections::VecDeque;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use perch_proto::{Msg, Patch, Screen, Widget};
use serde_json::json;
use sysinfo::{Components, Disks, Networks, System};

use crate::hub::Ev;

fn human_bytes(b: f64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut v = b;
    let mut i = 0;
    while v >= 1000.0 && i < units.len() - 1 {
        v /= 1000.0;
        i += 1;
    }
    if v >= 100.0 || i == 0 { format!("{v:.0} {}", units[i]) } else { format!("{v:.1} {}", units[i]) }
}

fn pretty_host(h: &str) -> String {
    let h = h.trim_end_matches(".local").trim_end_matches(".lan");
    h.replace('-', " ")
}

fn screen(title: &str, cores: usize) -> Screen {
    let w = |id: &str, kind: &str, label: &str| Widget { id: id.into(), kind: kind.into(), label: label.into(), ..Default::default() };
    let mut cores_w = w("cores", "bars", "Cores");
    cores_w.span = Some([2, 1]);
    cores_w.text = format!("{cores} cores");
    let mut net = w("net", "spark", "Network");
    net.span = Some([2, 1]);
    Screen {
        id: "main".into(),
        title: title.into(),
        cols: 4,
        rows: 2,
        knob: String::new(),
        hidden: false,
        swipe: String::new(),
        voice: false,
        back: String::new(),
        widgets: vec![w("cpu", "gauge", "CPU"), cores_w, w("mem", "gauge", "Memory"), net, w("disk", "bar", "Disk"), w("top", "list", "Top · CPU")],
    }
}

pub fn spawn(src: u64, interval: Duration, tx: Sender<Ev>) {
    thread::spawn(move || {
        let (mtx, mrx) = channel::<Msg>();
        let _ = tx.send(Ev::SourceUp { src, name: "sysmon".into(), kind: "builtin", tx: mtx });
        let send = |m: Msg| {
            let _ = tx.send(Ev::FromSource { src, msg: m });
        };
        let host = pretty_host(&System::host_name().unwrap_or_else(|| "This computer".into()));
        let mut sys = System::new();
        sys.refresh_cpu();
        sys.refresh_memory();
        let mut nets = Networks::new_with_refreshed_list();
        let mut disks = Disks::new_with_refreshed_list();
        let mut comps = Components::new_with_refreshed_list();
        send(Msg::ScreenSet(screen(&host, sys.cpus().len())));

        let mut hist: VecDeque<f32> = VecDeque::new();
        let mut visible = true;
        let mut by_mem = false;
        let mut tick = 0u64;
        let mut last = Instant::now();
        thread::sleep(Duration::from_millis(300));
        loop {
            let period = if visible { interval } else { interval * 4 };
            match mrx.recv_timeout(period) {
                Ok(Msg::Visible { screen }) => {
                    visible = screen == "main";
                }
                Ok(Msg::Input(i)) if i.kind == "press" => by_mem = !by_mem,
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            let dt = last.elapsed().as_secs_f64();
            if dt < 0.5 {
                continue;
            }
            last = Instant::now();
            tick += 1;

            sys.refresh_cpu();
            sys.refresh_memory();
            nets.refresh();
            let cpu = sys.global_cpu_info().cpu_usage() / 100.0;
            let cores: Vec<f32> = sys.cpus().iter().map(|c| c.cpu_usage() / 100.0).collect();
            let load = System::load_average().one;

            let mut temp_sub = format!("load {load:.1}");
            if tick % 5 == 1 {
                comps.refresh();
            }
            let temps: Vec<f32> = comps
                .list()
                .iter()
                .filter(|c| {
                    let l = c.label().to_lowercase();
                    l.contains("cpu") || l.contains("tdie") || l.contains("soc") || l.contains("package")
                })
                .map(|c| c.temperature())
                .filter(|t| *t > 0.0 && *t < 130.0)
                .collect();
            if !temps.is_empty() {
                temp_sub = format!("{temp_sub} · {:.0}°C", temps.iter().sum::<f32>() / temps.len() as f32);
            }

            let total = sys.total_memory() as f64;
            let used = sys.used_memory() as f64;
            let (mut rx, mut txb) = (0u64, 0u64);
            for (name, data) in nets.iter() {
                if name.starts_with("lo") {
                    continue;
                }
                rx += data.received();
                txb += data.transmitted();
            }
            let (rx_rate, tx_rate) = (rx as f64 / dt, txb as f64 / dt);
            hist.push_back((rx_rate / 1e6) as f32);
            while hist.len() > 40 {
                hist.pop_front();
            }

            if tick % 10 == 1 {
                disks.refresh_list();
            } else {
                disks.refresh();
            }
            let disk = disks
                .list()
                .iter()
                .find(|d| d.mount_point().to_str() == Some("/System/Volumes/Data"))
                .or_else(|| disks.list().iter().find(|d| d.mount_point().to_str() == Some("/")))
                .map(|d| (d.available_space() as f64, d.total_space() as f64));

            let mut patch = vec![
                json!({"id": "cpu", "value": cpu, "text": format!("{:.0}%", cpu * 100.0), "sub": temp_sub}),
                json!({"id": "cores", "values": cores}),
                json!({"id": "mem", "value": used / total.max(1.0), "text": format!("{:.1}", used / 1e9), "sub": format!("of {:.0} GB", total / 1e9)}),
                json!({"id": "net", "text": format!("↓ {}/s", human_bytes(rx_rate)), "sub": format!("↑ {}/s", human_bytes(tx_rate)), "values": hist}),
            ];
            if let Some((free, tot)) = disk {
                patch.push(json!({"id": "disk", "value": 1.0 - free / tot.max(1.0), "text": format!("{} free", human_bytes(free)), "sub": format!("of {}", human_bytes(tot))}));
            }
            if tick % 2 == 1 || by_mem {
                sys.refresh_processes();
                let mut procs: Vec<(String, f32, u64)> =
                    sys.processes().values().map(|p| (p.name().to_string(), p.cpu_usage(), p.memory())).collect();
                if by_mem {
                    procs.sort_by(|a, b| b.2.cmp(&a.2));
                } else {
                    procs.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
                }
                let items: Vec<_> = procs
                    .iter()
                    .take(16)
                    .map(|(n, c, m)| json!({"label": n, "value": if by_mem { human_bytes(*m as f64) } else { format!("{c:.0}%") }}))
                    .collect();
                patch.push(json!({"id": "top", "label": if by_mem { "Top · Memory" } else { "Top · CPU" }, "items": items}));
            }
            let p: Patch = serde_json::from_value(json!({"screen": "main", "widgets": patch})).expect("patch");
            send(Msg::ScreenPatch(p));
        }
    });
}
