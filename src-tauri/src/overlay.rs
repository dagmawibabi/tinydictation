//! The small pill at the bottom of the screen while you speak. Drawn by hand into a layered window, so that no web
//! view has to exist while the app sits in the tray.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::os::overlay::{IDLE, Pill};

#[derive(Clone, Copy, PartialEq)]
pub enum Show {
    Hidden,
    Listening,
    Thinking,
}

static TX: OnceLock<Mutex<Sender<Show>>> = OnceLock::new();

pub fn show(s: Show) {
    if let Some(tx) = TX.get() {
        let _ = tx.lock().unwrap().send(s);
    }
}

/// `dark`: asked before every frame, as the theme can change at any time.
pub fn start(dark: impl Fn() -> bool + Send + 'static) {
    let (tx, rx) = channel();
    let _ = TX.set(Mutex::new(tx));
    std::thread::spawn(move || run(rx, dark));
}

const W: f32 = 104.0;
const H: f32 = 32.0;
const BARS: usize = 11;

fn run(rx: Receiver<Show>, dark: impl Fn() -> bool) {
    let mut pill = Pill::new();
    let (mut state, mut level, mut since, mut scale) = (Show::Hidden, 0.0f32, Instant::now(), 1.0);
    loop {
        let wait = if state == Show::Hidden { IDLE } else { Duration::from_millis(33) };
        match rx.recv_timeout(wait) {
            Ok(s) => {
                if state == Show::Hidden && s != Show::Hidden {
                    (level, since) = (0.0, Instant::now());
                    scale = pill.place();
                }
                state = s;
                pill.show(s != Show::Hidden);
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
        pill.idle();
        if state != Show::Hidden {
            // quiet speech is around 0.01, loud 0.2
            let now = ((crate::audio::level().max(1e-4).log10() + 2.6) / 1.9).clamp(0.0, 1.0);
            level += (now - level) * if now > level { 0.6 } else { 0.25 };
            let (w, h, px) = draw(state, level, since.elapsed().as_secs_f32(), scale, dark());
            pill.draw(w, h, &px);
        }
    }
}

/// How much of the pixel at (x, y) a rounded bar centred at (cx, cy) covers.
fn bar(x: f32, y: f32, cx: f32, cy: f32, w: f32, h: f32) -> f32 {
    let r = w.min(h) / 2.0;
    let (dx, dy) = (((x - cx).abs() - (w / 2.0 - r)).max(0.0), ((y - cy).abs() - (h / 2.0 - r)).max(0.0));
    (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0)
}

/// The pill as premultiplied BGRA; only greys.
fn draw(state: Show, level: f32, t: f32, scale: f32, dark: bool) -> (i32, i32, Vec<u32>) {
    let (w, h) = ((W * scale).round(), (H * scale).round());
    let (cx, cy) = (w / 2.0, h / 2.0);
    let bars: [(f32, f32, f32); BARS] = std::array::from_fn(|i| {
        let off = i as f32 - (BARS / 2) as f32;
        let x = cx + off * 6.0 * scale;
        if state == Show::Listening {
            let arch = 1.0 - (off / 7.5).powi(2);
            let wobble = 0.65 + 0.35 * (t * 9.0 + i as f32 * 1.9).sin();
            (x, (2.5 + 15.5 * level * arch * wobble) * scale, 1.0)
        } else {
            let wave = (t * 7.0 - i as f32 * 0.7).sin();
            (x, 2.5 * scale, 0.3 + 0.7 * wave.max(0.0))
        }
    });
    // the window's own background and ink, with a grey rim to keep the pill visible on the same colour
    let (back, ink, rim) = if dark { (0.04, 1.0, 0.30) } else { (1.0, 0.04, 0.72) };
    let mut px = Vec::with_capacity((w * h) as usize);
    for yi in 0..h as i32 {
        for xi in 0..w as i32 {
            let (x, y) = (xi as f32 + 0.5, yi as f32 + 0.5);
            let outer = bar(x, y, cx, cy, w, h);
            let inner = bar(x, y, cx, cy, w - 2.0 * scale, h - 2.0 * scale);
            let mut c = rim + (back - rim) * inner;
            for &(bx, bh, tone) in &bars {
                c += (back + (ink - back) * tone - c) * bar(x, y, bx, cy, 2.5 * scale, bh);
            }
            let v = (c * outer * 255.0) as u32;
            px.push(((outer * 255.0) as u32) << 24 | v << 16 | v << 8 | v);
        }
    }
    (w as i32, h as i32, px)
}
