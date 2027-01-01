//! A same-logon, HWND-only bridge and a cancellable directory subscription.
use super::{location::epoch, media::send_event, window::WM_APP_WAKE};
use crate::core::{
    agents::{file_name, Message, LIMIT},
    events::AppEvent,
};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs,
    io::Read,
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender, SyncSender},
    thread,
};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::*,
        Security::Cryptography::*,
        Storage::FileSystem::*,
        System::{DataExchange::COPYDATASTRUCT, Threading::*, IO::*},
        UI::WindowsAndMessaging::*,
    },
};
const TAG: usize = 0x4b425331;
thread_local! {
    static INBOX: RefCell<Option<(HWND, SyncSender<Message>)>> = const { RefCell::new(None) };
}
pub fn bind(hwnd: HWND) -> Receiver<Message> {
    let (tx, rx) = mpsc::sync_channel(32);
    INBOX.set(Some((hwnd, tx)));
    rx
}
pub fn forward(message: &Message) -> bool {
    let Ok(hwnd) = (unsafe { FindWindowW(w!("Kubost.Ribbon"), w!("Kubost")) }) else {
        return false;
    };
    send_to(hwnd, message)
}
/// Explicit target lets the isolated probe exercise the real transport on its own HWND.
pub fn send_to(hwnd: HWND, message: &Message) -> bool {
    let Ok(mut bytes) = serde_json::to_vec(message) else {
        return false;
    };
    if bytes.len() > LIMIT {
        return false;
    }
    let block = CRYPTPROTECTMEMORY_BLOCK_SIZE as usize;
    bytes.resize(bytes.len().next_multiple_of(block), b' ');
    unsafe {
        if CryptProtectMemory(
            bytes.as_mut_ptr().cast(),
            bytes.len() as u32,
            CRYPTPROTECTMEMORY_SAME_LOGON,
        )
        .is_err()
        {
            return false;
        }
        let data = COPYDATASTRUCT {
            dwData: TAG,
            cbData: bytes.len() as u32,
            lpData: bytes.as_mut_ptr().cast(),
        };
        let mut ack = 0;
        SendMessageTimeoutW(
            hwnd,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&data as *const _ as isize),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            750,
            Some(&mut ack),
        )
        .0 != 0
            && ack == 1
    }
}
// Windows owns both pointers for the duration of this synchronous window message.
pub(super) unsafe fn receive(hwnd: HWND, lp: LPARAM) -> bool {
    let Some(data) = (lp.0 as *const COPYDATASTRUCT).as_ref() else {
        return false;
    };
    let n = data.cbData as usize;
    if data.dwData != TAG
        || !(1..=LIMIT).contains(&n)
        || !data.cbData.is_multiple_of(CRYPTPROTECTMEMORY_BLOCK_SIZE)
        || data.lpData.is_null()
    {
        return false;
    }
    let mut bytes = [0u8; LIMIT];
    std::ptr::copy_nonoverlapping(data.lpData.cast(), bytes.as_mut_ptr(), n);
    if CryptUnprotectMemory(
        bytes.as_mut_ptr().cast(),
        data.cbData,
        CRYPTPROTECTMEMORY_SAME_LOGON,
    )
    .is_err()
    {
        return false;
    }
    let Some(msg) = Message::decode(&bytes[..n]) else {
        return false;
    };
    let ok = INBOX.with_borrow(|slot| {
        slot.as_ref()
            .is_some_and(|(target, tx)| *target == hwnd && tx.try_send(msg).is_ok())
    });
    if ok {
        let _ = PostMessageW(Some(hwnd), WM_APP_WAKE, WPARAM(0), LPARAM(0));
    }
    ok
}

