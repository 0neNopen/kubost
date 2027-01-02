mod external;
pub use external::parse_external_media_title;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::core::{Error, Interface, Result as WinResult, RuntimeType, HRESULT};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    CurrentSessionChangedEventArgs, GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus, MediaPropertiesChangedEventArgs,
    PlaybackInfoChangedEventArgs,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows_future::{AsyncOperationCompletedHandler, AsyncStatus, IAsyncOperation};

use crate::core::events::{AppEvent, MediaCommand};
use crate::core::state::MediaState;
use crate::platform::window::WM_APP_WAKE;

/// Maximum width or height in pixels for decoded SMTC album-art thumbnails.
/// At 128×128 BGRA8 premultiplied, each thumbnail occupies at most 64 KiB.
const MAX_THUMBNAIL_DIM: u32 = 128;

/// Maximum time to wait for a single WinRT SMTC/imaging async operation before canceling.
const ASYNC_OP_TIMEOUT: Duration = Duration::from_secs(3);

/// Poll interval used while waiting on a WinRT async operation so shutdown cancels promptly.
const ASYNC_POLL_SLICE: Duration = Duration::from_millis(50);

fn check_com_init_hresult(hr: HRESULT) -> WinResult<()> {
    if hr.is_ok() {
        Ok(())
    } else {
        Err(Error::from_hresult(hr))
    }
}

pub(super) struct ComMtaGuard;

impl ComMtaGuard {
    pub(super) fn init_mta() -> WinResult<Self> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        check_com_init_hresult(hr)?;
        Ok(Self)
    }
}

impl Drop for ComMtaGuard {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AsyncWaitOutcome {
    Completed,
    Cancelled,
    TimedOut,
}

fn wait_with_stop(
    state: &(Mutex<bool>, Condvar),
    stop: &AtomicBool,
    timeout: Duration,
    poll_slice: Duration,
) -> AsyncWaitOutcome {
    let deadline = Instant::now() + timeout;
    let (lock, cv) = state;
    let mut done = lock.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if *done {
            return AsyncWaitOutcome::Completed;
        }
        if stop.load(Ordering::Acquire) {
            return AsyncWaitOutcome::Cancelled;
        }
        let now = Instant::now();
        if now >= deadline {
            return AsyncWaitOutcome::TimedOut;
        }
        let wait_for = (deadline - now).min(poll_slice);
        let (guard, _timeout_res) = cv
            .wait_timeout(done, wait_for)
            .unwrap_or_else(|e| e.into_inner());
        done = guard;
    }
}

/// Waits for a WinRT `IAsyncOperation<T>` up to `timeout`, canceling and returning `None`
/// if `stop` becomes `true` or the timeout elapses.
fn wait_async_op<T>(op: &IAsyncOperation<T>, stop: &AtomicBool, timeout: Duration) -> Option<T>
where
    T: RuntimeType + 'static,
{
    if stop.load(Ordering::Acquire) {
        let _ = op.Cancel();
        return None;
    }

    match op.Status().ok()? {
        AsyncStatus::Completed => return op.GetResults().ok(),
        AsyncStatus::Canceled | AsyncStatus::Error => return None,
        AsyncStatus::Started => {}
        _ => return None,
    }

    let state = Arc::new((Mutex::new(false), Condvar::new()));
    let handler_state = Arc::clone(&state);
    let handler = AsyncOperationCompletedHandler::<T>::new(move |_sender, _status| {
        let (lock, cv) = &*handler_state;
        let mut done = lock.lock().unwrap_or_else(|e| e.into_inner());
        *done = true;
        cv.notify_all();
        Ok(())
    });

    if op.SetCompleted(&handler).is_err() {
        return match op.Status().ok()? {
            AsyncStatus::Completed => op.GetResults().ok(),
            _ => None,
        };
    }

    match wait_with_stop(&state, stop, timeout, ASYNC_POLL_SLICE) {
        AsyncWaitOutcome::Completed => match op.Status().ok()? {
            AsyncStatus::Completed => op.GetResults().ok(),
            _ => None,
        },
        AsyncWaitOutcome::Cancelled | AsyncWaitOutcome::TimedOut => {
            let _ = op.Cancel();
            None
        }
    }
}

struct ManagerSubscription {
    manager: GlobalSystemMediaTransportControlsSessionManager,
    session_changed_token: Option<i64>,
    list_token: Option<i64>,
}

impl Drop for ManagerSubscription {
    fn drop(&mut self) {
        if let Some(t) = self.session_changed_token {
            let _ = self.manager.RemoveCurrentSessionChanged(t);
        }
        if let Some(t) = self.list_token {
            let _ = self.manager.RemoveSessionsChanged(t);
        }
    }
}

struct SessionSubscription {
    session: GlobalSystemMediaTransportControlsSession,
    props_token: i64,
    playback_token: i64,
    timeline_token: Option<i64>,
}

