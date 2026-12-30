use std::ptr::null_mut;
use windows_sys::Win32::System::Registry::*;
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn exists(key: &str, name: &str) -> bool {
    // SAFETY: RegGetValue only probes the value type, without a data buffer.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_ANY,
            null_mut(),
            null_mut(),
            null_mut(),
        ) == 0
    }
}
pub fn auto_default() -> bool {
    !crate::DEV && !exists(r"Software\Batuss", "NoAutoUpdates")
}
pub fn enabled() -> bool {
    !crate::DEV && exists(RUN, "Batuss")
}
pub fn set(on: bool) -> bool {
    if crate::DEV {
        return false;
    }
    let key = wide(RUN);
    let name = wide("Batuss");
    // SAFETY: all strings are terminated UTF-16. Only this user's stable Run value is modified.
    unsafe {
        if !on {
            return RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) == 0;
        }
        let Ok(path) = std::env::current_exe() else {
            return false;
        };
        let command = wide(&format!("\"{}\" --startup", path.display()));
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            command.as_ptr().cast(),
            (command.len() * 2) as u32,
        ) == 0
    }
}
