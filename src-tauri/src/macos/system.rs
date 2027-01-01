//! Permissions, the theme, opening at login.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_avf_audio::AVAudioApplication;
use objc2_core_foundation::{CFBoolean, CFDictionary, CFString, kCFBooleanTrue};
use objc2_foundation::{NSUserDefaults, ns_string};

pub const MIC_SETTINGS: &str = "System Settings > Privacy & Security > Microphone";
pub const MIC_ALLOWED: &str = "System Settings > Privacy & Security > Microphone allows TinyDictation";
pub const REFUSED: &str = "macOS did not let TinyDictation type there. Check System Settings > Privacy & Security > Accessibility.";

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: Option<&CFDictionary<CFString, CFBoolean>>) -> u8;
    static kAXTrustedCheckOptionPrompt: &'static CFString;
}

/// Whether macOS lets the app see and press keys.
pub fn access() -> bool {
    // SAFETY: no preconditions.
    unsafe { AXIsProcessTrusted() != 0 }
}

/// Has macOS ask for that permission, which also puts the app in the list in System Settings. It asks once; after that,
/// opens the list.
pub fn ask_access() {
    static ASKED: AtomicBool = AtomicBool::new(false);
    if ASKED.swap(true, Relaxed) {
        return open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility");
    }
    // SAFETY: constants, and the option is a boolean.
    unsafe {
        let options = CFDictionary::from_slices(&[kAXTrustedCheckOptionPrompt], &[kCFBooleanTrue.unwrap()]);
        AXIsProcessTrustedWithOptions(Some(&options));
    }
}

/// Has macOS ask for the microphone now, rather than in the middle of the first sentence. Asks only once, ever.
pub fn ask_microphone() {
    // SAFETY: the block takes the answer and may run on any thread.
    unsafe { AVAudioApplication::requestRecordPermissionWithCompletionHandler(&RcBlock::new(|_: Bool| {})) };
}

/// The theme macOS gives to apps.
pub fn system_theme() -> &'static str {
    let style = NSUserDefaults::standardUserDefaults().stringForKey(ns_string!("AppleInterfaceStyle"));
    if style.is_some_and(|s| s.to_string() == "Dark") { "dark" } else { "light" }
}

/// Opens a web page in the browser.
pub fn open_url(url: &str) {
    let _ = std::process::Command::new("/usr/bin/open").arg(url).status();
}

fn agent() -> Option<PathBuf> {
    Some(std::env::home_dir()?.join("Library/LaunchAgents/app.tinydictation.plist"))
}

pub fn autostart() -> bool {
    agent().is_some_and(|p| p.exists())
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    let path = agent().ok_or("There is no home folder.")?;
    let refused = |e: std::io::Error| format!("macOS refused the change ({e}).");
    if !on {
        return std::fs::remove_file(path).map_err(refused);
    }
    let exe = std::env::current_exe().map_err(refused)?.display().to_string();
    if exe.starts_with("/Volumes/") || exe.contains("/AppTranslocation/") {
        return Err("Move TinyDictation to the Applications folder first.".into());
    }
    std::fs::create_dir_all(path.parent().unwrap()).and_then(|_| std::fs::write(path, plist(&exe))).map_err(refused)
}

fn plist(exe: &str) -> String {
    let exe = exe.replace('&', "&amp;").replace('<', "&lt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>app.tinydictation</string>
	<key>ProgramArguments</key>
	<array>
		<string>{exe}</string>
		<string>--hidden</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>ProcessType</key>
	<string>Interactive</string>
</dict>
</plist>
"#
    )
}
