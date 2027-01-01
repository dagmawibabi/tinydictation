//! The global trigger key (a low-level keyboard hook) and typing into whichever app has the cursor.
//!
//! Two kinds of trigger:
//! - keys that type something (Space, letters): a tap must stay a normal key press, so the press goes through at once
//!   and only holding it starts dictation, which first takes the typed character back with a Backspace;
//! - everything else (Right Ctrl, F9, Ctrl+Space): swallowed, dictation starts on the press.

use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::speech::Msg;

pub const CTRL: u8 = 1;
pub const ALT: u8 = 2;
pub const SHIFT: u8 = 4;
pub const WIN: u8 = 8;

/// How long a typing key is held before it means "dictate".
const HOLD_MS: u32 = 350;
/// Between the text and Enter: terminal apps take an Enter that comes right behind text for part of a paste.
const ENTER_AFTER: Duration = Duration::from_millis(150);
const ENTER_SCAN: u16 = 0x1C;
const CTRL_SCAN: u16 = 0x1D;
/// Marks our own synthetic input, so the hook lets it through.
const OURS: usize = 0x7D1C_7A7E;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trigger {
    pub mods: u8,
    pub vk: u16,
}

impl Default for Trigger {
    fn default() -> Self {
        Trigger { mods: 0, vk: VK_SPACE }
    }
}

static TRIGGER: AtomicU32 = AtomicU32::new(0);
static TOGGLE: AtomicBool = AtomicBool::new(false);
static CAPTURE: AtomicBool = AtomicBool::new(false);
/// A model is loaded and dictation is not paused.
pub static READY: AtomicBool = AtomicBool::new(false);
pub static PAUSED: AtomicBool = AtomicBool::new(false);
pub static RECORDING: AtomicBool = AtomicBool::new(false);
/// Someone typed while we were dictating, so the cursor may no longer be after our text.
static TOUCHED: AtomicBool = AtomicBool::new(false);
static TX: OnceLock<Sender<Msg>> = OnceLock::new();
static CAPTURED: OnceLock<Box<dyn Fn(Option<Result<Trigger, String>>) + Send + Sync>> = OnceLock::new();

pub fn set_trigger(t: Trigger, toggle: bool) {
    TRIGGER.store((t.mods as u32) << 16 | t.vk as u32, Relaxed);
    TOGGLE.store(toggle, Relaxed);
}

fn trigger() -> Trigger {
    let t = TRIGGER.load(Relaxed);
    Trigger { mods: (t >> 16) as u8, vk: t as u16 }
}

/// Makes the next key press the answer to `captured` instead of input.
pub fn capture(on: bool) {
    CAPTURE.store(on, Relaxed);
}

fn modifier(vk: u16) -> u8 {
    match vk {
        VK_LCONTROL | VK_RCONTROL | VK_CONTROL => CTRL,
        VK_LMENU | VK_RMENU | VK_MENU => ALT,
        VK_LSHIFT | VK_RSHIFT | VK_SHIFT => SHIFT,
        VK_LWIN | VK_RWIN => WIN,
        _ => 0,
    }
}

impl Trigger {
    /// Pressing it types a character.
    pub fn types(self) -> bool {
        self.mods & !SHIFT == 0
            && matches!(self.vk, VK_SPACE | 0x30..=0x5A | VK_NUMPAD0..=VK_DIVIDE | VK_OEM_1..=VK_OEM_3 | VK_OEM_4..=VK_OEM_8 | VK_OEM_102)
    }

    fn check(self) -> Result<Trigger, String> {
        let plain = self.mods & !SHIFT == 0;
        let needed = matches!(self.vk, VK_LCONTROL | VK_LMENU | VK_LSHIFT | VK_LWIN)
            || plain && matches!(self.vk, VK_RETURN | VK_TAB | VK_BACK | VK_DELETE | VK_PRIOR..=VK_DOWN);
        if needed {
            return Err(format!("{} is needed for everyday typing. Pick another key.", self.name()));
        }
        Ok(self)
    }

