//! The Windows side of [`crate::keys`]: a low-level keyboard hook and `SendInput`.

use std::ptr::{null, null_mut};
use std::time::Duration;

use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::keys::{ALT, CTRL, SHIFT, WIN, held_long, on_key};

pub const SPACE: u16 = VK_SPACE;
pub const ESCAPE: u16 = VK_ESCAPE;
pub const MODIFIERS: [(u8, &str); 4] = [(CTRL, "Ctrl"), (ALT, "Alt"), (SHIFT, "Shift"), (WIN, "Win")];

const ENTER_SCAN: u16 = 0x1C;
const CTRL_SCAN: u16 = 0x1D;
/// Marks our own synthetic input, so the hook lets it through.
const OURS: usize = 0x7D1C_7A7E;

pub fn modifier(vk: u16) -> u8 {
    match vk {
        VK_LCONTROL | VK_RCONTROL | VK_CONTROL => CTRL,
        VK_LMENU | VK_RMENU | VK_MENU => ALT,
        VK_LSHIFT | VK_RSHIFT | VK_SHIFT => SHIFT,
        VK_LWIN | VK_RWIN => WIN,
        _ => 0,
    }
}

/// Pressing it types a character.
pub fn types(vk: u16) -> bool {
    matches!(vk, VK_SPACE | 0x30..=0x5A | VK_NUMPAD0..=VK_DIVIDE | VK_OEM_1..=VK_OEM_3 | VK_OEM_4..=VK_OEM_8 | VK_OEM_102)
}

/// Needed for everyday typing. `plain`: pressed without Ctrl, Alt or Win.
pub fn needed(vk: u16, plain: bool) -> bool {
    matches!(vk, VK_LCONTROL | VK_LMENU | VK_LSHIFT | VK_LWIN)
        || plain && matches!(vk, VK_RETURN | VK_TAB | VK_BACK | VK_DELETE | VK_PRIOR..=VK_DOWN)
}

pub fn key_name(vk: u16) -> String {
    let fixed = match vk {
        VK_SPACE => "Space",
        VK_LCONTROL => "Left Ctrl",
        VK_RCONTROL => "Right Ctrl",
        VK_LMENU => "Left Alt",
        VK_RMENU => "Right Alt",
        VK_LSHIFT => "Left Shift",
        VK_RSHIFT => "Right Shift",
        VK_LWIN => "Left Win",
        VK_RWIN => "Right Win",
        VK_RETURN => "Enter",
        VK_TAB => "Tab",
        VK_BACK => "Backspace",
        VK_DELETE => "Delete",
        VK_INSERT => "Insert",
        VK_HOME => "Home",
        VK_END => "End",
        VK_PRIOR => "Page Up",
        VK_NEXT => "Page Down",
        VK_LEFT => "Left",
        VK_RIGHT => "Right",
        VK_UP => "Up",
        VK_DOWN => "Down",
        VK_CAPITAL => "Caps Lock",
        VK_PAUSE => "Pause",
        VK_SNAPSHOT => "Print Screen",
        VK_NUMLOCK => "Num Lock",
        VK_DIVIDE => "Num /",
        VK_APPS => "Menu",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.into();
    }
    let mut buf = [0u16; 64];
    // SAFETY: the buffer and its length match.
    let n = unsafe {
        let scan = MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC);
        if scan == 0 { 0 } else { GetKeyNameTextW((scan << 16) as i32, buf.as_mut_ptr(), buf.len() as i32) }
    };
    if n > 0 { String::from_utf16_lossy(&buf[..n as usize]) } else { format!("Key {vk}") }
}

