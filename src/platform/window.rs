pub const WM_APP_WAKE: u32 = 0x8001;
pub const WM_APP_TRAY: u32 = 0x8002;
pub const TRAY_ACTION: u32 = WM_APP + 3;

use super::brand_icon;
use crate::ui::{
    layout::{HEIGHT, WIDTH},
    settings_window,
};
use std::{mem::size_of, os::windows::ffi::OsStrExt, path::Path};
use windows::{
    core::{w, Result, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::{
            Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE},
            Gdi::*,
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            Ole::{OleInitialize, OleUninitialize},
            Threading::CreateMutexW,
        },
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::ShellExecuteW, WindowsAndMessaging::*},
    },
};
pub const DISPLAY: u32 = WM_APP + 5;
pub const CLOSE: u32 = WM_APP + 6;
pub const SYSTEM: u32 = WM_APP + 7;
pub const THEME: u32 = WM_APP + 8;
pub const LEAVE: u32 = 0x02a3;
pub struct Ole;
impl Ole {
    pub fn init() -> Result<Self> {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            OleInitialize(None)?;
        }
        Ok(Self)
    }
}
impl Drop for Ole {
    fn drop(&mut self) {
        unsafe { OleUninitialize() }
    }
}
pub struct Instance(HANDLE);
impl Instance {
    pub fn acquire() -> Result<Option<Self>> {
        unsafe {
            let lock = Self(CreateMutexW(None, false, w!("Local\\Kubost.1"))?);
            Ok((GetLastError() != ERROR_ALREADY_EXISTS).then_some(lock))
        }
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let overlay = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE.0 != 0;
    let event = match msg {
        WM_COPYDATA if overlay => return LRESULT(super::agents::receive(hwnd, lp) as isize),
        WM_DEVICECHANGE if overlay => {
            super::hardware::change(hwnd, wp, lp);
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        WM_MOUSEACTIVATE if overlay => return LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => return LRESULT(1),
        WM_APP_TRAY => {
            let _ = PostMessageW(Some(hwnd), TRAY_ACTION, wp, lp);
            return LRESULT(0);
        }
        WM_CLOSE => CLOSE,
        WM_SETTINGCHANGE | WM_THEMECHANGED => THEME,
        WM_TIMECHANGE | WM_POWERBROADCAST => SYSTEM,
        WM_DPICHANGED => {
            if !overlay && lp.0 != 0 {
                let r = *(lp.0 as *const RECT);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
            DISPLAY
        }
        WM_DISPLAYCHANGE => DISPLAY,
        WM_MEASUREITEM | WM_DRAWITEM if overlay => return super::tray::paint_menu(hwnd, msg, lp),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    };
    let _ = PostMessageW(Some(hwnd), event, WPARAM(0), LPARAM(0));
    LRESULT(1)
}
pub struct Window {
    pub hwnd: HWND,
    icons: Vec<HICON>,
    probe: bool,
    last: Option<(i32, i32, i32, i32, i32)>,
    blur: bool,
}
pub fn dpi() -> f32 {
    unsafe { GetDpiForSystem() as f32 / 96. }
}
impl Window {
    pub fn overlay(scale: f32, probe: bool) -> Result<Self> {
        Self::create(scale, probe, true)
    }
    pub fn settings() -> Result<Self> {
        Self::create(dpi(), false, false)
    }
    fn create(scale: f32, probe: bool, overlay: bool) -> Result<Self> {
        unsafe {
            let hinstance = GetModuleHandleW(None)?.into();
            let name = if probe {
                w!("Kubost.Probe")
            } else if overlay {
                w!("Kubost.Ribbon")
            } else {
                w!("Kubost.Preferences")
            };
            let class = WNDCLASSW {
                hInstance: hinstance,
                lpszClassName: name,
                lpfnWndProc: Some(procedure),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(windows::core::Error::from_thread());
            }
            let (ex, style, title, w, h) = if overlay {
                (
                    WS_EX_NOACTIVATE
                        | WS_EX_TOOLWINDOW
                        | WS_EX_NOREDIRECTIONBITMAP
                        | if probe {
                            WS_EX_TRANSPARENT
                        } else {
                            WS_EX_TOPMOST
                        },
                    WS_POPUP,
                    w!("Kubost"),
                    WIDTH,
                    HEIGHT,
                )
            } else {
                (
                    WS_EX_NOREDIRECTIONBITMAP,
                    WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
                    w!("Kubost Control Panel"),
                    settings_window::W,
                    settings_window::H,
                )
            };
            let mut r = RECT {
                right: (w * scale).ceil() as i32,
                bottom: (h * scale).ceil() as i32,
                ..Default::default()
            };
            if !overlay {
                AdjustWindowRectExForDpi(&mut r, style, false, ex, GetDpiForSystem())?;
            }
            let (width, height) = (r.right - r.left, r.bottom - r.top);
            let x = if probe {
                GetSystemMetrics(SM_XVIRTUALSCREEN) - width - 256
            } else {
                (GetSystemMetrics(SM_CXSCREEN) - width) / 2
            };
            let y = if overlay {
                0
            } else {
                ((GetSystemMetrics(SM_CYSCREEN) - height) / 2).max(0)
            };
            let hwnd = CreateWindowExW(
                ex,
                name,
                title,
                style,
                x,
                y,
                width,
                height,
                None,
                None,
                Some(hinstance),
                None,
            )?;
            let mut out = Self {
                hwnd,
                icons: Vec::new(),
                probe,
                last: None,
                blur: false,
            };
            if !overlay {
                let dark = 1i32;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE,
                    (&dark as *const i32).cast(),
                    4,
                );
                for (which, n) in [(ICON_SMALL, 16), (ICON_BIG, 32)] {
                    if let Some(icon) = brand_icon::brand(n) {
                        SendMessageW(
                            hwnd,
                            WM_SETICON,
                            Some(WPARAM(which as usize)),
                            Some(LPARAM(icon.0 as isize)),
                        );
                        out.icons.push(icon)
                    }
                }
            }
            Ok(out)
        }
    }
    pub fn scale(&self) -> f32 {
        unsafe { GetDpiForWindow(self.hwnd) as f32 / 96. }
    }
    pub fn place(&mut self, scale: f32) -> Result<()> {
        self.last = None;
        unsafe {
            let w = (WIDTH * scale).ceil() as i32;
            let x = if self.probe {
                GetSystemMetrics(SM_XVIRTUALSCREEN) - w - 256
            } else {
                (GetSystemMetrics(SM_CXSCREEN) - w) / 2
            };
            SetWindowPos(
                self.hwnd,
                None,
                x,
                0,
                w,
                (HEIGHT * scale).ceil() as i32,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        }
    }
    /// The D2D path is authoritative for antialiasing. Leave one pixel
    /// outside the silhouette in the native window region for edge coverage.
    pub fn region(&mut self, f: &crate::core::state::Frame, scale: f32) {
        let w = (f.w * scale).ceil() as i32;
        let h = if f.h <= 11. {
            ((f.top + f.h) * scale).ceil() as i32 - (f.top * scale).round() as i32
        } else {
            (f.h * scale).ceil() as i32
        };
        if !self.probe && self.blur != f.glass {
            self.blur = f.glass;
            native_glass(self.hwnd, f.glass)
        }
        let dy = ((f.top - f.slide * (f.h + f.top)) * scale).round() as i32;
        let shape = (f.floating * 64.) as i32;
        let lean = (f.lean * scale).round() as i32;
        if self.last == Some((w, h, dy, shape, lean)) {
            return;
        }
        self.last = Some((w, h, dy, shape, lean));
        let points = outline(f, scale, w, h, dy);
        unsafe {
            let region = CreatePolygonRgn(&points, WINDING);
            if !region.is_invalid() && SetWindowRgn(self.hwnd, Some(region), false) == 0 {
                let _ = DeleteObject(region.into());
            }
        }
    }
    pub fn show(&self, show: bool) {
        unsafe {
            let _ = ShowWindow(self.hwnd, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }
    pub fn track(&self) {
        unsafe {
            let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                ..Default::default()
            });
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
            for icon in self.icons.drain(..) {
                let _ = DestroyIcon(icon);
            }
        }
    }
}
pub fn launch(path: &Path, reveal: bool) {
    if !path.is_absolute() || !path.exists() {
        return;
    }
    let name: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        if reveal {
            let args: Vec<_> = "/select,\""
                .encode_utf16()
                .chain(path.as_os_str().encode_wide())
                .chain([34, 0])
                .collect();
            ShellExecuteW(
                None,
                w!("open"),
                w!("explorer.exe"),
                PCWSTR(args.as_ptr()),
                None,
                SW_SHOWNORMAL,
            );
        } else {
            ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(name.as_ptr()),
                None,
                None,
                SW_SHOWNORMAL,
            );
        }
    }
}
pub fn cursor(lp: LPARAM, scale: f32) -> (f32, f32) {
    (
        lp.0 as i16 as f32 / scale,
        (lp.0 >> 16) as i16 as f32 / scale,
    )
}
pub fn schedule(hwnd: HWND, now: u64, deadline: u64) {
    unsafe {
        if deadline == u64::MAX {
            let _ = KillTimer(Some(hwnd), 1);
        }
        if deadline != u64::MAX {
            SetTimer(
                Some(hwnd),
                1,
                deadline.saturating_sub(now).clamp(1, 0x7fff_ffff) as u32,
                None,
            );
        }
    }
}

// Resolve the optional composition policy at runtime. The D2D veil remains
// independently legible if this API or the compositor effect is unavailable.
fn native_glass(hwnd: HWND, on: bool) {
    #[repr(C)]
    struct Policy {
        state: u32,
        flags: u32,
        gradient: u32,
        animation: u32,
    }
    #[repr(C)]
    struct Attribute {
        kind: u32,
        data: *mut Policy,
        len: usize,
    }
    unsafe {
        let Ok(module) = GetModuleHandleW(w!("user32.dll")) else {
            return;
        };
        let Some(proc) = windows::Win32::System::LibraryLoader::GetProcAddress(
            module,
            windows::core::s!("SetWindowCompositionAttribute"),
        ) else {
            return;
        };
        let set: unsafe extern "system" fn(HWND, *const Attribute) -> i32 =
            std::mem::transmute(proc);
        let mut policy = Policy {
            // ACCENT_ENABLE_ACRYLICBLURBEHIND (4) with minimal alpha (0x01) lets
            // Windows 11 supply live Gaussian blur while Direct2D controls the tint.
            state: if on { 4 } else { 0 },
            flags: if on { 2 } else { 0 },
            gradient: if on { 0x0114_0c08 } else { 0 },
            animation: 0,
        };
        let attr = Attribute {
            kind: 19,
            data: &mut policy,
            len: size_of::<Policy>(),
        };
        set(hwnd, &attr);
    }
}
fn outline(f: &crate::core::state::Frame, scale: f32, w: i32, h: i32, dy: i32) -> Vec<POINT> {
    let left = (WIDTH * scale - w as f32) * 0.5;
    let right = left + w as f32;
    let (ear, radius, top) = crate::ui::layout::shell(f);
    let top = top * scale;
    let lean = f.lean * scale;
    let (ear, radius) = (ear * scale, radius * scale);
    let margin = if f.h < 13. {
        0.
    } else if f.floating > 0.99 {
        3. * scale
    } else {
        1.5
    };
    let mut points = Vec::with_capacity(40);
    for (x, sign) in [(left, -1.), (right, 1.)] {
        let mut side = Vec::new();
        for i in 0..=8 {
            let a = i as f32 * std::f32::consts::FRAC_PI_2 / 8.;
            side.push(POINT {
                x: (x + sign * (margin + ear * (1. - a.sin()) - top * (1. - a.sin()))).round()
                    as i32,
                y: ((ear + top) * (1. - a.cos())).round() as i32 + dy,
            });
        }
        for i in 0..=10 {
            let a = i as f32 * std::f32::consts::FRAC_PI_2 / 10.;
            side.push(POINT {
                x: (x + lean + sign * ((radius + margin) * a.cos() - radius)).round() as i32,
                y: ((h as f32 - radius + (radius + margin) * a.sin()).round() as i32).min(
                    h + if f.floating > 0.99 && f.h > 14. {
                        (3. * scale) as i32
                    } else {
                        0
                    },
                ) + dy,
            });
        }
        if sign > 0. {
            side.reverse()
        }
        points.extend(side);
    }

    points
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn floating_sliver_has_a_clear_gap_and_bounded_bottom() {
        let mut s = crate::core::state::State::new(
            crate::config::Config {
                notch_shape: crate::config::NotchShape::Floating,
                ..Default::default()
            },
            1,
        );
        s.window_state = super::super::system::PrimaryWindowState::Maximized;
        s.step(2000, 0);
        let f = s.step(2500, 0);
        assert_eq!((f.h, f.top), (10., 4.));
        for k in [1f32, 1.25, 1.5, 2.] {
            let points = outline(
                &f,
                k,
                (f.w * k).ceil() as i32,
                (10. * k).ceil() as i32,
                (4. * k).round() as i32,
            );
            assert!(points
                .iter()
                .all(|p| p.y >= (4. * k).round() as i32 && p.y <= (14. * k).ceil() as i32))
        }
    }
    #[test]
    fn sliver_never_intercepts_the_row_below_it() {
        let mut s = crate::core::state::State::new(Default::default(), 1);
        s.window_state = super::super::system::PrimaryWindowState::Maximized;
        s.step(2000, 0);
        let f = s.step(3000, 0);
        for scale in [1., 1.25, 1.5, 2.] {
            let h = (11_f32 * scale).ceil() as i32;
            let points = outline(&f, scale, (f.w * scale).ceil() as i32, h, 0);
            assert_eq!(points.iter().map(|p| p.y).max(), Some(h));
        }
    }
}
