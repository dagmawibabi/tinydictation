//! The Linux side of [`crate::keys`]: `evdev` keyboard grab + `uinput` virtual keyboard (Wayland & X11),
//! with `XTest` Unicode typing on X11 sessions and `Ctrl+Shift+U` fallback on Wayland.

use std::cell::Cell;
use std::ffi::{CStr, CString, c_int};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use x11_dl::xlib::{AnyPropertyType, CurrentTime, Display, KeySym, Window, Xlib};
use x11_dl::xtest::Xf86vmode as XTest;

use crate::keys::{ALT, CTRL, SHIFT, WIN, held_long, on_key};

// Linux evdev key codes (<linux/input-event-codes.h>).
pub const ESCAPE: u16 = 1;
const KEY_1: u16 = 2;
const KEY_2: u16 = 3;
const KEY_3: u16 = 4;
const KEY_4: u16 = 5;
const KEY_5: u16 = 6;
const KEY_6: u16 = 7;
const KEY_7: u16 = 8;
const KEY_8: u16 = 9;
const KEY_9: u16 = 10;
const KEY_0: u16 = 11;
const KEY_MINUS: u16 = 12;
const KEY_EQUAL: u16 = 13;
const KEY_BACKSPACE: u16 = 14;
const KEY_TAB: u16 = 15;
const KEY_Q: u16 = 16;
const KEY_W: u16 = 17;
const KEY_E: u16 = 18;
const KEY_R: u16 = 19;
const KEY_T: u16 = 20;
const KEY_Y: u16 = 21;
const KEY_U: u16 = 22;
const KEY_I: u16 = 23;
const KEY_O: u16 = 24;
const KEY_P: u16 = 25;
const KEY_LEFTBRACE: u16 = 26;
const KEY_RIGHTBRACE: u16 = 27;
const KEY_ENTER: u16 = 28;
const KEY_LEFTCTRL: u16 = 29;
const KEY_A: u16 = 30;
const KEY_S: u16 = 31;
const KEY_D: u16 = 32;
const KEY_F: u16 = 33;
const KEY_G: u16 = 34;
const KEY_H: u16 = 35;
const KEY_J: u16 = 36;
const KEY_K: u16 = 37;
const KEY_L: u16 = 38;
const KEY_SEMICOLON: u16 = 39;
const KEY_APOSTROPHE: u16 = 40;
const KEY_GRAVE: u16 = 41;
const KEY_LEFTSHIFT: u16 = 42;
const KEY_BACKSLASH: u16 = 43;
const KEY_Z: u16 = 44;
const KEY_X: u16 = 45;
const KEY_C: u16 = 46;
const KEY_V: u16 = 47;
const KEY_B: u16 = 48;
const KEY_N: u16 = 49;
const KEY_M: u16 = 50;
const KEY_COMMA: u16 = 51;
const KEY_DOT: u16 = 52;
const KEY_SLASH: u16 = 53;
const KEY_RIGHTSHIFT: u16 = 54;
const KEY_KPASTERISK: u16 = 55;
const KEY_LEFTALT: u16 = 56;
pub const SPACE: u16 = 57;
const KEY_CAPSLOCK: u16 = 58;
const KEY_F1: u16 = 59;
const KEY_F10: u16 = 68;
const KEY_NUMLOCK: u16 = 69;
const KEY_SCROLLLOCK: u16 = 70;
const KEY_KP7: u16 = 71;
const KEY_KPDOT: u16 = 83;
const KEY_102ND: u16 = 86;
const KEY_F11: u16 = 87;
const KEY_F12: u16 = 88;
const KEY_KPENTER: u16 = 96;
const KEY_RIGHTCTRL: u16 = 97;
const KEY_KPSLASH: u16 = 98;
const KEY_SYSRQ: u16 = 99;
const KEY_RIGHTALT: u16 = 100;
const KEY_HOME: u16 = 102;
const KEY_UP: u16 = 103;
const KEY_PAGEUP: u16 = 104;
const KEY_LEFT: u16 = 105;
const KEY_RIGHT: u16 = 106;
const KEY_END: u16 = 107;
const KEY_DOWN: u16 = 108;
const KEY_PAGEDOWN: u16 = 109;
const KEY_INSERT: u16 = 110;
const KEY_DELETE: u16 = 111;
const KEY_KPEQUAL: u16 = 117;
const KEY_PAUSE: u16 = 119;
const KEY_LEFTMETA: u16 = 125;
const KEY_RIGHTMETA: u16 = 126;
const KEY_COMPOSE: u16 = 127;
const KEY_F13: u16 = 183;
const KEY_F24: u16 = 194;
const BTN_LEFT: usize = 0x110;
const BTN_RIGHT: usize = 0x111;
const BTN_MIDDLE: usize = 0x112;

const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const SYN_REPORT: u16 = 0;
const BUS_USB: u16 = 0x03;

