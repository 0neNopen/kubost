//! No device polling. All SetupAPI, storage and media I/O stays on a worker.
use super::media::send_event;
use crate::core::{
    agents::clean,
    events::AppEvent,
    live::{battery_percent, letters, Battery, Drive, Hardware, Volume},
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
        Arc,
    },
    thread,
};
use windows::{
    core::{GUID, HSTRING, PCWSTR},
    Win32::{
        Devices::{DeviceAndDriverInstallation::*, DeviceQuery::*, Properties::*},
        Foundation::*,
        Storage::FileSystem::*,
        System::{
            Diagnostics::Debug::{SetThreadErrorMode, SEM_FAILCRITICALERRORS},
            Ioctl::*,
            WindowsProgramming::DRIVE_REMOVABLE,
            IO::DeviceIoControl,
        },
        UI::{
            Input::{
                KeyboardAndMouse::{GetKeyState, VK_CAPITAL},
                *,
            },
            WindowsAndMessaging::*,
        },
    },
};

pub const DEVICES: u32 = WM_APP + 25;
/// Copy only a volume mask while Windows owns the broadcast structure.
pub(super) unsafe fn change(hwnd: HWND, wp: WPARAM, lp: LPARAM) {
    let kind = wp.0 as u32;
    let mut mask = 0;
    if matches!(kind, DBT_DEVICEARRIVAL | DBT_DEVICEREMOVECOMPLETE) {
        let Some(header) = (lp.0 as *const DEV_BROADCAST_HDR).as_ref() else {
            return;
        };
        if header.dbch_devicetype == DBT_DEVTYP_VOLUME
            && header.dbch_size as usize
                >= std::mem::offset_of!(DEV_BROADCAST_VOLUME, dbcv_flags)
                    + size_of::<DEV_BROADCAST_VOLUME_FLAGS>()
        {
            // Some broadcasts end at the flags field without the struct's tail padding.
            let volume = lp.0 as *const DEV_BROADCAST_VOLUME;
            if (*volume).dbcv_flags.0 & DBTF_NET.0 != 0 {
                return;
            }
            mask = (*volume).dbcv_unitmask;
        } else if header.dbch_devicetype != DBT_DEVTYP_DEVICEINTERFACE {
            return;
        }
    } else if kind != DBT_DEVNODES_CHANGED {
        return;
    }
    let _ = PostMessageW(Some(hwnd), DEVICES, wp, LPARAM(mask as isize));
}

#[derive(Default)]
pub struct Keyboard(Option<bool>);
fn caps() -> bool {
    unsafe { GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0 }
}
impl Keyboard {
    pub fn enable(&mut self, hwnd: HWND, enable: bool) {
        if self.0.is_some() == enable {
            return;
        }
        let keyboard = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 6,
            dwFlags: if enable {
                RIDEV_INPUTSINK
            } else {
                RIDEV_REMOVE
            },
            hwndTarget: if enable { hwnd } else { HWND::default() },
        };
        if unsafe { RegisterRawInputDevices(&[keyboard], size_of::<RAWINPUTDEVICE>() as u32) }
            .is_ok()
        {
            self.0 = enable.then(caps)
        }
    }
    pub fn input(&mut self, lp: LPARAM) -> Option<AppEvent> {
        let last = self.0.as_mut()?;
        let mut raw = RAWINPUT::default();
        let mut size = size_of::<RAWINPUT>() as u32;
        unsafe {
            let count = GetRawInputData(
                HRAWINPUT(lp.0 as _),
                RID_INPUT,
                Some((&mut raw as *mut RAWINPUT).cast()),
                &mut size,
                size_of::<RAWINPUTHEADER>() as u32,
            );
            if count == u32::MAX
                || count < (size_of::<RAWINPUTHEADER>() + size_of::<RAWKEYBOARD>()) as u32
                || raw.header.dwType != RIM_TYPEKEYBOARD.0
                || raw.data.keyboard.VKey != VK_CAPITAL.0
            {
                return None;
            }
        }
        transition(last, caps())
    }
}
fn transition(last: &mut bool, on: bool) -> Option<AppEvent> {
    if on == *last {
        return None;
    }
    *last = on;
    Some(AppEvent::CapsLockChanged(on))
}
impl Drop for Keyboard {
    fn drop(&mut self) {
        self.enable(HWND::default(), false)
    }
}

