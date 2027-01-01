//! The pill's window on Linux: a transparent, click-through, non-activating GTK3 window drawn via Cairo.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{cairo, gdk, glib};

/// Nothing has to be done while the pill is hidden; GTK runs on the main loop.
pub const IDLE: Duration = Duration::from_secs(3600);

struct PillUi {
    window: gtk::Window,
    area: gtk::DrawingArea,
    frame: Rc<RefCell<Option<(cairo::ImageSurface, i32)>>>,
    scale: i32,
}

thread_local! {
    static UI: RefCell<Option<PillUi>> = const { RefCell::new(None) };
}

pub struct Pill {
    /// Bottom centre of the pill in logical pixels.
    at: (i32, i32),
    scale: i32,
}

fn on_main(f: impl FnOnce() + Send + 'static) {
    glib::MainContext::default().invoke(f);
}

fn create_ui() -> PillUi {
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_app_paintable(true);
    window.set_accept_focus(false);
    window.set_focus_on_map(false);
    window.set_skip_taskbar_hint(true);
    window.set_skip_pager_hint(true);
    window.set_keep_above(true);
    window.set_resizable(false);
    window.set_type_hint(gdk::WindowTypeHint::Notification);
    if let Some(screen) = GtkWindowExt::screen(&window)
        && let Some(visual) = screen.rgba_visual()
    {
        window.set_visual(Some(&visual));
    }
    window.connect_realize(|w| {
        if let Some(gdk_win) = w.window() {
            gdk_win.set_pass_through(true);
        }
        w.input_shape_combine_region(Some(&cairo::Region::create()));
    });

    let frame: Rc<RefCell<Option<(cairo::ImageSurface, i32)>>> = Rc::new(RefCell::new(None));
    let area = gtk::DrawingArea::new();
    let f = frame.clone();
    area.connect_draw(move |_, cr| {
        cr.set_operator(cairo::Operator::Source);
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.0);
        let _ = cr.paint();
        if let Some((surf, scale)) = f.borrow().as_ref() {
            let _ = cr.save();
            let s = (*scale).max(1) as f64;
            cr.scale(1.0 / s, 1.0 / s);
            let _ = cr.set_source_surface(surf, 0.0, 0.0);
            let _ = cr.paint();
            let _ = cr.restore();
        }
        glib::Propagation::Stop
    });
    window.add(&area);
    PillUi { window, area, frame, scale: 1 }
}

fn ensure_ui<R>(f: impl FnOnce(&mut PillUi) -> R) -> R {
    UI.with(|cell| {
        let mut opt = cell.borrow_mut();
        let ui = opt.get_or_insert_with(create_ui);
        f(ui)
    })
}

impl Pill {
    pub fn new() -> Pill {
        on_main(|| {
            ensure_ui(|_| {});
        });
        Pill { at: (0, 0), scale: 1 }
    }

    /// Moves it to the bottom centre of the active monitor's workarea. Returns the screen's scale.
    pub fn place(&mut self) -> f32 {
        let (tx, rx) = mpsc::sync_channel(1);
        on_main(move || {
            let (at, scale) = ensure_ui(|ui| {
                let Some(display) = gdk::Display::default() else { return ((0, 0), 1) };
                let mon = display
                    .default_seat()
                    .and_then(|s| s.pointer())
                    .map(|p| p.position())
                    .and_then(|(_, x, y)| display.monitor_at_point(x, y))
                    .or_else(|| display.primary_monitor())
                    .or_else(|| display.monitor(0));
                let Some(mon) = mon else { return ((0, 0), 1) };
                let r = mon.workarea();
                let s = mon.scale_factor().max(1);
                ui.scale = s;
                ((r.x() + r.width() / 2, r.y() + r.height() - 20), s)
            });
            let _ = tx.send((at, scale));
        });
        if let Ok((at, scale)) = rx.recv() {
            self.at = at;
            self.scale = scale;
        }
        self.scale as f32
    }

    pub fn show(&self, on: bool) {
        let (x, y) = self.at;
        on_main(move || {
            ensure_ui(|ui| {
                if on {
                    ui.window.show_all();
                    ui.window.move_(x - 52, y - 32);
                } else {
                    ui.window.hide();
                }
            });
        });
    }

    pub fn idle(&self) {}

    /// `px`: w x h pixels, premultiplied BGRA.
    pub fn draw(&self, w: i32, h: i32, px: &[u32]) {
        let bytes: Vec<u8> = px.iter().flat_map(|p| p.to_le_bytes()).collect();
        let (at_x, at_y) = self.at;
        on_main(move || {
            ensure_ui(|ui| {
                let scale = ui.scale.max(1);
                let lw = (w as f32 / scale as f32).round().max(1.0) as i32;
                let lh = (h as f32 / scale as f32).round().max(1.0) as i32;
                if let Ok(surf) = cairo::ImageSurface::create_for_data(bytes, cairo::Format::ARgb32, w, h, w * 4) {
                    *ui.frame.borrow_mut() = Some((surf, scale));
                }
                ui.area.set_size_request(lw, lh);
                ui.window.resize(lw, lh);
                ui.window.move_(at_x - lw / 2, at_y - lh);
                ui.area.queue_draw();
            });
        });
    }
}