const VDEV_NAME: &str = "TinyDictation Virtual Keyboard";

// Kernel ioctls verified against <linux/input.h> and <linux/uinput.h>.
const EVIOCGRAB: libc::Ioctl = 0x4004_4590u32 as libc::Ioctl;
const UI_DEV_CREATE: libc::Ioctl = 0x5501u32 as libc::Ioctl;
const UI_DEV_DESTROY: libc::Ioctl = 0x5502u32 as libc::Ioctl;
const UI_SET_EVBIT: libc::Ioctl = 0x4004_5564u32 as libc::Ioctl;
const UI_SET_KEYBIT: libc::Ioctl = 0x4004_5565u32 as libc::Ioctl;
const EVIOCGNAME_256: libc::Ioctl = 0x8100_4506u32 as libc::Ioctl;
const EVIOCGBIT_0_8: libc::Ioctl = 0x8008_4520u32 as libc::Ioctl;
const EVIOCGBIT_KEY_96: libc::Ioctl = 0x8060_4521u32 as libc::Ioctl;
const EVIOCGKEY_96: libc::Ioctl = 0x8060_4518u32 as libc::Ioctl;

pub const MODIFIERS: [(u8, &str); 4] = [(CTRL, "Ctrl"), (ALT, "Alt"), (SHIFT, "Shift"), (WIN, "Super")];

#[repr(C)]
#[derive(Clone, Copy)]
struct InputEvent {
    tv_sec: libc::time_t,
    tv_usec: libc::suseconds_t,
    kind: u16,
    code: u16,
    value: i32,
}

#[repr(C)]
struct InputId {
    bustype: u16,
    vendor: u16,
    product: u16,
    version: u16,
}

#[repr(C)]
struct UinputUserDev {
    name: [u8; 80],
    id: InputId,
    ff_effects_max: u32,
    absmax: [i32; 64],
    absmin: [i32; 64],
    absfuzz: [i32; 64],
    absflat: [i32; 64],
}

static UINPUT: Mutex<Option<File>> = Mutex::new(None);
static CLICKED: AtomicBool = AtomicBool::new(false);

const MOD_KEYS: [u16; 8] = [KEY_LEFTCTRL, KEY_RIGHTCTRL, KEY_LEFTALT, KEY_RIGHTALT, KEY_LEFTSHIFT, KEY_RIGHTSHIFT, KEY_LEFTMETA, KEY_RIGHTMETA];
static MOD_STATE: [AtomicBool; 8] = [
    AtomicBool::new(false),
    AtomicBool::new(false),
    AtomicBool::new(false),
    AtomicBool::new(false),
    AtomicBool::new(false),
    AtomicBool::new(false),
    AtomicBool::new(false),
    AtomicBool::new(false),
];