fn regular(meta: &fs::Metadata) -> bool {
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0
}
fn read_drop(path: &Path, epoch: u64) -> Option<Message> {
    let name = path.file_name()?.to_str()?;
    file_name(name)?;
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !regular(&meta) || !meta.is_file() || meta.len() > LIMIT as u64 {
        return None;
    }
    let modified = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    let mut data = Vec::new();
    file.take((LIMIT + 1) as u64).read_to_end(&mut data).ok()?;
    Message::drop_file(name, &data, modified, epoch)
}
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Message> {
    let mut out = BTreeMap::new();
    if !fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && regular(&m)) {
        return out;
    }
    let Ok(list) = fs::read_dir(dir) else {
        return out;
    };
    let now = epoch();
    for entry in list.flatten().take(128) {
        let path = entry.path();
        if let Some(msg) = read_drop(&path, now) {
            out.insert(path, msg);
        }
    }
    out
}
struct Owned(HANDLE);
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
pub struct Watcher {
    stop: Owned,
    thread: Option<thread::JoinHandle<()>>,
}
impl Watcher {
    pub fn start(dir: PathBuf, tx: Sender<AppEvent>, hwnd: HWND) -> Option<Self> {
        let stop = Owned(unsafe { CreateEventW(None, true, false, None).ok()? });
        let signal = (stop.0).0 as usize;
        let window = hwnd.0 as usize;
        let thread = thread::Builder::new()
            .name("status drops".into())
            .spawn(move || {
                let _ = watch(&dir, HANDLE(signal as _), |msg| {
                    send_event(&tx, HWND(window as _), AppEvent::Live(msg))
                });
            })
            .ok()?;
        Some(Self {
            stop,
            thread: Some(thread),
        })
    }
}
impl Drop for Watcher {
    fn drop(&mut self) {
        unsafe {
            let _ = SetEvent(self.stop.0);
        }
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
    }
}
fn watch(dir: &Path, stop: HANDLE, emit: impl Fn(Message) -> bool) -> Option<()> {
    fs::create_dir_all(dir).ok()?;
    if !regular(&fs::symlink_metadata(dir).ok()?) {
        return None;
    }
    let path: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut previous = BTreeMap::new();
    unsafe {
        let directory = Owned(
            CreateFileW(
                PCWSTR(path.as_ptr()),
                FILE_LIST_DIRECTORY.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED | FILE_FLAG_OPEN_REPARSE_POINT,
                None,
            )
            .ok()?,
        );
        let ready = Owned(CreateEventW(None, true, false, None).ok()?);
        let mut buffer = [0u32; 2048];
        loop {
            // Arm first, then read. A write during a scan signals another scan.
            let mut op = OVERLAPPED {
                hEvent: ready.0,
                ..Default::default()
            };
            ResetEvent(ready.0).ok()?;
            ReadDirectoryChangesW(
                directory.0,
                buffer.as_mut_ptr().cast(),
                size_of_val(&buffer) as u32,
                false,
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_LAST_WRITE
                    | FILE_NOTIFY_CHANGE_SIZE,
                None,
                Some(&mut op),
                None,
            )
            .ok()?;
            let current = snapshot(dir);
            let mut running = true;
            for (path, msg) in &current {
                if previous.get(path) != Some(msg) && !emit(msg.clone()) {
                    running = false;
                    break;
                }
            }
            previous = current;
            let cancelled = !running
                || WaitForMultipleObjects(&[stop, ready.0], false, INFINITE).0
                    != WAIT_OBJECT_0.0 + 1;
            if cancelled {
                let _ = CancelIoEx(directory.0, Some(&op));
            }
            // The OVERLAPPED and its buffer must outlive cancellation too.
            let mut count = 0;
            let result = GetOverlappedResult(directory.0, &op, &mut count, true);
            if cancelled || result.is_err() {
                break;
            }
        }
    }
    Some(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn watch_initial_snapshot_atomic_replacement_and_cancellation() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let path = dir.join("Codex.json");
        fs::write(&path, br#"{"name":"Codex","state":"working"}"#).unwrap();
        fs::write(dir.join("oversize.json"), [b'x'; LIMIT + 1]).unwrap();
        let (tx, rx) = mpsc::channel();
        let stop = Owned(unsafe { CreateEventW(None, true, false, None).unwrap() });
        let signal = (stop.0).0 as usize;
        thread::scope(|scope| {
            let worker =
                scope.spawn(move || watch(dir, HANDLE(signal as _), |m| tx.send(m).is_ok()));
            let read = || rx.recv_timeout(std::time::Duration::from_secs(5));
            let first = read();
            let tmp = dir.join("temp");
            fs::write(&tmp, br#"{"name":"Codex","state":"done"}"#).unwrap();
            fs::rename(tmp, path).unwrap();
            let second = read();
            unsafe { SetEvent(stop.0).unwrap() }
            assert!(worker.join().unwrap().is_some());
            assert!(
                matches!(first,Ok(Message::Agent(a)) if a.state==crate::core::agents::Stage::Working)
            );
            assert!(
                matches!(second,Ok(Message::Agent(a)) if a.state==crate::core::agents::Stage::Done)
            );
        });
    }
}