fn is_down(vk: u16) -> bool {
    // SAFETY: no preconditions.
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

pub fn mods_down() -> u8 {
    let either = |a, b, bit| if is_down(a) || is_down(b) { bit } else { 0 };
    either(VK_LCONTROL, VK_RCONTROL, CTRL) | either(VK_LMENU, VK_RMENU, ALT) | either(VK_LSHIFT, VK_RSHIFT, SHIFT) | either(VK_LWIN, VK_RWIN, WIN)
}

/// Calls [`held_long`] after `ms`, unless stopped. Only on the thread of [`listen`].
pub fn start_timer(ms: u32) -> usize {
    // SAFETY: a thread timer; the hook runs on the thread with the message loop.
    unsafe { SetTimer(null_mut(), 0, ms, None) }
}

pub fn stop_timer(timer: usize) {
    // SAFETY: a timer of this thread.
    unsafe { KillTimer(null_mut(), timer) };
}

/// A full-screen game or video is in front.
pub fn busy() -> bool {
    let mut s = 0;
    // SAFETY: writes one value.
    unsafe { SHQueryUserNotificationState(&mut s) == 0 && matches!(s, QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN) }
}

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: Windows passes a KBDLLHOOKSTRUCT for HC_ACTION.
        let k = unsafe { &*(lp as *const KBDLLHOOKSTRUCT) };
        if k.dwExtraInfo != OURS {
            let down = matches!(wp as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let (swallow, mask) = on_key(k.vkCode as u16, down);
            if mask {
                press(0xE8);
            }
            if swallow {
                return 1;
            }
        }
    }
    // SAFETY: passing the same arguments on.
    unsafe { CallNextHookEx(null_mut(), code, wp, lp) }
}

/// Passes every key to [`on_key`]. Returns only if the app is closing.
pub fn listen() {
    // SAFETY: the hook lives as long as this thread, which runs its message loop.
    unsafe {
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(null()), 0);
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            if m.message == WM_TIMER {
                held_long();
            }
        }
    }
}

fn input(vk: u16, unit: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: unit, dwFlags: flags, time: 0, dwExtraInfo: OURS } },
    }
}

fn inject(events: &[INPUT]) -> bool {
    // SAFETY: a valid slice and the size of its elements.
    unsafe { SendInput(events.len() as u32, events.as_ptr(), size_of::<INPUT>() as i32) == events.len() as u32 }
}

fn press(vk: u16) {
    inject(&[input(vk, 0, 0), input(vk, 0, KEYEVENTF_KEYUP)]);
}

/// Takes back the character before the cursor.
pub fn backspace() {
    press(VK_BACK);
}

/// Presses Enter or Ctrl + Enter. False: Windows refused.
pub fn enter(ctrl: bool) -> bool {
    let keys = [
        input(VK_LCONTROL, CTRL_SCAN, 0),
        input(VK_RETURN, ENTER_SCAN, 0),
        input(VK_RETURN, ENTER_SCAN, KEYEVENTF_KEYUP),
        input(VK_LCONTROL, CTRL_SCAN, KEYEVENTF_KEYUP),
    ];
    inject(if ctrl { &keys } else { &keys[1..3] })
}

/// Lets go of the trigger's modifiers as far as other apps can tell: with them down, characters would be shortcuts.
pub fn release_modifiers() {
    for vk in [VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LSHIFT, VK_RSHIFT, VK_LWIN, VK_RWIN] {
        if is_down(vk) {
            press(0xE8); // or Alt and Win would open a menu
            inject(&[input(vk, 0, KEYEVENTF_KEYUP)]);
        }
    }
}

/// Modifiers that are down would turn typed characters into shortcuts.
pub fn modifiers_in_the_way() -> bool {
    mods_down() != 0
}

