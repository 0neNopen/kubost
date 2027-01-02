//! A Quick Tunnel exists only for a user-selected Internet session.
use super::{event, raw};
use std::{
    ffi::OsStr,
    fs::File,
    io::{self, Read},
    os::windows::{
        ffi::OsStrExt,
        io::{FromRawHandle, OwnedHandle},
    },
    path::{Component, Path, PathBuf, Prefix},
    process::Command,
    sync::{Arc, OnceLock},
    thread::{self, JoinHandle},
};
use windows::{
    core::{PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        System::{JobObjects::*, Threading::*},
    },
};

pub(super) const MISSING: &str = "cloudflared not found";
pub(super) const FAILED: &str = "Tunnel unavailable";
pub(super) const TIMEOUT: &str = "Tunnel timed out";

fn local_dir(path: &Path) -> bool {
    path.is_absolute()
        && matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)))
        && !path.components().any(|p| matches!(p, Component::ParentDir))
}
fn find() -> Option<PathBuf> {
    let env = |name| std::env::var_os(name).map(PathBuf::from);
    let standard = [
        env("ProgramFiles").map(|p| p.join("cloudflared")),
        env("ProgramFiles(x86)").map(|p| p.join("cloudflared")),
        env("LOCALAPPDATA").map(|p| p.join(r"Microsoft\WinGet\Links")),
    ];
    let path = std::env::var_os("PATH").unwrap_or_default();
    let cwd = std::env::current_dir().ok();
    standard
        .into_iter()
        .flatten()
        .chain(std::env::split_paths(&path))
        .filter(|p| local_dir(p) && Some(p) != cwd.as_ref())
        .map(|p| p.join("cloudflared.exe"))
        .find(|p| p.is_file())
}
fn origin(word: &str) -> Option<&str> {
    let slug = word
        .strip_prefix("https://")?
        .strip_suffix(".trycloudflare.com")?;
    (!slug.is_empty()
        && slug.len() <= 63
        && !slug.starts_with('-')
        && !slug.ends_with('-')
        && slug
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'))
    .then_some(word)
}
fn drain(mut pipe: impl Read, found: impl FnOnce(String)) {
    // A delimiter must terminate the entire word. Never keep raw logs.
    let mut block = [0u8; 2048];
    let mut word = Vec::with_capacity(128);
    let mut callback = Some(found);
    while let Ok(n) = pipe.read(&mut block) {
        if n == 0 {
            break;
        }
        if callback.is_none() {
            continue;
        }
        for &b in &block[..n] {
            if b.is_ascii_whitespace() {
                if let Some(url) = std::str::from_utf8(&word).ok().and_then(origin) {
                    callback.take().unwrap()(url.to_owned());
                    break;
                }
                word.clear()
            } else if word.len() < 128 {
                word.push(b)
            }
        }
    }
    if let (Some(cb), Some(url)) = (callback, std::str::from_utf8(&word).ok().and_then(origin)) {
        cb(url.to_owned())
    }
}
fn command(exe: &Path, port: u16) -> Command {
    let mut cmd = Command::new(exe);
    cmd.args([
        "tunnel",
        "--url",
        &format!("http://127.0.0.1:{port}"),
        "--no-autoupdate",
    ]);
    cmd
}

struct Attributes(LPPROC_THREAD_ATTRIBUTE_LIST);
impl Drop for Attributes {
    fn drop(&mut self) {
        unsafe { DeleteProcThreadAttributeList(self.0) }
    }
}
fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain([0]).collect()
}

