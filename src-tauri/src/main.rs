#![windows_subsystem = "windows"]

mod audio;
mod keys;
mod models;
mod overlay;
mod speech;

use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::Mutex;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Sender, channel};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::menu::{CheckMenuItem, Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, Theme, WebviewUrl, WebviewWindowBuilder};
use windows_sys::Win32::System::Registry::*;

use keys::Trigger;
use models::CATALOG;
use speech::{Model, Msg};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    trigger: Trigger,
    /// Start, then press again to stop; otherwise talk while held. Keys that type are held for a moment to start.
    toggle: bool,
    /// Press Enter after the text, which sends it in chats.
    enter: bool,
    /// Make that Ctrl + Enter, for apps where Enter alone starts a new line.
    ctrl_enter: bool,
    language: String,
    /// Empty: the system's default.
    microphone: String,
    /// "light" or "dark"; empty: as Windows.
    theme: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { trigger: Trigger::default(), toggle: false, enter: false, ctrl_enter: false, language: "en".into(), microphone: String::new(), theme: String::new() }
    }
}

pub struct App {
    settings: Mutex<Settings>,
    model: Mutex<Model>,
    /// The last error, for a window opened after it happened.
    last: Mutex<Option<String>>,
    tx: Mutex<Sender<Msg>>,
    config: PathBuf,
    models: PathBuf,
}

impl Settings {
    fn theme(&self) -> Option<Theme> {
        match self.theme.as_str() {
            "light" => Some(Theme::Light),
            "dark" => Some(Theme::Dark),
            _ => None,
        }
    }

    fn dark(&self) -> bool {
        if self.theme.is_empty() { system_theme() == "dark" } else { self.theme == "dark" }
    }
}

/// The theme Windows gives to apps.
fn system_theme() -> &'static str {
    let [key, name] = ["Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0", "AppsUseLightTheme\0"].map(|s| s.encode_utf16().collect::<Vec<u16>>());
    let (mut light, mut len) = (1u32, 4u32);
    // SAFETY: NUL-terminated strings, and room for the one DWORD asked for.
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, null_mut(), (&raw mut light).cast(), &mut len) };
    if light == 0 { "dark" } else { "light" }
}

impl App {
    fn send(&self, m: Msg) {
        let _ = self.tx.lock().unwrap().send(m);
    }
}

fn set_model(app: &AppHandle, m: Model) {
    keys::READY.store(matches!(m, Model::Ready { .. }), Relaxed);
    *app.state::<App>().model.lock().unwrap() = m.clone();
    let _ = app.emit("model", m);
}

/// Everything the window shows.
#[tauri::command]
fn snapshot(app: State<App>) -> Value {
    let s = app.settings.lock().unwrap().clone();
    json!({
        "trigger": s.trigger.name(),
        "types": s.trigger.types(),
        "settings": s,
        "autostart": autostart(),
        "catalog": &*CATALOG,
        "model": *app.model.lock().unwrap(),
        "error": *app.last.lock().unwrap(),
        "version": env!("CARGO_PKG_VERSION"),
    })
}

#[tauri::command(async)]
fn microphones() -> Vec<String> {
    audio::microphones()
}

#[tauri::command]
fn save(handle: AppHandle, app: State<App>, mut settings: Settings) -> Result<(), String> {
    if CATALOG.language(&settings.language).is_none() {
        return Err("Unknown language".into());
    }
    if settings.theme == system_theme() {
        settings.theme.clear(); // back in step with Windows: keep following it
    }
    if let Some(w) = handle.get_webview_window("main") {
        let _ = w.set_theme(settings.theme());
    }
    keys::set_trigger(settings.trigger, settings.toggle);
    let json = serde_json::to_string_pretty(&settings).unwrap();
    let new_language = std::mem::replace(&mut *app.settings.lock().unwrap(), settings.clone()).language != settings.language;
    if new_language {
        app.send(Msg::Load);
    }
    std::fs::create_dir_all(app.config.parent().unwrap()).and_then(|_| std::fs::write(&app.config, json)).map_err(|e| format!("The settings could not be saved: {e}"))
}

#[tauri::command]
fn capture_key(on: bool) {
    keys::capture(on);
}

#[tauri::command]
fn record(app: State<App>, on: bool) {
    app.send(if on { Msg::Start { from_app: true } } else { Msg::Stop });
}