/// Erases `erase` characters and types `add`, whatever the keyboard layout. False: Windows refused.
pub fn write(erase: usize, add: &[char]) -> bool {
    let mut ev = Vec::with_capacity(2 * (erase + add.len()));
    for _ in 0..erase {
        ev.extend([input(VK_BACK, 0, 0), input(VK_BACK, 0, KEYEVENTF_KEYUP)]);
    }
    for &u in add.iter().collect::<String>().encode_utf16().collect::<Vec<u16>>().iter() {
        ev.extend([input(0, u, KEYEVENTF_UNICODE), input(0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]);
    }
    ev.chunks(64).all(|c| {
        let ok = inject(c);
        std::thread::sleep(Duration::from_millis(2)); // slow apps drop keys that arrive all at once
        ok
    })
}

pub fn foreground() -> isize {
    // SAFETY: no preconditions.
    unsafe { GetForegroundWindow() as isize }
}

/// A mouse button was pressed since the last call.
pub fn clicked() -> bool {
    // SAFETY: no preconditions. Not `any`, which would stop early and leave the others for the next call.
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().fold(false, |c, &b| c | (unsafe { GetAsyncKeyState(b as i32) } != 0))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::atomic::Ordering::Relaxed;
    use std::time::Instant;

    use super::*;
    use crate::keys::{TOUCHED, Trigger, Typer};

    #[test]
    fn which_keys_type() {
        let t = |mods, vk| Trigger { mods, vk };
        assert!(t(0, VK_SPACE).types() && t(SHIFT, VK_SPACE).types() && t(0, b'A' as u16).types());
        assert!(!t(CTRL, VK_SPACE).types() && !t(0, VK_F9).types() && !t(0, VK_RCONTROL).types());
    }

    #[test]
    fn keys_people_need_are_refused() {
        let t = |mods, vk| Trigger { mods, vk }.check();
        assert!(t(0, VK_LCONTROL).is_err() && t(0, VK_RETURN).is_err() && t(0, VK_LEFT).is_err());
        assert!(t(0, VK_RCONTROL).is_ok() && t(CTRL, VK_RETURN).is_ok() && t(0, VK_CAPITAL).is_ok());
    }

    /// Types into a text box of its own. Run it alone: `cargo test enter_follows -- --ignored`
    #[test]
    #[ignore = "needs the desktop: opens a window for a moment"]
    fn enter_follows_the_text() {
        let class: Vec<u16> = "EDIT\0".encode_utf16().collect();
        // SAFETY: NUL-terminated class name; the window belongs to this thread.
        let edit = unsafe {
            let style = WS_POPUP | WS_VISIBLE | WS_BORDER | (ES_MULTILINE | ES_WANTRETURN) as u32;
            CreateWindowExW(WS_EX_TOPMOST, class.as_ptr(), null(), style, 200, 200, 400, 120, null_mut(), null_mut(), null_mut(), null())
        };
        let enters = RefCell::new(Vec::new()); // for each Enter that arrived: was Ctrl down?
        let pump = || {
            let t = Instant::now();
            while t.elapsed() < Duration::from_millis(200) {
                // SAFETY: a message loop of this thread.
                unsafe {
                    let mut m: MSG = std::mem::zeroed();
                    while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        if m.message == WM_KEYDOWN && m.wParam == VK_RETURN as usize {
                            enters.borrow_mut().push(GetKeyState(VK_CONTROL as i32) < 0);
                        }
                        TranslateMessage(&m);
                        DispatchMessageW(&m);
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let text = || {
            let mut b = [0u16; 100];
            // SAFETY: the buffer and its length match.
            let n = unsafe { GetWindowTextW(edit, b.as_mut_ptr(), b.len() as i32) };
            String::from_utf16_lossy(&b[..n as usize])
        };
        // SAFETY: our own window.
        unsafe {
            SetForegroundWindow(edit);
            SetFocus(edit);
        }
        pump();
        assert_eq!(foreground(), edit as isize, "the test window is not in front, so nothing was typed");

        let mut t = Typer::new();
        assert!(t.enter(false) && t.enter(true)); // nothing said, nothing sent
        pump();
        assert_eq!(text(), "");
        assert!(t.set("Hello", false) && t.set("Hi there.", true) && t.enter(false));
        pump();
        assert_eq!(text(), "Hi there.\r\n");
        assert_eq!(enters.take(), [false]);

        let mut t = Typer::new();
        assert!(t.set("One", true) && t.enter(true));
        pump();
        assert!(text().starts_with("Hi there.\r\nOne"));
        assert_eq!(enters.take(), [true]);
        assert_eq!(mods_down(), 0); // Ctrl was let go
        let before = text();

        let mut t = Typer::new();
        assert!(t.set("Two", true));
        TOUCHED.store(true, Relaxed); // the cursor was moved
        assert!(t.enter(true));
        pump();
        assert_eq!(text(), before + "Two");
        assert!(enters.take().is_empty());
        // SAFETY: our own window.
        unsafe { DestroyWindow(edit) };
    }

    #[test]
    fn names() {
        assert_eq!(Trigger { mods: CTRL | SHIFT, vk: VK_SPACE }.name(), "Ctrl + Shift + Space");
        assert_eq!(Trigger { mods: 0, vk: VK_F9 }.name(), "F9");
    }
}
