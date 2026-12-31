use std::ffi::c_void;
use std::mem::size_of;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, IsIconic,
    IsWindowVisible, IsZoomed, GWL_STYLE, WS_CAPTION,
};
const DESKTOP_SHELL_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "DV2ControlHost",
];

/// Returns whether a foreground window should be treated as covering the primary monitor
/// for fullscreen auto-hide, excluding desktop/shell classes, our own HWND, and hidden windows.
pub fn is_window_fullscreen_candidate(
    class_name: &str,
    win_rect: (i32, i32, i32, i32),
    primary_rect: (i32, i32, i32, i32),
    is_own_hwnd: bool,
    is_visible: bool,
) -> bool {
    if is_own_hwnd || !is_visible || is_desktop_shell_class(class_name) {
        return false;
    }
    let (pl, pt, pr, pb) = primary_rect;
    if pr <= pl || pb <= pt {
        return false;
    }
    let (wl, wt, wr, wb) = win_rect;
    wl <= pl && wt <= pt && wr >= pr && wb >= pb
}

/// Returns whether a foreground window is a maximized desktop window with title-bar chrome
/// (`IsZoomed` + `WS_CAPTION`), which must not trigger fullscreen hide under taskbar auto-hide.
pub fn is_decorated_maximized_window(is_zoomed: bool, style: u32) -> bool {
    is_zoomed && (style & WS_CAPTION.0) == WS_CAPTION.0
}

/// Combines foreground geometry, window chrome, and `QUNS_RUNNING_D3D_FULL_SCREEN` state so
/// ordinary maximized or non-fullscreen captioned windows never hide the primary notch.
pub fn should_hide_for_fullscreen_state(
    rect_covers: bool,
    is_decorated_maximized: bool,
    style: u32,
    quns_d3d_fullscreen: bool,
) -> bool {
    if is_decorated_maximized {
        return false;
    }
    if rect_covers {
        return true;
    }
    let is_borderless = (style & WS_CAPTION.0) != WS_CAPTION.0;
    quns_d3d_fullscreen && is_borderless
}

/// Parses Win32 `SYSTEM_POWER_STATUS` battery fields while guarding `BatteryFlag == 255` (unknown)
/// and bit `128` (no system battery).
pub fn parse_battery_status(life_percent: u8, ac_line: u8, battery_flag: u8) -> (Option<u8>, bool) {
    if life_percent == 255 || (battery_flag != 255 && (battery_flag & 128) != 0) {
        return (None, false);
    }
    let percent = Some(life_percent.min(100));
    let is_charging = ac_line == 1 || (battery_flag != 255 && (battery_flag & 8) != 0);
    (percent, is_charging)
}

fn is_desktop_shell_class(class_name: &str) -> bool {
    DESKTOP_SHELL_CLASSES
        .iter()
        .any(|shell| class_name.eq_ignore_ascii_case(shell))
}