thread_local! {
    static DUE: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub fn modifier(vk: u16) -> u8 {
    match vk {
        KEY_LEFTCTRL | KEY_RIGHTCTRL => CTRL,
        KEY_LEFTALT | KEY_RIGHTALT => ALT,
        KEY_LEFTSHIFT | KEY_RIGHTSHIFT => SHIFT,
        KEY_LEFTMETA | KEY_RIGHTMETA => WIN,
        _ => 0,
    }
}

/// Pressing it types a character.
pub fn types(vk: u16) -> bool {
    matches!(
        vk,
        SPACE
            | KEY_1..=KEY_EQUAL
            | KEY_Q..=KEY_RIGHTBRACE
            | KEY_A..=KEY_GRAVE
            | KEY_BACKSLASH..=KEY_SLASH
            | KEY_KPASTERISK
            | KEY_KP7..=KEY_KPDOT
            | KEY_102ND
            | KEY_KPSLASH
            | KEY_KPEQUAL
    )
}

/// Needed for everyday typing. `plain`: pressed without Ctrl, Alt or Super.
pub fn needed(vk: u16, plain: bool) -> bool {
    matches!(vk, KEY_LEFTCTRL | KEY_LEFTALT | KEY_LEFTSHIFT | KEY_LEFTMETA)
        || plain && matches!(vk, KEY_ENTER | KEY_TAB | KEY_BACKSPACE | KEY_DELETE | KEY_KPENTER | KEY_HOME..=KEY_PAGEDOWN)
}

pub fn key_name(vk: u16) -> String {
    let fixed = match vk {
        SPACE => "Space",
        ESCAPE => "Esc",
        KEY_LEFTCTRL => "Left Ctrl",
        KEY_RIGHTCTRL => "Right Ctrl",
        KEY_LEFTALT => "Left Alt",
        KEY_RIGHTALT => "Right Alt",
        KEY_LEFTSHIFT => "Left Shift",
        KEY_RIGHTSHIFT => "Right Shift",
        KEY_LEFTMETA => "Left Super",
        KEY_RIGHTMETA => "Right Super",
        KEY_CAPSLOCK => "Caps Lock",
        KEY_ENTER => "Enter",
        KEY_TAB => "Tab",
        KEY_BACKSPACE => "Backspace",
        KEY_DELETE => "Delete",
        KEY_INSERT => "Insert",
        KEY_HOME => "Home",
        KEY_END => "End",
        KEY_PAGEUP => "Page Up",
        KEY_PAGEDOWN => "Page Down",
        KEY_LEFT => "Left",
        KEY_RIGHT => "Right",
        KEY_UP => "Up",
        KEY_DOWN => "Down",
        KEY_PAUSE => "Pause",
        KEY_SYSRQ => "Print Screen",
        KEY_NUMLOCK => "Num Lock",
        KEY_SCROLLLOCK => "Scroll Lock",
        KEY_COMPOSE => "Menu",
        KEY_KPENTER => "Num Enter",
        KEY_KPSLASH => "Num /",
        KEY_KPASTERISK => "Num *",
        KEY_KPEQUAL => "Num =",
        71 => "Num 7",
        72 => "Num 8",
        73 => "Num 9",
        74 => "Num -",
        75 => "Num 4",
        76 => "Num 5",
        77 => "Num 6",
        78 => "Num +",
        79 => "Num 1",
        80 => "Num 2",
        81 => "Num 3",
        82 => "Num 0",
        83 => "Num .",
        KEY_MINUS => "-",
        KEY_EQUAL => "=",
        KEY_LEFTBRACE => "[",
        KEY_RIGHTBRACE => "]",
        KEY_SEMICOLON => ";",
        KEY_APOSTROPHE => "'",
        KEY_GRAVE => "`",
        KEY_BACKSLASH => "\\",
        KEY_COMMA => ",",
        KEY_DOT => ".",
        KEY_SLASH => "/",
        KEY_102ND => "\\",
        KEY_F1..=KEY_F10 => return format!("F{}", vk - KEY_F1 + 1),
        KEY_F11 => "F11",
        KEY_F12 => "F12",
        KEY_F13..=KEY_F24 => return format!("F{}", vk - KEY_F13 + 13),
        2..=10 => return format!("{}", vk - 1),
        11 => "0",
        16..=25 => return ["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"][(vk - 16) as usize].into(),
        30..=38 => return ["A", "S", "D", "F", "G", "H", "J", "K", "L"][(vk - 30) as usize].into(),
        44..=50 => return ["Z", "X", "C", "V", "B", "N", "M"][(vk - 44) as usize].into(),
        _ => "",
    };
    if !fixed.is_empty() { fixed.into() } else { format!("Key {vk}") }
}

pub fn mods_down() -> u8 {
    let mut m = 0;
    for (i, &vk) in MOD_KEYS.iter().enumerate() {
        if MOD_STATE[i].load(Relaxed) {
            m |= modifier(vk);
        }
    }
    m
}

fn update_mod(vk: u16, down: bool) {
    if let Some(i) = MOD_KEYS.iter().position(|&k| k == vk) {
        MOD_STATE[i].store(down, Relaxed);
    }
}

pub fn start_timer(ms: u32) -> usize {
    DUE.set(Some(Instant::now() + Duration::from_millis(ms as u64)));
    1
}

pub fn stop_timer(_: usize) {
    DUE.set(None);
}

fn is_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}

fn is_x11() -> bool {
    !is_wayland() && std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty())
}

fn has_bit(bits: &[u8], bit: usize) -> bool {
    bits.get(bit / 8).is_some_and(|&b| (b >> (bit % 8)) & 1 != 0)
}

fn device_name(fd: RawFd) -> String {
    let mut buf = [0u8; 256];
    // SAFETY: `buf` is 256 bytes, matching `EVIOCGNAME_256`.
    let n = unsafe { libc::ioctl(fd, EVIOCGNAME_256, buf.as_mut_ptr()) };
    if n <= 0 {
        return String::new();
    }
    CStr::from_bytes_until_nul(&buf[..n as usize]).map_or_else(|_| String::new(), |s| s.to_string_lossy().into_owned())
}

fn key_bits(fd: RawFd) -> Option<[u8; 96]> {
    let mut ev = [0u8; 8];
    // SAFETY: `ev` is 8 bytes, matching `EVIOCGBIT_0_8`.
    if unsafe { libc::ioctl(fd, EVIOCGBIT_0_8, ev.as_mut_ptr()) } < 0 || !has_bit(&ev, EV_KEY as usize) {
        return None;
    }
    let mut keys = [0u8; 96];
    // SAFETY: `keys` is 96 bytes, matching `EVIOCGBIT_KEY_96`.
    if unsafe { libc::ioctl(fd, EVIOCGBIT_KEY_96, keys.as_mut_ptr()) } < 0 {
        return None;
    }
    Some(keys)
}

