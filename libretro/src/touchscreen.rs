//! Whether the device has a touchscreen, for a game's `[touch]` settings
//! (rust_dos::touch), which do nothing without one. A frontend doesn't
//! tell: libretro's pointer is the mouse on a computer without one.

use std::sync::OnceLock;

/// Whether there is one, found out once. `RUST_DOS_TOUCHSCREEN=true` or
/// `false` goes before what the system says.
pub fn there() -> bool {
    static THERE: OnceLock<bool> = OnceLock::new();
    *THERE.get_or_init(|| {
        let said = std::env::var("RUST_DOS_TOUCHSCREEN").ok();
        let said = said.and_then(|value| rust_dos::config::parse_bool(&value));
        said.unwrap_or_else(system_has_one)
    })
}

/// Phones, tablets and Android's handhelds have one.
#[cfg(any(target_os = "android", target_os = "ios"))]
fn system_has_one() -> bool {
    true
}

/// Not a pen's tablet or a touchpad.
#[cfg(windows)]
fn system_has_one() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_DIGITIZER};
    // NID_INTEGRATED_TOUCH and NID_EXTERNAL_TOUCH.
    const TOUCH: i32 = 1 | 2;
    // SAFETY: it only reads a number of the system's.
    unsafe { GetSystemMetrics(SM_DIGITIZER) & TOUCH != 0 }
}

/// The kernel says of each input device what it is.
#[cfg(target_os = "linux")]
fn system_has_one() -> bool {
    let Ok(devices) = std::fs::read_dir("/sys/class/input") else {
        return false;
    };
    devices.flatten().any(|device| {
        let read = |name| std::fs::read_to_string(device.path().join(name)).unwrap_or_default();
        is_touchscreen(&read("properties"), &read("capabilities/abs"))
    })
}

#[cfg(not(any(target_os = "android", target_os = "ios", windows, target_os = "linux")))]
fn system_has_one() -> bool {
    false
}

/// Whether a device is touched where its picture is: `INPUT_PROP_DIRECT`
/// (bit 1) among its `properties`, and absolute axes. The kernel writes
/// both as words in base 16, the lowest last.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn is_touchscreen(properties: &str, axes: &str) -> bool {
    let word = |text: &str| u64::from_str_radix(text, 16).unwrap_or(0);
    let low = properties.split_whitespace().last().map_or(0, word);
    low & 2 != 0 && axes.split_whitespace().any(|text| word(text) != 0)
}

#[cfg(test)]
mod tests {
    use super::is_touchscreen;

    /// What the kernel has for a handheld's touchscreen, a laptop's
    /// touchpad (`INPUT_PROP_POINTER`), a gamepad with sticks, and a
    /// keyboard.
    #[test]
    fn a_touchscreen_is_told_from_other_devices() {
        assert!(is_touchscreen("2\n", "260800000000003\n"));
        assert!(is_touchscreen("0 2\n", "2608000 3\n"));
        assert!(!is_touchscreen("5\n", "2e0800000000003\n"));
        assert!(!is_touchscreen("0\n", "3003f\n"));
        assert!(!is_touchscreen("0\n", "0\n"));
        assert!(!is_touchscreen("", ""));
    }
}