impl Drop for SessionSubscription {
    fn drop(&mut self) {
        if let Some(t) = self.timeline_token {
            let _ = self.session.RemoveTimelinePropertiesChanged(t);
        }
        let _ = self.session.RemoveMediaPropertiesChanged(self.props_token);
        let _ = self.session.RemovePlaybackInfoChanged(self.playback_token);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WorkerMsg {
    Endpoint,
    AudioSessions,
    AudioState,
    Deadline,
    RefreshSession,
    RefreshProperties,
    RefreshPlayback,
    Command(MediaCommand),
    Sleep(MediaCommand),
    Shutdown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TrackIdentity {
    source_app_id: String,
    title: String,
    artist: String,
}

#[derive(Default)]
struct TrackThumbnailCache {
    current_track: Option<TrackIdentity>,
    current_key: Option<String>,
    last_track_thumb_hash: Option<u64>,
    active_hash: Option<u64>,
    rejected: Option<u64>,
    retries: std::collections::VecDeque<Instant>,
    seq: u64,
    app_icon: Option<(String, Option<u64>)>,
}
impl TrackThumbnailCache {
    fn begin(&mut self, track: &TrackIdentity, now: Instant) -> bool {
        if self.current_track.as_ref() == Some(track) {
            return false;
        }
        self.last_track_thumb_hash = self.active_hash.take().or(self.last_track_thumb_hash);
        self.current_track = Some(track.clone());
        self.current_key = None;
        self.rejected = None;
        self.retries = [500, 1500].map(|ms| now + Duration::from_millis(ms)).into();
        true
    }
    fn needs_decode(&self, hash: u64) -> bool {
        Some(hash) != self.active_hash
            && Some(hash) != self.last_track_thumb_hash
            && Some(hash) != self.rejected
    }
    fn record(&mut self, hash: u64) -> String {
        self.active_hash = Some(hash);
        self.seq += 1;
        let key = format!("media:thumb:{}", self.seq);
        self.current_key = Some(key.clone());
        self.retries.clear();
        key
    }
    fn clear_session(&mut self) {
        *self = Self {
            seq: self.seq,
            ..Self::default()
        };
    }
    fn app_hash(&mut self, source: &str) -> Option<u64> {
        if let Some((id, h)) = &self.app_icon {
            if id == source {
                return *h;
            }
        }
        let hash = super::icons::app_icon(source).map(|(w, h, data)| icon_fingerprint(w, h, &data));
        self.app_icon = Some((source.into(), hash));
        hash
    }
}
pub(super) fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |acc, &b| {
        (acc ^ b as u64).wrapping_mul(0x100000001b3)
    })
}
fn browser(source: &str) -> bool {
    let s = source.to_ascii_lowercase();
    [
        "brave",
        "chrome",
        "msedge",
        "firefox",
        "opera",
        "vivaldi",
        "arc",
        "waterfox",
        "zen",
        "floorp",
        "chromium",
        "microsoftedge",
    ]
    .iter()
    .any(|id| s.contains(id))
}
/// Use the same normalized grid on Shell bitmaps and differently sized thumbnails.
fn icon_fingerprint(w: u32, h: u32, data: &[u8]) -> u64 {
    let mut grid = [0u8; 16 * 16 * 4];
    for (i, cell) in grid.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (2 * (i % 16) + 1) * w as usize / 32;
        let y = (2 * (i / 16) + 1) * h as usize / 32;
        let offset = (y * w as usize + x) * 4;
        for (out, v) in cell.iter_mut().zip(&data[offset..offset + 4]) {
            *out = v >> 3;
        }
    }
    fnv(&grid)
}
pub fn is_likely_app_icon_impostor(width: u32, height: u32, bgra: &[u8], is_browser: bool) -> bool {
    let (w, h) = (width as usize, height as usize);
    if w < 3 || h < 3 || w.checked_mul(h).and_then(|n| n.checked_mul(4)) != Some(bgra.len()) {
        return true;
    }
    let clear = |x: usize, y: usize| bgra[(y * w + x) * 4 + 3] < 24;
    let corners = [(0, 0), (w - 3, 0), (0, h - 3), (w - 3, h - 3)]
        .into_iter()
        .filter(|&(x, y)| (0..9).filter(|i| clear(x + i % 3, y + i / 3)).count() >= 7)
        .count();
    let mut transparent = 0;
    for x in 0..w {
        transparent += clear(x, 0) as usize + clear(x, h - 1) as usize;
    }
    for y in 1..h - 1 {
        transparent += clear(0, y) as usize + clear(w - 1, y) as usize;
    }
    let border = 2 * (w + h) - 4;
    (corners >= 3 && transparent * 100 > 4 * border)
        || (is_browser && transparent * 100 > 18 * border)
        || bgra.as_chunks::<4>().0.iter().filter(|p| p[3] < 24).count() * 5 > w * h
}
/// Computes aspect-ratio-preserving thumbnail dimensions bounded by `max_dim`
/// without upscaling smaller images. Returns `None` if any dimension is zero.
pub(crate) fn compute_thumbnail_dimensions(
    src_w: u32,
    src_h: u32,
    max_dim: u32,
) -> Option<(u32, u32)> {
    if src_w == 0 || src_h == 0 || max_dim == 0 {
        return None;
    }
    if src_w <= max_dim && src_h <= max_dim {
        return Some((src_w, src_h));
    }

    let max_u64 = u64::from(max_dim);
    let sw = u64::from(src_w);
    let sh = u64::from(src_h);
    if src_w >= src_h {
        let scaled_h = ((sh * max_u64 + sw / 2) / sw).clamp(1, max_u64) as u32;
        Some((max_dim, scaled_h))
    } else {
        let scaled_w = ((sw * max_u64 + sh / 2) / sh).clamp(1, max_u64) as u32;
        Some((scaled_w, max_dim))
    }
}

pub(super) fn post_wake(hwnd: HWND) {
    if !hwnd.0.is_null() {
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_APP_WAKE, WPARAM(0), LPARAM(0));
        }
    }
}

pub(super) fn send_event(tx: &Sender<AppEvent>, hwnd: HWND, event: AppEvent) -> bool {
    if tx.send(event).is_err() {
        return false;
    }
    post_wake(hwnd);
    true
}

fn send_worker_msg(tx_cmd: &Arc<Mutex<Sender<WorkerMsg>>>, msg: WorkerMsg) {
    if let Ok(tx) = tx_cmd.lock() {
        let _ = tx.send(msg);
    }
}

