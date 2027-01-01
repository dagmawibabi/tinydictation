//! The Mac side of [`crate::keys`]: an event tap and `CGEventPost`. Both need the Accessibility permission.

use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::{NonNull, null_mut};
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

use objc2_app_kit::NSWorkspace;
use objc2_core_foundation::{CFDictionary, CFMachPort, CFNumber, CFRetained, CFRunLoop, CFString, kCFRunLoopDefaultMode};
use objc2_core_graphics::*;
use objc2_foundation::{NSBundle, NSString, ns_string};

use super::system::access;
use crate::keys::{ALT, CTRL, SHIFT, WIN, held_long, on_key};

// Key codes name places on the keyboard, whatever the layout prints there (kVK_... in Carbon's Events.h).
pub const SPACE: u16 = 49;
pub const ESCAPE: u16 = 53;
const RETURN: u16 = 36;
const DELETE: u16 = 51;
const CAPS_LOCK: u16 = 57;
const FN: u16 = 63;

pub const MODIFIERS: [(u8, &str); 4] = [(CTRL, "Control"), (ALT, "Option"), (SHIFT, "Shift"), (WIN, "Command")];

/// Marks our own synthetic input, so the tap lets it through.
const OURS: i64 = 0x7D1C_7A7E;

pub fn modifier(vk: u16) -> u8 {
    match vk {
        59 | 62 => CTRL,
        58 | 61 => ALT,
        56 | 60 => SHIFT,
        55 | 54 => WIN,
        _ => 0,
    }
}

/// The bit that is set in an event's flags while this key, not its twin on the other side, is down (NX_DEVICE... in
/// IOLLEvent.h).
fn flag(vk: u16) -> u64 {
    match vk {
        59 => 0x1,
        56 => 0x2,
        60 => 0x4,
        55 => 0x8,
        54 => 0x10,
        58 => 0x20,
        61 => 0x40,
        62 => 0x2000,
        FN => CGEventFlags::MaskSecondaryFn.0,
        _ => 0,
    }
}

/// Pressing it types a character.
pub fn types(vk: u16) -> bool {
    matches!(vk, 0..=35 | 37..=47 | SPACE | 50 | 65 | 67 | 69 | 75 | 78 | 81..=89 | 91..=95)
}

/// Needed for everyday typing. `plain`: pressed without Control, Option or Command.
pub fn needed(vk: u16, plain: bool) -> bool {
    // Caps Lock too: macOS reports it as a switch, not as a key that is held
    matches!(vk, 59 | 58 | 56 | 55 | CAPS_LOCK) || plain && matches!(vk, RETURN | 48 | DELETE | 76 | 115..=117 | 119 | 121 | 123..=126)
}

pub fn key_name(vk: u16) -> String {
    let fixed = match vk {
        SPACE => "Space",
        59 => "Left Control",
        62 => "Right Control",
        58 => "Left Option",
        61 => "Right Option",
        56 => "Left Shift",
        60 => "Right Shift",
        55 => "Left Command",
        54 => "Right Command",
        FN => "Fn",
        CAPS_LOCK => "Caps Lock",
        ESCAPE => "Esc",
        RETURN => "Return",
        48 => "Tab",
        DELETE => "Delete",
        117 => "Forward Delete",
        115 => "Home",
        119 => "End",
        116 => "Page Up",
        121 => "Page Down",
        123 => "Left",
        124 => "Right",
        126 => "Up",
        125 => "Down",
        114 => "Help",
        71 => "Clear",
        76 => "Enter",
        122 => "F1",
        120 => "F2",
        99 => "F3",
        118 => "F4",
        96 => "F5",
        97 => "F6",
        98 => "F7",
        100 => "F8",
        101 => "F9",
        109 => "F10",
        103 => "F11",
        111 => "F12",
        105 => "F13",
        107 => "F14",
        113 => "F15",
        106 => "F16",
        64 => "F17",
        79 => "F18",
        80 => "F19",
        90 => "F20",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.into();
    }
    match typed(vk).to_uppercase().trim() {
        "" => format!("Key {vk}"),
        s if matches!(vk, 65..=92) => format!("Num {s}"),
        s => s.into(),
    }
}

/// What the key types in the current layout. macOS loads the layout on the first call, and only on the main thread;
/// before that this is empty everywhere else, so it has to be called there once.
pub fn typed(vk: u16) -> String {
    let (mut buf, mut n) = ([0u16; 8], 0);
    let e = CGEvent::new_keyboard_event(None, vk, true);
    CGEvent::set_flags(e.as_deref(), CGEventFlags(0));
    // SAFETY: the buffer and its length match.
    unsafe { CGEvent::keyboard_get_unicode_string(e.as_deref(), buf.len() as _, &mut n, buf.as_mut_ptr()) };
    String::from_utf16_lossy(&buf[..n as usize])
}