    pub fn name(self) -> String {
        let mut s = String::new();
        for (bit, n) in [(CTRL, "Ctrl"), (ALT, "Alt"), (SHIFT, "Shift"), (WIN, "Win")] {
            if self.mods & bit != 0 {
                s += n;
                s += " + ";
            }
        }
        s + &key_name(self.vk)
    }
}

fn key_name(vk: u16) -> String {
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

fn mods_down() -> u8 {
    let either = |a, b, bit| if is_down(a) || is_down(b) { bit } else { 0 };
    either(VK_LCONTROL, VK_RCONTROL, CTRL) | either(VK_LMENU, VK_RMENU, ALT) | either(VK_LSHIFT, VK_RSHIFT, SHIFT) | either(VK_LWIN, VK_RWIN, WIN)
}

/// What the held trigger key is doing.
#[derive(Clone, Copy, PartialEq)]
enum Held {
    No,
    /// A typing key, not held long enough yet.
    Pending,
    /// Recording until it is released.
    Talking,
    /// A typing key that started a recording which goes on after it is released (toggle mode).
    Latched,
    /// Its press was handled (toggle mode).
    Swallowed,
    /// An ordinary press; nothing to do with us.
    Passed,
}

struct Hook {
    held: Held,
    timer: usize,
    /// Send a key that does nothing, once the hook's state is free again.
    mask: bool,
    esc: bool,
    cap_mods: u8,
    /// Keys whose press the capture swallowed: their release is swallowed too.
    cap_down: Vec<u16>,
}

thread_local! {
    static HOOK: RefCell<Hook> = const { RefCell::new(Hook { held: Held::No, timer: 0, mask: false, esc: false, cap_mods: 0, cap_down: Vec::new() }) };
}

fn send(m: Msg) {
    if let Some(tx) = TX.get() {
        let _ = tx.send(m);
    }
}

impl Hook {
    /// Returns true to swallow the event.
    fn key(&mut self, vk: u16, down: bool) -> bool {
        if !down && let Some(i) = self.cap_down.iter().position(|&k| k == vk) {
            self.cap_down.swap_remove(i);
            if CAPTURE.load(Relaxed) && modifier(vk) != 0 {
                // a modifier pressed and released on its own
                self.captured(Trigger { mods: 0, vk });
            }
            return true;
        }
        if CAPTURE.load(Relaxed) && down {
            if !self.cap_down.contains(&vk) {
                self.cap_down.push(vk);
            }
            if modifier(vk) != 0 {
                self.cap_mods |= modifier(vk);
            } else if vk == VK_ESCAPE && self.cap_mods == 0 {
                self.cap_mods = 0;
                capture(false);
                CAPTURED.get().inspect(|f| f(None));
            } else {
                self.captured(Trigger { mods: self.cap_mods, vk });
            }
            return true;
        }

        if vk == VK_ESCAPE {
            if down && RECORDING.load(Relaxed) {
                self.esc = true;
                send(Msg::Cancel);
            }
            return if down { self.esc } else { std::mem::take(&mut self.esc) };
        }

        let t = trigger();
        if vk != t.vk {
            if down && self.held == Held::Pending {
                self.stop_timer(); // typing on, not holding
                self.held = Held::Passed;
            }
            if down && modifier(vk) == 0 {
                TOUCHED.store(true, Relaxed);
            }
            return false;
        }
        if !down {
            let was = std::mem::replace(&mut self.held, Held::No);
            self.stop_timer();
            if was == Held::Talking {
                send(Msg::Stop);
            }
            return was == Held::Swallowed || was == Held::Talking && !t.types();
        }
        match self.held {
            Held::Passed => return false,
            Held::No => {}
            _ => return true, // auto-repeat
        }
        // a modifier on its own: AltGr layouts press Ctrl along with Right Alt
        if modifier(vk) == 0 && mods_down() != t.mods {
            return false;
        }
        if TOGGLE.load(Relaxed) && RECORDING.load(Relaxed) {
            self.held = Held::Swallowed;
            send(Msg::Stop);
            return true;
        }
        if PAUSED.load(Relaxed) {
            self.held = Held::Passed;
            return false;
        }
        if t.types() {
            if !READY.load(Relaxed) {
                self.held = Held::Passed;
                return false;
            }
            self.held = Held::Pending;
            // SAFETY: a thread timer; the hook runs on the thread with the message loop.
            self.timer = unsafe { SetTimer(null_mut(), 0, HOLD_MS, None) };
            return false;
        }
        if t.mods & (ALT | WIN) != 0 {
            // Alt or Win released with no other key seen would open a menu
            self.mask = true;
        }
        self.held = if TOGGLE.load(Relaxed) { Held::Swallowed } else { Held::Talking };
        send(Msg::Start { from_app: false });
        true
    }

    fn captured(&mut self, t: Trigger) {
        self.cap_mods = 0;
        capture(false);
        CAPTURED.get().inspect(|f| f(Some(t.check())));
    }

    fn stop_timer(&mut self) {
        if self.timer != 0 {
            // SAFETY: a timer of this thread.
            unsafe { KillTimer(null_mut(), self.timer) };
            self.timer = 0;
        }
    }

    /// The typing key has been held long enough: true to start dictating.
    fn held_long(&mut self, fullscreen: bool) -> bool {
        self.stop_timer();
        if self.held != Held::Pending {
            return false;
        }
        if fullscreen {
            self.held = Held::Passed; // a game or a video: the key is theirs
            return false;
        }
        self.held = if TOGGLE.load(Relaxed) { Held::Latched } else { Held::Talking };
        true
    }
}

fn fullscreen() -> bool {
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
            // sending keys lets Windows call this hook again, so never while its state is borrowed: that event would
            // slip through
            let (swallow, mask) = HOOK.with(|h| {
                let mut h = h.borrow_mut();
                (h.key(k.vkCode as u16, down), std::mem::take(&mut h.mask))
            });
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

/// Starts listening for the trigger key. `captured` gets the answer to [`capture`] (None: cancelled).
pub fn start(tx: Sender<Msg>, captured: impl Fn(Option<Result<Trigger, String>>) + Send + Sync + 'static) {
    let _ = TX.set(tx);
    let _ = CAPTURED.set(Box::new(captured));
    std::thread::spawn(|| {
        // SAFETY: the hook lives as long as this thread, which runs its message loop.
        unsafe {
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(null()), 0);
            let mut m: MSG = std::mem::zeroed();
            while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
                if m.message == WM_TIMER {
                    let full = fullscreen(); // may let the hook run, so before borrowing its state
                    if HOOK.with(|h| h.borrow_mut().held_long(full)) {
                        press(VK_BACK); // the character its press typed
                        send(Msg::Start { from_app: false });
                    }
                }
            }
        }
    });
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

/// Lets go of the trigger's modifiers as far as other apps can tell: with them down, characters would be shortcuts.
fn release_modifiers() {
    for vk in [VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LSHIFT, VK_RSHIFT, VK_LWIN, VK_RWIN] {
        if is_down(vk) {
            press(0xE8); // or Alt and Win would open a menu
            inject(&[input(vk, 0, KEYEVENTF_KEYUP)]);
        }
    }
}

/// Text that grows, and is corrected, where the cursor is while someone speaks. It is typed whatever the keyboard
/// layout, and leaves the clipboard alone.
pub struct Typer {
    window: isize,
    typed: Vec<char>,
    /// How much of `typed` must stay as it is, because the cursor has been moved since.
    fixed: usize,
}

impl Typer {
    pub fn new() -> Typer {
        TOUCHED.store(false, Relaxed);
        clicked();
        release_modifiers();
        Typer { window: foreground(), typed: Vec::new(), fixed: 0 }
    }

    /// Makes the typed text `text`, going back over no more than what changed. False: Windows refused.
    pub fn set(&mut self, text: &str, last: bool) -> bool {
        // a shortcut is being pressed: later, unless there is no later
        let t = Instant::now();
        while mods_down() != 0 {
            if !last {
                return true;
            }
            if t.elapsed() > Duration::from_secs(2) {
                release_modifiers();
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let moved = TOUCHED.swap(false, Relaxed) | clicked();
        let window = foreground();
        if moved || window != self.window {
            // erasing would now hit somebody else's text
            self.fixed = self.typed.len();
            self.window = window;
        }
        let text: Vec<char> = text.chars().collect();
        let (erase, add) = change(&self.typed, &text, self.fixed);
        let mut ev = Vec::with_capacity(2 * (erase + add.len()));
        for _ in 0..erase {
            ev.extend([input(VK_BACK, 0, 0), input(VK_BACK, 0, KEYEVENTF_KEYUP)]);
        }
        for &u in String::from_iter(add).encode_utf16().collect::<Vec<u16>>().iter() {
            ev.extend([input(0, u, KEYEVENTF_UNICODE), input(0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]);
        }
        self.typed.truncate(self.typed.len() - erase);
        self.typed.extend(add);
        ev.chunks(64).all(|c| {
            let ok = inject(c);
            std::thread::sleep(Duration::from_millis(2)); // slow apps drop keys that arrive all at once
            ok
        })
    }

    /// Presses Enter, or Ctrl + Enter, after the text, unless there is none or the cursor may have left it: that could send something
    /// else. False: Windows refused.
    pub fn enter(&mut self, ctrl: bool) -> bool {
        if self.typed.is_empty() {
            return true;
        }
        std::thread::sleep(ENTER_AFTER);
        let moved = TOUCHED.swap(false, Relaxed) | clicked();
        if moved || self.fixed > 0 || foreground() != self.window || mods_down() != 0 {
            return true;
        }
        let keys = [
            input(VK_LCONTROL, CTRL_SCAN, 0),
            input(VK_RETURN, ENTER_SCAN, 0),
            input(VK_RETURN, ENTER_SCAN, KEYEVENTF_KEYUP),
            input(VK_LCONTROL, CTRL_SCAN, KEYEVENTF_KEYUP),
        ];
        inject(if ctrl { &keys } else { &keys[1..3] })
    }
}

/// How many characters to erase from the end of `old`, and what to type then, to get `new`. The first `fixed` stay.
fn change<'a>(old: &[char], new: &'a [char], fixed: usize) -> (usize, &'a [char]) {
    let same = old.iter().zip(new).take_while(|(a, b)| a == b).count().max(fixed);
    (old.len() - same, new.get(same..).unwrap_or(&[]))
}

fn foreground() -> isize {
    // SAFETY: no preconditions.
    unsafe { GetForegroundWindow() as isize }
}

/// A mouse button was pressed since the last call.
fn clicked() -> bool {
    // SAFETY: no preconditions. Not `any`, which would stop early and leave the others for the next call.
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().fold(false, |c, &b| c | (unsafe { GetAsyncKeyState(b as i32) } != 0))
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn corrects_only_what_changed() {
        let c = |old: &str, new: &str, fixed| {
            let (old, new): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
            let (n, add) = change(&old, &new, fixed);
            (n, String::from_iter(add))
        };
        assert_eq!(c("Hello", "Hello there", 0), (0, " there".into()));
        assert_eq!(c("I sea", "I see it.", 0), (1, "e it.".into()));
        assert_eq!(c("Hello", "", 0), (5, "".into()));
        // the cursor moved after "Hello": nothing of it is erased, and the rest goes on
        assert_eq!(c("Hello", "hello there", 5), (0, " there".into()));
        assert_eq!(c("Hello", "", 5), (0, "".into()));
        assert_eq!(c("ሰላም", "ሰላም ነው", 0), (0, " ነው".into()));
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
