//! Input permissions, desktop theme, browser links, and XDG autostart on Linux.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

pub const MIC_SETTINGS: &str = "your system sound settings";
pub const MIC_ALLOWED: &str = "your microphone is enabled and unmuted";
pub const REFUSED: &str = "Linux did not let TinyDictation type there. Check input permissions.";

const UDEV_RULE: &str = concat!(
    "KERNEL==\"uinput\", SUBSYSTEM==\"misc\", GROUP=\"input\", MODE=\"0660\", TAG+=\"uaccess\", OPTIONS+=\"static_node=uinput\"\n",
    "SUBSYSTEM==\"input\", KERNEL==\"event*\", ENV{ID_INPUT_KEYBOARD}==\"1\", GROUP=\"input\", MODE=\"0660\", TAG+=\"uaccess\"\n",
    "SUBSYSTEM==\"input\", KERNEL==\"event*\", ENV{ID_INPUT_MOUSE}==\"1\", GROUP=\"input\", MODE=\"0660\", TAG+=\"uaccess\"\n",
);

/// Whether TinyDictation can read input devices and inject keystrokes via `/dev/uinput`.
pub fn access() -> bool {
    super::keys::has_input_access()
}

/// Installs a udev rule via polkit (`pkexec`) so the active desktop user can read keyboards and write to `/dev/uinput`.
pub fn ask_access() {
    static ASKING: AtomicBool = AtomicBool::new(false);
    if ASKING.swap(true, Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        let user = std::env::var("USER").unwrap_or_default();
        let valid_user = !user.is_empty() && user.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        let group_cmd = if valid_user {
            format!(
                "groupadd -f input 2>/dev/null || true; \
                 usermod -aG input {user} 2>/dev/null || true; \
                 if command -v setfacl >/dev/null 2>&1; then setfacl -m u:{user}:rw /dev/uinput /dev/input/event* 2>/dev/null || true; fi; "
            )
        } else {
            String::new()
        };
        let script = format!(
            "PATH=\"$PATH:/usr/sbin:/sbin\"; \
             modprobe uinput 2>/dev/null || true; \
             printf '%s' \"$1\" > /etc/udev/rules.d/99-tinydictation.rules && \
             udevadm control --reload-rules && \
             udevadm trigger --subsystem-match=input --subsystem-match=misc; \
             {group_cmd}"
        );
        let _ = Command::new("pkexec").args(["sh", "-c", &script, "sh", UDEV_RULE]).status();
        ASKING.store(false, Relaxed);
    });
}

/// The desktop theme reported by XDG Desktop Portal / GNOME / environment, cached briefly because the overlay polls every frame.
pub fn system_theme() -> &'static str {
    static CACHE: Mutex<Option<(Instant, &'static str)>> = Mutex::new(None);
    let mut guard = CACHE.lock().unwrap();
    if let Some((at, theme)) = *guard
        && at.elapsed() < Duration::from_secs(2)
    {
        return theme;
    }
    let theme = detect_theme();
    *guard = Some((Instant::now(), theme));
    theme
}

fn detect_theme() -> &'static str {
    if let Ok(out) = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.portal.Desktop",
            "--object-path",
            "/org/freedesktop/portal/desktop",
            "--method",
            "org.freedesktop.portal.Settings.Read",
            "org.freedesktop.appearance",
            "color-scheme",
        ])
        .output()
        && out.status.success()
    {
        let s = String::from_utf8_lossy(&out.stdout);
        if s.contains("uint32 1") {
            return "dark";
        }
        if s.contains("uint32 2") || s.contains("uint32 0") {
            return "light";
        }
    }
    if let Ok(out) = Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "color-scheme"]).output()
        && out.status.success()
    {
        if String::from_utf8_lossy(&out.stdout).contains("prefer-dark") {
            return "dark";
        }
        return "light";
    }
    if std::env::var("GTK_THEME").is_ok_and(|t| t.to_ascii_lowercase().contains("dark")) {
        return "dark";
    }
    "light"
}

/// Opens a web page in the user's browser.
pub fn open_url(url: &str) {
    let _ = Command::new("xdg-open").arg(url).spawn();
}

/// Whether a tray backend (`libayatana-appindicator3` or `libappindicator3`) is loadable on this system.
pub fn has_tray() -> bool {
    static HAS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HAS.get_or_init(|| {
        [c"libayatana-appindicator3.so.1", c"libappindicator3.so.1"].iter().any(|name| {
            // SAFETY: `name` is a static NUL-terminated library filename.
            let h = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
            if !h.is_null() {
                unsafe { libc::dlclose(h) };
                true
            } else {
                false
            }
        })
    })
}

fn desktop_file() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|h| h.join(".config")))?;
    Some(config.join("autostart/app.tinydictation.desktop"))
}

/// What to start at login. An AppImage runs from a mount that is gone once it quits, so there it is the AppImage file.
/// Programs started by some other AppImage inherit its variables, hence the look at where this one runs from.
fn program(exe: PathBuf, appimage: Option<PathBuf>, appdir: Option<PathBuf>) -> PathBuf {
    match (appimage, appdir) {
        (Some(file), Some(dir)) if dir.is_absolute() && dir != Path::new("/") && exe.starts_with(&dir) => file,
        _ => exe,
    }
}

pub fn autostart() -> bool {
    desktop_file().is_some_and(|p| p.exists())
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    let path = desktop_file().ok_or("Could not locate the user config directory.")?;
    let refused = |e: std::io::Error| format!("Could not update autostart ({e}).");
    if !on {
        return match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(refused(e)),
        };
    }
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    let appdir = var("APPDIR").map(|d| d.canonicalize().unwrap_or(d));
    let exe = program(std::env::current_exe().map_err(refused)?, var("APPIMAGE"), appdir).display().to_string();
    let escaped = exe.replace('\\', "\\\\").replace('"', "\\\"");
    let entry = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=TinyDictation\n\
         Comment=Hold a key, speak, and the words are typed where your cursor is.\n\
         Exec=\"{escaped}\" --hidden\n\
         Terminal=false\n\
         Categories=Utility;Accessibility;\n\
         X-GNOME-Autostart-enabled=true\n"
    );
    std::fs::create_dir_all(path.parent().unwrap()).and_then(|_| std::fs::write(path, entry)).map_err(refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_the_appimage_and_not_its_mount() {
        let start = |exe: &str, appimage: Option<&str>, appdir: Option<&str>| program(exe.into(), appimage.map(Into::into), appdir.map(Into::into));
        let (file, mount) = (Some("/home/me/TinyDictation.AppImage"), Some("/tmp/.mount_TinyDiAbc"));
        assert_eq!(start("/tmp/.mount_TinyDiAbc/usr/bin/tinydictation", file, mount), Path::new("/home/me/TinyDictation.AppImage"));
        // installed, and started from a terminal that is an AppImage itself
        assert_eq!(start("/usr/bin/tinydictation", Some("/opt/Terminal.AppImage"), Some("/tmp/.mount_TermXyz")), Path::new("/usr/bin/tinydictation"));
        assert_eq!(start("/usr/bin/tinydictation", None, None), Path::new("/usr/bin/tinydictation"));
    }
}
