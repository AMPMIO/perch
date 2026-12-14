//! What macOS lets perch-hub do (Privacy & Security), for the Mac app's Privacy page. Everything
//! here only reads the current answer: none of it makes macOS show a prompt.

use perch_proto::Permission;

/// Apps the hub (or a module it runs) sends Apple events to.
pub const AUTOMATES: [&str; 4] = ["com.apple.Music", "com.spotify.client", "com.apple.Notes", "com.apple.systemevents"];

fn row(id: &str, target: &str, state: &str) -> Permission {
    Permission { id: id.into(), target: target.into(), state: state.into() }
}

/// Apple-event answers, filled in the background: asking about a running app can hang (Spotify
/// does), so each app is asked by a child process that gets killed if it takes too long.
#[cfg(target_os = "macos")]
static AUTOMATION: std::sync::Mutex<Option<(std::time::Instant, Vec<(String, String)>)>> = std::sync::Mutex::new(None);
#[cfg(target_os = "macos")]
static ASKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(target_os = "macos")]
fn refresh_automation() {
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};
    let fresh = AUTOMATION.lock().ok().and_then(|g| g.as_ref().map(|(t, _)| t.elapsed() < Duration::from_secs(20))).unwrap_or(false);
    if fresh || ASKING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let me = std::env::current_exe().ok();
        let mut kids: Vec<(&str, Option<std::process::Child>)> = AUTOMATES
            .iter()
            .map(|id| {
                let kid = me.as_ref().and_then(|m| {
                    std::process::Command::new(m)
                        .args(["--automation", id])
                        .stdout(std::process::Stdio::piped())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                        .ok()
                });
                (*id, kid)
            })
            .collect();
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut out = Vec::new();
        for (id, kid) in kids.iter_mut() {
            let mut st = "unknown".to_string();
            if let Some(k) = kid {
                loop {
                    match k.try_wait() {
                        Ok(Some(_)) => {
                            let mut s = String::new();
                            if let Some(o) = k.stdout.as_mut() {
                                use std::io::Read;
                                let _ = o.read_to_string(&mut s);
                            }
                            if !s.trim().is_empty() {
                                st = s.trim().to_string();
                            }
                            break;
                        }
                        Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
                        _ => {
                            let _ = k.kill();
                            let _ = k.wait();
                            break;
                        }
                    }
                }
            }
            out.push((id.to_string(), st));
        }
        if let Ok(mut g) = AUTOMATION.lock() {
            *g = Some((Instant::now(), out));
        }
        ASKING.store(false, Ordering::SeqCst);
    });
}

/// `perch-hub --automation <bundle id>`: the answer for one app, printed (run by the hub itself).
#[cfg(target_os = "macos")]
pub fn automation(bundle: &str) -> &'static str {
    mac::automation(bundle)
}

#[cfg(not(target_os = "macos"))]
pub fn automation(_bundle: &str) -> &'static str {
    "unknown"
}

/// Everything at once. The Apple-event ones come from the last background check ("checking"
/// until there is one); the rest are read right now, which is instant.
#[cfg(target_os = "macos")]
pub fn check() -> Vec<Permission> {
    let mut v = vec![
        row("accessibility", "", if crate::keys::trusted(false) { "granted" } else { "off" }),
        row("screen", "", if mac::screen() { "granted" } else { "off" }),
        row("camera", "", mac::av("vide")),
        row("microphone", "", mac::av("soun")),
        row("calendars", "", mac::ek(0)),
        row("reminders", "", mac::ek(1)),
    ];
    refresh_automation();
    let known = AUTOMATION.lock().ok().and_then(|g| g.as_ref().map(|(_, v)| v.clone())).unwrap_or_default();
    for id in AUTOMATES {
        let st = known.iter().find(|(k, _)| k == id).map(|(_, s)| s.as_str()).unwrap_or("checking");
        v.push(row("automation", id, st));
    }
    v
}

#[cfg(not(target_os = "macos"))]
pub fn check() -> Vec<Permission> {
    Vec::new()
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{c_char, c_int, c_void, CStr, CString};

    use core_foundation::base::TCFType;
    use core_foundation::string::CFString;

    extern "C" {
        fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    }
    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGPreflightScreenCaptureAccess() -> bool;
    }
    #[repr(C)]
    struct AEDesc {
        kind: u32,
        data: *mut c_void,
    }
    #[link(name = "CoreServices", kind = "framework")]
    extern "C" {
        fn AECreateDesc(kind: u32, data: *const c_void, size: isize, out: *mut AEDesc) -> i16;
        fn AEDisposeDesc(d: *mut AEDesc) -> i16;
        fn AEDeterminePermissionToAutomateTarget(target: *const AEDesc, class: u32, id: u32, ask: u8) -> i32;
    }

    fn load(framework: &str) {
        let p = CString::new(format!("/System/Library/Frameworks/{framework}.framework/{framework}")).unwrap();
        unsafe {
            dlopen(p.as_ptr(), 1);
        }
    }

    /// `+[class selector:arg]` for a class method that answers an NSInteger.
    fn class_call(class: &CStr, selector: &CStr, arg: *const c_void) -> Option<isize> {
        unsafe {
            let c = objc_getClass(class.as_ptr());
            if c.is_null() {
                return None;
            }
            let s = sel_registerName(selector.as_ptr());
            let send: unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_void) -> isize =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            Some(send(c, s, arg))
        }
    }

    pub fn screen() -> bool {
        unsafe { CGPreflightScreenCaptureAccess() }
    }

    /// Camera ("vide") or microphone ("soun"), as AVCaptureDevice sees it.
    pub fn av(media: &str) -> &'static str {
        load("AVFoundation");
        let m = CFString::new(media);
        match class_call(c"AVCaptureDevice", c"authorizationStatusForMediaType:", m.as_concrete_TypeRef() as *const c_void) {
            Some(0) => "not_asked",
            Some(1) => "restricted",
            Some(2) => "denied",
            Some(3) => "granted",
            _ => "unknown",
        }
    }

    /// Calendars (0) or reminders (1), as EventKit sees it.
    pub fn ek(kind: usize) -> &'static str {
        load("EventKit");
        match class_call(c"EKEventStore", c"authorizationStatusForEntityType:", kind as *const c_void) {
            Some(0) => "not_asked",
            Some(1) => "restricted",
            Some(2) => "denied",
            Some(3) => "granted",
            Some(4) => "write_only",
            _ => "unknown",
        }
    }

    /// May the hub send Apple events to this app? Without asking.
    pub fn automation(bundle: &str) -> &'static str {
        let four = |s: &[u8; 4]| u32::from_be_bytes(*s);
        let mut d = AEDesc { kind: 0, data: std::ptr::null_mut() };
        unsafe {
            if AECreateDesc(four(b"bund"), bundle.as_ptr() as *const c_void, bundle.len() as isize, &mut d) != 0 {
                return "unknown";
            }
            let r = AEDeterminePermissionToAutomateTarget(&d, four(b"****"), four(b"****"), 0);
            AEDisposeDesc(&mut d);
            match r {
                0 => "granted",
                -1743 => "denied",
                -1744 => "not_asked",
                -600 => "not_running",
                _ => "unknown",
            }
        }
    }
}
