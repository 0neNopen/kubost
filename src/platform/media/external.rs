//! Event subscriptions live on the media MTA. Callbacks only enqueue work.
use super::{send_worker_msg, MediaCommand, MediaState, WorkerMsg};
use std::{
    sync::{mpsc::Sender, Arc, Mutex},
    time::{Duration, Instant},
};
use windows::{
    core::{implement, Interface, Ref, Result, BOOL, GUID, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, PROPERTYKEY, RECT, S_FALSE, WPARAM},
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
            Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST},
        },
        Media::Audio::{Endpoints::IAudioMeterInformation, *},
        System::{
            Com::{CoCreateInstance, CLSCTX_ALL},
            Diagnostics::ToolHelp::*,
            SystemServices::{
                APPCOMMAND_MEDIA_NEXTTRACK, APPCOMMAND_MEDIA_PLAY_PAUSE,
                APPCOMMAND_MEDIA_PREVIOUSTRACK,
            },
        },
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
type SenderRef = Arc<Mutex<Sender<WorkerMsg>>>;
const PLAYERS: &[&str] = &[
    "vlc media player",
    "vlc",
    "foobar2000",
    "aimp",
    "aimp5",
    "musicbee",
    "winamp",
    "mediamonkey",
    "dopamine",
    "groove music",
    "auvalys",
];
fn process_name(name: &str) -> String {
    let name = name.trim().to_ascii_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_owned()
}
fn excluded(name: &str) -> bool {
    matches!(
        name,
        "" | "kubost"
            | "explorer"
            | "shellexperiencehost"
            | "searchhost"
            | "audiodg"
            | "svchost"
            | "system"
            | "applicationframehost"
            | "startmenuexperiencehost"
            | "runtimebroker"
            | "textinputhost"
            | "discord"
            | "discordcanary"
            | "discordptb"
            | "teams"
            | "ms-teams"
            | "zoom"
            | "slack"
            | "skype"
            | "obs64"
            | "brave"
            | "chrome"
            | "msedge"
            | "msedgewebview2"
            | "firefox"
            | "opera"
            | "vivaldi"
            | "arc"
            | "code"
            | "devenv"
            | "antigravity"
            | "codex"
            | "notepad"
            | "winword"
            | "excel"
            | "powershell"
            | "pwsh"
            | "windowsterminal"
    )
}
/// Hyphens are ambiguous. Prefer the common artist-first convention for
/// desktop players, then allow the enrichment worker one reversed match.
pub fn parse_external_media_title(exe: &str, caption: &str) -> Option<(String, String)> {
    let app = process_name(exe);
    if excluded(&app)
        || caption.len() > 512
        || caption.contains(['\\', '/', '@'])
        || caption.chars().any(char::is_control)
    {
        return None;
    }
    let cleaned = crate::core::agents::clean(caption, 512);
    let mut s = cleaned.trim();
    let player = |v: &str| PLAYERS.iter().any(|p| v.eq_ignore_ascii_case(p));
    let recognized = player(&app);
    for sep in [" - ", " | ", " — ", " – "] {
        if let Some((rest, tail)) = s.rsplit_once(sep) {
            if player(tail.trim()) || tail.trim().eq_ignore_ascii_case(&app) {
                s = rest.trim();
                break;
            }
        }
    }
    let valid = |v: &str| {
        let lower = v.to_ascii_lowercase();
        !v.is_empty()
            && v.chars().any(char::is_alphanumeric)
            && !player(v)
            && lower != app
            && !matches!(
                lower.as_str(),
                "home"
                    | "settings"
                    | "library"
                    | "queue"
                    | "preferences"
                    | "paused"
                    | "now playing"
                    | "unknown"
                    | "untitled"
                    | "playlist"
                    | "downloads"
                    | "new tab"
            )
    };
    if !valid(s) {
        return None;
    }
    for sep in [" — ", " – ", " - ", ", "] {
        let split = if sep == ", " {
            s.rsplit_once(sep)
        } else {
            s.split_once(sep)
        };
        if let Some((left, right)) = split {
            let (a, b) = (left.trim(), right.trim());
            if !valid(a) || !valid(b) {
                return None;
            }
            return Some(if sep == " - " {
                (b.to_owned(), a.to_owned())
            } else {
                (a.to_owned(), b.to_owned())
            });
        }
    }
    (recognized && !s.ends_with(['-', ',', '|', '—', '–'])).then(|| (s.into(), String::new()))
}