#[tauri::command]
fn download(app: AppHandle) {
    let st = app.state::<App>();
    let lang = st.settings.lock().unwrap().language.clone();
    let (Some(pack), dir) = (CATALOG.language(&lang).map(|l| l.pack), st.models.clone()) else { return };
    if matches!(*st.model.lock().unwrap(), Model::Downloading { .. }) {
        return;
    }
    set_model(&app, Model::Downloading { progress: 0.0 });
    let app = app.clone();
    std::thread::spawn(move || {
        let shown = std::cell::Cell::new(0.0);
        let r = CATALOG.download(&dir, pack, |progress| {
            if progress - shown.get() >= 0.01 {
                shown.set(progress);
                set_model(&app, Model::Downloading { progress });
            }
        });
        match r {
            Ok(()) => app.state::<App>().send(Msg::Load),
            Err(e) => set_model(&app, Model::Missing { bytes: CATALOG.download_size(&dir, pack), error: Some(e) }),
        }
    });
}

#[tauri::command]
fn open_link(which: &str) {
    let url = match which {
        "app" => "https://github.com/dagmawibabi/tinydictation\0",
        "code" => "https://github.com/dkaraush/tinyasr\0",
        _ => "https://huggingface.co/TelegramMessenger/TinyASR\0",
    };
    let (open, url): (Vec<u16>, Vec<u16>) = ("open\0".encode_utf16().collect(), url.encode_utf16().collect());
    // SAFETY: NUL-terminated strings that outlive the call.
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(null_mut(), open.as_ptr(), url.as_ptr(), null_mut(), null_mut(), 1);
    }
}

fn run_key() -> [Vec<u16>; 2] {
    ["Software\\Microsoft\\Windows\\CurrentVersion\\Run\0", "TinyDictation\0"].map(|s| s.encode_utf16().collect())
}

fn autostart() -> bool {
    let [key, name] = run_key();
    // SAFETY: NUL-terminated strings; no output is asked for.
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), null_mut()) == 0 }
}

#[tauri::command]
fn set_autostart(on: bool) -> Result<(), String> {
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

/// Shows the window, creating it if it was closed: while the app is in the tray there is no web view at all.
pub fn open_window(app: &AppHandle) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = a.get_webview_window("main") {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
            return;
        }
        let theme = a.state::<App>().settings.lock().unwrap().theme();
        let _ = WebviewWindowBuilder::new(&a, "main", WebviewUrl::default())
            .title("TinyDictation")
            .inner_size(400.0, 720.0)
            .resizable(false)
            .maximizable(false)
            .center()
            .theme(theme)
            .build();
    });
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| open_window(app)))
        // without this Tauri's raw input keeps the keyboard hook from seeing keys typed in our own window
        .device_event_filter(tauri::DeviceEventFilter::Always)
        .invoke_handler(tauri::generate_handler![snapshot, microphones, save, capture_key, record, download, open_link, set_autostart])
        .setup(|app| {
            let h = app.handle().clone();
            let config = app.path().app_config_dir()?.join("settings.json");
            let dir = app.path().app_local_data_dir()?.join("models");
            if let Ok(d) = app.path().resource_dir() {
                let _ = models::BUNDLED.set(d.join("models"));
            }
            let settings: Settings = std::fs::read(&config).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            keys::set_trigger(settings.trigger, settings.toggle);
            let (tx, rx) = channel();
            app.manage(App {
                settings: Mutex::new(settings),
                model: Mutex::new(Model::Loading),
                last: Mutex::new(None),
                tx: Mutex::new(tx.clone()),
                config,
                models: dir.clone(),
            });
            let a = h.clone();
            overlay::start(move || a.state::<App>().settings.lock().unwrap().dark());
            let a = h.clone();
            keys::start(tx.clone(), move |r| {
                let _ = a.emit(
                    "captured",
                    match r {
                        None => json!({}),
                        Some(Err(error)) => json!({ "error": error }),
                        Some(Ok(t)) => json!({ "trigger": t, "name": t.name(), "types": t.types() }),
                    },
                );
            });
            let _ = tx.send(Msg::Load);
            let a = h.clone();
            std::thread::spawn(move || speech::run(a, dir, tx, rx));

            let open = MenuItem::with_id(app, "open", "Open", true, None::<&str>)?;
            let pause = CheckMenuItem::with_id(app, "pause", "Pause", true, false, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("TinyDictation")
                .menu(&Menu::with_items(app, &[&open, &pause, &quit])?)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, e| match e.id().as_ref() {
                    "open" => open_window(app),
                    "pause" => keys::PAUSED.store(pause.is_checked().unwrap_or(false), Relaxed),
                    _ => app.exit(0),
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                        open_window(tray.app_handle());
                    }
                })
                .build(app)?;
            if !std::env::args().any(|a| a == "--hidden") {
                open_window(&h);
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("TinyDictation could not start")
        .run(|_, e| {
            // closing the window leaves the app in the tray
            if let RunEvent::ExitRequested { api, code: None, .. } = e {
                api.prevent_exit();
            }
        });
}
