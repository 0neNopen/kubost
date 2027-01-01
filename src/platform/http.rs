//! Synchronous HTTPS, exclusively on the enrichment worker. Keep RAII handles
//! local to each transaction so idle installations hold no open HTTP session.
use std::{
    collections::HashMap,
    ffi::c_void,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::Networking::WinHttp::*,
};
pub(super) const LIMIT: usize = 512 * 1024;
pub(super) fn encode(value: &str) -> String {
    use std::fmt::Write;
    let mut result = String::new();
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            result.push(b as char)
        } else {
            let _ = write!(result, "%{b:02X}");
        }
    }
    result
}

#[derive(Debug, PartialEq)]
pub(super) enum Reply {
    Body(Vec<u8>),
    Missing,
    Unavailable,
}
struct Handle(*mut c_void);
impl Handle {
    fn new(raw: *mut c_void) -> Option<Self> {
        (!raw.is_null()).then_some(Self(raw))
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

#[derive(Default)]
pub(super) struct Client {
    blocked: HashMap<String, Instant>,
}
impl Client {
    fn response(
        &mut self,
        host: &str,
        now: Instant,
        status: u32,
        retry_after: Option<u32>,
        bytes: Vec<u8>,
    ) -> Reply {
        match status {
            200 if bytes.len() <= LIMIT => Reply::Body(bytes),
            404 => Reply::Missing,
            429 => {
                let delay = Duration::from_secs(retry_after.unwrap_or(120).max(60) as u64);
                self.blocked.insert(host.into(), now + delay);
                Reply::Unavailable
            }
            _ => Reply::Unavailable,
        }
    }
    pub(super) fn get(&mut self, host: &str, path: &str, current: &dyn Fn() -> bool) -> Reply {
        // Unit-test builds never fall through to the system transport.
        if cfg!(test)
            || !current()
            || self
                .blocked
                .get(host)
                .is_some_and(|until| *until > Instant::now())
        {
            return Reply::Unavailable;
        }
        match request(host, path, current) {
            Some((status, delay, bytes)) => {
                self.response(host, Instant::now(), status, delay, bytes)
            }
            None => Reply::Unavailable,
        }
    }
}
fn fits(len: usize, more: usize) -> bool {
    len.checked_add(more).is_some_and(|n| n <= LIMIT)
}
fn number(req: &Handle, header: u32) -> Option<u32> {
    let mut value = 0u32;
    let mut len = 4;
    unsafe {
        WinHttpQueryHeaders(
            req.0,
            header | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut value as *mut u32).cast()),
            &mut len,
            null_mut(),
        )
        .ok()?;
    }
    Some(value)
}
fn request(
    host: &str,
    path: &str,
    current: &dyn Fn() -> bool,
) -> Option<(u32, Option<u32>, Vec<u8>)> {
    if !path.starts_with('/') || path.len() > 8192 || path.chars().any(char::is_control) {
        return None;
    }
    let deadline = Instant::now() + Duration::from_secs(15);
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("Kubost/1.1.0 (+https://github.com/0neNopen/kubost)"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 4000, 4000, 4000, 5000).ok()?;
        let conn = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), 443, 0))?;
        let req = Handle::new(WinHttpOpenRequest(
            conn.0,
            w!("GET"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            null(),
            WINHTTP_FLAG_SECURE | WINHTTP_FLAG_ESCAPE_DISABLE_QUERY,
        ))?;
        let disabled =
            WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION;
        WinHttpSetOption(
            Some(req.0),
            WINHTTP_OPTION_DISABLE_FEATURE,
            Some(&disabled.to_ne_bytes()),
        )
        .ok()?;
        if !current() {
            return None;
        }
        WinHttpSendRequest(req.0, None, None, 0, 0, 0).ok()?;
        if !current() {
            return None;
        }
        WinHttpReceiveResponse(req.0, null_mut()).ok()?;
        let status = number(&req, WINHTTP_QUERY_STATUS_CODE)?;
        if status != 200 {
            return Some((status, number(&req, WINHTTP_QUERY_RETRY_AFTER), vec![]));
        }
        let expected = number(&req, WINHTTP_QUERY_CONTENT_LENGTH).map(|n| n as usize);
        if expected.is_some_and(|n| n > LIMIT) {
            return None;
        }
        let mut bytes = Vec::with_capacity(expected.unwrap_or(8192));
        while current() && Instant::now() < deadline {
            let mut ready = 0;
            WinHttpQueryDataAvailable(req.0, &mut ready).ok()?;
            if ready == 0 {
                if expected.is_some_and(|n| n != bytes.len()) {
                    return None;
                }
                return Some((status, None, bytes));
            }
            let at = bytes.len();
            if !fits(at, ready as usize) {
                return None;
            }
            bytes.resize(at + ready as usize, 0);
            let mut read = 0;
            WinHttpReadData(req.0, bytes[at..].as_mut_ptr().cast(), ready, &mut read).ok()?;
            if read == 0 {
                return None;
            }
            bytes.truncate(at + read as usize);
        }
    }
    None
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn query_is_encoded_as_utf8_bytes() {
        assert_eq!(
            encode("rain & 雪/?+#"),
            "rain%20%26%20%E9%9B%AA%2F%3F%2B%23"
        );
    }
    #[test]
    fn bounded_responses_and_per_host_retry_deadline() {
        let mut c = Client::default();
        let now = Instant::now();
        assert!(fits(LIMIT - 2, 2));
        assert!(!fits(LIMIT, 1));
        assert!(!fits(1, usize::MAX));
        assert_eq!(
            c.response("one", now, 429, Some(300), vec![]),
            Reply::Unavailable
        );
        assert_eq!(c.blocked["one"], now + Duration::from_secs(300));
        assert_eq!(c.response("two", now, 404, None, vec![]), Reply::Missing);
        assert_eq!(
            c.response("two", now, 500, None, vec![]),
            Reply::Unavailable
        );
        assert_eq!(
            c.response("two", now, 200, None, vec![0; LIMIT + 1]),
            Reply::Unavailable
        );
        assert_eq!(
            c.response("two", now, 200, None, vec![1]),
            Reply::Body(vec![1])
        );
    }
}
