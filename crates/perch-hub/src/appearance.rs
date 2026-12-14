//! The Mac's light or dark appearance (System Settings → Appearance, including Auto), so
//! Daylight and Nightfall can follow it and the warm filter can come on with it.

/// True when macOS is in dark mode right now.
#[cfg(target_os = "macos")]
pub fn dark() -> bool {
    use core_foundation::base::{CFType, TCFType};
    use core_foundation::string::{CFString, CFStringRef};
    use std::os::raw::c_void;
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFPreferencesAnyApplication: CFStringRef;
        fn CFPreferencesAppSynchronize(app: CFStringRef) -> u8;
        fn CFPreferencesCopyAppValue(key: CFStringRef, app: CFStringRef) -> *const c_void;
    }
    let key = CFString::from_static_string("AppleInterfaceStyle");
    unsafe {
        // the global domain is cached per process; look again each time
        CFPreferencesAppSynchronize(kCFPreferencesAnyApplication);
        let v = CFPreferencesCopyAppValue(key.as_concrete_TypeRef(), kCFPreferencesAnyApplication);
        if v.is_null() {
            return false; // the key only exists in dark mode
        }
        let v = CFType::wrap_under_create_rule(v as _);
        v.downcast::<CFString>().is_some_and(|s| s.to_string() == "Dark")
    }
}

#[cfg(not(target_os = "macos"))]
pub fn dark() -> bool {
    false
}

/// Daylight and Nightfall swap with the appearance when `follow` is on; anything else stays.
pub fn pick(name: &str, follow: bool, dark: bool) -> Option<&'static str> {
    if !follow {
        return None;
    }
    match name {
        "daylight" | "nightfall" => Some(if dark { "nightfall" } else { "daylight" }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_pair_swaps() {
        use super::pick;
        assert_eq!(pick("daylight", true, true), Some("nightfall"));
        assert_eq!(pick("nightfall", true, false), Some("daylight"));
        assert_eq!(pick("daylight", false, true), None);
        assert_eq!(pick("object", true, true), None);
    }

    #[test]
    fn reads_without_crashing() {
        let _ = super::dark();
    }
}
