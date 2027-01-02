//! One latest-wins queue. Only this worker may use WinHTTP or the music caches.
use super::{
    http::{encode, Client, Reply, LIMIT},
    media::{decode_art, fnv, is_likely_app_icon_impostor, send_event, ComMtaGuard},
};
use crate::{
    config::{atomic_write, Config},
    core::{events::AppEvent, lyrics::Lyrics, state::MediaState},
};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, RecvTimeoutError, Sender},
        Arc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::Win32::Foundation::HWND;

fn normalized(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .collect()
}
fn strip_feat(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let bytes = title.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let close = match bytes[i] {
            b'(' => Some(b')'),
            b'[' => Some(b']'),
            _ => None,
        };
        if let Some(end_ch) = close {
            if let Some(rel) = title[i + 1..].find(end_ch as char) {
                let inner = title[i + 1..i + 1 + rel].trim().to_ascii_lowercase();
                if inner.starts_with("feat.")
                    || inner.starts_with("feat ")
                    || inner.starts_with("ft.")
                    || inner.starts_with("ft ")
                    || inner.starts_with("featuring ")
                    || inner.starts_with("with ")
                {
                    i += rel + 2;
                    continue;
                }
            }
        }
        let ch = title[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    let lower = out.to_ascii_lowercase();
    for marker in [" feat. ", " feat ", " ft. ", " ft ", " featuring "] {
        if let Some(pos) = lower.find(marker) {
            out.truncate(pos);
            break;
        }
    }
    out.trim().to_owned()
}
fn primary_artist(artist: &str) -> &str {
    artist
        .split([',', ';'])
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(artist)
}
fn artist_tokens(artist: &str) -> Vec<String> {
    let mut parts = Vec::new();
    for chunk in artist.split([',', ';', '&']) {
        let trimmed = chunk.trim();
        let lower = trimmed.to_ascii_lowercase();
        let mut start = 0;
        for sep in [" feat. ", " feat ", " ft. ", " ft ", " featuring ", " x "] {
            if let Some(pos) = lower[start..].find(sep) {
                let n = normalized(&trimmed[start..start + pos]);
                if !n.is_empty() {
                    parts.push(n);
                }
                start += pos + sep.len();
            }
        }
        let n = normalized(&trimmed[start..]);
        if !n.is_empty() {
            parts.push(n);
        }
    }
    parts
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Query {
    external: bool,
    title: String,
    artist: String,
    duration: Option<u64>,
    lyrics: bool,
    art: bool,
}
impl Query {
    fn for_media(m: &MediaState, cfg: &Config) -> Self {
        if !m.has_session
            || [m.title.as_str(), m.artist.as_str()].iter().any(|s| {
                s.len() > 512 || normalized(s).is_empty() || s.contains("://") || s.contains('\\')
            })
        {
            return Self::default();
        }
        Self {
            external: m.external,
            title: m.title.clone(),
            artist: m.artist.clone(),
            duration: m.timeline.map(|(_, ms)| ms),
            lyrics: cfg.show_synced_lyrics,
            art: cfg.online_album_art && m.thumbnail_key.is_none(),
        }
    }
    fn key(&self) -> String {
        let pair = format!("{}\0{}", normalized(&self.artist), normalized(&self.title));
        // A fallback miss covers both orders. Keep it separate from exact SMTC keys.
        let pair = if self.external {
            format!("window\0{pair}")
        } else {
            pair
        };
        format!("{:016x}", fnv(pair.as_bytes()))
    }
    fn score(&self, title: &str, artist: &str, duration: Option<f64>) -> Option<i64> {
        // Punctuation/case and featuring credits are normalized carefully while
        // retaining live, remix, acoustic, and cover qualifiers so wrong versions fail.
        let q_title = normalized(&self.title);
        let c_title = normalized(title);
        let title_bonus = if q_title == c_title {
            10_000
        } else {
            let q_base = normalized(&strip_feat(&self.title));
            let c_base = normalized(&strip_feat(title));
            if !q_base.is_empty() && q_base == c_base {
                7_000
            } else {
                return None;
            }
        };

        let q_artist = normalized(&self.artist);
        let c_artist = normalized(artist);
        let artist_bonus = if q_artist == c_artist {
            10_000
        } else {
            let q_parts = artist_tokens(&self.artist);
            let c_parts = artist_tokens(artist);
            let q_multi = self.artist.contains(',') || self.artist.contains(';');
            let c_multi = artist.contains(',') || artist.contains(';');
            let title_both = format!("{q_title} {c_title}");
            let shared = q_parts
                .iter()
                .filter(|p| p.len() >= 3 && c_parts.iter().any(|o| o == *p))
                .count();
            if shared == 0 {
                return None;
            }
            let all_q_accounted = q_parts
                .iter()
                .all(|p| c_parts.iter().any(|o| o == p) || title_both.contains(p.as_str()));
            let all_c_accounted = c_parts
                .iter()
                .all(|p| q_parts.iter().any(|o| o == p) || title_both.contains(p.as_str()));
            if all_q_accounted && all_c_accounted {
                6_000
            } else if (q_multi || c_multi)
                && (q_parts.first() == c_parts.first()
                    || c_parts.iter().all(|p| q_parts.contains(p))
                    || q_parts.iter().all(|p| c_parts.contains(p)))
            {
                4_000
            } else {
                return None;
            }
        };

        let duration_bonus = match (self.duration, duration) {
            (Some(ms), Some(secs)) => {
                let delta = (secs * 1000. - ms as f64).abs();
                (delta <= 4000.).then_some(5000 - delta.round() as i64)?
            }
            _ => 1,
        };
        Some(title_bonus + artist_bonus + duration_bonus)
    }
}
enum Lookup<T> {
    Hit(T),
    Absent,
    Unavailable,
}
fn ordered<T>(q: &Query, mut lookup: impl FnMut(&Query) -> Lookup<T>) -> Lookup<T> {
    match lookup(q) {
        Lookup::Absent if q.external && !q.title.eq_ignore_ascii_case(&q.artist) => {
            let mut swapped = q.clone();
            std::mem::swap(&mut swapped.artist, &mut swapped.title);
            lookup(&swapped)
        }
        other => other,
    }
}
fn lrc(q: &Query, v: &Value) -> Option<(i64, String)> {
    let score = q.score(
        v["trackName"].as_str()?,
        v["artistName"].as_str()?,
        v["duration"].as_f64(),
    )?;
    let text = v["syncedLyrics"].as_str()?;
    (!Lyrics::parse(text).is_empty()).then(|| (score, text.to_owned()))
}
fn lookup_lyrics(q: &Query, get: &mut impl FnMut(&str, &str) -> Reply) -> Lookup<String> {
    let args = format!(
        "track_name={}&artist_name={}",
        encode(&q.title),
        encode(&q.artist)
    );
    let duration = q.duration.map_or(String::new(), |ms| {
        format!("&duration={}", (ms + 500) / 1000)
    });
    match get("lrclib.net", &format!("/api/get?{args}{duration}")) {
        Reply::Body(bytes) => {
            let Ok(data) = serde_json::from_slice::<Value>(&bytes) else {
                return Lookup::Unavailable;
            };
            if let Some((_, text)) = lrc(q, &data) {
                return Lookup::Hit(text);
            }
        }
        Reply::Missing => {}
        _ => return Lookup::Unavailable,
    }
    let search = |artist: &str, get: &mut dyn FnMut(&str, &str) -> Reply| {
        let search_args = format!(
            "track_name={}&artist_name={}",
            encode(&q.title),
            encode(artist)
        );
        match get("lrclib.net", &format!("/api/search?{search_args}")) {
            Reply::Body(bytes) => {
                let Ok(list) = serde_json::from_slice::<Vec<Value>>(&bytes) else {
                    return Lookup::Unavailable;
                };
                list.iter()
                    .filter_map(|item| lrc(q, item))
                    .max_by_key(|p| p.0)
                    .map_or(Lookup::Absent, |(_, s)| Lookup::Hit(s))
            }
            Reply::Missing => Lookup::Absent,
            _ => Lookup::Unavailable,
        }
    };
    match search(&q.artist, get) {
        Lookup::Absent => {
            let primary = primary_artist(&q.artist);
            if primary != q.artist {
                search(primary, get)
            } else {
                Lookup::Absent
            }
        }
        other => other,
    }
}
fn art_url(q: &Query, json: &Value, apple: bool) -> Option<String> {
    json[if apple { "results" } else { "data" }]
        .as_array()?
        .iter()
        .take(5)
        .filter_map(|v| {
            let (title, artist, seconds, url) = if apple {
                (
                    &v["trackName"],
                    &v["artistName"],
                    v["trackTimeMillis"].as_f64().map(|n| n / 1000.),
                    &v["artworkUrl100"],
                )
            } else {
                (
                    &v["title"],
                    &v["artist"]["name"],
                    v["duration"].as_f64(),
                    &v["album"]["cover_medium"],
                )
            };
            let score = q.score(title.as_str()?, artist.as_str()?, seconds)?;
            let url = url.as_str()?;
            image_target(url)?;
            Some((
                score,
                if apple {
                    url.replace("100x100bb.jpg", "300x300bb.jpg")
                } else {
                    url.to_owned()
                },
            ))
        })
        .max_by_key(|v| v.0)
        .map(|v| v.1)
}
fn image_target(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("https://")?;
    let (host, _) = rest.split_once('/')?;
    if !host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        || ![".mzstatic.com", ".dzcdn.net", ".deezer.com"]
            .iter()
            .any(|s| host.ends_with(s))
    {
        return None;
    }
    Some((host, &rest[host.len()..]))
}
type Pixels = (u32, u32, Vec<u8>);
fn validated_image(bytes: &[u8]) -> Option<Pixels> {
    let (w, h, data) = decode_art(bytes)?;
    (w >= 32
        && h >= 32
        && w.abs_diff(h) <= w.max(h) / 10
        && !is_likely_app_icon_impostor(w, h, &data, false))
    .then_some((w, h, data))
}
fn lookup_art(q: &Query, get: &mut impl FnMut(&str, &str) -> Reply) -> Lookup<(Vec<u8>, Pixels)> {
    let term = encode(&format!("{} {}", q.artist, q.title));
    let mut complete = true;
    for (apple, host, path) in [
        (
            true,
            "itunes.apple.com",
            format!("/search?term={term}&entity=song&limit=5"),
        ),
        (false, "api.deezer.com", format!("/search?q={term}&limit=5")),
    ] {
        let Reply::Body(bytes) = get(host, &path) else {
            complete = false;
            continue;
        };
        let Ok(json) = serde_json::from_slice::<Value>(&bytes) else {
            complete = false;
            continue;
        };
        if !json[if apple { "results" } else { "data" }].is_array() {
            complete = false;
            continue;
        }
        let Some(url) = art_url(q, &json, apple) else {
            continue;
        };
        let Some((host, path)) = image_target(&url) else {
            continue;
        };
        if let Reply::Body(bytes) = get(host, path) {
            if let Some(img) = validated_image(&bytes) {
                return Lookup::Hit((bytes, img));
            }
        }
        complete = false;
    }
    if complete {
        Lookup::Absent
    } else {
        Lookup::Unavailable
    }
}

struct Cache {
    root: PathBuf,
    extension: &'static str,
    capacity: usize,
}
fn epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
impl Cache {
    fn path(&self, key: &str) -> PathBuf {
        self.root.join(format!("{key}.{}", self.extension))
    }
    fn read(&self, key: &str, now: u64) -> Lookup<Vec<u8>> {
        let path = self.path(key);
        let Ok(meta) = path.symlink_metadata() else {
            return Lookup::Unavailable;
        };
        if !meta.is_file() || meta.len() > LIMIT as u64 {
            return Lookup::Unavailable;
        }
        let Ok(bytes) = fs::read(&path) else {
            return Lookup::Unavailable;
        };
        let result = if let Some(s) = bytes.strip_prefix(b"miss:") {
            let Some(t) = std::str::from_utf8(s)
                .ok()
                .and_then(|n| n.parse::<u64>().ok())
            else {
                return Lookup::Unavailable;
            };
            if now < t || now - t >= 86400 {
                return Lookup::Unavailable;
            }
            Lookup::Absent
        } else {
            Lookup::Hit(bytes)
        };
        // Recency is separate from the creation time in a negative sentinel.
        if let Ok(f) = fs::OpenOptions::new().write(true).open(path) {
            let _ = f.set_modified(SystemTime::now());
        }
        result
    }
    fn save(&self, key: &str, data: &[u8]) {
        if data.len() > LIMIT || atomic_write(&self.path(key), data).is_err() {
            return;
        }
        let Ok(files) = fs::read_dir(&self.root) else {
            return;
        };
        let mut entries: Vec<_> = files
            .flatten()
            .filter_map(|f| {
                let p = f.path();
                let stem = p.file_stem()?.to_str()?;
                if p.extension()? != self.extension
                    || stem.len() != 16
                    || !stem.bytes().all(|b| b.is_ascii_hexdigit())
                    || !f.file_type().ok()?.is_file()
                {
                    return None;
                }
                Some((f.metadata().ok()?.modified().ok()?, p))
            })
            .collect();
        entries.sort_unstable();
        let excess = entries.len().saturating_sub(self.capacity);
        for (_, p) in entries.into_iter().take(excess) {
            let _ = fs::remove_file(p);
        }
    }
    fn miss(&self, key: &str) {
        self.save(key, format!("miss:{}", epoch()).as_bytes())
    }
}

struct Job {
    id: u64,
    query: Query,
    ready: Instant,
}
struct Worker {
    generation: Arc<AtomicU64>,
    http: Client,
    lyrics: Cache,
    art: Cache,
    tx: Sender<AppEvent>,
    hwnd: HWND,
}
impl Worker {
    fn process(&mut self, job: Job) {
        let q = job.query;
        let id = job.id;
        let key = q.key();
        let current = || self.generation.load(Ordering::Acquire) == id;
        let mut get = |host: &str, path: &str| self.http.get(host, path, &current);
        // Cached lyrics should be available even when artwork services are slow.
        if q.lyrics {
            let mut resolve = || {
                if !current() {
                    return;
                }
                let cached = match self.lyrics.read(&key, epoch()) {
                    Lookup::Hit(data) => String::from_utf8(data)
                        .ok()
                        .filter(|s| !Lyrics::parse(s).is_empty()),
                    Lookup::Absent => return,
                    _ => None,
                };
                let text = if let Some(text) = cached {
                    text
                } else {
                    match ordered(&q, |order| lookup_lyrics(order, &mut get)) {
                        Lookup::Hit(text) if current() => {
                            self.lyrics.save(&key, text.as_bytes());
                            text
                        }
                        Lookup::Absent if current() => {
                            self.lyrics.miss(&key);
                            return;
                        }
                        _ => return,
                    }
                };
                if current() {
                    send_event(
                        &self.tx,
                        self.hwnd,
                        AppEvent::LyricsLoaded {
                            id,
                            lines: Lyrics::parse(&text),
                        },
                    );
                }
            };
            resolve();
        }
        if q.art && current() {
            let cached = match self.art.read(&key, epoch()) {
                Lookup::Hit(data) => {
                    validated_image(&data).map_or(Lookup::Unavailable, Lookup::Hit)
                }
                Lookup::Absent => Lookup::Absent,
                _ => Lookup::Unavailable,
            };
            let image = match cached {
                Lookup::Hit(p) => Some(p),
                Lookup::Absent => None,
                Lookup::Unavailable => match ordered(&q, |order| lookup_art(order, &mut get)) {
                    Lookup::Hit((data, p)) if current() => {
                        self.art.save(&key, &data);
                        Some(p)
                    }
                    Lookup::Absent if current() => {
                        self.art.miss(&key);
                        None
                    }
                    _ => None,
                },
            };
            if let Some((width, height, bgra)) = image.filter(|_| current()) {
                send_event(
                    &self.tx,
                    self.hwnd,
                    AppEvent::IconLoaded {
                        path: PathBuf::from(format!("media:thumb:web:{id}")),
                        width,
                        height,
                        bgra,
                    },
                );
            }
        }
    }
    fn run(mut self, rx: mpsc::Receiver<Job>) {
        let Ok(_guard) = ComMtaGuard::init_mta() else {
            return;
        };
        while let Ok(mut job) = rx.recv() {
            // Replace pending work in place. Skips and preference changes
            // invalidate the token immediately, even during a blocking read.
            loop {
                if !(job.query.lyrics || job.query.art) {
                    break;
                }
                match rx.recv_timeout(job.ready.saturating_duration_since(Instant::now())) {
                    Ok(new) => job = new,
                    Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) => {
                        self.process(job);
                        break;
                    }
                }
            }
        }
    }
}
pub struct Enrichment {
    generation: Arc<AtomicU64>,
    query: Query,
    jobs: Option<Sender<Job>>,
    thread: Option<JoinHandle<()>>,
}
impl Enrichment {
    pub fn spawn(hwnd: HWND, tx: Sender<AppEvent>, root: &Path) -> Self {
        let (jobs, rx) = mpsc::channel();
        let generation = Arc::new(AtomicU64::new(0));
        let token = generation.clone();
        let base = root.to_owned();
        let target = hwnd.0 as usize;
        let thread = thread::Builder::new()
            .name("music-lookups".into())
            .spawn(move || {
                Worker {
                    generation: token,
                    http: Client::default(),
                    tx,
                    hwnd: HWND(target as _),
                    lyrics: Cache {
                        root: base.join("lyrics"),
                        extension: "lrc",
                        capacity: 250,
                    },
                    art: Cache {
                        root: base.join("art-cache"),
                        extension: "img",
                        capacity: 200,
                    },
                }
                .run(rx)
            })
            .ok();
        Self {
            generation,
            query: Query::default(),
            jobs: Some(jobs),
            thread,
        }
    }
    pub fn sync(&mut self, m: &MediaState, cfg: &Config) {
        let q = Query::for_media(m, cfg);
        if q == self.query {
            return;
        }
        let id = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        let wait = if q.art { 750 } else { 100 };
        self.query = q.clone();
        if let Some(tx) = &self.jobs {
            let _ = tx.send(Job {
                id,
                query: q,
                ready: Instant::now() + Duration::from_millis(wait),
            });
        }
    }
    pub fn accepts(&self, id: u64) -> bool {
        self.generation.load(Ordering::Acquire) == id
    }
}
impl Drop for Enrichment {
    fn drop(&mut self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        self.jobs.take();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn query() -> Query {
        Query {
            title: "South Window".into(),
            artist: "Unit & Test".into(),
            duration: Some(120000),
            lyrics: true,
            art: true,
            external: false,
        }
    }
    #[test]
    fn only_external_misses_retry_in_reverse_and_transport_errors_do_not() {
        for external in [false, true] {
            let q = Query {
                external,
                ..query()
            };
            let mut calls = 0;
            let result = ordered(&q, |p| {
                calls += 1;
                if p.title == q.artist && p.artist == q.title {
                    Lookup::Hit(())
                } else {
                    Lookup::Absent
                }
            });
            assert_eq!(matches!(result, Lookup::Hit(_)), external);
            assert_eq!(calls, if external { 2 } else { 1 });
            for hit in [false, true] {
                let mut n = 0;
                ordered(&q, |_| {
                    n += 1;
                    if hit {
                        Lookup::Hit(1)
                    } else {
                        Lookup::Unavailable
                    }
                });
                assert_eq!(n, 1);
            }
        }
        let mut q = query();
        let original = q.key();
        q.external = true;
        assert_ne!(original, q.key());
        let mut count = 0;
        let reply = ordered(&q, |order| {
            count += 1;
            lookup_lyrics(order, &mut |_, path| {
                if path.starts_with("/api/search") {
                    return Reply::Body(b"[]".to_vec());
                }
                Reply::Body(serde_json::to_vec(&json!({"trackName":q.artist,"artistName":q.title,"duration":120,"syncedLyrics":"[00:00.00]Fixture"})).unwrap())
            })
        });
        assert_eq!(count, 2);
        assert!(matches!(reply, Lookup::Hit(_)));
    }
    #[test]
    fn strict_matching_and_https_art_hosts() {
        let q = query();
        let json = json!({"results":[
            {"trackName":"South Window Live","artistName":"Unit & Test","artworkUrl100":"https://a.mzstatic.com/bad"},
            {"trackName":"South Window","artistName":"Other","artworkUrl100":"https://a.mzstatic.com/bad"},
            {"trackName":"South Window","artistName":"Unit & Test","trackTimeMillis":150001,"artworkUrl100":"https://a.mzstatic.com/bad"},
            {"trackName":"South Window","artistName":"Unit & Test","trackTimeMillis":121000,"artworkUrl100":"https://a.mzstatic.com/image/100x100bb.jpg"}]});
        assert_eq!(
            art_url(&q, &json, true).unwrap(),
            "https://a.mzstatic.com/image/300x300bb.jpg"
        );
        for url in [
            "http://a.mzstatic.com/b",
            "https://a.mzstatic.com.invalid/path",
            "https://localhost/a",
            "https://abc@x.dzcdn.net/p",
        ] {
            assert!(image_target(url).is_none())
        }
        let v = json!({"data":[{"title":"South window","artist":{"name":"Unit Test"},"album":{"cover_medium":"https://e.dzcdn.net/cover"}}]});
        assert!(art_url(&q, &v, false).is_some());
    }
    #[test]
    fn duet_and_featuring_credits_match_without_accepting_live_or_remix() {
        let duet = Query {
            title: "Mantan Terindah".into(),
            artist: "Yovie Widianto, Raisa".into(),
            duration: Some(208_000),
            lyrics: true,
            art: true,
            external: false,
        };
        let itunes_feat = json!({"results":[
            {"trackName":"Mantan Terindah (Live)","artistName":"Yovie Widianto","trackTimeMillis":208000,"artworkUrl100":"https://a.mzstatic.com/live/100x100bb.jpg"},
            {"trackName":"Mantan Terindah (feat. Raisa)","artistName":"Yovie Widianto","trackTimeMillis":208000,"artworkUrl100":"https://a.mzstatic.com/feat/100x100bb.jpg"}
        ]});
        assert_eq!(
            art_url(&duet, &itunes_feat, true).unwrap(),
            "https://a.mzstatic.com/feat/300x300bb.jpg"
        );
        let deezer_primary = json!({"data":[
            {"title":"Mantan Terindah","artist":{"name":"Yovie Widianto"},"duration":208,"album":{"cover_medium":"https://e.dzcdn.net/duet.jpg"}}
        ]});
        assert_eq!(
            art_url(&duet, &deezer_primary, false).unwrap(),
            "https://e.dzcdn.net/duet.jpg"
        );
        let wrong_artist = json!({"data":[
            {"title":"Mantan Terindah","artist":{"name":"Someone Else"},"duration":208,"album":{"cover_medium":"https://e.dzcdn.net/wrong.jpg"}}
        ]});
        assert!(art_url(&duet, &wrong_artist, false).is_none());

        // Fallback lyrics search retries with the primary artist on comma-separated duets.
        let mut paths = Vec::new();
        let found = lookup_lyrics(&duet, &mut |_, path| {
            paths.push(path.to_owned());
            if path.contains("artist_name=Yovie%20Widianto") && !path.contains("Raisa") {
                Reply::Body(
                    json!([{
                        "trackName": "Mantan Terindah (feat. Raisa)",
                        "artistName": "Yovie Widianto",
                        "duration": 208,
                        "syncedLyrics": "[00:10.00]Mengapa engkau waktu itu"
                    }])
                    .to_string()
                    .into_bytes(),
                )
            } else {
                Reply::Body(b"[]".to_vec())
            }
        });
        assert!(matches!(found, Lookup::Hit(s) if s.contains("Mengapa engkau")));
        assert_eq!(paths.len(), 3);
    }
    #[test]
    fn synthetic_fallback_uses_best_match_and_honors_duration() {
        let mut calls = 0;
        let result = lookup_lyrics(&query(), &mut |host, path| {
            calls += 1;
            assert_eq!(host, "lrclib.net");
            assert!(path.contains("artist_name=Unit%20%26%20Test"));
            if calls == 1 {
                assert!(path.ends_with("&duration=120"));
                return Reply::Missing;
            }
            assert!(path.starts_with("/api/search?"));
            let item = |duration, name| json!({"trackName":"South Window","artistName":"Unit Test","duration":duration,"syncedLyrics":name});
            Reply::Body(
                json!([
                    item(115, "[00:01.00]Wrong"),
                    item(119, "[00:02.00]Close"),
                    item(120, "[00:02.00]Match")
                ])
                .to_string()
                .into_bytes(),
            )
        });
        assert!(matches!(result,Lookup::Hit(s) if s.ends_with("Match")));
        assert_eq!(calls, 2);
        assert!(matches!(
            lookup_lyrics(&query(), &mut |_, _| Reply::Body(b"[]".to_vec())),
            Lookup::Absent
        ));
        assert!(matches!(
            lookup_lyrics(&query(), &mut |_, _| Reply::Unavailable),
            Lookup::Unavailable
        ));
    }
    #[test]
    fn artwork_search_tries_the_second_provider_once_and_skips_mismatches() {
        let mut hosts = Vec::new();
        let out = lookup_art(&query(), &mut |host, _| {
            hosts.push(host.to_owned());
            Reply::Body(if host == "itunes.apple.com" {
                br#"{"results":[]}"#.to_vec()
            } else {
                br#"{"data":[{"title":"Other","artist":{"name":"Unit Test"},"album":{"cover_medium":"https://e.dzcdn.net/art"}}]}"#.to_vec()
            })
        });
        assert!(matches!(out, Lookup::Absent));
        assert_eq!(hosts, ["itunes.apple.com", "api.deezer.com"]);
    }
    #[test]
    fn cached_lyrics_and_negative_art_are_served_without_transport() {
        let tmp = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let mut worker = Worker {
            generation: Arc::new(AtomicU64::new(3)),
            tx,
            hwnd: HWND::default(),
            http: Client::default(),
            lyrics: Cache {
                root: tmp.path().join("lyrics"),
                extension: "lrc",
                capacity: 250,
            },
            art: Cache {
                root: tmp.path().join("art-cache"),
                extension: "img",
                capacity: 200,
            },
        };
        worker.lyrics.save(&query().key(), b"[00:00.00]Fixture");
        worker.art.miss(&query().key());
        worker.process(Job {
            id: 3,
            query: query(),
            ready: Instant::now(),
        });
        assert!(matches!(
            rx.try_recv(),
            Ok(AppEvent::LyricsLoaded { id: 3, .. })
        ));
        worker.process(Job {
            id: 2,
            query: query(),
            ready: Instant::now(),
        });
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn disk_cache_lru_and_negative_expiry_are_independent() {
        let tmp = tempfile::tempdir().unwrap();
        let c = Cache {
            root: tmp.path().into(),
            extension: "lrc",
            capacity: 2,
        };
        let k = query().key();
        let mut q = query();
        q.artist = "Unit Test".into();
        assert_eq!(q.key(), k);
        c.save(&k, b"miss:100");
        assert!(matches!(c.read(&k, 86499), Lookup::Absent));
        assert!(matches!(c.read(&k, 86500), Lookup::Unavailable));
        let old = "1111111111111111";
        c.save(old, b"older");
        fs::OpenOptions::new()
            .write(true)
            .open(c.path(old))
            .unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_secs(1234))
            .unwrap();
        c.save("2222222222222222", b"new");
        assert!(!c.path(old).exists());
        assert!(c.path(&k).is_file());
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 2);
    }
    #[test]
    fn superseded_responses_and_disabled_features_cannot_win() {
        let (jobs, rx) = mpsc::channel();
        let mut e = Enrichment {
            generation: Arc::default(),
            query: Query::default(),
            jobs: Some(jobs),
            thread: None,
        };
        let mut m = MediaState {
            has_session: true,
            artist: "Fixture".into(),
            title: "A".into(),
            ..Default::default()
        };
        let mut cfg = Config::default();
        e.sync(&m, &cfg);
        let a = rx.recv().unwrap();
        assert!(a.query.art && !a.query.lyrics);
        e.sync(&m, &cfg);
        assert!(rx.try_recv().is_err());
        m.title = "B".into();
        e.sync(&m, &cfg);
        assert!(!e.accepts(a.id));
        let b = rx.recv().unwrap();
        assert!(e.accepts(b.id));
        cfg.online_album_art = false;
        e.sync(&m, &cfg);
        assert!(!e.accepts(b.id));
        assert!(!rx.recv().unwrap().query.art);
    }
}