fn thumbnail_bytes(reference: &IRandomAccessStreamReference, stop: &AtomicBool) -> Option<Vec<u8>> {
    let stream = wait_async_op(&reference.OpenReadAsync().ok()?, stop, ASYNC_OP_TIMEOUT)?;
    let result = (|| {
        let size = stream.Size().ok()?;
        if !(1..=8 * 1024 * 1024).contains(&size) {
            return None;
        }
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
        let op: IAsyncOperation<u32> = reader.LoadAsync(size as u32).ok()?.cast().ok()?;
        if wait_async_op(&op, stop, ASYNC_OP_TIMEOUT)? as u64 != size {
            return None;
        }
        let mut data = vec![0; size as usize];
        reader.ReadBytes(&mut data).ok()?;
        Some(data)
    })();
    let _ = stream.Close();
    result
}
/// WIC stream borrows the compressed bytes only until the pixel copy completes.
pub(super) fn decode_art(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    decode_bitmap(bytes, false)
}
pub(super) fn decode_bitmap(bytes: &[u8], square: bool) -> Option<(u32, u32, Vec<u8>)> {
    use windows::Win32::{
        Graphics::Imaging::*,
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
    };
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(bytes).ok()?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .ok()?;
        let image = decoder.GetFrame(0).ok()?;
        let (mut w, mut h) = (0, 0);
        image.GetSize(&mut w, &mut h).ok()?;
        if w.max(h) > 8192 || w * h > 32_000_000 {
            return None;
        }
        let scale = factory.CreateBitmapScaler().ok()?;
        let (w, h) = if square {
            let side = w.min(h);
            if side == 0 {
                return None;
            }
            let clip = factory.CreateBitmapClipper().ok()?;
            clip.Initialize(
                &image,
                &WICRect {
                    X: ((w - side) / 2) as i32,
                    Y: ((h - side) / 2) as i32,
                    Width: side as i32,
                    Height: side as i32,
                },
            )
            .ok()?;
            scale
                .Initialize(&clip, 96, 96, WICBitmapInterpolationModeFant)
                .ok()?;
            (96, 96)
        } else {
            let dims = compute_thumbnail_dimensions(w, h, MAX_THUMBNAIL_DIM)?;
            scale
                .Initialize(&image, dims.0, dims.1, WICBitmapInterpolationModeFant)
                .ok()?;
            dims
        };
        let convert = factory.CreateFormatConverter().ok()?;
        convert
            .Initialize(
                &scale,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
        let mut bgra = vec![0; (w * h * 4) as usize];
        convert
            .CopyPixels(std::ptr::null(), w * 4, &mut bgra)
            .ok()?;
        Some((w, h, bgra))
    }
}

fn read_is_playing(session: &GlobalSystemMediaTransportControlsSession) -> bool {
    session
        .GetPlaybackInfo()
        .and_then(|info| info.PlaybackStatus())
        .map(|status| status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
        .unwrap_or(false)
}

fn subscribe_session(
    session: GlobalSystemMediaTransportControlsSession,
    tx_cmd: &Arc<Mutex<Sender<WorkerMsg>>>,
) -> windows::core::Result<SessionSubscription> {
    let props_tx = Arc::clone(tx_cmd);
    let props_handler = TypedEventHandler::<
        GlobalSystemMediaTransportControlsSession,
        MediaPropertiesChangedEventArgs,
    >::new(move |_sender, _args| {
        send_worker_msg(&props_tx, WorkerMsg::RefreshProperties);
        Ok(())
    });
    let props_token = session.MediaPropertiesChanged(&props_handler)?;

    let playback_tx = Arc::clone(tx_cmd);
    let playback_handler = TypedEventHandler::<
        GlobalSystemMediaTransportControlsSession,
        PlaybackInfoChangedEventArgs,
    >::new(move |_sender, _args| {
        send_worker_msg(&playback_tx, WorkerMsg::RefreshSession);
        Ok(())
    });
    match session.PlaybackInfoChanged(&playback_handler) {
        Ok(playback_token) => Ok(SessionSubscription {
            timeline_token: {
                let tx = Arc::clone(tx_cmd);
                session
                    .TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                        send_worker_msg(&tx, WorkerMsg::RefreshPlayback);
                        Ok(())
                    }))
                    .ok()
            },
            session,
            props_token,
            playback_token,
        }),
        Err(err) => {
            let _ = session.RemoveMediaPropertiesChanged(props_token);
            Err(err)
        }
    }
}

struct PlaybackWatch(GlobalSystemMediaTransportControlsSession, i64);
impl Drop for PlaybackWatch {
    fn drop(&mut self) {
        let _ = self.0.RemovePlaybackInfoChanged(self.1);
    }
}
// Current is first when available. With no playback retain the paused card.
fn preferred(playing: &[bool]) -> Option<usize> {
    playing
        .iter()
        .position(|v| *v)
        .or_else(|| (!playing.is_empty()).then_some(0))
}
struct MediaRuntime {
    manager: Option<GlobalSystemMediaTransportControlsSessionManager>,
    others: Vec<PlaybackWatch>,
    audio: Option<external::Monitor>,
    session_sub: Option<SessionSubscription>,
    thumb_cache: TrackThumbnailCache,
    last_state: MediaState,
    hwnd: HWND,
}

impl MediaRuntime {
    fn new(manager: Option<GlobalSystemMediaTransportControlsSessionManager>, hwnd: HWND) -> Self {
        Self {
            manager,
            others: vec![],
            audio: None,
            session_sub: None,
            thumb_cache: TrackThumbnailCache::default(),
            last_state: MediaState::default(),
            hwnd,
        }
    }

