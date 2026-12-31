use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::core::{Error, Interface, Result as WinResult, RuntimeType, HRESULT};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Imaging::{
    BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform,
    ColorManagementMode, ExifOrientationMode,
};
use windows::Media::Control::{
    CurrentSessionChangedEventArgs, GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus, MediaPropertiesChangedEventArgs,
    PlaybackInfoChangedEventArgs,
};
use windows::Storage::Streams::{
    IRandomAccessStream, IRandomAccessStreamReference, IRandomAccessStreamWithContentType,
};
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

struct ComMtaGuard;

impl ComMtaGuard {
    fn init_mta() -> WinResult<Self> {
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
    session_changed_token: i64,
}

impl Drop for ManagerSubscription {
    fn drop(&mut self) {
        let _ = self
            .manager
            .RemoveCurrentSessionChanged(self.session_changed_token);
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
    RefreshSession,
    RefreshProperties,
    RefreshPlayback,
    Command(MediaCommand),
    Shutdown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TrackIdentity {
    source_app_id: String,
    title: String,
    artist: String,
}

#[derive(Debug, Default)]
struct TrackThumbnailCache {
    current_track: Option<TrackIdentity>,
    current_key: Option<String>,
    seq: u64,
}

impl TrackThumbnailCache {
    fn needs_thumbnail_decode(&self, track: &TrackIdentity, allow_retry: bool) -> bool {
        if self.current_track.as_ref() != Some(track) {
            true
        } else {
            self.current_key.is_none() && allow_retry
        }
    }

    fn begin_track(&mut self, track: TrackIdentity) {
        if self.current_track.as_ref() != Some(&track) {
            self.current_track = Some(track);
            self.current_key = None;
        }
    }

    fn record_decoded(&mut self, track: TrackIdentity) -> String {
        self.seq = self.seq.saturating_add(1);
        let key = format!("media:thumb:{}", self.seq);
        self.current_track = Some(track);
        self.current_key = Some(key.clone());
        key
    }

    fn current_key(&self) -> Option<&str> {
        self.current_key.as_deref()
    }

    fn clear_session(&mut self) {
        self.current_track = None;
        self.current_key = None;
    }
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

fn post_wake(hwnd: HWND) {
    if !hwnd.0.is_null() {
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_APP_WAKE, WPARAM(0), LPARAM(0));
        }
    }
}

fn send_event(tx: &Sender<AppEvent>, hwnd: HWND, event: AppEvent) -> bool {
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

fn decode_thumbnail(
    thumb_ref: &IRandomAccessStreamReference,
    stop: &AtomicBool,
) -> Option<(u32, u32, Vec<u8>)> {
    let stream_op = thumb_ref.OpenReadAsync().ok()?;
    let stream = wait_async_op(&stream_op, stop, ASYNC_OP_TIMEOUT)?;
    let decoded = decode_thumbnail_stream(&stream, stop);
    let _ = stream.Close();
    decoded
}

fn decode_thumbnail_stream(
    stream: &IRandomAccessStreamWithContentType,
    stop: &AtomicBool,
) -> Option<(u32, u32, Vec<u8>)> {
    let ras: IRandomAccessStream = stream.cast().ok()?;
    let decoder_op = BitmapDecoder::CreateAsync(&ras).ok()?;
    let decoder = wait_async_op(&decoder_op, stop, ASYNC_OP_TIMEOUT)?;

    let raw_w = decoder.PixelWidth().ok()?;
    let raw_h = decoder.PixelHeight().ok()?;
    let (scale_w, scale_h) = compute_thumbnail_dimensions(raw_w, raw_h, MAX_THUMBNAIL_DIM)?;

    let swapped = match (decoder.OrientedPixelWidth(), decoder.OrientedPixelHeight()) {
        (Ok(ow), Ok(oh)) => ow == raw_h && oh == raw_w && raw_w != raw_h,
        _ => false,
    };
    let (out_w, out_h) = if swapped {
        (scale_h, scale_w)
    } else {
        (scale_w, scale_h)
    };

    let transform = BitmapTransform::new().ok()?;
    if (scale_w, scale_h) != (raw_w, raw_h) {
        transform.SetScaledWidth(scale_w).ok()?;
        transform.SetScaledHeight(scale_h).ok()?;
        transform
            .SetInterpolationMode(BitmapInterpolationMode::Fant)
            .ok()?;
    }

    let pixel_op = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &transform,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )
        .ok()?;
    let pixel_provider = wait_async_op(&pixel_op, stop, ASYNC_OP_TIMEOUT)?;

    let pixel_array = pixel_provider.DetachPixelData().ok()?;
    let expected_len = (out_w as usize)
        .checked_mul(out_h as usize)?
        .checked_mul(4)?;
    let pixels = pixel_array.as_slice();
    if pixels.len() != expected_len {
        return None;
    }

    Some((out_w, out_h, pixels.to_vec()))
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
        send_worker_msg(&playback_tx, WorkerMsg::RefreshPlayback);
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

struct MediaRuntime {
    manager: GlobalSystemMediaTransportControlsSessionManager,
    session_sub: Option<SessionSubscription>,
    thumb_cache: TrackThumbnailCache,
    last_state: MediaState,
    hwnd: HWND,
}

impl MediaRuntime {
    fn new(manager: GlobalSystemMediaTransportControlsSessionManager, hwnd: HWND) -> Self {
        Self {
            manager,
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
        let next_session = self.manager.GetCurrentSession().ok();
        match (&self.session_sub, &next_session) {
            (Some(existing), Some(next)) if existing.session == *next => {
                return self.refresh_properties(stop, tx);
            }
            (None, None) => {
                return self.emit_if_changed(tx, MediaState::default());
            }
            _ => {}
        }

        // Unregister old session handlers before subscribing to the new session.
        self.session_sub = None;
        self.thumb_cache.clear_session();
        self.last_state.thumbnail_key = None;

        let Some(session) = next_session else {
            return self.emit_if_changed(tx, MediaState::default());
        };

        match subscribe_session(session, tx_cmd) {
            Ok(sub) => {
                self.session_sub = Some(sub);
                self.refresh_properties(stop, tx)
            }
            Err(err) => {
                tracing::debug!(?err, "failed to subscribe to SMTC session events");
                self.emit_if_changed(tx, MediaState::default())
            }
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

        let should_decode = self.thumb_cache.needs_thumbnail_decode(&identity, true);
        self.thumb_cache.begin_track(identity.clone());
        if should_decode {
            if let Ok(thumb_ref) = props.Thumbnail() {
                if let Some((width, height, bgra)) = decode_thumbnail(&thumb_ref, stop) {
                    if stop.load(Ordering::Acquire) {
                        return false;
                    }
                    let key = self.thumb_cache.record_decoded(identity);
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
                } else if stop.load(Ordering::Acquire) {
                    return false;
                }
            }
        }

        let next = MediaState {
            title: clean(&title),
            artist: clean(&artist),
            timeline: timeline(&session),
            is_playing,
            has_session: true,
            thumbnail_key: self.thumb_cache.current_key().map(str::to_string),
        };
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
    F: FnMut(WorkerMsg, &AtomicBool, &Sender<AppEvent>) -> bool,
{
    while let Ok(msg) = rx_cmd.recv() {
        if stop.load(Ordering::Acquire) || matches!(msg, WorkerMsg::Shutdown) {
            return;
        }
        if !on_msg(msg, &stop, &tx) {
            return;
        }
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

    let manager_op = match GlobalSystemMediaTransportControlsSessionManager::RequestAsync() {
        Ok(op) => op,
        Err(err) => {
            tracing::warn!(?err, "failed to request SMTC session manager");
            return;
        }
    };
    let Some(manager) = wait_async_op(&manager_op, &stop, ASYNC_OP_TIMEOUT) else {
        if !stop.load(Ordering::Acquire) {
            tracing::warn!("timed out or failed acquiring SMTC session manager");
        }
        return;
    };
    if stop.load(Ordering::Acquire) {
        return;
    }

    let session_tx = Arc::clone(&tx_cmd);
    let session_handler = TypedEventHandler::<
        GlobalSystemMediaTransportControlsSessionManager,
        CurrentSessionChangedEventArgs,
    >::new(move |_sender, _args| {
        send_worker_msg(&session_tx, WorkerMsg::RefreshSession);
        Ok(())
    });
    let session_changed_token = match manager.CurrentSessionChanged(&session_handler) {
        Ok(token) => token,
        Err(err) => {
            tracing::warn!(?err, "failed to subscribe to CurrentSessionChanged");
            return;
        }
    };
    let _manager_sub = ManagerSubscription {
        manager: manager.clone(),
        session_changed_token,
    };

    let mut runtime = MediaRuntime::new(manager, hwnd);
    if !runtime.refresh_session(&tx_cmd, &stop, &tx) {
        return;
    }

    run_worker_loop_with_handler(rx_cmd, stop, tx, |msg, stop, tx| match msg {
        WorkerMsg::RefreshSession => runtime.refresh_session(&tx_cmd, stop, tx),
        WorkerMsg::RefreshProperties => runtime.refresh_properties(stop, tx),
        WorkerMsg::RefreshPlayback => runtime.refresh_playback(stop, tx),
        WorkerMsg::Command(cmd) => {
            runtime.send_command(cmd);
            true
        }
        WorkerMsg::Shutdown => false,
    });
}

/// Background MTA WinRT worker monitoring Windows SMTC media sessions, decoding
/// album-art thumbnails to premultiplied BGRA8, and dispatching playback commands.
pub struct MediaWorker {
    tx_cmd: Option<Arc<Mutex<Sender<WorkerMsg>>>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl MediaWorker {
    /// Spawns the background SMTC listener thread. Dropping the returned handle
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

    /// Dispatches a playback control command to the active SMTC session, if any.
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
    let duration = p.EndTime().ok()?.Duration.checked_sub(start)? / 10_000_000;
    if !(1..=604800).contains(&duration) {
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
            if (0..=duration * 10_000_000).contains(&delta) {
                let rate = session
                    .GetPlaybackInfo()
                    .and_then(|info| info.PlaybackRate())
                    .and_then(|r| r.Value())
                    .unwrap_or(1.);
                ticks = ticks.saturating_add((delta as f64 * rate) as i64);
            }
        }
    }
    Some((
        (ticks / 10_000_000).clamp(0, duration) as u64,
        duration as u64,
    ))
}
#[cfg(test)]
mod tests {
    use super::*;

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
    fn track_thumbnail_cache_reuses_key_for_same_track_and_bumps_on_change() {
        let mut cache = TrackThumbnailCache::default();
        let track_a = TrackIdentity {
            source_app_id: "Spotify.exe".to_string(),
            title: "Song A".to_string(),
            artist: "Artist A".to_string(),
        };
        let track_b = TrackIdentity {
            source_app_id: "Spotify.exe".to_string(),
            title: "Song B".to_string(),
            artist: "Artist A".to_string(),
        };

        assert!(cache.needs_thumbnail_decode(&track_a, true));
        let key1 = cache.record_decoded(track_a.clone());
        assert_eq!(key1, "media:thumb:1");
        assert!(!cache.needs_thumbnail_decode(&track_a, false));
        assert!(!cache.needs_thumbnail_decode(&track_a, true));
        assert_eq!(cache.current_key(), Some("media:thumb:1"));

        // Switching to a new track invalidates previous art before decoding finishes.
        assert!(cache.needs_thumbnail_decode(&track_b, true));
        cache.begin_track(track_b.clone());
        assert_eq!(cache.current_key(), None);
        let key2 = cache.record_decoded(track_b.clone());
        assert_eq!(key2, "media:thumb:2");

        // Clearing session clears track and key without resetting sequence counter.
        cache.clear_session();
        assert_eq!(cache.current_key(), None);
        assert!(cache.needs_thumbnail_decode(&track_a, true));
        let key3 = cache.record_decoded(track_a);
        assert_eq!(key3, "media:thumb:3");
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

        run_worker_loop_with_handler(rx_cmd, loop_stop, tx_evt, |msg, _stop, tx| match msg {
            WorkerMsg::RefreshSession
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
            WorkerMsg::Command(cmd) => {
                handled_cmds.push(cmd);
                true
            }
            WorkerMsg::Shutdown => false,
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