/// Listen to BLE endpoints, their GATT services and audio device interfaces.
/// Classic devices also trigger the top-level DBT_DEVNODES_CHANGED broadcast.
#[derive(Default)]
pub struct DeviceNotifications(Vec<HDEVNOTIFY>);
impl DeviceNotifications {
    pub fn enable(&mut self, hwnd: HWND, enabled: bool) {
        if !enabled {
            for h in self.0.drain(..) {
                unsafe {
                    let _ = UnregisterDeviceNotification(h);
                }
            }
        } else if self.0.is_empty() {
            for class in [
                GUID::from_u128(0x781aee18_7733_4ce4_add0_91f41c67b592),
                GUID::from_u128(0x6e3bb679_4372_40c8_9eaa_4509df260cd8),
                GUID::from_u128(0x6994ad04_93ef_11d0_a3cc_00a0c9223196),
            ] {
                let filter = DEV_BROADCAST_DEVICEINTERFACE_W {
                    dbcc_size: size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32,
                    dbcc_devicetype: DBT_DEVTYP_DEVICEINTERFACE.0,
                    dbcc_classguid: class,
                    ..Default::default()
                };
                if let Ok(h) = unsafe {
                    RegisterDeviceNotificationW(
                        HANDLE(hwnd.0),
                        std::ptr::from_ref(&filter).cast(),
                        DEVICE_NOTIFY_WINDOW_HANDLE,
                    )
                } {
                    self.0.push(h)
                }
            }
        }
    }
}
impl Drop for DeviceNotifications {
    fn drop(&mut self) {
        self.enable(HWND::default(), false)
    }
}