fn is_keyboard_fd(fd: RawFd) -> bool {
    if device_name(fd) == VDEV_NAME {
        return false;
    }
    key_bits(fd).is_some_and(|k| has_bit(&k, SPACE as usize) && has_bit(&k, KEY_A as usize) && has_bit(&k, KEY_ENTER as usize))
}

fn is_mouse_fd(fd: RawFd) -> bool {
    if device_name(fd) == VDEV_NAME {
        return false;
    }
    key_bits(fd).is_some_and(|k| has_bit(&k, BTN_LEFT) && !has_bit(&k, KEY_A as usize))
}

fn open_nonblock(path: &std::path::Path) -> Option<File> {
    let c = CString::new(path.to_str()?).ok()?;
    // SAFETY: NUL-terminated path string.
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC) };
    if fd < 0 { None } else { Some(unsafe { File::from_raw_fd(fd) }) }
}

pub fn has_input_access() -> bool {
    if OpenOptions::new().write(true).open("/dev/uinput").is_err() {
        return false;
    }
    let Ok(entries) = fs::read_dir("/dev/input") else { return false };
    entries.flatten().any(|e| {
        e.file_name().to_str().is_some_and(|n| n.starts_with("event")) && open_nonblock(&e.path()).is_some_and(|f| is_keyboard_fd(f.as_raw_fd()))
    })
}

fn open_uinput() -> Option<File> {
    let c = CString::new("/dev/uinput").ok()?;
    // SAFETY: NUL-terminated static path.
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_WRONLY | libc::O_NONBLOCK | libc::O_CLOEXEC) };
    if fd < 0 {
        return None;
    }
    // SAFETY: `fd` is a valid `/dev/uinput` descriptor.
    let file = unsafe { File::from_raw_fd(fd) };
    unsafe {
        if libc::ioctl(fd, UI_SET_EVBIT, EV_KEY as c_int) < 0 || libc::ioctl(fd, UI_SET_EVBIT, EV_SYN as c_int) < 0 {
            return None;
        }
        for code in 1..=255 {
            let _ = libc::ioctl(fd, UI_SET_KEYBIT, code as c_int);
        }
    }
    let mut dev: UinputUserDev = unsafe { std::mem::zeroed() };
    let name = VDEV_NAME.as_bytes();
    dev.name[..name.len()].copy_from_slice(name);
    dev.id = InputId { bustype: BUS_USB, vendor: 0x1234, product: 0x5678, version: 1 };
    // SAFETY: `UinputUserDev` is POD with `size_of::<UinputUserDev>() == 1116`.
    let bytes = unsafe { std::slice::from_raw_parts((&raw const dev).cast::<u8>(), size_of::<UinputUserDev>()) };
    if (&file).write_all(bytes).is_err() {
        return None;
    }
    // SAFETY: `fd` has a written `uinput_user_dev` header.
    if unsafe { libc::ioctl(fd, UI_DEV_CREATE) } < 0 {
        return None;
    }
    Some(file)
}

fn emit_events(events: &[(u16, u16, i32)]) -> bool {
    let mut guard = UINPUT.lock().unwrap();
    let Some(file) = guard.as_mut() else { return false };
    let mut buf = Vec::with_capacity((events.len() + 1) * size_of::<InputEvent>());
    for &(kind, code, value) in events.iter().chain(&[(EV_SYN, SYN_REPORT, 0)]) {
        let ev = InputEvent { tv_sec: 0, tv_usec: 0, kind, code, value };
        // SAFETY: `InputEvent` is POD.
        let raw = unsafe { std::slice::from_raw_parts((&raw const ev).cast::<u8>(), size_of::<InputEvent>()) };
        buf.extend_from_slice(raw);
    }
    file.write_all(&buf).is_ok()
}

fn emit_key(vk: u16, value: i32) -> bool {
    emit_events(&[(EV_KEY, vk, value)])
}

fn press_key(vk: u16) -> bool {
    emit_events(&[(EV_KEY, vk, 1), (EV_KEY, vk, 0)])
}

struct Dev {
    path: String,
    file: File,
    keyboard: bool,
}

fn scan_devices(existing: &mut Vec<Dev>) {
    let Ok(entries) = fs::read_dir("/dev/input") else { return };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else { continue };
        if !name.starts_with("event") {
            continue;
        }
        let path = entry.path();
        let path_str = path.to_string_lossy().into_owned();
        if existing.iter().any(|d| d.path == path_str) {
            continue;
        }
        let Some(file) = open_nonblock(&path) else { continue };
        let fd = file.as_raw_fd();
        if is_keyboard_fd(fd) {
            // Wait briefly until no key is physically held so grabbing never traps a held key (like Enter at launch).
            for _ in 0..30 {
                let mut down = [0u8; 96];
                // SAFETY: `down` is 96 bytes, matching `EVIOCGKEY_96`.
                if unsafe { libc::ioctl(fd, EVIOCGKEY_96, down.as_mut_ptr()) } >= 0 && down.iter().all(|&b| b == 0) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            // SAFETY: exclusive grab for the lifetime of `file`.
            if unsafe { libc::ioctl(fd, EVIOCGRAB, 1 as c_int) } == 0 {
                existing.push(Dev { path: path_str, file, keyboard: true });
            }
        } else if is_mouse_fd(fd) {
            existing.push(Dev { path: path_str, file, keyboard: false });
        }
    }
}