    fn emit_if_changed(&mut self, tx: &Sender<AppEvent>, next: MediaState) -> bool {
        if self.last_state == next {
            return true;
        }
        self.last_state = next.clone();
        send_event(tx, self.hwnd, AppEvent::MediaUpdated(next))
    }

    fn refresh_session(
        &mut self,
        tx_cmd: &Arc<Mutex<Sender<WorkerMsg>>>,
        stop: &AtomicBool,
        tx: &Sender<AppEvent>,
    ) -> bool {
        let mut sessions = Vec::new();
        if let Some(manager) = &self.manager {
            if let Ok(s) = manager.GetCurrentSession() {
                sessions.push(s)
            }
            if let Ok(view) = manager.GetSessions() {
                for i in 0..view.Size().unwrap_or(0) {
                    if let Ok(session) = view.GetAt(i) {
                        if !sessions.contains(&session) {
                            sessions.push(session)
                        }
                    }
                }
            }
        }
        let playing: Vec<_> = sessions.iter().map(read_is_playing).collect();
        let index = preferred(&playing);
        let active = index.is_some_and(|i| playing[i]);
        let chosen = index.map(|i| sessions.remove(i));
        // A non-current paused session may start without CurrentSessionChanged.
        self.others.retain(|w| sessions.contains(&w.0));
        for session in sessions {
            if self.others.iter().any(|w| w.0 == session) {
                continue;
            }
            let channel = tx_cmd.clone();
            if let Ok(token) = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                send_worker_msg(&channel, WorkerMsg::RefreshSession);
                Ok(())
            })) {
                self.others.push(PlaybackWatch(session, token));
            }
        }
        if chosen.as_ref() != self.session_sub.as_ref().map(|sub| &sub.session) {
            self.session_sub = None;
            self.thumb_cache.clear_session();
            self.session_sub = chosen.and_then(|session| subscribe_session(session, tx_cmd).ok());
        }
        if active {
            self.audio = None;
        } else {
            if self.audio.is_none() {
                self.audio = external::Monitor::new(tx_cmd).ok()
            }
            if let Some(state) = self.audio.as_mut().and_then(|m| m.sample()) {
                return self.publish_external(tx, state);
            }
        }
        self.refresh_properties(stop, tx)
    }
    fn publish_external(&mut self, tx: &Sender<AppEvent>, state: MediaState) -> bool {
        if !self.last_state.external {
            self.thumb_cache.clear_session()
        }
        self.emit_if_changed(tx, state)
    }
    fn audio_event(&mut self, msg: WorkerMsg, stop: &AtomicBool, tx: &Sender<AppEvent>) -> bool {
        let Some(m) = &mut self.audio else {
            return true;
        };
        match msg {
            WorkerMsg::Endpoint => m.connect(),
            WorkerMsg::AudioSessions => m.reload(),
            _ => {}
        }
        if let Some(state) = m.sample() {
            self.publish_external(tx, state)
        } else if self.last_state.external {
            self.refresh_properties(stop, tx)
        } else {
            true
        }
    }
    fn refresh_properties(&mut self, stop: &AtomicBool, tx: &Sender<AppEvent>) -> bool {
        if stop.load(Ordering::Acquire) {
            return false;
        }
        let Some(session) = self.session_sub.as_ref().map(|s| s.session.clone()) else {
            return self.emit_if_changed(tx, MediaState::default());
        };

        let raw_aumid = session
            .SourceAppUserModelId()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();

        let is_playing = read_is_playing(&session);

        let Ok(props_op) = session.TryGetMediaPropertiesAsync() else {
            let fallback = if self.thumb_cache.current_track.is_none() {
                MediaState {
                    timeline: timeline(&session),
                    is_playing,
                    has_session: true,
                    ..MediaState::default()
                }
            } else {
                let mut state = self.last_state.clone();
                state.timeline = timeline(&session);
                state.is_playing = is_playing;
                state.has_session = true;
                state
            };
            return self.emit_if_changed(tx, fallback);
        };
        let Some(props) = wait_async_op(&props_op, stop, ASYNC_OP_TIMEOUT) else {
            if stop.load(Ordering::Acquire) {
                return false;
            }
            if self.thumb_cache.current_track.is_none() {
                return self.emit_if_changed(
                    tx,
                    MediaState {
                        timeline: timeline(&session),
                        is_playing,
                        has_session: true,
                        ..MediaState::default()
                    },
                );
            }
            return true;
        };
        if stop.load(Ordering::Acquire) {
            return false;
        }

        let title = props
            .Title()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
        let artist = props
            .Artist()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
        let identity = TrackIdentity {
            source_app_id: raw_aumid,
            title: title.clone(),
            artist: artist.clone(),
        };

        let changed = self.thumb_cache.begin(&identity, Instant::now());
        let mut next = MediaState {
            external: false,
            title: clean(&title),
            artist: clean(&artist),
            timeline: timeline(&session),
            is_playing,
            has_session: true,
            thumbnail_key: self.thumb_cache.current_key.clone(),
        };
        // Clear the previous frame before opening a potentially slow stream.
        if changed && !self.emit_if_changed(tx, next.clone()) {
            return false;
        }
        if let Some(bytes) = props
            .Thumbnail()
            .ok()
            .and_then(|r| thumbnail_bytes(&r, stop))
        {
            let hash = fnv(&bytes);
            if self.thumb_cache.needs_decode(hash) {
                if let Some((width, height, bgra)) = decode_art(&bytes) {
                    if is_likely_app_icon_impostor(
                        width,
                        height,
                        &bgra,
                        browser(&identity.source_app_id),
                    ) || self.thumb_cache.app_hash(&identity.source_app_id)
                        == Some(icon_fingerprint(width, height, &bgra))
                    {
                        self.thumb_cache.rejected = Some(hash);
                    } else {
                        let key = self.thumb_cache.record(hash);
                        if !send_event(
                            tx,
                            self.hwnd,
                            AppEvent::IconLoaded {
                                path: PathBuf::from(&key),
                                width,
                                height,
                                bgra,
                            },
                        ) {
                            return false;
                        }
                        next.thumbnail_key = Some(key);
                    }
                }
            }
        }
        if stop.load(Ordering::Acquire) {
            return false;
        }
        next.timeline = timeline(&session);
        self.emit_if_changed(tx, next)
    }

    fn refresh_playback(&mut self, stop: &AtomicBool, tx: &Sender<AppEvent>) -> bool {
        if stop.load(Ordering::Acquire) {
            return false;
        }
        let Some(session) = self.session_sub.as_ref().map(|s| s.session.clone()) else {
            return self.emit_if_changed(tx, MediaState::default());
        };
        if self.thumb_cache.current_track.is_none() {
            return self.refresh_properties(stop, tx);
        }

        let mut next = self.last_state.clone();
        next.is_playing = read_is_playing(&session);
        next.timeline = timeline(&session);
        next.has_session = true;
        self.emit_if_changed(tx, next)
    }

    fn send_command(&self, cmd: MediaCommand) {
        let Some(sub) = &self.session_sub else {
            return;
        };
        let res = match cmd {
            MediaCommand::TogglePlayPause => sub.session.TryTogglePlayPauseAsync(),
            MediaCommand::Next => sub.session.TrySkipNextAsync(),
            MediaCommand::Previous => sub.session.TrySkipPreviousAsync(),
        };
        if let Err(err) = res {
            tracing::debug!(?cmd, ?err, "SMTC media command failed");
        }
    }
}

