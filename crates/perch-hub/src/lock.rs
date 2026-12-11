//! Is the Mac's screen locked? Standby follows it.

#[cfg(target_os = "macos")]
pub fn screen_locked() -> bool {
    use core_foundation::base::{CFType, TCFType};
    use core_foundation::boolean::CFBoolean;
    use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
    use core_foundation::string::CFString;
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGSessionCopyCurrentDictionary() -> CFDictionaryRef;
    }
    unsafe {
        let d = CGSessionCopyCurrentDictionary();
        if d.is_null() {
            return false;
        }
        let dict: CFDictionary<CFString, CFType> = CFDictionary::wrap_under_create_rule(d);
        let key = CFString::from_static_string("CGSSessionScreenIsLocked");
        dict.find(&key).and_then(|v| v.downcast::<CFBoolean>()).map(bool::from).unwrap_or(false)
    }
}

#[cfg(not(target_os = "macos"))]
pub fn screen_locked() -> bool {
    false
}
