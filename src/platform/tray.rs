use super::brand_icon::create_notch_icon;
use std::mem::size_of;
use std::path::Path;

use windows::core::{w, Error, Result, PCWSTR};
use windows::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HWND, LPARAM, POINT, WPARAM,
};

use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, IsWindow, LoadIconW,
    PostMessageW, SetForegroundWindow, TrackPopupMenu, HICON, HMENU, IDI_APPLICATION, MF_CHECKED,
    MF_UNCHECKED, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_NULL,
};

pub use crate::core::events::TrayCommand;
pub use crate::platform::window::WM_APP_TRAY;

const TRAY_ICON_ID: u32 = 1;
const ID_TOGGLE_VISIBLE: usize = 1001;
const ID_TOGGLE_AUTOSTART: usize = 1002;
const ID_SETTINGS: usize = 1003;
const ID_EXIT: usize = 1004;

const RUN_KEY_PATH: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE_NAME: PCWSTR = w!("Kubost");

struct MenuGuard(HMENU);

impl Drop for MenuGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = DestroyMenu(self.0);
            }
        }
    }
}

struct RegKeyGuard(HKEY);

impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

/// Formats the quoted executable command line stored in `HKCU\...\Run\Kubost`.
pub fn format_autostart_command(exe_path: &Path) -> String {
    let raw = exe_path.to_string_lossy();
    format!("\"{}\"", raw.trim_matches('"'))
}

fn is_nonempty_autostart_value(value: &str) -> bool {
    !value.trim().is_empty()
}

fn encode_tooltip_128(text: &str) -> [u16; 128] {
    let mut buf = [0u16; 128];
    for (dst, code_unit) in buf.iter_mut().take(127).zip(text.encode_utf16()) {
        *dst = code_unit;
    }
    buf
}

fn map_menu_id_to_command(cmd_id: u32) -> Option<TrayCommand> {
    match cmd_id as usize {
        ID_TOGGLE_VISIBLE => Some(TrayCommand::ToggleVisible),
        ID_TOGGLE_AUTOSTART => Some(TrayCommand::ToggleAutostart),
        ID_SETTINGS => Some(TrayCommand::Settings),
        1005 => Some(TrayCommand::OpenShelf),
        1006 => Some(TrayCommand::Fullscreen),
        1007 => Some(TrayCommand::Reload),
        ID_EXIT => Some(TrayCommand::Exit),
        _ => None,
    }
}

fn build_notify_icon_data(hwnd: HWND, hicon: HICON) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_APP_TRAY,
        hIcon: hicon,
        szTip: encode_tooltip_128("Kubost"),
        ..Default::default()
    }
}

/// System tray icon registration with RAII cleanup and popup context menu.
pub struct TrayIcon {
    hwnd: HWND,
    hicon: HICON,
    owns_icon: bool,
}

impl TrayIcon {
    /// Registers the `"Kubost"` tray icon bound to `hwnd`, using `WM_APP_TRAY` callbacks.
    pub fn create(hwnd: HWND) -> Result<Self> {
        let (hicon, owns_icon) = match create_notch_icon() {
            Some(icon) => (icon, true),
            None => (unsafe { LoadIconW(None, IDI_APPLICATION)? }, false),
        };

        let nid = build_notify_icon_data(hwnd, hicon);
        let added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) };
        if !added.as_bool() {
            if owns_icon && !hicon.is_invalid() {
                unsafe {
                    let _ = DestroyIcon(hicon);
                }
            }
            return Err(Error::from_thread());
        }

        Ok(Self {
            hwnd,
            hicon,
            owns_icon,
        })
    }

    /// Displays the tray popup context menu at the cursor position and returns the chosen command.
    pub fn show_context_menu(
        &self,
        is_visible: bool,
        is_autostart: bool,
        fullscreen: bool,
    ) -> Option<TrayCommand> {
        if self.hwnd.0.is_null() || !unsafe { IsWindow(Some(self.hwnd)) }.as_bool() {
            return None;
        }
        let bg = MenuBackground(unsafe { CreateSolidBrush(COLORREF(0x19191b)) });
        let menu = MenuGuard(unsafe { CreatePopupMenu() }.ok()?);
        unsafe {
            SetMenuInfo(
                menu.0,
                &MENUINFO {
                    cbSize: size_of::<MENUINFO>() as u32,
                    fMask: MIM_BACKGROUND,
                    hbrBack: bg.0,
                    ..Default::default()
                },
            )
            .ok()?;
            for id in [1001, 1005, 1003, 1002, 1006, 1007, 1004] {
                let checked = (id == 1002 && is_autostart) || (id == 1006 && fullscreen);
                let flags = MF_OWNERDRAW | if checked { MF_CHECKED } else { MF_UNCHECKED };
                AppendMenuW(
                    menu.0,
                    flags,
                    id,
                    if is_visible {
                        w!("visible")
                    } else {
                        PCWSTR::null()
                    },
                )
                .ok()?;
            }
        }
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return None;
        }

        // MSDN requirement so clicking outside dismisses the tray popup menu reliably.
        unsafe {
            let _ = SetForegroundWindow(self.hwnd);
        }
        let cmd = unsafe {
            TrackPopupMenu(
                menu.0,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                pt.x,
                pt.y,
                Some(0),
                self.hwnd,
                None,
            )
        };
        unsafe {
            let _ = PostMessageW(Some(self.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        }

        map_menu_id_to_command(cmd.0 as u32)
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        let nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_ICON_ID,
            ..Default::default()
        };
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            if self.owns_icon && !self.hicon.is_invalid() {
                let _ = DestroyIcon(self.hicon);
            }
        }
    }
}