fn open_inotify() -> Option<OwnedFd> {
    // SAFETY: flags are valid constants.
    let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
    if fd < 0 {
        return None;
    }
    let dir = CString::new("/dev/input").ok()?;
    // SAFETY: valid inotify fd and NUL-terminated path.
    unsafe { libc::inotify_add_watch(fd, dir.as_ptr(), libc::IN_CREATE | libc::IN_ATTRIB) };
    Some(unsafe { OwnedFd::from_raw_fd(fd) })
}

/// Passes every key to [`on_key`] via `evdev` + `uinput`, starting once input permissions are available.
pub fn listen() {
    loop {
        while !has_input_access() {
            std::thread::sleep(Duration::from_secs(1));
        }
        let Some(uinput) = open_uinput() else {
            std::thread::sleep(Duration::from_secs(1));
            continue;
        };
        *UINPUT.lock().unwrap() = Some(uinput);
        std::thread::sleep(Duration::from_millis(100)); // let udev register the virtual keyboard

        let mut devs = Vec::new();
        scan_devices(&mut devs);
        let inotify = open_inotify();
        let mut rescan_at: Option<Instant> = None;

        'session: loop {
            let mut pfds: Vec<libc::pollfd> = devs.iter().map(|d| libc::pollfd { fd: d.file.as_raw_fd(), events: libc::POLLIN, revents: 0 }).collect();
            if let Some(in_fd) = &inotify {
                pfds.push(libc::pollfd { fd: in_fd.as_raw_fd(), events: libc::POLLIN, revents: 0 });
            }
            let wait_ms = DUE
                .get()
                .map(|d| d.saturating_duration_since(Instant::now()).as_millis().min(500) as c_int)
                .unwrap_or(500);
            // SAFETY: `pfds` points to `pfds.len()` valid `pollfd` structs.
            let n = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, wait_ms) };
            if n < 0 {
                let err = std::io::Error::last_os_error();
                if err.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                break;
            }

            if DUE.get().is_some_and(|t| t <= Instant::now()) {
                held_long();
            }

            if let Some(in_fd) = &inotify
                && pfds.last().is_some_and(|p| p.revents & libc::POLLIN != 0)
            {
                let mut tmp = [0u8; 512];
                // SAFETY: draining non-blocking inotify events.
                while unsafe { libc::read(in_fd.as_raw_fd(), tmp.as_mut_ptr().cast(), tmp.len()) } > 0 {}
                rescan_at = Some(Instant::now() + Duration::from_millis(80));
            }

            let mut dead = Vec::new();
            for (idx, dev) in devs.iter_mut().enumerate() {
                let revents = pfds[idx].revents;
                if revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
                    dead.push(idx);
                    continue;
                }
                if revents & libc::POLLIN == 0 {
                    continue;
                }
                let mut buf = [0u8; size_of::<InputEvent>() * 64];
                loop {
                    match dev.file.read(&mut buf) {
                        Ok(0) => {
                            dead.push(idx);
                            break;
                        }
                        Ok(bytes) => {
                            let count = bytes / size_of::<InputEvent>();
                            // SAFETY: `buf` is aligned to read packed kernel events via `read_unaligned`.
                            for i in 0..count {
                                let ptr = unsafe { buf.as_ptr().add(i * size_of::<InputEvent>()).cast::<InputEvent>() };
                                let ev = unsafe { ptr.read_unaligned() };
                                if !dev.keyboard {
                                    if ev.kind == EV_KEY && ev.value == 1 && matches!(ev.code as usize, BTN_LEFT | BTN_RIGHT | BTN_MIDDLE) {
                                        CLICKED.store(true, Relaxed);
                                    }
                                    continue;
                                }
                                if ev.kind == EV_KEY {
                                    if ev.value == 2 {
                                        // Forward autorepeat only for ordinary passed keys.
                                        let (swallow, _) = on_key(ev.code, true);
                                        if !swallow {
                                            emit_key(ev.code, 2);
                                        }
                                        continue;
                                    }
                                    let down = ev.value != 0;
                                    update_mod(ev.code, down);
                                    let (swallow, mask) = on_key(ev.code, down);
                                    if mask {
                                        press_key(KEY_F24);
                                    }
                                    if !swallow {
                                        emit_key(ev.code, ev.value);
                                    }
                                } else if ev.kind != EV_SYN {
                                    // Mouse buttons on combo devices still register clicks.
                                    emit_events(&[(ev.kind, ev.code, ev.value)]);
                                }
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                        Err(_) => {
                            dead.push(idx);
                            break;
                        }
                    }
                }
            }

            for idx in dead.into_iter().rev() {
                devs.swap_remove(idx);
            }
            if rescan_at.is_some_and(|t| t <= Instant::now()) {
                rescan_at = None;
                scan_devices(&mut devs);
                if devs.is_empty() {
                    break 'session;
                }
            }
        }

        if let Some(u) = UINPUT.lock().unwrap().take() {
            // SAFETY: destroying the virtual device before closing its descriptor.
            unsafe { libc::ioctl(u.as_raw_fd(), UI_DEV_DESTROY) };
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Takes back the character before the cursor.
pub fn backspace() {
    press_key(KEY_BACKSPACE);
}

/// Presses Enter or Ctrl + Enter.
pub fn enter(ctrl: bool) -> bool {
    if ctrl {
        emit_events(&[(EV_KEY, KEY_LEFTCTRL, 1), (EV_KEY, KEY_ENTER, 1), (EV_KEY, KEY_ENTER, 0), (EV_KEY, KEY_LEFTCTRL, 0)])
    } else {
        press_key(KEY_ENTER)
    }
}

/// Releases held modifiers so characters aren't turned into shortcuts.
pub fn release_modifiers() {
    let mut need_mask = false;
    let mut ups = Vec::new();
    for (i, &vk) in MOD_KEYS.iter().enumerate() {
        if MOD_STATE[i].load(Relaxed) {
            if matches!(vk, KEY_LEFTALT | KEY_RIGHTALT | KEY_LEFTMETA | KEY_RIGHTMETA) {
                need_mask = true;
            }
            ups.push((EV_KEY, vk, 0));
        }
    }
    if need_mask {
        press_key(KEY_F24);
    }
    if !ups.is_empty() {
        emit_events(&ups);
    }
}

pub fn modifiers_in_the_way() -> bool {
    mods_down() != 0
}

/// Maps printable ASCII characters to US QWERTY `(keycode, shift)`.
fn ascii_uinput_key(c: char) -> Option<(u16, bool)> {
    let k = match c {
        ' ' => (SPACE, false),
        '\n' => (KEY_ENTER, false),
        '\t' => (KEY_TAB, false),
        'a'..='z' => ([KEY_A, KEY_B, KEY_C, KEY_D, KEY_E, KEY_F, KEY_G, KEY_H, KEY_I, KEY_J, KEY_K, KEY_L, KEY_M, KEY_N, KEY_O, KEY_P, KEY_Q, KEY_R, KEY_S, KEY_T, KEY_U, KEY_V, KEY_W, KEY_X, KEY_Y, KEY_Z][(c as u8 - b'a') as usize], false),
        'A'..='Z' => ([KEY_A, KEY_B, KEY_C, KEY_D, KEY_E, KEY_F, KEY_G, KEY_H, KEY_I, KEY_J, KEY_K, KEY_L, KEY_M, KEY_N, KEY_O, KEY_P, KEY_Q, KEY_R, KEY_S, KEY_T, KEY_U, KEY_V, KEY_W, KEY_X, KEY_Y, KEY_Z][(c as u8 - b'A') as usize], true),
        '1' => (KEY_1, false),
        '!' => (KEY_1, true),
        '2' => (KEY_2, false),
        '@' => (KEY_2, true),
        '3' => (KEY_3, false),
        '#' => (KEY_3, true),
        '4' => (KEY_4, false),
        '$' => (KEY_4, true),
        '5' => (KEY_5, false),
        '%' => (KEY_5, true),
        '6' => (KEY_6, false),
        '^' => (KEY_6, true),
        '7' => (KEY_7, false),
        '&' => (KEY_7, true),
        '8' => (KEY_8, false),
        '*' => (KEY_8, true),
        '9' => (KEY_9, false),
        '(' => (KEY_9, true),
        '0' => (KEY_0, false),
        ')' => (KEY_0, true),
        '-' => (KEY_MINUS, false),
        '_' => (KEY_MINUS, true),
        '=' => (KEY_EQUAL, false),
        '+' => (KEY_EQUAL, true),
        '[' => (KEY_LEFTBRACE, false),
        '{' => (KEY_LEFTBRACE, true),
        ']' => (KEY_RIGHTBRACE, false),
        '}' => (KEY_RIGHTBRACE, true),
        ';' => (KEY_SEMICOLON, false),
        ':' => (KEY_SEMICOLON, true),
        '\'' => (KEY_APOSTROPHE, false),
        '"' => (KEY_APOSTROPHE, true),
        '`' => (KEY_GRAVE, false),
        '~' => (KEY_GRAVE, true),
        '\\' => (KEY_BACKSLASH, false),
        '|' => (KEY_BACKSLASH, true),
        ',' => (KEY_COMMA, false),
        '<' => (KEY_COMMA, true),
        '.' => (KEY_DOT, false),
        '>' => (KEY_DOT, true),
        '/' => (KEY_SLASH, false),
        '?' => (KEY_SLASH, true),
        _ => return None,
    };
    Some(k)
}

fn type_unicode_hex(ch: char) -> bool {
    if !emit_events(&[
        (EV_KEY, KEY_LEFTCTRL, 1),
        (EV_KEY, KEY_LEFTSHIFT, 1),
        (EV_KEY, KEY_U, 1),
        (EV_KEY, KEY_U, 0),
        (EV_KEY, KEY_LEFTSHIFT, 0),
        (EV_KEY, KEY_LEFTCTRL, 0),
    ]) {
        return false;
    }
    let hex = format!("{:x}", ch as u32);
    for d in hex.chars() {
        let Some((vk, _)) = ascii_uinput_key(d) else { return false };
        if !press_key(vk) {
            return false;
        }
    }
    let ok = press_key(SPACE);
    std::thread::sleep(Duration::from_millis(2));
    ok
}

fn write_uinput(add: &[char]) -> bool {
    for (i, &c) in add.iter().enumerate() {
        if let Some((vk, shift)) = ascii_uinput_key(c) {
            let ok = if shift {
                emit_events(&[(EV_KEY, KEY_LEFTSHIFT, 1), (EV_KEY, vk, 1), (EV_KEY, vk, 0), (EV_KEY, KEY_LEFTSHIFT, 0)])
            } else {
                press_key(vk)
            };
            if !ok {
                return false;
            }
            if i % 16 == 15 {
                std::thread::sleep(Duration::from_millis(2));
            }
        } else if !type_unicode_hex(c) {
            return false;
        }
    }
    true
}

struct X11Api {
    xlib: Xlib,
    xtest: XTest,
}

// SAFETY: Xlib/XTest wrappers hold loaded function pointers; each XOpenDisplay connection is confined to one call.
unsafe impl Send for X11Api {}
unsafe impl Sync for X11Api {}

fn x11_api() -> Option<&'static X11Api> {
    static API: OnceLock<Option<X11Api>> = OnceLock::new();
    API.get_or_init(|| {
        let xlib = Xlib::open().ok()?;
        let xtest = XTest::open().ok()?;
        Some(X11Api { xlib, xtest })
    })
    .as_ref()
}