// Stable Command::spawn cannot attach a job atomically. Pass its exact program
// and fixed arguments to CreateProcessW with a job list. No execution window
// exists between process creation and assignment, even on parent failure.
fn spawn_in_job(
    cmd: &Command,
    job: &OwnedHandle,
    pipe: &io::PipeWriter,
) -> windows::core::Result<OwnedHandle> {
    let program = wide(cmd.get_program());
    let mut args = vec![34];
    args.extend(cmd.get_program().encode_wide());
    args.push(34);
    for a in cmd.get_args() {
        args.push(32);
        args.extend(a.encode_wide())
    }
    args.push(0);
    let nul = File::options()
        .read(true)
        .write(true)
        .open("NUL")
        .map_err(|_| E_FAIL)?;
    let handles = [raw(pipe), raw(&nul)];
    let jobs = [raw(job)];
    unsafe {
        for h in handles {
            SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT)?
        }
        let mut size = 0;
        let _ = InitializeProcThreadAttributeList(None, 2, None, &mut size);
        let mut storage = vec![0usize; size.div_ceil(size_of::<usize>())];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(storage.as_mut_ptr().cast());
        InitializeProcThreadAttributeList(Some(list), 2, None, &mut size)?;
        let attrs = Attributes(list);
        for (attr, values) in [
            (PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs[..]),
            (PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &handles[..]),
        ] {
            UpdateProcThreadAttribute(
                attrs.0,
                0,
                attr as usize,
                Some(values.as_ptr().cast()),
                size_of_val(values),
                None,
                None,
            )?;
        }
        let startup = STARTUPINFOEXW {
            lpAttributeList: attrs.0,
            StartupInfo: STARTUPINFOW {
                cb: size_of::<STARTUPINFOEXW>() as u32,
                dwFlags: STARTF_USESTDHANDLES,
                hStdInput: handles[1],
                hStdOutput: handles[1],
                hStdError: handles[0],
                ..Default::default()
            },
        };
        let mut info = PROCESS_INFORMATION::default();
        CreateProcessW(
            PCWSTR(program.as_ptr()),
            Some(PWSTR(args.as_mut_ptr())),
            None,
            None,
            true,
            CREATE_NO_WINDOW | EXTENDED_STARTUPINFO_PRESENT,
            None,
            PCWSTR::null(),
            &startup.StartupInfo,
            &mut info,
        )?;
        let _ = CloseHandle(info.hThread);
        Ok(OwnedHandle::from_raw_handle(info.hProcess.0))
    }
}
pub(super) struct Tunnel {
    job: Option<OwnedHandle>,
    pub process: OwnedHandle,
    pub ready: Arc<OwnedHandle>,
    pub address: Arc<OnceLock<String>>,
    reader: Option<JoinHandle<()>>,
}
impl Tunnel {
    pub fn start(port: u16) -> Result<Self, &'static str> {
        if cfg!(test) {
            return Err(FAILED);
        }
        let exe = find().ok_or(MISSING)?;
        let cmd = command(&exe, port);
        let job = unsafe {
            let h = CreateJobObjectW(None, PCWSTR::null()).map_err(|_| FAILED)?;
            let owner = OwnedHandle::from_raw_handle(h.0);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                h,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of_val(&limits) as u32,
            )
            .map_err(|_| FAILED)?;
            owner
        };
        let ready = Arc::new(event().map_err(|_| FAILED)?);
        let address = Arc::new(OnceLock::new());
        let (read, write) = io::pipe().map_err(|_| FAILED)?;
        let process = spawn_in_job(&cmd, &job, &write).map_err(|_| FAILED)?;
        drop(write);
        let (signal, output) = (ready.clone(), address.clone());
        let reader = thread::Builder::new()
            .name("tunnel-status".into())
            .spawn(move || {
                drain(read, |url| {
                    let _ = output.set(url);
                    unsafe {
                        let _ = SetEvent(raw(&*signal));
                    }
                })
            })
            .map_err(|_| FAILED)?;
        Ok(Self {
            job: Some(job),
            process,
            ready,
            address,
            reader: Some(reader),
        })
    }
}
impl Drop for Tunnel {
    fn drop(&mut self) {
        self.job.take();
        if let Some(t) = self.reader.take() {
            let _ = t.join();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_arguments_and_only_absolute_local_search_paths() {
        let cmd = command(Path::new("cloudflared.exe"), 4123);
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            [
                "tunnel",
                "--url",
                "http://127.0.0.1:4123",
                "--no-autoupdate"
            ]
        );
        for path in ["", ".", "bin", r"\\host\share", r"Q:\tmp\..\bin"] {
            assert!(!local_dir(Path::new(path)))
        }
        assert!(local_dir(Path::new(r"Q:\tools")));
    }
    #[test]
    fn strict_origin_and_bounded_chunk_parser() {
        let ok = "https://blue-42.trycloudflare.com";
        assert_eq!(origin(ok), Some(ok));
        for bad in [
            "http://foo.trycloudflare.com",
            "https://.trycloudflare.com",
            "https://-x.trycloudflare.com",
            "https://x-.trycloudflare.com",
            "https://a.b.trycloudflare.com",
            "https://evil@x.trycloudflare.com",
            "https://UP.trycloudflare.com",
            "https://test.invalid",
            "https://a.trycloudflare.com/path",
            "https://a.trycloudflare.com:443",
            "https://a.trycloudflare.com.evil",
        ] {
            assert_eq!(origin(bad), None);
        }
        assert!(origin(&format!("https://{}.trycloudflare.com", "a".repeat(64))).is_none());
        let input = format!(
            "{} | {ok} |\n https://new.trycloudflare.com ",
            "x".repeat(4090)
        );
        let mut seen = None;
        drain(input.as_bytes(), |s| seen = Some(s));
        assert_eq!(seen.as_deref(), Some(ok));
    }
}