// Snapshot executable basenames only on session discovery. No process handle.
fn executable(pid: u32) -> Option<String> {
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snapshot, &mut entry);
        while ok.is_ok() && entry.th32ProcessID != pid {
            ok = Process32NextW(snapshot, &mut entry)
        }
        let _ = CloseHandle(snapshot);
        ok.ok()?;
        let n = entry.szExeFile.iter().position(|x| *x == 0)?;
        Some(process_name(&String::from_utf16_lossy(
            &entry.szExeFile[..n],
        )))
    }
}
#[derive(Clone, Copy, PartialEq)]
struct Player {
    pid: u32,
    hwnd: HWND,
}
impl Player {
    fn owns(self) -> bool {
        let mut owner = 0;
        unsafe {
            GetWindowThreadProcessId(self.hwnd, Some(&mut owner));
        }
        owner == self.pid && owner != 0
    }
    fn dispatch(self, cmd: MediaCommand) {
        if !self.owns() {
            return;
        }
        let (app, key) = match cmd {
            MediaCommand::TogglePlayPause => (APPCOMMAND_MEDIA_PLAY_PAUSE, VK_MEDIA_PLAY_PAUSE),
            MediaCommand::Previous => (APPCOMMAND_MEDIA_PREVIOUSTRACK, VK_MEDIA_PREV_TRACK),
            MediaCommand::Next => (APPCOMMAND_MEDIA_NEXTTRACK, VK_MEDIA_NEXT_TRACK),
        };
        unsafe {
            if PostMessageW(
                Some(self.hwnd),
                WM_APPCOMMAND,
                WPARAM(self.hwnd.0 as usize),
                LPARAM((app.0 as isize) << 16),
            )
            .is_ok()
            {
                return;
            }
            // Never broadcast a second toggle after a queued message, or
            // redirect input to an unrelated foreground window.
            if GetForegroundWindow() != self.hwnd || !self.owns() {
                return;
            }
            let inputs = [KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP].map(|flags| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: key,
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            });
            SendInput(&inputs, size_of::<INPUT>() as i32);
        }
    }
}
struct Search<'a> {
    pid: u32,
    exe: &'a str,
    found: Option<(Player, MediaState)>,
}
unsafe extern "system" fn visit(hwnd: HWND, param: LPARAM) -> BOOL {
    let s = &mut *(param.0 as *mut Search<'_>);
    let player = Player { pid: s.pid, hwnd };
    if !player.owns()
        || !IsWindowVisible(hwnd).as_bool()
        || GetWindow(hwnd, GW_OWNER).is_ok()
        || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0
    {
        return BOOL(1);
    }
    let mut hidden = 0u32;
    let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&mut hidden as *mut u32).cast(), 4);
    if hidden != 0 {
        return BOOL(1);
    }
    let mut rect = RECT::default();
    let mut screen = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
    if (style & WS_CAPTION.0) != WS_CAPTION.0
        && GetWindowRect(hwnd, &mut rect).is_ok()
        && GetMonitorInfoW(
            MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
            &mut screen,
        )
        .as_bool()
    {
        let m = screen.rcMonitor;
        if rect.left <= m.left
            && rect.top <= m.top
            && rect.right >= m.right
            && rect.bottom >= m.bottom
        {
            return BOOL(1);
        }
    }
    let mut title = [0u16; 514];
    let n = GetWindowTextW(hwnd, &mut title) as usize;
    if n > 0 && n < 513 {
        if let Some((title, artist)) =
            parse_external_media_title(s.exe, &String::from_utf16_lossy(&title[..n]))
        {
            s.found = Some((
                player,
                MediaState {
                    title,
                    artist,
                    external: true,
                    has_session: true,
                    is_playing: true,
                    ..Default::default()
                },
            ));
            return BOOL(0);
        }
    }
    BOOL(1)
}
fn identify(pid: u32, exe: &str) -> Option<(Player, MediaState)> {
    let mut s = Search {
        pid,
        exe,
        found: None,
    };
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut s as *mut _ as isize));
    }
    s.found
}