fn run_worker_loop_with_handler<F>(
    rx_cmd: Receiver<WorkerMsg>,
    stop: Arc<AtomicBool>,
    tx: Sender<AppEvent>,
    mut on_msg: F,
) where
    F: FnMut(WorkerMsg, &AtomicBool, &Sender<AppEvent>) -> (bool, Option<Instant>),
{
    let mut timeout: Option<Instant> = None;
    loop {
        let msg = if let Some(deadline) = timeout {
            match rx_cmd.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(m) => m,
                Err(mpsc::RecvTimeoutError::Timeout) => WorkerMsg::Deadline,
                Err(_) => return,
            }
        } else if let Ok(msg) = rx_cmd.recv() {
            msg
        } else {
            return;
        };
        if stop.load(Ordering::Acquire) || matches!(msg, WorkerMsg::Shutdown) {
            return;
        }
        let (cont, next) = on_msg(msg, &stop, &tx);
        if !cont {
            return;
        }
        timeout = next
    }
}

fn run_media_thread(
    rx_cmd: Receiver<WorkerMsg>,
    tx_cmd: Arc<Mutex<Sender<WorkerMsg>>>,
    stop: Arc<AtomicBool>,
    hwnd: HWND,
    tx: Sender<AppEvent>,
) {
    // Declare COM guard first so `runtime` (session tokens) and `manager_sub`
    // (manager token) drop before `CoUninitialize`.
    let _com = match ComMtaGuard::init_mta() {
        Ok(guard) => guard,
        Err(err) => {
            tracing::warn!(?err, "failed to initialize COM MTA on media worker thread");
            return;
        }
    };

    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .ok()
        .and_then(|op| wait_async_op(&op, &stop, ASYNC_OP_TIMEOUT));
    if stop.load(Ordering::Acquire) {
        return;
    }
    let _manager_sub = manager.as_ref().map(|manager| {
        let current = tx_cmd.clone();
        let list = tx_cmd.clone();
        ManagerSubscription {
            manager: manager.clone(),
            session_changed_token: manager
                .CurrentSessionChanged(&TypedEventHandler::<
                    GlobalSystemMediaTransportControlsSessionManager,
                    CurrentSessionChangedEventArgs,
                >::new(move |_, _| {
                    send_worker_msg(&current, WorkerMsg::RefreshSession);
                    Ok(())
                }))
                .ok(),
            list_token: manager
                .SessionsChanged(&TypedEventHandler::new(move |_, _| {
                    send_worker_msg(&list, WorkerMsg::RefreshSession);
                    Ok(())
                }))
                .ok(),
        }
    });
    let mut runtime = MediaRuntime::new(manager, hwnd);
    // Start through the same loop so even the very first deadline is armed.
    send_worker_msg(&tx_cmd, WorkerMsg::RefreshSession);
    run_worker_loop_with_handler(rx_cmd, stop, tx, |msg, stop, tx| {
        let now = Instant::now();
        let mut retry = false;
        while runtime
            .thumb_cache
            .retries
            .front()
            .is_some_and(|&at| at <= now)
        {
            runtime.thumb_cache.retries.pop_front();
            retry = true;
        }
        let external = runtime.last_state.external;
        let mut cont = match msg {
            WorkerMsg::RefreshSession => runtime.refresh_session(&tx_cmd, stop, tx),
            WorkerMsg::RefreshProperties if !external => runtime.refresh_properties(stop, tx),
            WorkerMsg::RefreshPlayback if !external => runtime.refresh_playback(stop, tx),
            WorkerMsg::Endpoint | WorkerMsg::AudioSessions | WorkerMsg::AudioState => {
                runtime.audio_event(msg, stop, tx)
            }
            WorkerMsg::Command(cmd) | WorkerMsg::Sleep(cmd) => {
                let sleep = matches!(msg, WorkerMsg::Sleep(_));
                if external {
                    if let Some(m) = &runtime.audio {
                        m.command(cmd, sleep)
                    }
                } else if !sleep
                    || runtime
                        .session_sub
                        .as_ref()
                        .is_some_and(|s| read_is_playing(&s.session))
                {
                    runtime.send_command(cmd)
                }
                true
            }
            WorkerMsg::Shutdown => false,
            _ => true,
        };
        if cont
            && runtime
                .audio
                .as_ref()
                .and_then(|m| m.next)
                .is_some_and(|at| at <= Instant::now())
        {
            cont = runtime.audio_event(WorkerMsg::Deadline, stop, tx)
        }
        if cont
            && retry
            && !runtime.last_state.external
            && !matches!(
                msg,
                WorkerMsg::RefreshProperties | WorkerMsg::RefreshSession
            )
        {
            cont = runtime.refresh_properties(stop, tx);
        }
        let next = runtime
            .thumb_cache
            .retries
            .front()
            .copied()
            .into_iter()
            .chain(runtime.audio.as_ref().and_then(|m| m.next))
            .min();
        (cont, next)
    });
}