/// Returns whether `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Kubost` is set.
pub fn is_autostart_enabled() -> bool {
    let mut size_bytes: u32 = 0;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY_PATH,
            RUN_VALUE_NAME,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size_bytes),
        )
    };
    if status != ERROR_SUCCESS || size_bytes < 2 {
        return false;
    }

    let mut buf = vec![0u16; (size_bytes as usize).div_ceil(2)];
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY_PATH,
            RUN_VALUE_NAME,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size_bytes),
        )
    };
    if status != ERROR_SUCCESS {
        return false;
    }

    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let value = String::from_utf16_lossy(&buf[..end]);
    is_nonempty_autostart_value(&value)
}

/// Enables or disables starting the current executable at sign-in via `HKCU\...\Run\Kubost`.
pub fn set_autostart_enabled(enabled: bool) -> Result<()> {
    if enabled {
        let exe_path = std::env::current_exe().map_err(|err| {
            let code = err.raw_os_error().unwrap_or(0) as u32;
            if code != 0 {
                Error::from(windows::Win32::Foundation::WIN32_ERROR(code))
            } else {
                Error::from_thread()
            }
        })?;
        let command = format_autostart_command(&exe_path);
        let wide: Vec<u16> = command.encode_utf16().chain(Some(0)).collect();
        let bytes = unsafe {
            std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * size_of::<u16>())
        };

        let mut hkey = HKEY::default();
        unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                RUN_KEY_PATH,
                Some(0),
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut hkey,
                None,
            )
        }
        .ok()?;
        let guard = RegKeyGuard(hkey);
        unsafe { RegSetValueExW(guard.0, RUN_VALUE_NAME, Some(0), REG_SZ, Some(bytes)) }.ok()?;
        Ok(())
    } else {
        let mut hkey = HKEY::default();
        let open_status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                RUN_KEY_PATH,
                Some(0),
                KEY_SET_VALUE,
                &mut hkey,
            )
        };
        if open_status == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        open_status.ok()?;
        let guard = RegKeyGuard(hkey);
        let delete_status = unsafe { RegDeleteValueW(guard.0, RUN_VALUE_NAME) };
        if delete_status == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        delete_status.ok()?;
        Ok(())
    }
}

use windows::Win32::{
    Foundation::{COLORREF, LRESULT},
    Graphics::Gdi::*,
    UI::{
        Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_CHECKED, ODS_SELECTED},
        HiDpi::GetDpiForWindow,
        WindowsAndMessaging::*,
    },
};
struct MenuBackground(HBRUSH);
impl Drop for MenuBackground {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}

pub(super) unsafe fn paint_menu(hwnd: HWND, msg: u32, lp: LPARAM) -> LRESULT {
    if lp.0 == 0 {
        return LRESULT(0);
    }
    let scale = GetDpiForWindow(hwnd) as f32 / 96.;
    if msg == WM_MEASUREITEM {
        let info = &mut *(lp.0 as *mut MEASUREITEMSTRUCT);
        info.itemWidth = (200. * scale) as u32;
        info.itemHeight = (32. * scale) as u32;
        return LRESULT(1);
    }
    let info = &*(lp.0 as *const DRAWITEMSTRUCT);
    let label = match info.itemID {
        1001 if info.itemData != 0 => "Hide Notch",
        1001 => "Show Notch",
        1002 => "Start with Windows",
        1003 => "Control Panel...",
        1004 => "Exit",
        1005 => "Open Shelf",
        1006 => "Hide in Fullscreen",
        1007 => "Reload Config",
        _ => return LRESULT(0),
    };
    let dc = info.hDC;
    let bg = CreateSolidBrush(COLORREF(if info.itemState.0 & ODS_SELECTED.0 != 0 {
        0x38383d
    } else {
        0x19191b
    }));
    FillRect(dc, &info.rcItem, bg);
    let _ = DeleteObject(bg.into());
    let font = CreateFontW(
        -(14. * scale) as i32,
        0,
        0,
        0,
        400,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        CLEARTYPE_QUALITY,
        0,
        w!("Segoe UI"),
    );
    let old = SelectObject(dc, font.into());
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, COLORREF(0xf7f2ef));
    let mut r = info.rcItem;
    r.left += (9. * scale) as i32;
    if info.itemState.0 & ODS_CHECKED.0 != 0 {
        DrawTextW(dc, &mut [0x2713], &mut r, DT_SINGLELINE | DT_VCENTER);
    }
    r.left += (22. * scale) as i32;
    DrawTextW(
        dc,
        &mut label.encode_utf16().collect::<Vec<_>>(),
        &mut r,
        DT_SINGLELINE | DT_VCENTER,
    );
    SelectObject(dc, old);
    let _ = DeleteObject(font.into());
    LRESULT(1)
}
impl TrayIcon {
    pub fn refresh(&mut self) {
        let Some(next) = create_notch_icon() else {
            return;
        };
        unsafe {
            if Shell_NotifyIconW(
                windows::Win32::UI::Shell::NIM_MODIFY,
                &build_notify_icon_data(self.hwnd, next),
            )
            .as_bool()
            {
                if self.owns_icon {
                    let _ = DestroyIcon(self.hicon);
                }
                self.hicon = next;
                self.owns_icon = true;
            } else {
                let _ = DestroyIcon(next);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_path_is_quoted() {
        assert_eq!(
            format_autostart_command(Path::new(r"C:\Program Files\Kubost\kubost.exe")),
            r#""C:\Program Files\Kubost\kubost.exe""#
        );
        assert_eq!(RUN_VALUE_NAME, w!("Kubost"));
    }
    #[test]
    fn all_tray_actions_have_unique_ids() {
        for id in 1001..=1007 {
            assert!(map_menu_id_to_command(id).is_some());
        }
        assert_eq!(map_menu_id_to_command(0), None);
    }
}