pub fn detect_primary_fullscreen(own_hwnd: HWND) -> bool {
    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() {
        return false;
    }
    let is_own = !own_hwnd.0.is_null() && fg == own_hwnd;
    let is_visible = unsafe { IsWindowVisible(fg) }.as_bool();
    if is_own || !is_visible || unsafe { IsIconic(fg) }.as_bool() {
        return false;
    }

    let primary_mon = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let fg_mon = unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) };
    if fg_mon != primary_mon {
        return false;
    }

    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(primary_mon, &mut mi) }.as_bool() {
        return false;
    }
    let primary_rect = (
        mi.rcMonitor.left,
        mi.rcMonitor.top,
        mi.rcMonitor.right,
        mi.rcMonitor.bottom,
    );

    let mut class_buf = [0u16; 256];
    let len = unsafe { GetClassNameW(fg, &mut class_buf) };
    if len <= 0 {
        return false;
    }
    let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
    if is_desktop_shell_class(&class_name) {
        return false;
    }

    let style = unsafe { GetWindowLongPtrW(fg, GWL_STYLE) } as u32;
    let is_zoomed = unsafe { IsZoomed(fg) }.as_bool();
    let is_decorated_maximized = is_decorated_maximized_window(is_zoomed, style);
    if is_decorated_maximized {
        return false;
    }

    let mut win_rect = RECT::default();
    let dwm_ok = unsafe {
        DwmGetWindowAttribute(
            fg,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut win_rect as *mut RECT).cast::<c_void>(),
            size_of::<RECT>() as u32,
        )
    }
    .is_ok();
    if !dwm_ok && unsafe { GetWindowRect(fg, &mut win_rect) }.is_err() {
        return false;
    }

    let rect_covers = is_window_fullscreen_candidate(
        &class_name,
        (win_rect.left, win_rect.top, win_rect.right, win_rect.bottom),
        primary_rect,
        is_own,
        is_visible,
    );
    if rect_covers {
        return true;
    }

    let is_borderless = (style & WS_CAPTION.0) != WS_CAPTION.0;
    let quns_d3d_fullscreen = is_borderless
        && matches!(
            unsafe { SHQueryUserNotificationState() },
            Ok(QUNS_RUNNING_D3D_FULL_SCREEN)
        );
    should_hide_for_fullscreen_state(
        rect_covers,
        is_decorated_maximized,
        style,
        quns_d3d_fullscreen,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn battery_colors_change_only_at_thresholds_or_on_power() {
        let mut status = Status {
            clock: String::new(),
            battery: None,
            charging: false,
        };
        for (level, expected) in [
            (10, 0xff453a),
            (11, 0xff9f0a),
            (19, 0xff9f0a),
            (20, 0xf2f4f8),
            (21, 0xf2f4f8),
            (100, 0x30d158),
        ] {
            status.battery = Some(level);
            assert_eq!(status.color(), expected);
        }
        status.charging = true;
        assert_eq!(status.color(), 0x30d158);
    }
    #[test]
    fn fullscreen_candidate_ignores_desktop_shell_and_own_window() {
        let mon = (0, 0, 1920, 1200);
        assert!(!is_window_fullscreen_candidate(
            "Progman", mon, mon, false, true
        ));
        assert!(!is_window_fullscreen_candidate(
            "WorkerW", mon, mon, false, true
        ));
        assert!(!is_window_fullscreen_candidate(
            "Shell_TrayWnd",
            mon,
            mon,
            false,
            true
        ));
        assert!(!is_window_fullscreen_candidate(
            "Shell_SecondaryTrayWnd",
            mon,
            mon,
            false,
            true
        ));
        assert!(!is_window_fullscreen_candidate(
            "DV2ControlHost",
            mon,
            mon,
            false,
            true
        ));
        assert!(!is_window_fullscreen_candidate(
            "progman", mon, mon, false, true
        ));
        assert!(!is_window_fullscreen_candidate(
            "Chrome_WidgetWin_1",
            mon,
            mon,
            true,
            true
        ));
        assert!(!is_window_fullscreen_candidate(
            "Chrome_WidgetWin_1",
            mon,
            mon,
            false,
            false
        ));
        assert!(is_window_fullscreen_candidate(
            "Chrome_WidgetWin_1",
            mon,
            mon,
            false,
            true
        ));
        assert!(is_window_fullscreen_candidate(
            "Chrome_WidgetWin_1",
            (-8, -8, 1928, 1208),
            mon,
            false,
            true
        ));
        assert!(!is_window_fullscreen_candidate(
            "Chrome_WidgetWin_1",
            (0, 0, 1920, 1152),
            mon,
            false,
            true
        ));
        assert!(!is_window_fullscreen_candidate(
            "Chrome_WidgetWin_1",
            mon,
            (0, 0, 0, 0),
            false,
            true
        ));
    }

    #[test]
    fn decorated_maximized_window_excludes_captioned_zoomed_windows() {
        let captioned = WS_CAPTION.0 | 0x1000_0000;
        let borderless_popup = 0x8000_0000 | 0x1000_0000;
        assert!(is_decorated_maximized_window(true, captioned));
        assert!(!is_decorated_maximized_window(false, captioned));
        assert!(!is_decorated_maximized_window(true, borderless_popup));
        // Partial caption bit (WS_BORDER without WS_DLGFRAME) is not full WS_CAPTION chrome.
        assert!(!is_decorated_maximized_window(true, 0x0080_0000));
    }

    #[test]
    fn fullscreen_quns_fallback_requires_borderless_or_covering_non_maximized_window() {
        let captioned = WS_CAPTION.0;
        let borderless = 0x8000_0000;
        // Maximized captioned window under taskbar auto-hide never hides even if rect covers or QUNS fires.
        assert!(!should_hide_for_fullscreen_state(
            true, true, captioned, true
        ));
        assert!(!should_hide_for_fullscreen_state(
            true, true, captioned, false
        ));
        // Small captioned foreground window ignores global QUNS_RUNNING_D3D_FULL_SCREEN.
        assert!(!should_hide_for_fullscreen_state(
            false, false, captioned, true
        ));
        // Borderless foreground window covering primary monitor always hides.
        assert!(should_hide_for_fullscreen_state(
            true, false, borderless, false
        ));
        // Unmaximized captioned window whose extended frame truly covers primary monitor still hides.
        assert!(should_hide_for_fullscreen_state(
            true, false, captioned, false
        ));
        // Borderless exclusive D3D fullscreen hides even if window rect differs from rcMonitor.
        assert!(should_hide_for_fullscreen_state(
            false, false, borderless, true
        ));
        assert!(!should_hide_for_fullscreen_state(
            false, false, borderless, false
        ));
    }

    #[test]
    fn parse_battery_status_guards_unknown_255_and_no_battery_128() {
        // Unknown BatteryFlag (255) must NOT trigger charging bit (8).
        assert_eq!(parse_battery_status(80, 0, 255), (Some(80), false));
        assert_eq!(parse_battery_status(80, 1, 255), (Some(80), true));
        // Unknown percentage (255) returns (None, false) even with AC online and flag 255.
        assert_eq!(parse_battery_status(255, 1, 255), (None, false));
        // No system battery flag (128) returns (None, false).
        assert_eq!(parse_battery_status(100, 1, 128), (None, false));
        assert_eq!(parse_battery_status(50, 0, 128 | 8), (None, false));
        // Normal discharging / charging / clamping.
        assert_eq!(parse_battery_status(55, 0, 1), (Some(55), false));
        assert_eq!(parse_battery_status(55, 0, 8), (Some(55), true));
        assert_eq!(parse_battery_status(105, 1, 1), (Some(100), true));
    }
}

