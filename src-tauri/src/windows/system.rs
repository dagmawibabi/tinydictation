//! The registry and the shell.

use std::ptr::null_mut;

use windows_sys::Win32::System::Registry::*;

pub const MIC_SETTINGS: &str = "Windows Settings > Privacy > Microphone";
pub const MIC_ALLOWED: &str = "Windows Settings > Privacy > Microphone allows desktop apps";
pub const REFUSED: &str = "Windows did not let TinyDictation type there.";

/// Whether the system lets the app see and press keys. Windows asks nobody.
pub fn access() -> bool {
    true
}

pub fn ask_access() {}

/// The theme Windows gives to apps.
pub fn system_theme() -> &'static str {
    let [key, name] = ["Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0", "AppsUseLightTheme\0"].map(|s| s.encode_utf16().collect::<Vec<u16>>());
    let (mut light, mut len) = (1u32, 4u32);
    // SAFETY: NUL-terminated strings, and room for the one DWORD asked for.
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, null_mut(), (&raw mut light).cast(), &mut len) };
    if light == 0 { "dark" } else { "light" }
}

/// Opens a web page in the browser.
pub fn open_url(url: &str) {
    let [open, url] = ["open", url].map(|s| s.encode_utf16().chain([0]).collect::<Vec<u16>>());
    // SAFETY: NUL-terminated strings that outlive the call.
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(null_mut(), open.as_ptr(), url.as_ptr(), null_mut(), null_mut(), 1);
    }
}

fn run_key() -> [Vec<u16>; 2] {
    ["Software\\Microsoft\\Windows\\CurrentVersion\\Run\0", "TinyDictation\0"].map(|s| s.encode_utf16().collect())
}

pub fn autostart() -> bool {
    let [key, name] = run_key();
    // SAFETY: NUL-terminated strings; no output is asked for.
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), null_mut()) == 0 }
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    let [key, name] = run_key();
    // SAFETY: NUL-terminated strings; the value's length is in bytes, with its NUL.
    let r = unsafe {
        if on {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let v: Vec<u16> = format!("\"{}\" --hidden\0", exe.display()).encode_utf16().collect();
            RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, v.as_ptr().cast(), (v.len() * 2) as u32)
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr())
        }
    };
    if r == 0 { Ok(()) } else { Err(format!("Windows refused the change (error {r}).")) }
}