fn write_x11(add: &[char]) -> Option<bool> {
    let api = x11_api()?;
    // SAFETY: standard X11 display open/close lifecycle.
    unsafe {
        let dpy = (api.xlib.XOpenDisplay)(null());
        if dpy.is_null() {
            return None;
        }
        let (mut min_kc, mut max_kc) = (0 as c_int, 0 as c_int);
        (api.xlib.XDisplayKeycodes)(dpy, &mut min_kc, &mut max_kc);
        let mut syms_per_kc = 0;
        let map = (api.xlib.XGetKeyboardMapping)(dpy, min_kc as u8, max_kc - min_kc + 1, &mut syms_per_kc);
        if map.is_null() || syms_per_kc < 1 {
            if !map.is_null() {
                (api.xlib.XFree)(map.cast());
            }
            (api.xlib.XCloseDisplay)(dpy);
            return None;
        }
        let mut scratch = None;
        for kc in (min_kc..=max_kc).rev() {
            let off = ((kc - min_kc) * syms_per_kc) as isize;
            let slice = std::slice::from_raw_parts(map.offset(off), syms_per_kc as usize);
            if slice.iter().all(|&s| s == 0) {
                scratch = Some(kc as u8);
                break;
            }
        }
        (api.xlib.XFree)(map.cast());
        let Some(scratch) = scratch else {
            (api.xlib.XCloseDisplay)(dpy);
            return None;
        };

        for (i, &c) in add.iter().enumerate() {
            let ks: KeySym = match c {
                '\n' => 0xff0d,
                '\t' => 0xff09,
                ' '..='~' => c as KeySym,
                _ => 0x0100_0000 | (c as KeySym),
            };
            let mut pair = [ks, ks];
            (api.xlib.XChangeKeyboardMapping)(dpy, scratch as c_int, 2, pair.as_mut_ptr(), 1);
            (api.xlib.XSync)(dpy, 0);
            (api.xtest.XTestFakeKeyEvent)(dpy, scratch as u32, 1, CurrentTime);
            (api.xtest.XTestFakeKeyEvent)(dpy, scratch as u32, 0, CurrentTime);
            (api.xlib.XFlush)(dpy);
            if i % 16 == 15 {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        let mut clear = [0 as KeySym, 0 as KeySym];
        (api.xlib.XChangeKeyboardMapping)(dpy, scratch as c_int, 2, clear.as_mut_ptr(), 1);
        (api.xlib.XCloseDisplay)(dpy);
        Some(true)
    }
}

/// Erases `erase` characters and types `add`.
pub fn write(erase: usize, add: &[char]) -> bool {
    for i in 0..erase {
        if !press_key(KEY_BACKSPACE) {
            return false;
        }
        if i % 16 == 15 {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    if add.is_empty() {
        return true;
    }
    if is_x11()
        && let Some(ok) = write_x11(add)
    {
        return ok;
    }
    write_uinput(add)
}

unsafe fn x11_active_window(api: &X11Api, dpy: *mut Display) -> Option<Window> {
    let root = unsafe { (api.xlib.XDefaultRootWindow)(dpy) };
    let name = CString::new("_NET_ACTIVE_WINDOW").ok()?;
    let atom = unsafe { (api.xlib.XInternAtom)(dpy, name.as_ptr(), 1) };
    if atom == 0 {
        return None;
    }
    let (mut actual_type, mut actual_fmt, mut nitems, mut after) = (0, 0, 0, 0);
    let mut prop: *mut u8 = null_mut();
    let r = unsafe { (api.xlib.XGetWindowProperty)(dpy, root, atom, 0, 1, 0, AnyPropertyType as _, &mut actual_type, &mut actual_fmt, &mut nitems, &mut after, &mut prop) };
    if r != 0 || prop.is_null() {
        return None;
    }
    let win = if nitems >= 1 && actual_fmt == 32 { Some(unsafe { *(prop as *const libc::c_ulong) } as Window) } else { None };
    unsafe { (api.xlib.XFree)(prop.cast()) };
    win.filter(|&w| w != 0)
}

pub fn foreground() -> isize {
    if !is_x11() {
        return 0;
    }
    let Some(api) = x11_api() else { return 0 };
    // SAFETY: standard display open/property query/close.
    unsafe {
        let dpy = (api.xlib.XOpenDisplay)(null());
        if dpy.is_null() {
            return 0;
        }
        let win = x11_active_window(api, dpy).unwrap_or(0) as isize;
        (api.xlib.XCloseDisplay)(dpy);
        win
    }
}

pub fn busy() -> bool {
    if !is_x11() {
        return false;
    }
    let Some(api) = x11_api() else { return false };
    // SAFETY: standard X11 property query on active window.
    unsafe {
        let dpy = (api.xlib.XOpenDisplay)(null());
        if dpy.is_null() {
            return false;
        }
        let mut full = false;
        if let Some(win) = x11_active_window(api, dpy) {
            let state_name = CString::new("_NET_WM_STATE").unwrap();
            let fs_name = CString::new("_NET_WM_STATE_FULLSCREEN").unwrap();
            let state = (api.xlib.XInternAtom)(dpy, state_name.as_ptr(), 1);
            let fs = (api.xlib.XInternAtom)(dpy, fs_name.as_ptr(), 1);
            if state != 0 && fs != 0 {
                let (mut actual_type, mut actual_fmt, mut nitems, mut after) = (0, 0, 0, 0);
                let mut prop: *mut u8 = null_mut();
                if (api.xlib.XGetWindowProperty)(dpy, win, state, 0, 32, 0, AnyPropertyType as _, &mut actual_type, &mut actual_fmt, &mut nitems, &mut after, &mut prop) == 0 && !prop.is_null() {
                    if actual_fmt == 32 {
                        let atoms = std::slice::from_raw_parts(prop as *const libc::c_ulong, nitems as usize);
                        full = atoms.iter().any(|&a| a == fs);
                    }
                    (api.xlib.XFree)(prop.cast());
                }
            }
        }
        (api.xlib.XCloseDisplay)(dpy);
        full
    }
}

/// A mouse button was pressed since the last call.
pub fn clicked() -> bool {
    CLICKED.swap(false, Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::Trigger;

    const KEY_F9: u16 = 67;

    #[test]
    fn which_keys_type() {
        let t = |mods, vk| Trigger { mods, vk };
        assert!(t(0, SPACE).types() && t(SHIFT, SPACE).types() && t(0, KEY_A).types());
        assert!(!t(CTRL, SPACE).types() && !t(0, KEY_F9).types() && !t(0, KEY_RIGHTCTRL).types());
    }

    #[test]
    fn keys_people_need_are_refused() {
        let t = |mods, vk| Trigger { mods, vk }.check();
        assert!(t(0, KEY_LEFTCTRL).is_err() && t(0, KEY_ENTER).is_err() && t(0, KEY_LEFT).is_err());
        assert!(t(0, KEY_RIGHTCTRL).is_ok() && t(CTRL, KEY_ENTER).is_ok() && t(0, KEY_CAPSLOCK).is_ok());
    }

    #[test]
    fn names() {
        assert_eq!(Trigger { mods: CTRL | SHIFT, vk: SPACE }.name(), "Ctrl + Shift + Space");
        assert_eq!(Trigger { mods: 0, vk: KEY_F9 }.name(), "F9");
    }
}
