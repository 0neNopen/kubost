//! A short-lived capability URL. Production binds only on an explicit Shelf action.
mod mobile;
mod tunnel;
use crate::core::events::AppEvent;
use crate::core::state::ShareMode;
use std::os::windows::io::{AsRawHandle, AsRawSocket, FromRawHandle, OwnedHandle};
use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Seek, Write},
    net::{Ipv4Addr, Shutdown, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::Arc,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::HWND,
    Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG},
};
use windows::Win32::{
    Foundation::{HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
    Networking::WinSock::{
        WSAEnumNetworkEvents, WSAEventSelect, FD_ACCEPT, SOCKET, WSAEVENT, WSANETWORKEVENTS,
    },
    System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, WaitForSingleObject},
};
const TTL: Duration = Duration::from_secs(300);
const MAX: u64 = 100 * 1024 * 1024;
const HEADER: usize = 16384;
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid request")
}
fn token() -> io::Result<String> {
    let mut bytes = [0; 16];
    unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }
        .ok()
        .map_err(io::Error::other)?;
    Ok(bytes.iter().map(|v| format!("{v:02x}")).collect())
}
fn route<'a>(path: &'a str, secret: &str) -> Option<&'a str> {
    let tail = path.strip_prefix("/t/")?;
    let (key, op) = tail.split_once('/').unwrap_or((tail, ""));
    if key.len() != 32 || secret.len() != 32 {
        return None;
    }
    let mut diff = 0u8;
    for (a, b) in key.bytes().zip(secret.bytes()) {
        diff |= std::hint::black_box(a ^ b);
    }
    (std::hint::black_box(diff) == 0).then_some(op)
}
fn clean(name: &str) -> String {
    let name: String = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
                && !"<>:\"|?*".contains(*c)
        })
        .take(120)
        .collect();
    let name = name.trim_matches(['.', ' ']);
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    if name.is_empty() {
        "Upload".into()
    } else if matches!(
        stem.as_str(),
        "CON" | "NUL" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|p| {
        stem.strip_prefix(p).is_some_and(|n| {
            matches!(
                n,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    }) {
        format!("_{name}")
    } else {
        name.into()
    }
}
struct Download {
    name: String,
    format: mobile::Format,
    file: File,
}
impl Download {
    fn open(path: PathBuf) -> Option<Self> {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use windows::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
        };
        let file = File::options()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(&path)
            .ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            return None;
        }
        let original = path.file_name()?.to_string_lossy();
        let format = mobile::Format::of(&original);
        let name = clean(&original);
        Some(Self { name, format, file })
    }
}

fn headers(reader: &mut impl BufRead) -> io::Result<String> {
    let mut bytes = vec![];
    while bytes.len() < HEADER {
        let remaining = HEADER - bytes.len();
        if reader
            .take(remaining as u64)
            .read_until(b'\n', &mut bytes)?
            == 0
        {
            break;
        }
        if bytes.ends_with(b"\r\n\r\n") {
            return String::from_utf8(bytes).map_err(|_| invalid());
        }
    }
    Err(invalid())
}
fn field<'a>(head: &'a str, key: &str) -> Option<&'a str> {
    let mut values = head
        .lines()
        .filter_map(|l| l.split_once(':'))
        .filter(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.trim());
    let v = values.next()?;
    values.next().is_none().then_some(v)
}
// Retain at most one delimiter of look-behind. A delimiter inside binary
// data is ordinary data unless followed by CRLF or the closing "--".
fn part(
    reader: &mut impl BufRead,
    delimiter: &[u8],
    output: &mut impl Write,
    limit: u64,
) -> io::Result<bool> {
    let mut pending = Vec::with_capacity(delimiter.len() + 2);
    let mut written = 0;
    loop {
        let buf = reader.fill_buf()?;
        if buf.is_empty() {
            return Err(invalid());
        }
        if pending.is_empty() && buf[0] != b'\r' {
            let n = buf.iter().position(|b| *b == b'\r').unwrap_or(buf.len());
            written += n as u64;
            if written > limit {
                return Err(too_large());
            }
            output.write_all(&buf[..n])?;
            reader.consume(n);
            continue;
        }
        pending.push(buf[0]);
        reader.consume(1);
        if pending.len() == delimiter.len() + 2 {
            match &pending[delimiter.len()..] {
                b"--" => return Ok(true),
                b"\r\n" => return Ok(false),
                _ => {}
            }
        } else if pending.starts_with(delimiter) || delimiter.starts_with(&pending) {
            continue;
        }
        while !delimiter.starts_with(&pending) {
            written += 1;
            if written > limit {
                return Err(too_large());
            }
            output.write_all(&pending[..1])?;
            pending.remove(0);
        }
    }
}
fn too_large() -> io::Error {
    io::Error::new(io::ErrorKind::FileTooLarge, "File exceeds limit")
}

