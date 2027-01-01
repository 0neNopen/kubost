//! A short-lived capability URL. Production binds only on an explicit Shelf action.
use super::media::send_event;
use crate::core::events::AppEvent;
use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Seek, Write},
    net::{Ipv4Addr, Shutdown, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::HWND,
    Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG},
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
        .filter(|c| !c.is_control() && !"<>:\"|?*".contains(*c))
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
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
struct Download {
    name: String,
    file: File,
}
impl Download {
    fn open(path: PathBuf) -> Option<Self> {
        if !path.symlink_metadata().ok()?.is_file() {
            return None;
        }
        let file = File::open(&path).ok()?;
        Some(Self {
            name: clean(&path.file_name()?.to_string_lossy()),
            file,
        })
    }
}
fn page(key: &str, files: &[Download], success: bool) -> String {
    let mut links = String::new();
    for (i, f) in files.iter().enumerate() {
        links.push_str(&format!(
            "<a download href=\"/t/{key}/d/{i}\">{}</a>",
            escape(&f.name)
        ))
    }
    if links.is_empty() {
        links = "Nothing shared for download.".into()
    }
    let message = if success {
        "Received on your laptop."
    } else {
        "This private link expires in five minutes."
    };
    format!(
        r#"<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Kubost Shelf</title>
<style>body{{font:16px/1.5 system-ui;background:#09090d;color:#eff2f7;max-width:32rem;margin:6vh auto;padding:0 6vw}}p{{color:#b7bdc8}}section,form{{background:#ffffff09;border:1px solid #ffffff1c;padding:1.2rem;border-radius:22px;margin:1rem 0}}h1,h2{{margin:0}}h2{{font-size:18px;margin-bottom:1rem}}input,button,a{{display:block;width:100%;box-sizing:border-box;padding:14px;border-radius:14px;font:inherit;overflow-wrap:anywhere}}a{{color:#b4dcff;background:#24242c;margin-top:8px}}button{{background:#eff2f7;color:#131318;border:0;margin-top:12px;font-weight:600}}</style>
<h1>Kubost Shelf</h1><p>{message}</p><form action="/t/{key}/upload" method="post" enctype="multipart/form-data"><h2>Send to laptop</h2><input type="file" multiple required name="file"><p>Up to 100 MiB per file</p><button>Send files</button></form><section><h2>Download to phone</h2>{links}</section></html>"#
    )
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
    write!(w,"HTTP/1.1 {code}\r\nConnection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; form-action 'self'\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\r\n{body}",body.len())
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
    fn handle(&mut self, s: &TcpStream, mut notify: impl FnMut(Option<PathBuf>)) -> io::Result<()> {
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
        let mut line = head.split_whitespace();
        let method = line.next();
        let op = line.next().and_then(|p| route(p, &self.key));
        match (method, op) {
            (Some("GET"), Some("")) => {
                return reply(&mut w, "200 OK", &page(&self.key, &self.files, false))
            }
            (Some("GET"), Some(p)) => {
                if let Some(file) = p
                    .strip_prefix("d/")
                    .filter(|n| n.bytes().all(|c| c.is_ascii_digit()))
                    .and_then(|n| n.parse::<usize>().ok())
                    .and_then(|n| self.files.get_mut(n))
                {
                    file.file.rewind()?;
                    let size = file.file.metadata()?.len();
                    write!(w,"HTTP/1.1 200 OK\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Type: application/octet-stream\r\nX-Content-Type-Options: nosniff\r\nContent-Length: {size}\r\nContent-Disposition: attachment; filename*=UTF-8''{}\r\n\r\n",super::http::encode(&file.name))?;
                    if io::copy(&mut (&file.file).take(size), &mut w)? == size {
                        notify(None)
                    }
                    return Ok(());
                }
            }
            (Some("POST"), Some("upload")) => {
                if head.lines().any(|l| {
                    l.split_once(':')
                        .is_some_and(|(k, _)| k.eq_ignore_ascii_case("transfer-encoding"))
                }) {
                    return reply(&mut w, "400 Bad Request", "Use Content-Length");
                }
                return match receive(&mut reader, &head, &self.dir, &mut notify) {
                    Ok(()) => reply(&mut w, "200 OK", &page(&self.key, &self.files, true)),
                    Err(e) if e.kind() == io::ErrorKind::FileTooLarge => {
                        reply(&mut w, "413 Content Too Large", "Transfer limit exceeded")
                    }
                    Err(_) => reply(&mut w, "400 Bad Request", "Upload incomplete"),
                };
            }
            _ => {}
        }
        reply(&mut w, "404 Not Found", "Not found")
    }
}
#[derive(Default)]
struct Control {
    stop: AtomicBool,
    current: Mutex<Option<TcpStream>>,
}
impl Control {
    fn cancel(&self) {
        self.stop.store(true, Ordering::Release);
        if let Some(s) = self.current.lock().unwrap().as_ref() {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
}
pub struct Transfer {
    pub url: String,
    pub end: Instant,
    control: Arc<Control>,
    worker: Option<JoinHandle<()>>,
}
impl Transfer {
    #[cfg(not(test))]
    pub fn begin(files: Vec<PathBuf>, tx: Sender<AppEvent>, hwnd: HWND) -> io::Result<Self> {
        let ip = local_ipv4()?;
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        let dir = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or_else(invalid)?
            .join("Downloads")
            .join("Kubost");
        Self::serve(listener, ip, dir, files, tx, hwnd)
    }
    fn serve(
        listener: TcpListener,
        ip: Ipv4Addr,
        dir: PathBuf,
        files: Vec<PathBuf>,
        tx: Sender<AppEvent>,
        hwnd: HWND,
    ) -> io::Result<Self> {
        let end = Instant::now() + TTL;
        let key = token()?;
        let url = format!("http://{ip}:{}/t/{key}", listener.local_addr()?.port());
        listener.set_nonblocking(true)?;
        let control = Arc::new(Control::default());
        let flag = control.clone();
        let target = hwnd.0 as usize;
        let worker = thread::Builder::new()
            .name("shelf-transfer".into())
            .spawn(move || {
                let mut session = Session {
                    key,
                    dir,
                    files: files.into_iter().filter_map(Download::open).collect(),
                    end,
                };
                while !flag.stop.load(Ordering::Acquire) && Instant::now() < end {
                    match listener.accept() {
                        Ok((socket, _)) => {
                            if socket.set_nonblocking(false).is_err() {
                                continue;
                            }
                            *flag.current.lock().unwrap() = socket.try_clone().ok();
                            if flag.stop.load(Ordering::Acquire) {
                                break;
                            }
                            let _ = session.handle(&socket, |path| {
                                send_event(
                                    &tx,
                                    HWND(target as _),
                                    AppEvent::Transfer { end, path },
                                );
                            });
                            flag.current.lock().unwrap().take();
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => thread::park_timeout(
                            Duration::from_millis(65)
                                .min(end.saturating_duration_since(Instant::now())),
                        ),
                        Err(_) => break,
                    }
                }
            })?;
        Ok(Self {
            end,
            url,
            control,
            worker: Some(worker),
        })
    }
}
impl Drop for Transfer {
    fn drop(&mut self) {
        self.control.cancel();
        if let Some(t) = self.worker.take() {
            t.thread().unpark();
            let _ = t.join();
        }
    }
}
#[cfg(not(test))]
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
        let (tx, rx) = std::sync::mpsc::channel();
        let active = Transfer::serve(
            listener,
            Ipv4Addr::LOCALHOST,
            dir.path().into(),
            vec![file.clone()],
            tx,
            HWND::default(),
        )
        .unwrap();
        let prefix = active.url.strip_prefix(&format!("http://{addr}")).unwrap();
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
    fn expired_requests_do_not_serve_bytes() {
        assert_eq!(TTL.as_secs(), 300);
        assert_eq!(MAX, 104857600);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let mut w = Timed(&client, Instant::now());
        assert!(w.write_all(b"denied").is_err());
    }
}
