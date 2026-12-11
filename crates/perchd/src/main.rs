//! perchd — the Perch device daemon (Spotify Car Thing / superbird).
//! Linux-only; on other platforms this builds to a stub so the workspace still compiles.

#[cfg(target_os = "linux")]
mod device;

#[cfg(target_os = "linux")]
fn main() {
    device::main();
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("perchd runs on the Car Thing (Linux, aarch64). Build it with:");
    eprintln!("  cargo build --release -p perchd --target aarch64-unknown-linux-musl");
    eprintln!("To preview the UI on this machine, use perch-sim.");
}