/// The modifiers of the event the tap is looking at.
static MODS: AtomicU8 = AtomicU8::new(0);

pub fn mods_down() -> u8 {
    MODS.load(Relaxed)
}

thread_local! {
    static DUE: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Calls [`held_long`] after `ms`, unless stopped. Only on the thread of [`listen`].
pub fn start_timer(ms: u32) -> usize {
    DUE.set(Some(Instant::now() + Duration::from_millis(ms as u64)));
    1
}

pub fn stop_timer(_: usize) {
    DUE.set(None);
}

/// A game is in front. Full-screen windows are everyday work on a Mac, so they don't count.
pub fn busy() -> bool {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication();
    let info = app.and_then(|a| a.bundleURL()).and_then(|u| NSBundle::bundleWithURL(&u)).and_then(|b| b.objectForInfoDictionaryKey(ns_string!("LSApplicationCategoryType")));
    info.and_then(|c| c.downcast::<NSString>().ok()).is_some_and(|c| c.to_string().ends_with("games"))
}

unsafe extern "C-unwind" fn tapped(_: CGEventTapProxy, kind: CGEventType, event: NonNull<CGEvent>, _: *mut c_void) -> *mut CGEvent {
    let pass = event.as_ptr();
    if !matches!(kind, CGEventType::KeyDown | CGEventType::KeyUp | CGEventType::FlagsChanged) {
        return pass; // the tap was turned off: `listen` sees to it
    }
    // SAFETY: macOS passes a valid event, which outlives the call.
    let e = Some(unsafe { event.as_ref() });
    if CGEvent::integer_value_field(e, CGEventField::EventSourceUserData) == OURS {
        return pass;
    }
    let vk = CGEvent::integer_value_field(e, CGEventField::KeyboardEventKeycode) as u16;
    let flags = CGEvent::flags(e);
    let mods = [(CTRL, CGEventFlags::MaskControl), (ALT, CGEventFlags::MaskAlternate), (SHIFT, CGEventFlags::MaskShift), (WIN, CGEventFlags::MaskCommand)];
    MODS.store(mods.iter().filter(|(_, f)| flags.contains(*f)).fold(0, |m, (bit, _)| m | bit), Relaxed);
    let swallow = if kind == CGEventType::FlagsChanged && vk == CAPS_LOCK {
        // one event for each press, and no release
        let down = on_key(vk, true).0;
        on_key(vk, false).0 || down
    } else {
        let down = if kind == CGEventType::FlagsChanged { flags.0 & flag(vk) != 0 } else { kind == CGEventType::KeyDown };
        on_key(vk, down).0
    };
    if swallow { null_mut() } else { pass }
}

/// Passes every key to [`on_key`], from the moment the user allows it.
pub fn listen() {
    loop {
        while !access() {
            std::thread::sleep(Duration::from_secs(1));
        }
        let mask = [CGEventType::KeyDown, CGEventType::KeyUp, CGEventType::FlagsChanged].iter().fold(0, |m, t| m | 1 << t.0);
        // SAFETY: the callback matches the type asked for, and needs no data.
        let tap = unsafe {
            CGEvent::tap_create(CGEventTapLocation::SessionEventTap, CGEventTapPlacement::HeadInsertEventTap, CGEventTapOptions::Default, mask, Some(tapped), null_mut())
        };
        if let Some(tap) = tap {
            run(&tap);
            tap.invalidate();
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Returns when the permission is taken away: a tap left in place then would hold up every key.
fn run(tap: &CFMachPort) {
    // SAFETY: a constant.
    let mode = unsafe { kCFRunLoopDefaultMode };
    let source = CFMachPort::new_run_loop_source(None, Some(tap), 0);
    CFRunLoop::current().unwrap().add_source(source.as_deref(), mode);
    while access() {
        if !CGEvent::tap_is_enabled(tap) {
            CGEvent::tap_enable(tap, true); // macOS turns off taps that were slow once, as after sleep
        }
        // one event at a time, as it may start the timer
        let wait = DUE.get().map_or(Duration::from_secs(2), |t| t.saturating_duration_since(Instant::now()));
        CFRunLoop::run_in_mode(mode, wait.as_secs_f64(), true);
        if DUE.get().is_some_and(|t| t <= Instant::now()) {
            held_long();
        }
    }
}

/// Types a character, or presses the key `vk` if there is none, with the modifiers in `flags`, whichever are down.
fn press(source: Option<&CGEventSource>, vk: u16, c: Option<char>, flags: CGEventFlags) {
    for down in [true, false] {
        let e = CGEvent::new_keyboard_event(source, vk, down);
        let e = e.as_deref();
        if let Some(c) = c {
            let mut buf = [0; 2];
            let s = c.encode_utf16(&mut buf);
            // SAFETY: the string and its length match.
            unsafe { CGEvent::keyboard_set_unicode_string(e, s.len() as _, s.as_ptr()) };
        }
        CGEvent::set_flags(e, flags);
        CGEvent::set_integer_value_field(e, CGEventField::EventSourceUserData, OURS);
        CGEvent::post(CGEventTapLocation::SessionEventTap, e);
    }
}

fn source() -> Option<CFRetained<CGEventSource>> {
    let s = CGEventSource::new(CGEventSourceStateID::Private);
    // by default the real keyboard would be ignored for a moment after each of our events
    CGEventSource::set_local_events_suppression_interval(s.as_deref(), 0.0);
    s
}

/// Takes back the character before the cursor.
pub fn backspace() {
    press(source().as_deref(), DELETE, None, CGEventFlags(0));
}

/// Presses Return, or Command + Return, which Mac apps send with where others use Ctrl + Enter. False: macOS refused.
pub fn enter(command: bool) -> bool {
    press(source().as_deref(), RETURN, None, if command { CGEventFlags::MaskCommand } else { CGEventFlags(0) });
    access()
}

/// Nothing to do: on a Mac each event says which modifiers it has.
pub fn release_modifiers() {}

pub fn modifiers_in_the_way() -> bool {
    false
}

/// Erases `erase` characters and types `add`, whatever the keyboard layout. False: macOS refused.
pub fn write(erase: usize, add: &[char]) -> bool {
    let source = source();
    let keys = std::iter::repeat_n((DELETE, None), erase).chain(add.iter().map(|&c| (if c == ' ' { SPACE } else { 0 }, Some(c))));
    for (i, (vk, c)) in keys.enumerate() {
        press(source.as_deref(), vk, c, CGEventFlags(0));
        if i % 16 == 15 {
            std::thread::sleep(Duration::from_millis(2)); // slow apps drop keys that arrive all at once
        }
    }
    access()
}

/// The number of the frontmost ordinary window.
pub fn foreground() -> isize {
    let on_screen = CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(list) = CGWindowListCopyWindowInfo(on_screen, 0) else { return 0 };
    // SAFETY: documented to be an array of dictionaries with string keys; these two values are numbers.
    unsafe {
        let list = list.cast_unchecked::<CFDictionary<CFString, CFNumber>>();
        let number = |w: &CFDictionary<CFString, CFNumber>, key| w.get(key).and_then(|n| n.as_i64());
        list.iter().find(|w| number(w, kCGWindowLayer) == Some(0)).and_then(|w| number(&w, kCGWindowNumber)).unwrap_or(0) as isize
    }
}

/// A mouse button was pressed since the last call.
pub fn clicked() -> bool {
    static CLICKS: AtomicU32 = AtomicU32::new(0);
    let all = [CGEventType::LeftMouseDown, CGEventType::RightMouseDown, CGEventType::OtherMouseDown];
    let n = all.iter().fold(0u32, |n, &t| n.wrapping_add(CGEventSource::counter_for_event_type(CGEventSourceStateID::CombinedSessionState, t)));
    CLICKS.swap(n, Relaxed) != n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::Trigger;

    const F9: u16 = 101;

    #[test]
    fn which_keys_type() {
        let t = |mods, vk| Trigger { mods, vk };
        assert!(t(0, SPACE).types() && t(SHIFT, SPACE).types() && t(0, 0).types());
        assert!(!t(CTRL, SPACE).types() && !t(0, F9).types() && !t(0, 54).types() && !t(0, 36).types() && !t(0, FN).types());
    }

    #[test]
    fn keys_people_need_are_refused() {
        let t = |mods, vk| Trigger { mods, vk }.check();
        assert!(t(0, 55).is_err() && t(0, 36).is_err() && t(0, 123).is_err() && t(0, CAPS_LOCK).is_err());
        assert!(t(0, 54).is_ok() && t(CTRL, 36).is_ok() && t(0, FN).is_ok());
    }

    #[test]
    fn names() {
        assert_eq!(Trigger { mods: CTRL | SHIFT, vk: SPACE }.name(), "Control + Shift + Space");
        assert_eq!(Trigger { mods: 0, vk: F9 }.name(), "F9");
    }
}