use std::cell::Cell;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount};
use windows::Win32::UI::{
    Accessibility::*,
    Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
    WindowsAndMessaging::*,
};

pub fn idle_ms() -> u64 {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        if GetLastInputInfo(&mut info).as_bool() {
            GetTickCount().wrapping_sub(info.dwTime) as u64
        } else {
            0
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub clock: String,
    pub battery: Option<u8>,
    pub charging: bool,
}
impl Status {
    pub fn sample() -> (Self, u64) {
        let local = unsafe { GetLocalTime() };
        let clock = format!("{:02}:{:02}", local.wHour, local.wMinute);
        let mut p = SYSTEM_POWER_STATUS::default();
        let (battery, charging) = if unsafe { GetSystemPowerStatus(&mut p) }.is_ok() {
            parse_battery_status(p.BatteryLifePercent, p.ACLineStatus, p.BatteryFlag)
        } else {
            (None, false)
        };
        (
            Self {
                clock,
                battery,
                charging,
            },
            60000 - local.wSecond as u64 * 1000 - local.wMilliseconds as u64,
        )
    }
    pub fn tone(&self) -> crate::core::power::Tone {
        crate::core::power::Tone::for_level(self.battery.unwrap_or(50), self.charging)
    }
    pub fn color(&self) -> u32 {
        self.tone().color()
    }
}
pub const MONITOR_CHANGED: u32 = WM_APP + 4;
thread_local! {static TARGET:Cell<HWND>=Cell::default();}
unsafe extern "system" fn changed(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    obj: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND || (obj == 0 && hwnd == GetForegroundWindow()) {
        TARGET.with(|target| {
            let _ = PostMessageW(Some(target.get()), MONITOR_CHANGED, WPARAM(0), LPARAM(0));
        });
    }
}
/// Out-of-context accessibility notifications only. Scope geometry events
/// to the foreground thread so an unrelated window moving cannot wake us.
pub struct MonitorWatch {
    focus: HWINEVENTHOOK,
    geometry: HWINEVENTHOOK,
    thread: u32,
}
impl MonitorWatch {
    pub fn new(hwnd: HWND) -> Self {
        TARGET.with(|t| t.set(hwnd));
        let focus = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(changed),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        let mut watch = Self {
            focus,
            geometry: HWINEVENTHOOK::default(),
            thread: 0,
        };
        watch.refresh();
        watch
    }
    pub fn refresh(&mut self) {
        unsafe {
            let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
            if thread != self.thread {
                self.thread = thread;
                if !self.geometry.is_invalid() {
                    let _ = UnhookWinEvent(self.geometry);
                }
                self.geometry = if thread == 0 {
                    HWINEVENTHOOK::default()
                } else {
                    SetWinEventHook(
                        EVENT_OBJECT_LOCATIONCHANGE,
                        EVENT_OBJECT_LOCATIONCHANGE,
                        None,
                        Some(changed),
                        0,
                        thread,
                        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                    )
                };
            }
        }
    }
    pub fn fallback_needed(&self) -> bool {
        self.focus.is_invalid() || self.geometry.is_invalid()
    }
}
impl Drop for MonitorWatch {
    fn drop(&mut self) {
        for h in [self.focus, self.geometry] {
            if !h.is_invalid() {
                unsafe {
                    let _ = UnhookWinEvent(h);
                }
            }
        }
        TARGET.with(|t| t.set(HWND::default()))
    }
}
