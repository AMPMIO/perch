//! The Mac's alert sound for a banner (the Car Thing has no speaker of its own).

/// Play one of macOS's alert sounds by name ("Glass", "Ping"...), without waiting for it.
pub fn play(name: &str) {
    let name: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == ' ').collect();
    let name = if name.trim().is_empty() { "Glass".to_string() } else { name };
    let path = format!("/System/Library/Sounds/{}.aiff", name.trim());
    if !std::path::Path::new(&path).exists() {
        eprintln!("perch-hub: no sound {path}");
        return;
    }
    match std::process::Command::new("afplay").arg(&path).spawn() {
        Ok(mut c) => {
            std::thread::spawn(move || {
                let _ = c.wait();
            });
        }
        Err(e) => eprintln!("perch-hub: afplay: {e}"),
    }
}