struct Pending(PathBuf);
impl Drop for Pending {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn store(
    reader: &mut impl BufRead,
    delimiter: &[u8],
    dir: &Path,
    name: &str,
) -> io::Result<(PathBuf, bool)> {
    fs::create_dir_all(dir)?;
    if !dir.symlink_metadata()?.is_dir() {
        return Err(invalid());
    }
    let path = dir.join(format!(".{}.part", token()?));
    let tmp = File::create_new(&path)?;
    let temp = Pending(path);
    let mut out = io::BufWriter::new(tmp);
    let done = part(reader, delimiter, &mut out, MAX)?;
    out.flush()?;
    drop(out);
    let safe = clean(name);
    let (stem, ext) = safe
        .rfind('.')
        .map_or((safe.as_str(), ""), |i| safe.split_at(i));
    for i in 0..10000 {
        let dest = dir.join(if i == 0 {
            safe.clone()
        } else {
            format!("{stem} ({i}){ext}")
        });
        match fs::hard_link(&temp.0, &dest) {
            Ok(()) => return Ok((dest, done)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(invalid())
}
fn receive(
    reader: &mut impl BufRead,
    head: &str,
    dir: &Path,
    notify: &mut impl FnMut(Option<PathBuf>),
) -> io::Result<()> {
    let mut kind = field(head, "content-type").ok_or_else(invalid)?.split(';');
    if kind.next() != Some("multipart/form-data") {
        return Err(invalid());
    }
    let marker = kind
        .find_map(|p| p.trim().strip_prefix("boundary="))
        .ok_or_else(invalid)?
        .trim_matches('"');
    if marker.is_empty() || marker.len() > 70 || !marker.bytes().all(|c| c.is_ascii_graphic()) {
        return Err(invalid());
    }
    let len = field(head, "content-length")
        .and_then(|s| s.parse::<u64>().ok())
        .ok_or_else(invalid)?;
    if len > 64 * (MAX + HEADER as u64) {
        return Err(too_large());
    }
    let mut body = reader.take(len);
    let delimiter = format!("\r\n--{marker}");
    for i in 0..64 {
        let header = headers(&mut body)?;
        if i == 0 && !header.starts_with(&format!("--{marker}\r\n")) {
            return Err(invalid());
        }
        let name = field(&header, "content-disposition")
            .and_then(|v| v.split_once("filename=\""))
            .and_then(|(_, v)| v.split_once('"'))
            .map(|(v, _)| v)
            .filter(|s| !s.is_empty())
            .ok_or_else(invalid)?;
        let (path, done) = store(&mut body, delimiter.as_bytes(), dir, name)?;
        notify(Some(path));
        if done {
            return Ok(());
        }
    }
    Err(too_large())
}
fn reply(w: &mut impl Write, code: &str, body: &str) -> io::Result<()> {
    write!(w,"HTTP/1.1 {code}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\r\n{body}",mobile::CSP,body.len())
}

// A half-open span avoids overflow when a client asks for u64::MAX.
fn span(value: &str, size: u64) -> Option<std::ops::Range<u64>> {
    let (a, b) = value.strip_prefix("bytes=")?.split_once('-')?;
    let number = |s: &str| {
        if s.bytes().all(|c| c.is_ascii_digit()) {
            s.parse::<u64>().ok()
        } else {
            None
        }
    };
    let (start, end) = if a.is_empty() {
        (size.saturating_sub(number(b)?), size)
    } else {
        (
            number(a)?,
            if b.is_empty() {
                size
            } else {
                number(b)?.saturating_add(1).min(size)
            },
        )
    };
    (start < end).then_some(start..end)
}

impl Download {
    fn serve(
        &self,
        w: &mut impl Write,
        head: &str,
        preview: bool,
        headers_only: bool,
    ) -> io::Result<bool> {
        use std::os::windows::io::{AsRawHandle, FromRawHandle};
        use windows::Win32::{
            Foundation::{GENERIC_READ, HANDLE},
            Storage::FileSystem::*,
        };
        let format = self.format;
        if preview && format.kind == "none" {
            reply(w, "415 Unsupported Media Type", "Download only")?;
            return Ok(false);
        }
        // Reopen the original handle, not its possibly replaced path. Each
        // concurrent media seek gets an independent file position.
        let mut src = unsafe {
            let handle = ReOpenFile(
                HANDLE(self.file.as_raw_handle()),
                GENERIC_READ.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                FILE_FLAGS_AND_ATTRIBUTES(0),
            )
            .map_err(io::Error::other)?;
            File::from_raw_handle(handle.0)
        };
        let mut size = src.metadata()?.len();
        if preview && format.kind == "text" {
            size = size.min(mobile::TEXT_LIMIT)
        }
        let mut ranges = head
            .lines()
            .filter_map(|l| l.split_once(':'))
            .filter(|(k, _)| k.eq_ignore_ascii_case("range"));
        let (range, status) = if let Some((_, value)) = ranges.next() {
            let Some(r) = span(value.trim(), size).filter(|_| ranges.next().is_none()) else {
                write!(w,"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{size}\r\nContent-Length: 0\r\nAccept-Ranges: bytes\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\r\n")?;
                return Ok(false);
            };
            let status = format!(
                "206 Partial Content\r\nContent-Range: bytes {}-{}/{size}",
                r.start,
                r.end - 1
            );
            (r, status)
        } else {
            (0..size, "200 OK".to_owned())
        };
        let len = range.end - range.start;
        let mime = if preview {
            format.mime
        } else {
            "application/octet-stream"
        };
        let disposition = if preview { "inline" } else { "attachment" };
        let csp = if preview && format.kind == "pdf" {
            "sandbox"
        } else {
            "default-src 'none'; sandbox"
        };
        write!(w,"HTTP/1.1 {status}\r\nConnection: close\r\nAccept-Ranges: bytes\r\nContent-Length: {len}\r\nContent-Type: {mime}\r\nContent-Disposition: {disposition}; filename*=UTF-8''{}\r\nContent-Security-Policy: {csp}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\n\r\n",super::http::encode(&self.name))?;
        if headers_only {
            return Ok(false);
        }
        src.seek(io::SeekFrom::Start(range.start))?;
        Ok(io::copy(&mut src.take(len), w)? == len && !preview && range == (0..size))
    }
}
fn read_note(head: &str, reader: &mut impl Read) -> io::Result<String> {
    let mime = field(head, "content-type").ok_or_else(invalid)?;
    if !mime
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .eq_ignore_ascii_case("text/plain")
    {
        return Err(invalid());
    }
    let len = field(head, "content-length")
        .and_then(|s| s.parse::<usize>().ok())
        .ok_or_else(invalid)?;
    if len > 16384 {
        return Err(too_large());
    }
    let mut bytes = vec![0; len];
    reader.read_exact(&mut bytes)?;
    let mut text = String::from_utf8(bytes).map_err(|_| invalid())?;
    text.retain(|c| {
        matches!(c, '\n' | '\t' | '\r')
            || (!c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
    });
    if text.trim().is_empty() {
        return Err(invalid());
    }
    Ok(text)
}
struct Session {
    key: String,
    dir: PathBuf,
    files: Vec<Download>,
    end: Instant,
}
struct Timed<'a>(&'a TcpStream, Instant);
impl Read for Timed<'_> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if Instant::now() >= self.1 {
            return Err(invalid());
        }
        self.0.read(b)
    }
}
impl Write for Timed<'_> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if Instant::now() >= self.1 {
            return Err(invalid());
        }
        self.0.write(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
impl Session {
    fn handle(&self, s: &TcpStream, mut notify: impl FnMut(AppEvent) -> bool) -> io::Result<()> {
        let timeout = Some(
            self.end
                .saturating_duration_since(Instant::now())
                .min(Duration::from_secs(4)),
        );
        s.set_read_timeout(timeout)?;
        s.set_write_timeout(timeout)?;
        let mut reader = BufReader::new(Timed(s, self.end));
        let mut w = Timed(s, self.end);
        let head = headers(&mut reader)?;
        let mut line = head.lines().next().ok_or_else(invalid)?.split_whitespace();
        let method = line.next();
        let op = line.next().and_then(|p| route(p, &self.key));
        if head.lines().any(|l| {
            l.split_once(':')
                .is_some_and(|(k, _)| k.eq_ignore_ascii_case("transfer-encoding"))
        }) {
            return reply(&mut w, "400 Bad Request", "Use Content-Length");
        }
        let completed = |path| AppEvent::Transfer {
            end: self.end,
            path,
        };
        match (method, op) {
            (Some("GET"), Some("")) => {
                return reply(&mut w, "200 OK", &mobile::page(&self.key, &self.files))
            }
            (Some("GET" | "HEAD"), Some(p)) => {
                if let Some((prefix, n)) = p.split_once('/') {
                    if let Some(file) = n
                        .parse::<usize>()
                        .ok()
                        .filter(|_| {
                            matches!(prefix, "p" | "d") && n.bytes().all(|b| b.is_ascii_digit())
                        })
                        .and_then(|n| self.files.get(n))
                    {
                        if file.serve(&mut w, &head, prefix == "p", method == Some("HEAD"))? {
                            notify(completed(None));
                        }
                        return Ok(());
                    }
                }
            }
            (Some("POST"), Some("upload" | "text")) => {
                let result = if op == Some("text") {
                    read_note(&head, &mut reader).and_then(|s| {
                        if notify(AppEvent::TextReceived(s)) {
                            Ok(())
                        } else {
                            Err(io::ErrorKind::WouldBlock.into())
                        }
                    })
                } else {
                    receive(&mut reader, &head, &self.dir, &mut |p| {
                        notify(completed(p));
                    })
                };
                return match result {
                    Ok(()) => reply(&mut w, "200 OK", "Received"),
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        reply(&mut w, "503 Service Unavailable", "Try again")
                    }
                    Err(e) if e.kind() == io::ErrorKind::FileTooLarge => {
                        reply(&mut w, "413 Content Too Large", "Transfer limit exceeded")
                    }
                    Err(_) => reply(&mut w, "400 Bad Request", "Transfer incomplete"),
                };
            }
            _ => {}
        }
        reply(&mut w, "404 Not Found", "Not found")
    }
}
fn raw(h: &impl AsRawHandle) -> HANDLE {
    HANDLE(h.as_raw_handle())
}
fn event() -> io::Result<OwnedHandle> {
    let h = unsafe { CreateEventW(None, true, false, None) }.map_err(io::Error::other)?;
    Ok(unsafe { OwnedHandle::from_raw_handle(h.0) })
}
fn bind(mode: ShareMode) -> io::Result<TcpListener> {
    let ip = match mode {
        ShareMode::Internet => Ipv4Addr::LOCALHOST,
        ShareMode::Wifi => local_ipv4()?,
    };
    TcpListener::bind((ip, 0))
}
struct Output {
    tx: std::sync::mpsc::SyncSender<AppEvent>,
    hwnd: usize,
}
impl Output {
    fn send(&self, msg: AppEvent) -> bool {
        if self.tx.try_send(msg).is_err() {
            return false;
        }
        super::media::post_wake(HWND(self.hwnd as _));
        true
    }
}
struct Request {
    socket: std::sync::Weak<TcpStream>,
    task: JoinHandle<()>,
}
struct Server {
    listener: TcpListener,
    session: Arc<Session>,
    output: Arc<Output>,
    stop: Arc<OwnedHandle>,
    pending: Vec<Request>,
}
impl Server {
    fn announce(&self, url: Result<String, &'static str>) {
        self.output.send(AppEvent::ShareReady {
            end: self.session.end,
            url,
            files: self.session.files.len(),
        });
    }
    fn accept(&mut self) -> io::Result<()> {
        let (socket, _) = match self.listener.accept() {
            Ok(pair) => pair,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(()),
            Err(e) => return Err(e),
        };
        // Accepted sockets inherit the listening socket's event selection.
        if unsafe { WSAEventSelect(SOCKET(socket.as_raw_socket() as usize), None, 0) } != 0 {
            return Ok(());
        }
        socket.set_nonblocking(false)?;
        self.pending.retain(|p| !p.task.is_finished());
        if self.pending.len() >= 12 {
            return Ok(());
        }
        let socket = Arc::new(socket);
        let cancel = Arc::downgrade(&socket);
        let (session, out) = (self.session.clone(), self.output.clone());
        let task = thread::Builder::new()
            .name("shelf-request".into())
            .spawn(move || {
                let _ = session.handle(&socket, |event| out.send(event));
                let _ = socket.shutdown(Shutdown::Both);
            })?;
        self.pending.push(Request {
            socket: cancel,
            task,
        });
        Ok(())
    }
    fn run(&mut self, mode: ShareMode) -> Result<(), &'static str> {
        let addr = self.listener.local_addr().map_err(|_| tunnel::FAILED)?;
        let accepts = event().map_err(|_| tunnel::FAILED)?;
        let net = WSAEVENT(raw(&accepts).0 as isize);
        let socket = SOCKET(self.listener.as_raw_socket() as usize);
        if unsafe { WSAEventSelect(socket, Some(net), FD_ACCEPT as i32) } != 0 {
            return Err(tunnel::FAILED);
        }
        let deadline = (Instant::now() + Duration::from_secs(12)).min(self.session.end);
        if unsafe { WaitForSingleObject(raw(&*self.stop), 0) } == WAIT_OBJECT_0 {
            return Ok(());
        }
        let child = if mode == ShareMode::Internet {
            Some(tunnel::Tunnel::start(addr.port())?)
        } else {
            None
        };
        let mut handles = vec![raw(&*self.stop), raw(&accepts)];
        let mut connecting = child.is_some();
        if let Some(t) = &child {
            handles.push(raw(&t.process));
            handles.push(raw(&*t.ready));
        } else {
            self.announce(Ok(format!("http://{addr}/t/{}", self.session.key)));
        }
        loop {
            let end = if connecting {
                deadline
            } else {
                self.session.end
            };
            let wait = end.saturating_duration_since(Instant::now());
            if wait.is_zero() {
                return if connecting {
                    Err(tunnel::TIMEOUT)
                } else {
                    Ok(())
                };
            }
            match unsafe { WaitForMultipleObjects(&handles, false, wait.as_millis().max(1) as u32) }
                .0
            {
                0 => return Ok(()),
                1 => {
                    let mut events = WSANETWORKEVENTS::default();
                    if unsafe { WSAEnumNetworkEvents(socket, net, &mut events) } != 0 {
                        return Err(tunnel::FAILED);
                    }
                    if events.lNetworkEvents & FD_ACCEPT as i32 != 0 {
                        self.accept().map_err(|_| tunnel::FAILED)?;
                    }
                }
                3 if connecting => {
                    let base = child
                        .as_ref()
                        .and_then(|t| t.address.get())
                        .ok_or(tunnel::FAILED)?;
                    self.announce(Ok(format!("{base}/t/{}", self.session.key)));
                    connecting = false;
                    handles.pop();
                }
                v if v == WAIT_TIMEOUT.0 => continue,
                _ => return Err(tunnel::FAILED),
            }
        }
    }
    fn finish(self) {
        drop(self.listener);
        for p in &self.pending {
            if let Some(socket) = p.socket.upgrade() {
                // Winsock shutdown alone can leave an outstanding synchronous
                // recv blocked until its four-second inactivity timeout.
                let _ = socket.shutdown(Shutdown::Both);
                unsafe {
                    let _ = windows::Win32::System::IO::CancelIoEx(
                        HANDLE(socket.as_raw_socket() as _),
                        None,
                    );
                }
            }
        }
        for p in self.pending {
            let _ = p.task.join();
        }
    }
}
pub struct Transfer {
    pub end: Instant,
    pub events: std::sync::mpsc::Receiver<AppEvent>,
    stop: Arc<OwnedHandle>,
    worker: Option<JoinHandle<()>>,
}
impl Transfer {
    pub fn begin(mode: ShareMode, files: Vec<PathBuf>, hwnd: HWND) -> io::Result<Self> {
        if cfg!(test) {
            return Err(invalid());
        }
        let dir = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or_else(invalid)?
            .join("Downloads")
            .join("Kubost");
        Self::serve(bind(mode)?, mode, dir, files, hwnd)
    }
    fn serve(
        listener: TcpListener,
        mode: ShareMode,
        dir: PathBuf,
        files: Vec<PathBuf>,
        hwnd: HWND,
    ) -> io::Result<Self> {
        let end = Instant::now() + TTL;
        let key = token()?;
        let stop = Arc::new(event()?);
        let flag = stop.clone();
        let (tx, events) = std::sync::mpsc::sync_channel(128);
        let output = Arc::new(Output {
            tx,
            hwnd: hwnd.0 as usize,
        });
        let worker = thread::Builder::new()
            .name("shelf-transfer".into())
            .spawn(move || {
                let session = Arc::new(Session {
                    key,
                    dir,
                    end,
                    files: files
                        .into_iter()
                        .take(64)
                        .filter_map(Download::open)
                        .collect(),
                });
                let mut server = Server {
                    session,
                    listener,
                    output,
                    stop: flag,
                    pending: vec![],
                };
                let status = server.run(mode);
                let output = server.output.clone();
                server.finish();
                if let Err(reason) = status {
                    output.send(AppEvent::ShareReady {
                        end,
                        url: Err(reason),
                        files: 0,
                    });
                }
            })?;
        Ok(Self {
            end,
            events,
            stop,
            worker: Some(worker),
        })
    }
}
impl Drop for Transfer {
    fn drop(&mut self) {
        unsafe {
            let _ = SetEvent(raw(&*self.stop));
        }
        if let Some(t) = self.worker.take() {
            let _ = t.join();
        }
    }
}
fn local_ipv4() -> io::Result<Ipv4Addr> {
    let socket = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.connect("192.0.2.1:80")?;
    match socket.local_addr()?.ip() {
        std::net::IpAddr::V4(ip)
            if !ip.is_loopback() && !ip.is_link_local() && !ip.is_unspecified() =>
        {
            Ok(ip)
        }
        _ => Err(io::Error::new(
            io::ErrorKind::NotConnected,
            "Join a local network first",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_are_basenames_and_partial_files_are_removed() {
        assert_eq!(clean(r"../../dir\a:b?.jpg"), "ab.jpg");
        assert_eq!(clean("Company.docx"), "Company.docx");
        assert_eq!(clean(".."), "Upload");
        assert_eq!(clean("con.txt"), "_con.txt");
        let temp = tempfile::tempdir().unwrap();
        assert!(store(&mut &b"short"[..], b"\r\n--x", temp.path(), "file").is_err());
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
        assert_eq!(
            part(&mut &b"123456\r\n--x--"[..], b"\r\n--x", &mut io::sink(), 5)
                .unwrap_err()
                .kind(),
            io::ErrorKind::FileTooLarge
        );
        for n in 1..11 {
            let mut buf = BufReader::with_capacity(n, &b"ab\r\n--Xy2\r\n--X--"[..]);
            let mut out = vec![];
            assert!(part(&mut buf, b"\r\n--X", &mut out, 100).unwrap());
            assert_eq!(out, b"ab\r\n--Xy2");
        }
    }
    #[test]
    fn loopback_only_token_indices_streaming_and_stop() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("photo.png");
        fs::write(&file, b"original").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let active = Transfer::serve(
            listener,
            ShareMode::Wifi,
            dir.path().into(),
            vec![file.clone()],
            HWND::default(),
        )
        .unwrap();
        let rx = &active.events;
        let AppEvent::ShareReady { url: Ok(url), .. } =
            rx.recv_timeout(Duration::from_secs(5)).unwrap()
        else {
            panic!()
        };
        let prefix = url.strip_prefix(&format!("http://{addr}")).unwrap();
        let request = |raw: String| {
            let mut s = TcpStream::connect(addr).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            s.write_all(raw.as_bytes()).unwrap();
            let mut v = String::new();
            s.read_to_string(&mut v).unwrap();
            v
        };
        for op in [
            "/".into(),
            format!("/t/{}/d/0", "X".repeat(32)),
            format!("{prefix}/d/../0"),
            format!("{prefix}/d/1"),
        ] {
            assert!(request(format!("GET {op} HTTP/1.1\r\nHost: test\r\n\r\n"))
                .starts_with("HTTP/1.1 404"));
        }
        assert!(
            request(format!("GET {prefix} HTTP/1.1\r\nHost: test\r\n\r\n")).contains("photo.png")
        );
        assert!(
            request(format!("GET {prefix}/d/0 HTTP/1.1\r\nHost: test\r\n\r\n"))
                .ends_with("original")
        );
        let body="--abc\r\nContent-Disposition: form-data; name=\"file\"; filename=\"../photo.png\"\r\n\r\nfirst\r\n--abc\r\nContent-Disposition: form-data; name=\"file\"; filename=\"photo.png\"\r\n\r\nsecond\r\n--abc--\r\n";
        assert!(request(format!("POST {prefix}/upload HTTP/1.1\r\nContent-Type: multipart/form-data; boundary=abc\r\nContent-Length: {}\r\n\r\n{body}",body.len())).contains("200 OK"));
        assert_eq!(fs::read(file).unwrap(), b"original");
        for (i, b) in ["first", "second"].iter().enumerate() {
            assert_eq!(
                fs::read_to_string(dir.path().join(format!("photo ({}).png", i + 1))).unwrap(),
                *b
            )
        }
        assert_eq!(rx.try_iter().count(), 3);
        drop(active);
        assert!(TcpListener::bind(addr).is_ok());
    }
    #[test]
    fn internet_binding_and_byte_ranges() {
        let l = bind(ShareMode::Internet).unwrap();
        assert_eq!(l.local_addr().unwrap().ip(), Ipv4Addr::LOCALHOST);
        assert_eq!(span("bytes=2-4", 8), Some(2..5));
        assert_eq!(span("bytes=3-", 8), Some(3..8));
        assert_eq!(span("bytes=-2", 8), Some(6..8));
        assert_eq!(span("bytes=0-18446744073709551615", 8), Some(0..8));
        for bad in [
            "bytes=8-",
            "bytes=2-1",
            "items=2-3",
            "bytes=-0",
            "bytes=1-2,3-4",
            "bytes=+1-",
            "bytes=0- 4",
        ] {
            assert_eq!(span(bad, 8), None);
        }
        assert_eq!(span("bytes=0-", 0), None);
    }
    #[test]
    fn notes_require_utf8_valid_size_and_plain_text() {
        let head =
            |size| format!("Content-Length: {size}\r\nContent-Type: text/plain; charset=utf-8\r\n");
        assert!(read_note(&head(16385), &mut io::empty()).is_err());
        assert_eq!(
            read_note(&head(16384), &mut &vec![b'x'; 16384][..])
                .unwrap()
                .len(),
            16384
        );
        assert!(read_note(&head(2), &mut &b"\0\x1f"[..]).is_err());
        assert!(read_note(&head(1), &mut &b"\xff"[..]).is_err());
        assert!(read_note(
            "Content-Type: text/html\r\nContent-Length: 1",
            &mut &b"x"[..]
        )
        .is_err());
    }
    #[test]
    fn loopback_previews_attachments_pagination_text_and_interrupt() {
        let temp = tempfile::tempdir().unwrap();
        let files: Vec<_> = (0..18)
            .map(|idx| {
                let ext = match idx {
                    0 => "mp4",
                    1 => "mp3",
                    2 => "html",
                    3 => "svg",
                    4 => "js",
                    5 => "pdf",
                    6 => "zip",
                    _ => "jpg",
                };
                let path = temp.path().join(format!("Report & {idx}.{ext}"));
                fs::write(&path, b"0123456789").unwrap();
                if idx == 4 {
                    File::options()
                        .write(true)
                        .open(&path)
                        .unwrap()
                        .set_len(300000)
                        .unwrap()
                }
                path
            })
            .collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let t = Transfer::serve(
            listener,
            ShareMode::Wifi,
            temp.path().into(),
            files,
            HWND::default(),
        )
        .unwrap();
        let AppEvent::ShareReady {
            url: Ok(url),
            files: 18,
            ..
        } = t.events.recv_timeout(Duration::from_secs(5)).unwrap()
        else {
            panic!()
        };
        let root = url.strip_prefix(&format!("http://{addr}")).unwrap();
        let req = |raw: String| {
            let mut stream = TcpStream::connect(addr).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            stream.write_all(raw.as_bytes()).unwrap();
            let mut buf = String::new();
            stream.read_to_string(&mut buf).unwrap();
            buf
        };
        let get = |path: &str, extra: &str| {
            req(format!(
                "GET {root}{path} HTTP/1.1\r\nHost: fixture\r\n{extra}\r\n"
            ))
        };
        let page = get("", "");
        assert!(page.contains(mobile::CSP) && page.contains("const PAGE_SIZE = 8;"));
        assert!(page.contains(r"Report \u0026 0.mp4"));
        let json = page
            .lines()
            .find_map(|l| l.strip_prefix("const files = "))
            .unwrap()
            .trim_end_matches(';');
        let list: Vec<serde_json::Value> = serde_json::from_str(json).unwrap();
        assert_eq!(
            list.chunks(8).map(|p| p.len()).collect::<Vec<_>>(),
            [8, 8, 2]
        );
        assert_eq!(list[0]["previewKind"], "video");
        assert_eq!(list[0]["size"], 10);
        assert_eq!(list[5]["category"], "document");
        assert_eq!(list[17]["index"], 17);
        for idx in [0, 1] {
            let path = format!("/p/{idx}");
            let s = get(&path, "Range: bytes=3-5\r\n");
            assert!(
                s.contains("206 Partial Content")
                    && s.contains("Accept-Ranges: bytes")
                    && s.contains("Content-Range: bytes 3-5/10")
                    && s.ends_with("\r\n\r\n345")
            );
            assert!(get(&path, "Range: bytes=-2\r\n").ends_with("\r\n\r\n89"));
            assert!(get(&path, "Range: bytes=12-\r\n").contains("416 Range Not Satisfiable"));
            assert!(get(&path, "Range: bytes=1-\r\nRange: bytes=2-\r\n")
                .contains("416 Range Not Satisfiable"));
        }
        for idx in [2, 3, 6] {
            assert!(get(&format!("/p/{idx}"), "").contains("415 Unsupported Media Type"));
            let s = get(&format!("/d/{idx}"), "");
            assert!(s.contains("Content-Disposition: attachment") && s.ends_with("0123456789"));
        }
        let text = get("/p/4", "");
        assert!(
            text.contains("Content-Type: text/plain; charset=utf-8")
                && text.contains("nosniff")
                && text.contains("no-store")
        );
        assert_eq!(text.split_once("\r\n\r\n").unwrap().1.len(), 262144);
        let pdf = get("/p/5", "");
        assert!(
            pdf.contains("application/pdf") && pdf.contains("Content-Security-Policy: sandbox")
        );
        let note = "https://sample.invalid/\x00a\u{202e}\x01b";
        let post = |len, body: &str| {
            req(format!("POST {root}/text HTTP/1.1\r\nContent-Type: text/plain\r\nContent-Length: {len}\r\n\r\n{body}"))
        };
        assert!(post(16385, "").contains("413 Content Too Large"));
        assert!(post(note.len(), note).starts_with("HTTP/1.1 200"));
        assert!(t
            .events
            .try_iter()
            .any(|e| e == AppEvent::TextReceived("https://sample.invalid/ab".into())));
        let start = Instant::now();
        let mut stalled = TcpStream::connect(addr).unwrap();
        stalled.write_all(b"POST /").unwrap();
        assert!(get("/p/7", "").contains("image/jpeg"));
        drop(t);
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "Stop waited for the read timeout"
        );
        assert!(TcpListener::bind(addr).is_ok());
    }
    #[test]
    fn expired_requests_do_not_serve_bytes() {
        assert_eq!(TTL.as_secs(), 300);
        assert_eq!(MAX, 104857600);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let mut w = Timed(&client, Instant::now());
        assert!(w.write_all(b"denied").is_err());
    }
}
