//! The pill's window: a panel that takes no clicks and no focus, with the pixels as its layer. AppKit wants all of it
//! on the main thread.

use std::time::Duration;

use dispatch2::{MainThreadBound, run_on_main};
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSBackingStoreType, NSColor, NSPanel, NSScreen, NSStatusWindowLevel, NSWindowCollectionBehavior, NSWindowStyleMask};
use objc2_core_foundation::CFData;
use objc2_core_graphics::{CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::{CALayer, CATransaction};

/// Nothing has to be done while the pill is hidden.
pub const IDLE: Duration = Duration::from_secs(3600);

pub struct Pill {
    panel: MainThreadBound<Retained<NSPanel>>,
    /// Its bottom centre.
    at: NSPoint,
    scale: f64,
}

fn panel(mtm: MainThreadMarker) -> Retained<NSPanel> {
    let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
    let p = NSPanel::initWithContentRect_styleMask_backing_defer(NSPanel::alloc(mtm), NSRect::ZERO, style, NSBackingStoreType::Buffered, false);
    // SAFETY: the panel is ours to release.
    unsafe { p.setReleasedWhenClosed(false) };
    p.setOpaque(false);
    p.setBackgroundColor(Some(&NSColor::clearColor()));
    p.setHasShadow(false);
    p.setHidesOnDeactivate(false);
    p.setIgnoresMouseEvents(true);
    p.setLevel(NSStatusWindowLevel);
    // also over full-screen apps
    p.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary | NSWindowCollectionBehavior::Stationary);
    if let Some(v) = p.contentView() {
        v.setLayer(Some(&CALayer::new()));
        v.setWantsLayer(true);
    }
    p
}

impl Pill {
    pub fn new() -> Pill {
        Pill { panel: run_on_main(|mtm| MainThreadBound::new(panel(mtm), mtm)), at: NSPoint::ZERO, scale: 1.0 }
    }

    /// Moves it to the bottom of the screen being worked on, above the Dock. Returns the screen's scale.
    pub fn place(&mut self) -> f32 {
        (self.at, self.scale) = run_on_main(|mtm| {
            let Some(s) = NSScreen::mainScreen(mtm) else { return (NSPoint::ZERO, 1.0) };
            let r = s.visibleFrame();
            (NSPoint::new(r.origin.x + r.size.width / 2.0, r.origin.y + 20.0), s.backingScaleFactor())
        });
        self.scale as f32
    }

    pub fn show(&self, on: bool) {
        run_on_main(|mtm| {
            let p = self.panel.get(mtm);
            if on { p.orderFrontRegardless() } else { p.orderOut(None) }
        });
    }

    pub fn idle(&self) {}

    /// `px`: w x h pixels, premultiplied BGRA.
    pub fn draw(&self, w: i32, h: i32, px: &[u32]) {
        let bytes: Vec<u8> = px.iter().flat_map(|p| p.to_le_bytes()).collect();
        let (pw, ph) = (w as f64 / self.scale, h as f64 / self.scale);
        run_on_main(|mtm| {
            let data = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(&bytes)));
            let info = CGBitmapInfo(CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0);
            // SAFETY: the provider holds h rows of 4 * w bytes; there is no decode array.
            let image = unsafe {
                CGImage::new(w as _, h as _, 8, 32, 4 * w as usize, CGColorSpace::new_device_rgb().as_deref(), info, data.as_deref(), std::ptr::null(), false, CGColorRenderingIntent::RenderingIntentDefault)
            };
            let p = self.panel.get(mtm);
            p.setFrame_display(NSRect::new(NSPoint::new(self.at.x - pw / 2.0, self.at.y), NSSize::new(pw, ph)), false);
            if let (Some(image), Some(layer)) = (image, p.contentView().and_then(|v| v.layer())) {
                CATransaction::begin();
                CATransaction::setDisableActions(true); // no fading from frame to frame
                // SAFETY: an image is what a layer shows.
                unsafe { layer.setContents(Some(image.as_ref())) };
                CATransaction::commit();
            }
        });
    }
}