enum Job {
    Mounted,
    Arrived(u32),
    Removed(u32),
    Bluetooth,
    Eject(Volume),
}
pub struct Worker {
    tx: Option<Sender<Job>>,
    thread: Option<thread::JoinHandle<()>>,
    bluetooth: Arc<AtomicBool>,
}
impl Worker {
    pub fn new(hwnd: HWND, events: Sender<AppEvent>) -> Self {
        let (tx, rx) = mpsc::channel();
        let window = hwnd.0 as usize;
        let bluetooth = Arc::new(AtomicBool::new(false));
        let pending = bluetooth.clone();
        let thread = thread::spawn(move || {
            unsafe {
                let _ = SetThreadErrorMode(SEM_FAILCRITICALERRORS, None);
            }
            for job in rx {
                let result = match job {
                    Job::Mounted => drives(unsafe { GetLogicalDrives() }, false),
                    Job::Arrived(mask) => drives(mask, true),
                    Job::Removed(mask) => Hardware::Removed(mask),
                    Job::Bluetooth => {
                        pending.store(false, Ordering::Release);
                        Hardware::Batteries(batteries())
                    }
                    Job::Eject(id) => Hardware::Ejected(id, eject(id)),
                };
                if !send_event(&events, HWND(window as _), AppEvent::Hardware(result)) {
                    break;
                }
            }
        });
        Self {
            tx: Some(tx),
            thread: Some(thread),
            bluetooth,
        }
    }
    fn send(&self, job: Job) {
        let _ = self.tx.as_ref().unwrap().send(job);
    }
    pub fn mounted(&self) {
        self.send(Job::Mounted)
    }
    pub fn volume(&self, mask: u32, arrival: bool) {
        self.send(if arrival {
            Job::Arrived(mask)
        } else {
            Job::Removed(mask)
        })
    }
    pub fn bluetooth(&self) {
        if !self.bluetooth.swap(true, Ordering::AcqRel) {
            self.send(Job::Bluetooth)
        }
    }
    pub fn eject(&self, id: Volume) {
        self.send(Job::Eject(id))
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn text(wide: &[u16]) -> String {
    let len = wide.iter().position(|v| *v == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..len])
}
fn drive(letter: char) -> Option<Drive> {
    if !letter.is_ascii_uppercase() {
        return None;
    }
    let root = HSTRING::from(format!("{letter}:\\"));
    let mut label = [0u16; 261];
    let mut serial = 0;
    unsafe {
        if GetDriveTypeW(&root) != DRIVE_REMOVABLE {
            return None;
        }
        GetVolumeInformationW(&root, Some(&mut label), Some(&mut serial), None, None, None).ok()?;
    }
    let label = clean(&text(&label), 20);
    Some(Drive {
        id: Volume { letter, serial },
        label: if label.is_empty() {
            "Removable".into()
        } else {
            label
        },
    })
}
fn drives(mask: u32, attached: bool) -> Hardware {
    Hardware::Drives {
        mask,
        attached,
        items: letters(mask).filter_map(drive).collect(),
    }
}
struct File(HANDLE);
impl Drop for File {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
impl File {
    fn open(path: PCWSTR, access: u32) -> windows::core::Result<Self> {
        unsafe {
            CreateFileW(
                path,
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
            .map(Self)
        }
    }
    fn number(&self) -> Option<u32> {
        let mut number = STORAGE_DEVICE_NUMBER::default();
        let mut n = 0;
        unsafe {
            DeviceIoControl(
                self.0,
                IOCTL_STORAGE_GET_DEVICE_NUMBER,
                None,
                0,
                Some((&mut number as *mut STORAGE_DEVICE_NUMBER).cast()),
                size_of_val(&number) as u32,
                Some(&mut n),
                None,
            )
            .ok()?;
        }
        (n as usize == size_of_val(&number)
            && number.DeviceType == FILE_DEVICE_DISK.0
            && number.DeviceNumber != u32::MAX)
            .then_some(number.DeviceNumber)
    }
    fn control(&self, code: u32) -> bool {
        let allow = PREVENT_MEDIA_REMOVAL {
            PreventMediaRemoval: false,
        };
        let input = (code == IOCTL_STORAGE_MEDIA_REMOVAL)
            .then_some((&allow as *const PREVENT_MEDIA_REMOVAL).cast());
        let mut n = 0;
        unsafe {
            DeviceIoControl(
                self.0,
                code,
                input,
                if input.is_some() {
                    size_of_val(&allow) as u32
                } else {
                    0
                },
                None,
                0,
                Some(&mut n),
                None,
            )
            .is_ok()
        }
    }
}
/// A volume lock cannot protect sibling partitions from a physical eject.
/// Unknown or multi-partition layouts must go through the PnP veto path.
fn single_partition(layout: &[u8]) -> bool {
    use std::mem::offset_of;
    let count = offset_of!(DRIVE_LAYOUT_INFORMATION_EX, PartitionCount);
    let Some(bytes) = layout.get(count..count + 4) else {
        return false;
    };
    let n = u32::from_le_bytes(bytes.try_into().unwrap()) as usize;
    let first = offset_of!(DRIVE_LAYOUT_INFORMATION_EX, PartitionEntry);
    let stride = size_of::<PARTITION_INFORMATION_EX>();
    let length = offset_of!(PARTITION_INFORMATION_EX, PartitionLength);
    let Some(entries) = layout.get(first..) else {
        return false;
    };
    n <= entries.len() / stride
        && entries
            .chunks_exact(stride)
            .take(n)
            .filter(|p| p[length..length + 8].iter().any(|&b| b != 0))
            .count()
            == 1
}
fn sole_volume(number: u32) -> bool {
    let path = HSTRING::from(format!(r"\\.\PhysicalDrive{number}"));
    let Ok(disk) = File::open(PCWSTR(path.as_ptr()), GENERIC_READ.0) else {
        return false;
    };
    let mut buf = [0u8; 4096];
    let mut used = 0;
    let result = unsafe {
        DeviceIoControl(
            disk.0,
            IOCTL_DISK_GET_DRIVE_LAYOUT_EX,
            None,
            0,
            Some(buf.as_mut_ptr().cast()),
            buf.len() as u32,
            Some(&mut used),
            None,
        )
    };
    result.is_ok() && buf.get(..used as usize).is_some_and(single_partition)
}
enum Outcome {
    Ejected,
    Busy,
    Request,
}
fn sequence(mut control: impl FnMut(u32) -> bool) -> Outcome {
    if !control(FSCTL_LOCK_VOLUME) || !control(FSCTL_DISMOUNT_VOLUME) {
        return Outcome::Busy;
    }
    if control(IOCTL_STORAGE_MEDIA_REMOVAL) && control(IOCTL_STORAGE_EJECT_MEDIA) {
        Outcome::Ejected
    } else {
        Outcome::Request
    }
}
fn eject(id: Volume) -> bool {
    // Never trust a letter saved in the UI. Recheck type and serial after opening.
    let current = || drive(id.letter).is_some_and(|d| d.id == id);
    if !current() {
        return false;
    }
    let path = HSTRING::from(format!(r"\\.\{}:", id.letter));
    let open = |access| File::open(PCWSTR(path.as_ptr()), access);
    let Ok(probe) = open(0) else { return false };
    let Some(number) = probe.number() else {
        return false;
    };
    drop(probe);
    let fallback = match open(GENERIC_READ.0 | GENERIC_WRITE.0) {
        Ok(file) => {
            if file.number() != Some(number) || !current() {
                return false;
            }
            let outcome = if sole_volume(number) {
                sequence(|code| file.control(code))
            } else {
                Outcome::Request
            };
            match outcome {
                Outcome::Busy => return false,
                Outcome::Ejected => return true,
                Outcome::Request => true,
            }
        }
        // Windows can deny a standard user a writable volume handle. PnP
        // still checks open files, privileges and vetoes. Never force removal.
        Err(error) => error.code() == E_ACCESSDENIED,
    };
    fallback
        && current()
        && open(0).ok().and_then(|f| f.number()) == Some(number)
        && request_eject(number, id)
}

struct Devices(HDEVINFO);
impl Drop for Devices {
    fn drop(&mut self) {
        unsafe {
            let _ = SetupDiDestroyDeviceInfoList(self.0);
        }
    }
}
fn node() -> SP_DEVINFO_DATA {
    SP_DEVINFO_DATA {
        cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
        ..Default::default()
    }
}
fn request_eject(number: u32, id: Volume) -> bool {
    unsafe {
        let Ok(set) = SetupDiGetClassDevsW(
            Some(&GUID_DEVINTERFACE_DISK),
            None,
            None,
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        )
        .map(Devices) else {
            return false;
        };
        for index in 0.. {
            let mut interface = SP_DEVICE_INTERFACE_DATA {
                cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..Default::default()
            };
            if SetupDiEnumDeviceInterfaces(
                set.0,
                None,
                &GUID_DEVINTERFACE_DISK,
                index,
                &mut interface,
            )
            .is_err()
            {
                break;
            }
            let mut info = node();
            let mut buf = [0u32; 1024];
            let detail = buf.as_mut_ptr().cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(
                set.0,
                &interface,
                Some(detail),
                size_of_val(&buf) as u32,
                None,
                Some(&mut info),
            )
            .is_err()
            {
                continue;
            }
            let path = PCWSTR(std::ptr::addr_of!((*detail).DevicePath).cast());
            if File::open(path, 0).ok().and_then(|file| file.number()) != Some(number) {
                continue;
            }
            let mut parent = 0;
            let mut child = 0;
            let mut sibling = 0;
            let mut name = [0u16; 256];
            // Do not climb into a hub or request removal of a composite device.
            if CM_Get_Parent(&mut parent, info.DevInst, 0) != CR_SUCCESS
                || CM_Get_Device_IDW(parent, &mut name, 0) != CR_SUCCESS
                || !text(&name).starts_with("USB\\VID_")
                || CM_Get_Child(&mut child, parent, 0) != CR_SUCCESS
                || child != info.DevInst
                || CM_Get_Sibling(&mut sibling, child, 0) != CR_NO_SUCH_DEVNODE
            {
                return false;
            }
            if !drive(id.letter).is_some_and(|d| d.id == id) {
                return false;
            }
            let mut veto = PNP_VETO_TYPE::default();
            let mut name = [0u16; 256];
            return CM_Request_Device_EjectW(parent, Some(&mut veto), Some(&mut name), 0)
                == CR_SUCCESS;
        }
    }
    false
}

// DEVPKEY_Bluetooth_Battery, exposed by Hands-Free and battery service nodes.
const BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),
    pid: 2,
};
fn property(dev: u32, key: &DEVPROPKEY, expected: DEVPROPTYPE, buf: &mut [u8]) -> Option<usize> {
    let mut ty = DEVPROPTYPE::default();
    let mut n = buf.len() as u32;
    let result =
        unsafe { CM_Get_DevNode_PropertyW(dev, key, &mut ty, Some(buf.as_mut_ptr()), &mut n, 0) };
    (result == CR_SUCCESS && ty == expected && n as usize <= buf.len()).then_some(n as usize)
}
fn connected(id: &str) -> bool {
    let key = DEVPROPCOMPKEY {
        Key: DEVPKEY_DeviceContainer_IsConnected,
        Store: DEVPROP_STORE_SYSTEM,
        LocaleName: PCWSTR::null(),
    };
    let mut count = 0;
    let mut ptr = std::ptr::null_mut();
    unsafe {
        if DevGetObjectProperties(
            DevObjectTypeDeviceContainer,
            &HSTRING::from(id),
            0,
            &[key],
            &mut count,
            &mut ptr,
        )
        .is_err()
            || ptr.is_null()
        {
            return false;
        }
        let props = std::slice::from_raw_parts(ptr, count as usize);
        let online = props.iter().any(|p| {
            p.Type == DEVPROP_TYPE_BOOLEAN
                && p.BufferSize == 1
                && !p.Buffer.is_null()
                && *p.Buffer.cast::<u8>() != 0
        });
        DevFreeObjectProperties(props);
        online
    }
}
fn read_battery(dev: u32) -> Option<Battery> {
    let mut bytes = [0; 16];
    let n = property(dev, &BATTERY, DEVPROP_TYPE_BYTE, &mut bytes)?;
    let level = battery_percent(&bytes[..n])?;
    if property(
        dev,
        &DEVPKEY_Device_ContainerId,
        DEVPROP_TYPE_GUID,
        &mut bytes,
    )? != 16
    {
        return None;
    }
    let guid = unsafe { std::ptr::read_unaligned(bytes.as_ptr().cast::<GUID>()) };
    let id = format!("{{{guid:?}}}");
    if !connected(&id) {
        return None;
    }
    for key in [DEVPKEY_Device_FriendlyName, DEVPKEY_Device_DeviceDesc] {
        let mut buf = [0; 512];
        if let Some(n) = property(dev, &key, DEVPROP_TYPE_STRING, &mut buf) {
            let words: Vec<_> = buf[..n]
                .as_chunks::<2>()
                .0
                .iter()
                .copied()
                .map(u16::from_le_bytes)
                .collect();
            let name = clean(&text(&words), 32);
            if !name.is_empty() {
                return Some(Battery { id, name, level });
            }
        }
    }
    None
}
fn batteries() -> Vec<Battery> {
    let mut items = Vec::new();
    unsafe {
        let Ok(set) =
            SetupDiGetClassDevsW(None, None, None, DIGCF_PRESENT | DIGCF_ALLCLASSES).map(Devices)
        else {
            return items;
        };
        for index in 0.. {
            let mut info = node();
            if SetupDiEnumDeviceInfo(set.0, index, &mut info).is_err() {
                break;
            }
            if let Some(item) = read_battery(info.DevInst) {
                if !items.iter().any(|v: &Battery| v.id == item.id) {
                    items.push(item)
                }
            }
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_eject_requires_one_complete_partition() {
        use std::mem::offset_of;
        let stride = size_of::<PARTITION_INFORMATION_EX>();
        let first = offset_of!(DRIVE_LAYOUT_INFORMATION_EX, PartitionEntry);
        let count = offset_of!(DRIVE_LAYOUT_INFORMATION_EX, PartitionCount);
        let len = first + offset_of!(PARTITION_INFORMATION_EX, PartitionLength);
        let mut bytes = vec![0; first + 4 * stride];
        bytes[count] = 4;
        assert!(!single_partition(&bytes));
        bytes[len + 2] = 1;
        assert!(single_partition(&bytes));
        assert!(!single_partition(&bytes[..bytes.len() - 1]));
        bytes[len + 2 + stride] = 1;
        assert!(!single_partition(&bytes));
    }
    #[test]
    fn caps_key_repeats_cannot_emit_duplicates() {
        let mut previous = false;
        let observed: Vec<_> = [false, true, true, true, false, false]
            .into_iter()
            .filter_map(|on| transition(&mut previous, on))
            .collect();
        assert_eq!(
            observed,
            [
                AppEvent::CapsLockChanged(true),
                AppEvent::CapsLockChanged(false)
            ]
        );
    }
    #[test]
    fn no_dismount_on_failed_lock_and_no_forced_eject() {
        let codes = [
            FSCTL_LOCK_VOLUME,
            FSCTL_DISMOUNT_VOLUME,
            IOCTL_STORAGE_MEDIA_REMOVAL,
            IOCTL_STORAGE_EJECT_MEDIA,
        ];
        for fail in 0..=4 {
            let mut calls = Vec::new();
            let result = sequence(|code| {
                calls.push(code);
                calls.len() != fail + 1
            });
            assert_eq!(calls, codes[..(fail + 1).min(4)]);
            assert!(matches!(
                (fail, result),
                (0 | 1, Outcome::Busy) | (2 | 3, Outcome::Request) | (4, Outcome::Ejected)
            ))
        }
    }
}
