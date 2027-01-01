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

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimaryWindowState {
    #[default]
    Normal,
    Maximized,
    Fullscreen,
}
use PrimaryWindowState::*;

#[derive(Default)]
struct Candidate {
    bounds: (i32, i32, i32, i32),
    style: u32,
    zoomed: bool,
    visible: bool,
    iconic: bool,
    cloaked: bool,
    primary: bool,
}
impl Candidate {
    fn classify(
        &self,
        class: &str,
        monitor: (i32, i32, i32, i32),
        active: bool,
        d3d: bool,
    ) -> PrimaryWindowState {
        if !self.primary
            || !self.visible
            || self.iconic
            || self.cloaked
            || is_desktop_shell_class(class)
        {
            return Normal;
        }
        let (l, t, r, b) = self.bounds;
        let (x, y, right, _) = monitor;
        let mid = x + (right - x) / 2;
        if is_decorated_maximized_window(self.zoomed, self.style) {
            if active || (t <= y + 16 && b > y && l <= mid && r > mid) {
                return Maximized;
            }
        } else if active
            && should_hide_for_fullscreen_state(
                is_window_fullscreen_candidate(class, self.bounds, monitor, false, true),
                false,
                self.style,
                d3d,
            )
        {
            return Fullscreen;
        }
        Normal
    }
}
struct Search {
    own: [HWND; 2],
    monitor: windows::Win32::Graphics::Gdi::HMONITOR,
    bounds: (i32, i32, i32, i32),
    state: PrimaryWindowState,
}
impl Search {
    fn inspect(&self, h: HWND, active: bool) -> PrimaryWindowState {
        unsafe {
            if self.own.contains(&h)
                || !IsWindowVisible(h).as_bool()
                || IsIconic(h).as_bool()
                || MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) != self.monitor
            {
                return Normal;
            }
            let style = GetWindowLongPtrW(h, GWL_STYLE) as u32;
            let zoomed = IsZoomed(h).as_bool();
            if !active && !is_decorated_maximized_window(zoomed, style) {
                return Normal;
            }
            let mut buf = [0u16; 256];
            let n = GetClassNameW(h, &mut buf);
            if n <= 0 {
                return Normal;
            }
            let mut cloak = 0u32;
            let _ = DwmGetWindowAttribute(
                h,
                windows::Win32::Graphics::Dwm::DWMWA_CLOAKED,
                (&mut cloak as *mut u32).cast(),
                4,
            );
            let mut r = RECT::default();
            if DwmGetWindowAttribute(
                h,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut r as *mut RECT).cast::<c_void>(),
                size_of::<RECT>() as u32,
            )
            .is_err()
                && GetWindowRect(h, &mut r).is_err()
            {
                return Normal;
            }
            let info = Candidate {
                bounds: (r.left, r.top, r.right, r.bottom),
                style,
                zoomed,
                primary: true,
                visible: true,
                iconic: false,
                cloaked: cloak != 0,
            };
            info.classify(
                &String::from_utf16_lossy(&buf[..n as usize]),
                self.bounds,
                active,
                active
                    && style & WS_CAPTION.0 != WS_CAPTION.0
                    && matches!(
                        SHQueryUserNotificationState(),
                        Ok(QUNS_RUNNING_D3D_FULL_SCREEN)
                    ),
            )
        }
    }
}
unsafe extern "system" fn visit(h: HWND, ctx: LPARAM) -> windows::core::BOOL {
    // EnumWindows invokes this synchronously on the calling thread.
    let search = &mut *(ctx.0 as *mut Search);
    search.state = search.inspect(h, false);
    (search.state == Normal).into()
}
pub fn primary_state(own: [HWND; 2], previous: PrimaryWindowState) -> PrimaryWindowState {
    unsafe {
        let fg = GetForegroundWindow();
        if !fg.0.is_null() && own.contains(&fg) {
            return previous;
        }
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut mi).as_bool() {
            return previous;
        }
        let r = mi.rcMonitor;
        let mut search = Search {
            own,
            monitor,
            bounds: (r.left, r.top, r.right, r.bottom),
            state: Normal,
        };
        search.state = search.inspect(fg, true);
        if search.state == Normal {
            let _ = EnumWindows(Some(visit), LPARAM((&mut search as *mut Search) as isize));
        }
        search.state
    }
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
    fn maximized_covers_the_strip_only_on_the_visible_primary_desktop() {
        let m = (0, 0, 1920, 1080);
        let mut c = Candidate {
            bounds: m,
            style: WS_CAPTION.0,
            zoomed: true,
            visible: true,
            primary: true,
            ..Default::default()
        };
        for active in [true, false] {
            assert_eq!(c.classify("Editor", m, active, true), Maximized)
        }
        for name in DESKTOP_SHELL_CLASSES {
            assert_eq!(c.classify(name, m, true, true), Normal)
        }
        c.bounds.1 = 17;
        assert_eq!(c.classify("Editor", m, false, false), Normal);
        c.bounds.1 = 16;
        assert_eq!(c.classify("Editor", m, false, false), Maximized);
        c.bounds.2 = 890;
        assert_eq!(c.classify("Editor", m, false, false), Normal);
        c.bounds = m;
        c.style = 0;
        assert_eq!(c.classify("Game", m, true, false), Fullscreen);
        assert_eq!(c.classify("Game", m, false, false), Normal);
        c.style = WS_CAPTION.0;
        for i in 0..4 {
            c.cloaked = i == 0;
            c.iconic = i == 1;
            c.visible = i != 2;
            c.primary = i != 3;
            assert_eq!(c.classify("Editor", m, true, true), Normal);
        }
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
    pub fn night(&self) -> bool {
        matches!(
            self.clock.get(..2).and_then(|h| h.parse::<u8>().ok()),
            Some(23 | 0..=4)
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
    if event == EVENT_SYSTEM_FOREGROUND
        || (obj == 0
            && !hwnd.0.is_null()
            && (event != EVENT_OBJECT_LOCATIONCHANGE
                || hwnd == GetForegroundWindow()
                || IsZoomed(hwnd).as_bool()))
    {
        TARGET.with(|target| {
            let h = target.get();
            if !h.0.is_null() && !PENDING.replace(true) {
                let _ = PostMessageW(Some(h), MONITOR_CHANGED, WPARAM(0), LPARAM(0));
            }
        });
    }
}
thread_local! {static PENDING:Cell<bool>=const {Cell::new(false)};}
/// Out-of-context window notifications can affect the strip behind a floating window.
pub struct MonitorWatch(Vec<HWINEVENTHOOK>);
impl MonitorWatch {
    pub fn new(hwnd: HWND) -> Self {
        TARGET.with(|t| t.set(hwnd));
        let hooks = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ];
        Self(
            hooks
                .into_iter()
                .map(|(a, b)| unsafe {
                    SetWinEventHook(
                        a,
                        b,
                        None,
                        Some(changed),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                    )
                })
                .collect(),
        )
    }
    pub fn refresh(&self) {
        PENDING.set(false)
    }
    pub fn fallback_needed(&self) -> bool {
        self.0.iter().any(|h| h.is_invalid())
    }
}
impl Drop for MonitorWatch {
    fn drop(&mut self) {
        for h in self.0.drain(..).filter(|h| !h.is_invalid()) {
            unsafe {
                let _ = UnhookWinEvent(h);
            }
        }
        TARGET.with(|t| t.set(HWND::default()));
    }
}