#[implement(IAudioSessionNotification, IAudioSessionEvents, IMMNotificationClient)]
struct Events(SenderRef);
impl IAudioSessionNotification_Impl for Events_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        send_worker_msg(&self.0, WorkerMsg::AudioSessions);
        Ok(())
    }
}
impl IMMNotificationClient_Impl for Events_Impl {
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eConsole {
            send_worker_msg(&self.0, WorkerMsg::Endpoint)
        }
        Ok(())
    }
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}
impl IAudioSessionEvents_Impl for Events_Impl {
    fn OnStateChanged(&self, state: AudioSessionState) -> Result<()> {
        send_worker_msg(
            &self.0,
            if state == AudioSessionStateExpired {
                WorkerMsg::AudioSessions
            } else {
                WorkerMsg::AudioState
            },
        );
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        send_worker_msg(&self.0, WorkerMsg::AudioState);
        Ok(())
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        send_worker_msg(&self.0, WorkerMsg::AudioSessions);
        Ok(())
    }
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
}
fn candidate(pid: u32, own: u32, system_status: windows::core::HRESULT) -> bool {
    pid != 0 && pid != own && system_status == S_FALSE
}
fn rendering(state: AudioSessionState, muted: bool) -> bool {
    state == AudioSessionStateActive && !muted
}
fn audible_peak(peak: f32) -> bool {
    peak > 0.001 && peak.is_finite()
}
// Some players start rendering before updating the caption. Give the UI
// two more samples, then sleep until a state or session notification.
#[derive(Default)]
struct CaptionGrace(Option<Instant>);
impl CaptionGrace {
    fn pending(&mut self, now: Instant) -> bool {
        now < *self.0.get_or_insert_with(|| now + Duration::from_secs(2))
    }
}
struct Stream {
    grace: CaptionGrace,
    session: IAudioSessionControl,
    meter: IAudioMeterInformation,
    volume: ISimpleAudioVolume,
    events: IAudioSessionEvents,
    pid: u32,
    exe: String,
}
impl Drop for Stream {
    fn drop(&mut self) {
        unsafe {
            let _ = self
                .session
                .UnregisterAudioSessionNotification(&self.events);
        }
    }
}
impl Stream {
    fn watch(session: IAudioSessionControl, events: &IAudioSessionEvents) -> Option<Self> {
        unsafe {
            let info: IAudioSessionControl2 = session.cast().ok()?;
            let pid = info.GetProcessId().ok()?;
            if !candidate(pid, std::process::id(), info.IsSystemSoundsSession())
                || session.GetState().ok()? == AudioSessionStateExpired
            {
                return None;
            }
            let exe = executable(pid)?;
            if excluded(&exe) {
                return None;
            }
            let meter = session.cast().ok()?;
            let volume = session.cast().ok()?;
            session.RegisterAudioSessionNotification(events).ok()?;
            Some(Self {
                grace: CaptionGrace::default(),
                session,
                meter,
                volume,
                events: events.clone(),
                pid,
                exe,
            })
        }
    }
    fn active(&self) -> bool {
        unsafe {
            self.session.GetState().is_ok_and(|state| {
                self.volume
                    .GetMute()
                    .is_ok_and(|m| rendering(state, m.as_bool()))
            })
        }
    }
}
struct Endpoint {
    manager: IAudioSessionManager2,
    notify: IAudioSessionNotification,
    streams: Vec<Stream>,
}
impl Drop for Endpoint {
    fn drop(&mut self) {
        unsafe {
            let _ = self.manager.UnregisterSessionNotification(&self.notify);
        }
    }
}
impl Endpoint {
    fn open(devices: &IMMDeviceEnumerator, notify: &IAudioSessionNotification) -> Result<Self> {
        unsafe {
            let manager: IAudioSessionManager2 = devices
                .GetDefaultAudioEndpoint(eRender, eConsole)?
                .Activate(CLSCTX_ALL, None)?;
            manager.RegisterSessionNotification(notify)?;
            Ok(Self {
                manager,
                notify: notify.clone(),
                streams: vec![],
            })
        }
    }
    fn reload(&mut self) -> Result<()> {
        unsafe {
            let list = self.manager.GetSessionEnumerator()?;
            let count = list.GetCount()?;
            let events = self.notify.cast()?;
            self.streams.clear();
            for i in 0..count {
                if let Some(s) = list
                    .GetSession(i)
                    .ok()
                    .and_then(|s| Stream::watch(s, &events))
                {
                    self.streams.push(s)
                }
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Activity {
    until: Option<Instant>,
}
impl Activity {
    fn sample(&mut self, now: Instant, audible: bool, active: bool) -> (bool, Option<Instant>) {
        if audible {
            self.until = Some(now + Duration::from_secs(2))
        }
        self.until = self.until.filter(|&t| t > now);
        let check = active.then(|| now + Duration::from_secs(1));
        (
            self.until.is_some(),
            check.into_iter().chain(self.until).min(),
        )
    }
}
pub(super) struct Monitor {
    devices: IMMDeviceEnumerator,
    notifications: IMMNotificationClient,
    endpoint: Option<Endpoint>,
    selected: Option<(Player, MediaState)>,
    activity: Activity,
    pub(super) next: Option<Instant>,
}
impl Monitor {
    pub(super) fn new(tx: &SenderRef) -> Result<Self> {
        let devices: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
        let notifications: IMMNotificationClient = Events(tx.clone()).into();
        unsafe { devices.RegisterEndpointNotificationCallback(&notifications)? }
        let mut observer = Self {
            devices,
            notifications,
            endpoint: None,
            selected: None,
            activity: Activity::default(),
            next: None,
        };
        observer.connect();
        Ok(observer)
    }
    pub(super) fn connect(&mut self) {
        self.endpoint = None;
        self.selected = None;
        self.activity = Activity::default();
        self.endpoint = self
            .notifications
            .cast()
            .ok()
            .and_then(|n| Endpoint::open(&self.devices, &n).ok());
        self.reload()
    }
    pub(super) fn reload(&mut self) {
        if let Some(endpoint) = &mut self.endpoint {
            if endpoint.reload().is_err() {
                endpoint.streams.clear()
            }
        }
    }
    pub(super) fn sample(&mut self) -> Option<MediaState> {
        let streams = self
            .endpoint
            .as_mut()
            .map_or(&mut [][..], |e| e.streams.as_mut_slice());
        let mut active = false;
        let mut audible = None;
        let now = Instant::now();
        for stream in streams.iter_mut() {
            if !stream.active() {
                stream.grace = CaptionGrace::default();
                continue;
            }
            let Some(candidate) = identify(stream.pid, &stream.exe) else {
                active |= stream.grace.pending(now);
                continue;
            };
            stream.grace = CaptionGrace::default();
            active = true;
            let peak = unsafe { stream.meter.GetPeakValue() }.unwrap_or_default();
            if audible_peak(peak) {
                let current = self.selected.as_ref().is_some_and(|v| v.0 == candidate.0);
                if current || audible.is_none() {
                    audible = Some(candidate)
                }
                if current {
                    break;
                }
            }
        }
        let (playing, next) = self
            .activity
            .sample(Instant::now(), audible.is_some(), active);
        self.next = next;
        if let Some(now) = audible {
            self.selected = Some(now)
        }
        let (target, state) = self.selected.as_mut()?;
        if !target.owns() || (!playing && !streams.iter().any(|s| s.pid == target.pid)) {
            self.selected = None;
            return None;
        }
        state.is_playing = playing;
        Some(state.clone())
    }
    pub(super) fn command(&self, cmd: MediaCommand, sleep: bool) {
        if let Some((target, state)) = &self.selected {
            if !sleep
                || (state.is_playing
                    && self.endpoint.as_ref().is_some_and(|e| {
                        e.streams.iter().any(|s| {
                            s.pid == target.pid
                                && s.active()
                                && unsafe { s.meter.GetPeakValue() }.is_ok_and(audible_peak)
                        })
                    }))
            {
                target.dispatch(cmd)
            }
        }
    }
}
impl Drop for Monitor {
    fn drop(&mut self) {
        unsafe {
            let _ = self
                .devices
                .UnregisterEndpointNotificationCallback(&self.notifications);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn title_formats_and_player_suffixes() {
        for (app, caption, title, artist) in [
            (
                "Auvalys.exe",
                "Terbuang Dalam Waktu, Barasuara",
                "Terbuang Dalam Waktu",
                "Barasuara",
            ),
            (
                "Player",
                "Barasuara - Terbuang Dalam Waktu",
                "Terbuang Dalam Waktu",
                "Barasuara",
            ),
            (
                "VLC.exe",
                "Artist - Song - VLC media player",
                "Song",
                "Artist",
            ),
            (
                "foobar2000.exe",
                "Song — Artist - foobar2000",
                "Song",
                "Artist",
            ),
            ("Player", "Song – Artist", "Song", "Artist"),
            (
                "Player",
                "Here, There, Artist | AUVALYS",
                "Here, There",
                "Artist",
            ),
            ("Player", "Song, Artist - Auvalys", "Song", "Artist"),
            (
                "vlc",
                "Untitled Track - VLC media player",
                "Untitled Track",
                "",
            ),
        ] {
            assert_eq!(
                parse_external_media_title(app, caption),
                Some((title.into(), artist.into()))
            )
        }
        for suffix in PLAYERS {
            assert_eq!(
                parse_external_media_title("Player", &format!("Song, Artist - {suffix}")),
                Some(("Song".into(), "Artist".into()))
            );
        }
    }
    #[test]
    fn rejects_generic_private_and_unrelated_titles() {
        for name in [
            "Auvalys",
            "VLC media player",
            "foobar2000",
            "Settings",
            "Home",
            "Home - AIMP",
            "C:\\private.mp3",
            "https://invalid",
            "Song - ",
            "\nUnknown",
            "Brief - Settings",
        ] {
            assert!(parse_external_media_title("vlc", name).is_none(), "{name}");
        }
        for app in [
            "explorer",
            "ShellExperienceHost",
            "SearchHost",
            "audiodg",
            "svchost",
            "discord",
            "teams",
            "zoom",
            "slack",
            "skype",
            "obs64",
            "brave",
            "Chrome",
            "msedge",
            "firefox",
            "opera",
            "vivaldi",
            "arc",
            "code",
            "devenv",
            "antigravity",
            "codex",
            "kubost",
        ] {
            assert!(parse_external_media_title(&format!("{app}.exe"), "Song, Artist").is_none())
        }
        assert!(parse_external_media_title("player", "Just a window").is_none());
    }
    #[test]
    fn endpoint_eligibility_and_peak_threshold() {
        use windows::Win32::Foundation::{E_FAIL, S_OK};
        assert!(candidate(10, 11, S_FALSE));
        assert!(!candidate(10, 10, S_FALSE));
        assert!(!candidate(0, 10, S_FALSE));
        assert!(!candidate(10, 11, S_OK));
        assert!(!candidate(10, 11, E_FAIL));
        assert!(rendering(AudioSessionStateActive, false));
        assert!(!rendering(AudioSessionStateActive, true));
        assert!(!rendering(AudioSessionStateInactive, false));
        assert!(!rendering(AudioSessionStateExpired, false));
        assert!(audible_peak(0.0011));
        assert!(!audible_peak(0.001));
        assert!(!audible_peak(f32::NAN));
    }
    #[test]
    fn delayed_title_gets_two_more_samples_without_endless_discovery() {
        let mut grace = CaptionGrace::default();
        let now = Instant::now();
        assert!(grace.pending(now));
        assert!(grace.pending(now + Duration::from_secs(1)));
        assert!(!grace.pending(now + Duration::from_secs(2)));
        assert!(!grace.pending(now + Duration::from_secs(3)));
    }
    #[test]
    fn inactive_endpoint_keeps_only_one_silence_deadline() {
        let now = Instant::now();
        let mut a = Activity::default();
        assert_eq!(a.sample(now, false, false), (false, None));
        assert_eq!(
            a.sample(now, true, true),
            (true, Some(now + Duration::from_secs(1)))
        );
        let end = now + Duration::from_secs(2);
        assert_eq!(
            a.sample(now + Duration::from_millis(1999), false, false),
            (true, Some(end))
        );
        assert_eq!(a.sample(end, false, false), (false, None));
        assert_eq!(
            a.sample(end, false, true),
            (false, Some(end + Duration::from_secs(1)))
        );
    }
}
