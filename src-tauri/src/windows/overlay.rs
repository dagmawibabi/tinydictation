//! The pill's window: a layered one, which takes finished pixels.

use std::ptr::{null, null_mut};
use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// How often [`Pill::idle`] is needed while the pill is hidden.
pub const IDLE: Duration = Duration::from_millis(500);

pub struct Pill {
    hwnd: HWND,
    /// Its bottom centre.
    at: (i32, i32),
}

impl Pill {
    pub fn new() -> Pill {
        // SAFETY: plain window creation with a static class name.
        let hwnd = unsafe {
            let class: Vec<u16> = "TinyDictationPill\0".encode_utf16().collect();
            let inst = GetModuleHandleW(null());
            let wc = WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: inst, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
            RegisterClassW(&wc);
            let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
            CreateWindowExW(ex, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), inst, null())
        };
        Pill { hwnd, at: (0, 0) }
    }

    /// Moves it to the bottom of the screen being worked on, above the taskbar. Returns the screen's scale.
    pub fn place(&mut self) -> f32 {
        let (x, y, scale) = bottom_centre();
        self.at = (x, y);
        scale
    }

    pub fn show(&self, on: bool) {
        // SAFETY: our own window.
        unsafe { ShowWindow(self.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
    }

    /// The message queue has to be emptied now and then, also while hidden.
    pub fn idle(&self) {
        // SAFETY: this thread's queue.
        unsafe {
            let mut m: MSG = std::mem::zeroed();
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&m);
            }
        }
    }

    /// `px`: w x h pixels, premultiplied BGRA.
    pub fn draw(&self, w: i32, h: i32, px: &[u32]) {
        present(self.hwnd, self.at.0 - w / 2, self.at.1 - h, w, h, px);
    }
}

/// Where the pill's bottom centre goes: above the taskbar of the screen being worked on, and its scale.
fn bottom_centre() -> (i32, i32, f32) {
    // SAFETY: out parameters are valid for writes.
    unsafe {
        let mon = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        let (mut dx, mut dy) = (96, 96);
        GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let s = dx as f32 / 96.0;
        ((mi.rcWork.left + mi.rcWork.right) / 2, mi.rcWork.bottom - (20.0 * s) as i32, s)
    }
}

fn present(hwnd: HWND, x: i32, y: i32, w: i32, h: i32, px: &[u32]) {
    // SAFETY: the bitmap is w x h 32-bit pixels, the length of `px`; every GDI object is released.
    unsafe {
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bmp.is_null() {
            std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u32, px.len());
            let old = SelectObject(dc, bmp);
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            UpdateLayeredWindow(hwnd, screen, &POINT { x, y }, &SIZE { cx: w, cy: h }, dc, &POINT { x: 0, y: 0 }, 0, &blend, ULW_ALPHA);
            SelectObject(dc, old);
            DeleteObject(bmp);
        }
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
    }
}
