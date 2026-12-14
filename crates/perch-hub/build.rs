// macOS: embed an Info.plist in the perch-hub binary. Modules (and the tools they run) count
// as perch-hub for privacy permissions, and macOS only asks for the camera when the asking
// program explains why (NSCameraUsageDescription).
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>io.ampm.perch-hub</string>
  <key>CFBundleName</key><string>Perch Hub</string>
  <key>CFBundleShortVersionString</key><string>{version}</string>
  <key>NSCameraUsageDescription</key><string>Perch shows your webcam on the Car Thing while its Camera screen is open.</string>
  <key>NSMicrophoneUsageDescription</key><string>Perch modules can listen to this Mac's microphone when you ask them to.</string>
  <key>NSCalendarsFullAccessUsageDescription</key><string>Perch shows what's next in your calendar on the Car Thing's Work screens.</string>
  <key>NSRemindersFullAccessUsageDescription</key><string>Perch shows your open reminders on the Car Thing's Work screens.</string>
</dict>
</plist>
"#
    );
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR")).join("Info.plist");
    std::fs::write(&out, plist).expect("write Info.plist");
    println!("cargo:rustc-link-arg-bins=-Wl,-sectcreate,__TEXT,__info_plist,{}", out.display());
}
