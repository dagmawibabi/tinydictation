//! The global trigger key and typing into whichever app has the cursor. What is the same on every system is here; the
//! keyboard itself is in `windows/keys.rs` and `macos/keys.rs`.
//!
//! Two kinds of trigger:
//! - keys that type something (Space, letters): a tap must stay a normal key press, so the press goes through at once
//!   and only holding it starts dictation, which first takes the typed character back with a Backspace;
//! - everything else (Right Ctrl, F9, Ctrl+Space): swallowed, dictation starts on the press.

use std::cell::RefCell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::os::keys as os;
use crate::speech::Msg;

pub const CTRL: u8 = 1;
pub const ALT: u8 = 2;
pub const SHIFT: u8 = 4;
pub const WIN: u8 = 8;

/// How long a typing key is held before it means "dictate".
const HOLD_MS: u32 = 350;
/// Between the text and Enter: terminal apps take an Enter that comes right behind text for part of a paste.
const ENTER_AFTER: Duration = Duration::from_millis(150);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trigger {
    pub mods: u8,
    pub vk: u16,
}

impl Default for Trigger {
    fn default() -> Self {
        Trigger { mods: 0, vk: os::SPACE }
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
pub static TOUCHED: AtomicBool = AtomicBool::new(false);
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

impl Trigger {
    /// Pressing it types a character.
    pub fn types(self) -> bool {
        self.mods & !SHIFT == 0 && os::types(self.vk)
    }

    pub fn check(self) -> Result<Trigger, String> {
        if os::needed(self.vk, self.mods & !SHIFT == 0) {
            return Err(format!("{} is needed for everyday typing. Pick another key.", self.name()));
        }
        Ok(self)
    }

    pub fn name(self) -> String {
        let mut s = String::new();
        for (bit, n) in os::MODIFIERS {
            if self.mods & bit != 0 {
                s += n;
                s += " + ";
            }
        }
        s + &os::key_name(self.vk)
    }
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
            if CAPTURE.load(Relaxed) && os::modifier(vk) != 0 {
                // a modifier pressed and released on its own
                self.captured(Trigger { mods: 0, vk });
            }
            return true;
        }
        if CAPTURE.load(Relaxed) && down {
            if !self.cap_down.contains(&vk) {
                self.cap_down.push(vk);
            }
            if os::modifier(vk) != 0 {
                self.cap_mods |= os::modifier(vk);
            } else if vk == os::ESCAPE && self.cap_mods == 0 {
                self.cap_mods = 0;
                capture(false);
                CAPTURED.get().inspect(|f| f(None));
            } else {
                self.captured(Trigger { mods: self.cap_mods, vk });
            }
            return true;
        }

        if vk == os::ESCAPE {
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
            if down && os::modifier(vk) == 0 {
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
        if os::modifier(vk) == 0 && os::mods_down() != t.mods {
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
            self.timer = os::start_timer(HOLD_MS);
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
            os::stop_timer(self.timer);
            self.timer = 0;
        }
    }

    /// The typing key has been held long enough: true to start dictating.
    fn held_long(&mut self, busy: bool) -> bool {
        self.stop_timer();
        if self.held != Held::Pending {
            return false;
        }
        if busy {
            self.held = Held::Passed; // a game or a video: the key is theirs
            return false;
        }
        self.held = if TOGGLE.load(Relaxed) { Held::Latched } else { Held::Talking };
        true
    }
}

/// A key went down or up. Returns whether to swallow it, and whether to send a key that does nothing, so that letting
/// go of Alt or Win opens no menu.
pub fn on_key(vk: u16, down: bool) -> (bool, bool) {
    // sending keys lets Windows call this hook again, so never while its state is borrowed: that event would slip
    // through
    HOOK.with(|h| {
        let mut h = h.borrow_mut();
        (h.key(vk, down), std::mem::take(&mut h.mask))
    })
}

/// The timer of a typing key ran out.
pub fn held_long() {
    let busy = os::busy(); // may let the hook run, so before borrowing its state
    if HOOK.with(|h| h.borrow_mut().held_long(busy)) {
        os::backspace(); // the character its press typed
        send(Msg::Start { from_app: false });
    }
}

/// Starts listening for the trigger key. `captured` gets the answer to [`capture`] (None: cancelled).
pub fn start(tx: Sender<Msg>, captured: impl Fn(Option<Result<Trigger, String>>) + Send + Sync + 'static) {
    let _ = TX.set(tx);
    let _ = CAPTURED.set(Box::new(captured));
    std::thread::spawn(os::listen);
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
        os::clicked();
        os::release_modifiers();
        Typer { window: os::foreground(), typed: Vec::new(), fixed: 0 }
    }

    /// Makes the typed text `text`, going back over no more than what changed. False: the system refused.
    pub fn set(&mut self, text: &str, last: bool) -> bool {
        // a shortcut is being pressed: later, unless there is no later
        let t = Instant::now();
        while os::modifiers_in_the_way() {
            if !last {
                return true;
            }
            if t.elapsed() > Duration::from_secs(2) {
                os::release_modifiers();
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let moved = TOUCHED.swap(false, Relaxed) | os::clicked();
        let window = os::foreground();
        if moved || window != self.window {
            // erasing would now hit somebody else's text
            self.fixed = self.typed.len();
            self.window = window;
        }
        let text: Vec<char> = text.chars().collect();
        let (erase, add) = change(&self.typed, &text, self.fixed);
        self.typed.truncate(self.typed.len() - erase);
        self.typed.extend(add);
        os::write(erase, add)
    }

    /// Presses Enter, or Ctrl + Enter (on a Mac Command + Return), after the text, unless there is none or the cursor may
    /// have left it: that could send something else. False: the system refused.
    pub fn enter(&mut self, ctrl: bool) -> bool {
        if self.typed.is_empty() {
            return true;
        }
        std::thread::sleep(ENTER_AFTER);
        let moved = TOUCHED.swap(false, Relaxed) | os::clicked();
        if moved || self.fixed > 0 || os::foreground() != self.window || os::modifiers_in_the_way() {
            return true;
        }
        os::enter(ctrl)
    }
}

/// How many characters to erase from the end of `old`, and what to type then, to get `new`. The first `fixed` stay.
fn change<'a>(old: &[char], new: &'a [char], fixed: usize) -> (usize, &'a [char]) {
    let same = old.iter().zip(new).take_while(|(a, b)| a == b).count().max(fixed);
    (old.len() - same, new.get(same..).unwrap_or(&[]))
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