/// Background MTA WinRT worker monitoring SMTC and WASAPI sessions, decoding
/// album-art thumbnails to premultiplied BGRA8, and dispatching playback commands.
pub struct MediaWorker {
    tx_cmd: Option<Arc<Mutex<Sender<WorkerMsg>>>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl MediaWorker {
    /// Spawns the background media listener thread. Dropping the returned handle
    /// signals shutdown, unregisters WinRT event tokens, and joins the thread.
    pub fn spawn(hwnd: HWND, tx: Sender<AppEvent>) -> Self {
        let (raw_tx_cmd, rx_cmd) = mpsc::channel::<WorkerMsg>();
        let tx_cmd = Arc::new(Mutex::new(raw_tx_cmd));
        let worker_tx_cmd = Arc::clone(&tx_cmd);
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let hwnd_raw = hwnd.0 as isize;

        let spawned = thread::Builder::new()
            .name("media-smtc".to_string())
            .spawn(move || {
                let hwnd = HWND(hwnd_raw as *mut c_void);
                run_media_thread(rx_cmd, worker_tx_cmd, worker_stop, hwnd, tx);
            });

        match spawned {
            Ok(handle) => Self {
                tx_cmd: Some(tx_cmd),
                stop,
                handle: Some(handle),
            },
            Err(err) => {
                tracing::warn!(?err, "failed to spawn media-smtc thread");
                Self {
                    tx_cmd: None,
                    stop,
                    handle: None,
                }
            }
        }
    }

    /// Recheck playback on the owning MTA before a timer can toggle it.
    pub fn sleep_command(&self, cmd: MediaCommand) {
        if let Some(tx_cmd) = &self.tx_cmd {
            send_worker_msg(tx_cmd, WorkerMsg::Sleep(cmd));
        }
    }
    /// Dispatches a playback control command to the selected player, if any.
    pub fn send_command(&self, cmd: MediaCommand) {
        if let Some(tx_cmd) = &self.tx_cmd {
            send_worker_msg(tx_cmd, WorkerMsg::Command(cmd));
        }
    }
}

impl Drop for MediaWorker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(tx_cmd) = self.tx_cmd.take() {
            send_worker_msg(&tx_cmd, WorkerMsg::Shutdown);
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Only session metadata reaches the UI. Never substitute the source AUMID.
pub fn clean(input: &str) -> String {
    let normalized = input.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut text = normalized.trim();
    loop {
        let split = [" - ", " — ", " – ", " | ", " · ", " • "]
            .iter()
            .filter_map(|sep| text.rsplit_once(sep))
            .max_by_key(|(a, _)| a.len());
        if let Some((head, tail)) = split {
            if browser_identity(tail) {
                text = head.trim();
                continue;
            }
        }
        if browser_identity(text) {
            return String::new();
        }
        return text.to_owned();
    }
}
fn browser_identity(value: &str) -> bool {
    let v = value
        .trim_matches([' ', '(', ')', '[', ']'])
        .to_ascii_lowercase();
    if [
        "userdata.profile",
        "user data\\profile",
        "bravesoftware.",
        "microsoft.microsoftedge",
        "msedge",
        "chrome.profile",
        "firefox.profile",
        ".exe",
    ]
    .iter()
    .any(|id| v.contains(id))
    {
        return true;
    }
    [
        "brave",
        "brave browser",
        "google chrome",
        "chrome",
        "mozilla firefox",
        "firefox",
        "microsoft edge",
        "edge",
        "chromium",
        "arc",
        "waterfox",
        "floorp",
        "zen browser",
        "opera",
        "vivaldi",
        "youtube music",
        "youtube",
    ]
    .iter()
    .any(|prefix| {
        v.strip_prefix(prefix).is_some_and(|tail| {
            tail.is_empty()
                || tail.starts_with(['.', '_', '!', ':', '/', '-', '\\'])
                || [
                    " (",
                    " [",
                    " profile",
                    " - ",
                    " | ",
                    " — ",
                    " browser",
                    " private",
                    " incognito",
                ]
                .iter()
                .any(|p| tail.starts_with(p))
        })
    })
}
fn timeline(session: &GlobalSystemMediaTransportControlsSession) -> Option<(u64, u64)> {
    let p = session.GetTimelineProperties().ok()?;
    let start = p.StartTime().ok()?.Duration;
    let duration = p.EndTime().ok()?.Duration.checked_sub(start)? / 10_000;
    if !(1..=604800000).contains(&duration) {
        return None;
    }
    let mut ticks = p.Position().ok()?.Duration.saturating_sub(start);
    if read_is_playing(session) {
        if let Ok(updated) = p.LastUpdatedTime() {
            let current = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_nanos() as i64
                / 100
                + 116444736000000000;
            let delta = current.saturating_sub(updated.UniversalTime);
            if (0..=duration * 10_000).contains(&delta) {
                let rate = session
                    .GetPlaybackInfo()
                    .and_then(|info| info.PlaybackRate())
                    .and_then(|r| r.Value())
                    .unwrap_or(1.);
                ticks = ticks.saturating_add((delta as f64 * rate) as i64);
            }
        }
    }
    Some(((ticks / 10_000).clamp(0, duration) as u64, duration as u64))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_then_other_playing_then_paused_then_absent() {
        assert_eq!(preferred(&[true, true]), Some(0));
        assert_eq!(preferred(&[false, false, true]), Some(2));
        assert_eq!(preferred(&[false, true]), Some(1));
        assert_eq!(preferred(&[false, false]), Some(0));
        assert_eq!(preferred(&[]), None);
    }
    #[test]
    fn compute_thumbnail_dimensions_scales_and_bounds_aspect_ratio() {
        assert_eq!(compute_thumbnail_dimensions(0, 100, 128), None);
        assert_eq!(compute_thumbnail_dimensions(100, 0, 128), None);
        assert_eq!(compute_thumbnail_dimensions(100, 100, 0), None);
        // Does not upscale small art.
        assert_eq!(compute_thumbnail_dimensions(64, 48, 128), Some((64, 48)));
        assert_eq!(
            compute_thumbnail_dimensions(128, 128, 128),
            Some((128, 128))
        );
        // Scales down landscape and portrait preserving aspect ratio.
        assert_eq!(
            compute_thumbnail_dimensions(1000, 500, 128),
            Some((128, 64))
        );
        assert_eq!(compute_thumbnail_dimensions(300, 600, 128), Some((64, 128)));
        // Extreme aspect ratio clamps minor dimension to at least 1 pixel.
        assert_eq!(compute_thumbnail_dimensions(10_000, 1, 128), Some((128, 1)));
    }

    #[test]
    fn changed_bytes_win_and_stale_bytes_get_only_two_retries() {
        let mut c = TrackThumbnailCache::default();
        let mut track = TrackIdentity {
            source_app_id: "fixture".into(),
            title: "A".into(),
            artist: "B".into(),
        };
        let t = Instant::now();
        c.begin(&track, t);
        let a = fnv(b"artwork one");
        let b = fnv(b"artwork two");
        c.record(a);
        assert!(!c.needs_decode(a));
        assert!(c.needs_decode(b));
        track.title = "C".into();
        c.begin(&track, t);
        assert!(c.current_key.is_none() && !c.needs_decode(a));
        assert_eq!(c.retries.len(), 2);
        for ms in [500, 1500] {
            assert!(!c.begin(&track, t));
            assert_eq!(c.retries.pop_front(), Some(t + Duration::from_millis(ms)));
            assert!(!c.needs_decode(a));
        }
        assert!(c.retries.is_empty());
        c.record(b);
        assert!(!c.needs_decode(b));
        assert!(!c.needs_decode(a));
        track.title = "D".into();
        c.begin(&track, t);
        c.record(a);
        assert!(c.retries.is_empty());
    }
    #[test]
    fn icon_corner_and_border_detection_is_independent_of_hue() {
        for app in [
            "BRAVE", "Chrome.x", "msedge", "Firefox", "Opera", "Vivaldi", "Arc", "Waterfox", "Zen",
            "floorp",
        ] {
            assert!(browser(app))
        }
        let mut image = [0, 90, 255, 255].repeat(32 * 32);
        let opaque = icon_fingerprint(32, 32, &image);
        for b in [true, false] {
            assert!(!is_likely_app_icon_impostor(32, 32, &image, b))
        }
        for (x, y) in [(0, 0), (0, 29), (29, 0)] {
            for i in 0..9 {
                image[((y + i / 3) * 32 + x + i % 3) * 4 + 3] = 0
            }
        }
        assert_ne!(opaque, icon_fingerprint(32, 32, &image));
        assert!(is_likely_app_icon_impostor(32, 32, &image, true));
        assert!(is_likely_app_icon_impostor(32, 32, &image, false));
        assert!(is_likely_app_icon_impostor(32, 32, &image[..42], false));
        assert_eq!(fnv(b"hello"), 0xa430d84680aabd0b);
    }
    #[test]
    fn wic_downscales_synthetic_bmp_and_rejects_bad_bytes() {
        let _guard = ComMtaGuard::init_mta().unwrap();
        let w = 256_u32;
        let size = 54 + 3 * w * w;
        let mut image = vec![0; size as usize];
        image[..2].copy_from_slice(b"BM");
        for (offset, value) in [
            (2, size),
            (10, 54),
            (14, 40),
            (18, w),
            (22, w),
            (26, (24 << 16) | 1),
        ] {
            image[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        for p in image[54..].as_chunks_mut::<3>().0 {
            *p = [23, 74, 192];
        }
        let (w, h, b) = decode_art(&image).unwrap();
        assert_eq!((w, h), (128, 128));
        assert_eq!(&b[..4], &[23, 74, 192, 255]);
        assert!(!is_likely_app_icon_impostor(w, h, &b, true));
        assert!(decode_art(&image[..18]).is_none());
        assert!(decode_art(b"not an image").is_none());
    }

    #[test]
    fn worker_loop_handles_commands_and_stops_promptly_on_shutdown() {
        let (tx_cmd, rx_cmd) = mpsc::channel();
        let (tx_evt, rx_evt) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let loop_stop = Arc::clone(&stop);

        let mut handled_cmds = Vec::new();
        let mut refreshes = 0usize;

        tx_cmd.send(WorkerMsg::RefreshSession).unwrap();
        tx_cmd
            .send(WorkerMsg::Command(MediaCommand::TogglePlayPause))
            .unwrap();
        tx_cmd.send(WorkerMsg::RefreshPlayback).unwrap();
        tx_cmd.send(WorkerMsg::Shutdown).unwrap();
        tx_cmd.send(WorkerMsg::Command(MediaCommand::Next)).unwrap();

        run_worker_loop_with_handler(rx_cmd, loop_stop, tx_evt, |msg, _stop, tx| {
            (
                match msg {
                    WorkerMsg::Endpoint
                    | WorkerMsg::AudioSessions
                    | WorkerMsg::AudioState
                    | WorkerMsg::Deadline
                    | WorkerMsg::RefreshSession
                    | WorkerMsg::RefreshProperties
                    | WorkerMsg::RefreshPlayback => {
                        refreshes += 1;
                        let _ = tx.send(AppEvent::MediaUpdated(MediaState {
                            title: "T".to_string(),
                            has_session: true,
                            ..MediaState::default()
                        }));
                        true
                    }
                    WorkerMsg::Command(cmd) | WorkerMsg::Sleep(cmd) => {
                        handled_cmds.push(cmd);
                        true
                    }
                    WorkerMsg::Shutdown => false,
                },
                None,
            )
        });

        assert_eq!(refreshes, 2);
        assert_eq!(handled_cmds, vec![MediaCommand::TogglePlayPause]);
        assert!(rx_evt.try_recv().is_ok());
    }

    #[test]
    fn wait_with_stop_handles_completion_stop_and_timeout() {
        // Already completed returns immediately even when stop is true.
        let done_state = (Mutex::new(true), Condvar::new());
        let stop_true = AtomicBool::new(true);
        assert_eq!(
            wait_with_stop(
                &done_state,
                &stop_true,
                Duration::from_millis(500),
                Duration::from_millis(10)
            ),
            AsyncWaitOutcome::Completed
        );

        // Stop flag set mid-wait interrupts promptly before timeout.
        let stop_state = Arc::new((Mutex::new(false), Condvar::new()));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop_flag);
        let start = Instant::now();
        let setter = thread::spawn(move || {
            thread::sleep(Duration::from_millis(25));
            worker_stop.store(true, Ordering::Release);
        });
        let outcome = wait_with_stop(
            &stop_state,
            &stop_flag,
            Duration::from_secs(2),
            Duration::from_millis(10),
        );
        setter.join().unwrap();
        assert_eq!(outcome, AsyncWaitOutcome::Cancelled);
        assert!(start.elapsed() < Duration::from_millis(500));

        // Unsignaled operation times out promptly at deadline.
        let hang_state = (Mutex::new(false), Condvar::new());
        let stop_false = AtomicBool::new(false);
        let hang_start = Instant::now();
        assert_eq!(
            wait_with_stop(
                &hang_state,
                &stop_false,
                Duration::from_millis(40),
                Duration::from_millis(10)
            ),
            AsyncWaitOutcome::TimedOut
        );
        assert!(hang_start.elapsed() >= Duration::from_millis(35));

        // Background completion wakes Condvar and returns Completed.
        let wake_state = Arc::new((Mutex::new(false), Condvar::new()));
        let wake_clone = Arc::clone(&wake_state);
        let waker = thread::spawn(move || {
            thread::sleep(Duration::from_millis(15));
            let (lock, cv) = &*wake_clone;
            *lock.lock().unwrap() = true;
            cv.notify_all();
        });
        assert_eq!(
            wait_with_stop(
                &wake_state,
                &stop_false,
                Duration::from_secs(1),
                Duration::from_millis(200)
            ),
            AsyncWaitOutcome::Completed
        );
        waker.join().unwrap();
    }

    #[test]
    fn com_mta_guard_accepts_ok_and_rejects_failure_hresults() {
        assert!(check_com_init_hresult(HRESULT(0)).is_ok()); // S_OK
        assert!(check_com_init_hresult(HRESULT(1)).is_ok()); // S_FALSE
        let rpc_changed = HRESULT(0x8001_0106u32 as i32); // RPC_E_CHANGED_MODE
        let err = check_com_init_hresult(rpc_changed).expect_err("expected COM error");
        assert_eq!(err.code(), rpc_changed);

        // Verify real thread conflict: initializing STA then attempting MTA returns Err cleanly.
        let code = thread::spawn(|| {
            use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;
            let sta_hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let mta_res = ComMtaGuard::init_mta();
            if sta_hr.is_ok() {
                unsafe { CoUninitialize() };
            }
            mta_res.err().map(|e| e.code())
        })
        .join()
        .unwrap();
        assert_eq!(code, Some(rpc_changed));
    }

    #[test]
    fn strips_browser_identity_without_losing_track_names() {
        for s in [
            "Brave.UserData.Profile42",
            "MSEdge",
            "Chrome",
            "firefox.exe",
            "Google Chrome",
            "Microsoft Edge",
            "Microsoft.MicrosoftEdge_8wekyb3d8bbwe!MicrosoftEdge",
            "Brave Browser",
            "Chrome.Profile 2",
            "Mozilla Firefox",
        ] {
            assert_eq!(clean(s), "", "{s}");
            assert_eq!(clean(&format!("Artist — {s}")), "Artist");
        }
        assert_eq!(clean("  Ω – Title | YouTube - Google Chrome"), "Ω – Title");
        assert_eq!(clean("Brave New World"), "Brave New World");
        assert_eq!(clean("Chromeo"), "Chromeo");
        assert_eq!(clean("A Tune — Chromeo"), "A Tune — Chromeo");
        assert_eq!(clean("Track — YouTube Music | Firefox"), "Track");
        assert_eq!(clean("BraveSoftware.Brave-Browser"), "");
    }
}
