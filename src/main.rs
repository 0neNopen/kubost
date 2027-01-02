#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use kubost::{
    config::{self, Config},
    core::{
        agents::Message,
        events::{AppEvent, TrayCommand},
        live::Hardware,
        state::{Mode, Share, ShareMode, Tab},
    },
    platform::{
        agents,
        drag_drop::{register_drop_target, start_file_drag_out, DropTargetGuard},
        enrichment::Enrichment,
        hardware,
        icons::IconWorker,
        location::{self, SkyWorker},
        media::MediaWorker,
        qr_transfer::Transfer,
        system::{self, MonitorWatch, Status, MONITOR_CHANGED},
        tray::{self, TrayIcon},
        window::{self, TRAY_ACTION},
    },
    shelf_store::Shelf,
    ui::{
        layout::{self, Hit},
        ribbon::Ribbon,
        settings_window::{Action, ControlPanel, Page, View},
    },
};
use std::{
    path::PathBuf,
    sync::mpsc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    core::{w, Result},
    Win32::{
        Foundation::*,
        System::SystemServices::{MK_CONTROL, MK_LBUTTON},
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, ReleaseCapture, SetCapture, VK_ESCAPE},
            WindowsAndMessaging::*,
        },
    },
};

struct Press {
    target: Hit,
    start_px: (f32, f32),
    path: Option<PathBuf>,
    ctrl: bool,
}
impl Press {
    fn released(self, shelf: &Shelf, hit: Option<Hit>) -> Option<Hit> {
        if hit != Some(self.target) || self.path.as_ref() != card_path(shelf, self.target) {
            return None;
        }
        match self.target {
            Hit::Card(i) if self.ctrl => Some(Hit::Check(i)),
            Hit::Card(i) if shelf.selected(i) => None,
            other => Some(other),
        }
    }
}
fn card_path(shelf: &Shelf, hit: Hit) -> Option<&PathBuf> {
    match hit {
        Hit::Card(i) | Hit::Check(i) | Hit::Remove(i) => shelf.entries.get(i).map(|e| &e.path),
        _ => None,
    }
}
fn shelf_escape(shelf: &mut Shelf) -> bool {
    let dismiss = shelf.selection_count() == 0;
    shelf.deselect_all();
    dismiss
}
#[derive(Default)]
struct Wheel {
    horizontal: i32,
    vertical: i32,
}
impl Wheel {
    fn steps(&mut self, horizontal: bool, delta: i16) -> isize {
        let total = if horizontal {
            &mut self.horizontal
        } else {
            &mut self.vertical
        };
        *total += if horizontal {
            i32::from(delta)
        } else {
            -i32::from(delta)
        };
        let steps = *total / 120;
        *total %= 120;
        steps as isize
    }
}
#[cfg(not(test))]
fn copy_text(hwnd: HWND, text: &str) -> bool {
    use windows::Win32::System::{DataExchange::*, Memory::*, Ole::CF_UNICODETEXT};
    let data: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2) else {
            return false;
        };
        let buffer = GlobalLock(mem);
        if buffer.is_null() {
            let _ = GlobalFree(Some(mem));
            return false;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), buffer.cast(), data.len());
        let _ = GlobalUnlock(mem);
        let mut copied = false;
        if OpenClipboard(Some(hwnd)).is_ok() {
            copied = EmptyClipboard().is_ok()
                && SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(mem.0))).is_ok();
            let _ = CloseClipboard();
        }
        if !copied {
            let _ = GlobalFree(Some(mem));
        }
        copied
    }
}
#[cfg(test)]
fn copy_text(_: HWND, _: &str) -> bool {
    false
}

struct App {
    wheel: Wheel,
    shared_paths: Vec<PathBuf>,
    notifications: hardware::DeviceNotifications,
    keyboard: hardware::Keyboard,
    devices: hardware::Worker,
    usb_enabled: bool,
    drops: Option<agents::Watcher>,
    drop_target: DropTargetGuard,
    icons: IconWorker,
    media: MediaWorker,
    enrichment: Enrichment,
    sky: SkyWorker,
    sky_at: u64,
    tx: mpsc::Sender<AppEvent>,
    transfer: Option<Transfer>,
    native: kubost::core::state::MediaState,
    watch: MonitorWatch,
    tray: Option<TrayIcon>,
    prefs: Option<ControlPanel>,
    r: Ribbon,
    dir: PathBuf,
    autostart: bool,
    pressed: Option<Press>,
    escape_down: bool,
    prune_at: u64,
    clock_at: u64,
    taskbar_created: u32,
    exit: bool,
}
impl App {
    fn sync_live(&mut self) {
        let cfg = &self.r.state.config;
        self.keyboard.enable(self.r.window.hwnd, cfg.caps_alerts);
        self.notifications
            .enable(self.r.window.hwnd, cfg.bluetooth_alerts);
        if self.usb_enabled != cfg.usb_alerts {
            self.usb_enabled = cfg.usb_alerts;
            if self.usb_enabled {
                self.devices.mounted()
            }
        }
        if cfg.agent_monitor && self.drops.is_none() {
            self.drops =
                agents::Watcher::start(self.dir.join("agents"), self.tx.clone(), self.r.window.hwnd)
        } else if !cfg.agent_monitor {
            self.drops = None
        }
        self.r.state.live.sync(cfg);
        self.r.state.next = 0;
    }
    fn refresh_monitor(&mut self) {
        let panel = self
            .prefs
            .as_ref()
            .map_or(HWND::default(), |p| p.window.hwnd);
        self.r.state.window_state =
            system::primary_state([self.r.window.hwnd, panel], self.r.state.window_state);
        self.r.state.next = 0;
    }
    fn cancel_press(&mut self) {
        if self.pressed.take().is_some() {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
    }
    fn save_shelf(&mut self) {
        // A prune during mouse-down can change Remove into Clear all.
        if self
            .pressed
            .as_ref()
            .is_some_and(|p| p.target == Hit::RemoveOrClear)
        {
            self.cancel_press();
        }
        self.r.evict();
        self.r.dirty = true;
        self.r.hover = None;
        if let Some(p) = &mut self.prefs {
            p.panel.shelf_changed();
        }
        if self.r.state.config.persist_shelf {
            if let Err(e) = self.r.shelf.save(&self.dir) {
                tracing::error!(%e,"Could not save shelf")
            }
        }
    }
    fn stop_transfer(&mut self) {
        self.transfer = None;
        self.shared_paths.clear();
        self.r.state.share = None;
        self.r.dirty = true;
    }
    fn start_transfer(&mut self, mode: ShareMode) {
        if self
            .r
            .state
            .share
            .as_ref()
            .is_some_and(|s| s.mode == mode && s.error.is_none())
        {
            return;
        }
        // Join the previous worker before binding the other transport.
        self.transfer = None;
        self.wheel = Wheel::default();
        let shelf = &self.r.shelf;
        let selected = if let Some(view) = &self.r.state.share {
            view.selected
        } else {
            let selected = shelf.selection_count() > 0;
            self.shared_paths = if selected {
                shelf.selected_paths()
            } else {
                shelf.entries.iter().map(|e| e.path.clone()).collect()
            };
            selected
        };
        self.r.state.open(Tab::Shelf);
        self.r.shelf.armed_until = None;
        let mut view = Share::pending(mode, self.shared_paths.len(), selected);
        match Transfer::begin(mode, self.shared_paths.clone(), self.r.window.hwnd) {
            Ok(session) => self.transfer = Some(session),
            Err(_) => {
                view.error = Some(if mode == ShareMode::Wifi {
                    "Join a Wi-Fi network"
                } else {
                    "Tunnel unavailable"
                })
            }
        }
        self.r.state.share = Some(view);
    }
    fn event(&mut self, event: AppEvent, now: u64) -> Result<()> {
        match event {
            AppEvent::CapsLockChanged(on) => {
                if self.r.state.config.caps_alerts {
                    self.r.state.live.caps(now, on);
                    self.r.state.next = 0;
                }
            }
            AppEvent::Live(msg) => {
                if self.r.state.config.agent_monitor || matches!(msg, Message::Notify { .. }) {
                    self.r.state.live.message(now, location::epoch(), msg);
                    self.r.state.next = 0;
                }
            }
            AppEvent::Hardware(event) => {
                let s = &mut self.r.state;
                if matches!(event, Hardware::Ejected(..)) {
                    s.live.pending = None
                }
                let enabled = if matches!(event, Hardware::Batteries(_)) {
                    s.config.bluetooth_alerts
                } else {
                    s.config.usb_alerts
                };
                if enabled {
                    s.live.hardware(now, event);
                    s.next = 0;
                }
            }
            AppEvent::IconLoaded {
                path,
                width,
                height,
                bgra,
            } => {
                let web = path
                    .to_str()
                    .and_then(|p| p.strip_prefix("media:thumb:web:"))
                    .and_then(|s| s.parse::<u64>().ok());
                if let Some(id) = web {
                    if self.enrichment.accepts(id)
                        && self.native.thumbnail_key.is_none()
                        && self.r.state.config.online_album_art
                    {
                        self.r.upload(path.clone(), width, height, bgra)?;
                        self.r.cover(path.to_str().map(str::to_owned));
                    }
                } else {
                    self.r.upload(path, width, height, bgra)?;
                }
            }
            AppEvent::LyricsLoaded { id, lines } => {
                if self.enrichment.accepts(id) && self.r.state.config.show_synced_lyrics {
                    self.r.state.lyrics.lines = lines;
                    self.r.state.next = 0;
                }
            }
            AppEvent::MediaUpdated(mut m) => {
                self.enrichment.sync(&m, &self.r.state.config);
                self.native = m.clone();
                if m.thumbnail_key.is_none()
                    && self.r.media.external == m.external
                    && (&self.r.media.title, &self.r.media.artist) == (&m.title, &m.artist)
                    && self
                        .r
                        .media
                        .thumbnail_key
                        .as_deref()
                        .is_some_and(|k| k.starts_with("media:thumb:web:"))
                {
                    m.thumbnail_key.clone_from(&self.r.media.thumbnail_key);
                }
                let old = &self.r.media;
                if (m.has_session, m.is_playing, &m.title, &m.artist)
                    != (old.has_session, old.is_playing, &old.title, &old.artist)
                {
                    if let Some(p) = &mut self.prefs {
                        if p.panel.page == Page::Music {
                            p.panel.invalidate()
                        }
                    }
                }
                self.r.track(now, m);
            }
            AppEvent::Cities(query, cities) => {
                if let Some(p) = self
                    .prefs
                    .as_mut()
                    .filter(|p| p.panel.picker && p.panel.query == query)
                {
                    p.panel.results = Some(cities);
                    p.panel.searching = false;
                    p.panel.invalidate()
                }
            }
            AppEvent::Sky {
                generation,
                city,
                weather,
                offset,
            } => {
                if generation == self.sky.generation {
                    let s = &mut self.r.state;
                    if city != s.sky.city || !s.config.weather_enabled {
                        s.sky.weather = None;
                    }
                    s.sky.city = city;
                    s.sky.offset = offset;
                    if weather.is_some() {
                        s.sky.weather = weather;
                    }
                    s.update_prayer(now, (location::epoch() / 60) as i64);
                    if let Some(p) = self.prefs.as_mut().filter(|p| p.panel.page == Page::Sky) {
                        p.panel.invalidate()
                    }
                }
            }
            AppEvent::ShareReady { end, url, files } => {
                if self.transfer.as_ref().is_some_and(|t| t.end == end) {
                    if let Some(view) = &mut self.r.state.share {
                        match url {
                            Ok(url) => {
                                view.files = files;
                                let ready = Share::new(url);
                                view.matrix = ready.matrix;
                                view.url = ready.url;
                                if view.matrix.is_none() {
                                    view.error = Some("QR link too long")
                                }
                            }
                            Err(error) => view.error = Some(error),
                        }
                        if view.error.is_some() {
                            self.transfer = None;
                            view.matrix = None;
                            view.url.clear();
                        }
                        self.r.dirty = true;
                    }
                }
            }
            AppEvent::TextReceived(text) => {
                if let Some(view) = &mut self.r.state.share {
                    let copied = copy_text(self.r.window.hwnd, &text);
                    let title = self.r.state.live.beam(now, &text, copied);
                    view.feedback = Some((title, now + 3500, copied));
                    view.count += 1;
                    self.r.state.next = 0;
                    self.r.dirty = true;
                }
            }
            AppEvent::Transfer { end, path } => {
                let active = self.transfer.as_ref().is_some_and(|t| t.end == end);
                if active {
                    if let Some(share) = &mut self.r.state.share {
                        share.count += 1
                    }
                }
                if let Some(path) = path {
                    self.r.shelf.add(vec![path.clone()]);
                    if self.r.shelf.entries.iter().any(|e| e.path == path) {
                        self.icons.request_icons(vec![path]);
                    }
                    self.r.shelf.scroll(isize::MAX);
                    if active {
                        self.r.state.received(now)
                    }
                    self.save_shelf();
                }
            }
            AppEvent::DragEnter => {
                self.stop_transfer();
                self.r.state.drag(true, now);
                self.r.hover = None;
                self.r.dirty = true;
            }
            AppEvent::DragLeave => {
                self.r.state.drag(false, now);
                self.r.dirty = true;
            }
            AppEvent::FilesDropped(paths) => {
                let before = self.r.shelf.entries.len();
                self.r.shelf.add(paths);
                let added = &self.r.shelf.entries[before..];
                self.icons
                    .request_icons(added.iter().map(|e| e.path.clone()).collect());
                self.r.shelf.scroll(isize::MAX);
                self.r.state.dropped(now);
                self.save_shelf();
            }
        }
        Ok(())
    }
    fn storage_change(&mut self, previous: bool) {
        let enabled = self.r.state.config.persist_shelf;
        if previous != enabled {
            if let Err(e) = self.r.shelf.sync_storage(&self.dir, enabled) {
                tracing::error!(%e,"Could not switch shelf storage");
                self.r.state.config.persist_shelf = previous;
            }
        }
    }
    fn sync_config(&mut self, save: bool) -> Result<()> {
        self.sync_live();
        self.sky_at = 0;
        if !self.r.state.config.weather_enabled {
            self.r.state.sky.weather = None
        }
        self.enrichment.sync(&self.native, &self.r.state.config);
        if !self.r.state.config.show_synced_lyrics {
            self.r.state.lyrics.lines = Default::default();
        }
        if !self.r.state.config.online_album_art
            && self
                .r
                .media
                .thumbnail_key
                .as_deref()
                .is_some_and(|k| k.starts_with("media:thumb:web:"))
        {
            self.r.cover(None);
        }
        let cfg = &self.r.state.config;
        if save {
            if let Err(e) = cfg.save(&self.dir) {
                tracing::error!(%e,"Could not save settings")
            }
        }
        if let Some(p) = &mut self.prefs {
            p.panel.invalidate();
        }
        let scale = self.r.window.scale() * cfg.scale();
        if scale != self.r.scale {
            self.r.rebuild(scale)?
        }
        self.r.dirty = true;
        self.clock_at = 0;
        Ok(())
    }
    fn command(&mut self, command: TrayCommand) -> Result<()> {
        match command {
            TrayCommand::Exit => self.exit = true,
            TrayCommand::ToggleVisible => self.r.state.visible ^= true,
            TrayCommand::OpenShelf => {
                self.r.state.visible = true;
                self.r.state.open(Tab::Shelf);
            }
            TrayCommand::Settings => {
                self.r.state.close();
                self.r.hover = None;
                if self.prefs.is_none() {
                    self.prefs = Some(ControlPanel::new()?);
                }
                let p = self.prefs.as_mut().unwrap();
                p.panel.invalidate();
                unsafe {
                    let _ = ShowWindow(p.window.hwnd, SW_RESTORE);
                    let _ = SetForegroundWindow(p.window.hwnd);
                }
            }
            TrayCommand::ToggleAutostart => {
                if tray::set_autostart_enabled(!self.autostart).is_ok() {
                    self.autostart = !self.autostart;
                }
                self.sync_config(false)?;
            }
            TrayCommand::Fullscreen => {
                self.r.state.config.hide_in_fullscreen ^= true;
                self.sync_config(true)?;
            }
            TrayCommand::Reload => {
                self.autostart = tray::is_autostart_enabled();
                let previous = self.r.state.config.persist_shelf;
                self.r.state.config = Config::load(&self.dir);
                self.storage_change(previous);
                self.sync_config(false)?;
            }
        }
        Ok(())
    }
    fn settings_event(&mut self, m: &MSG, now: u64) -> Result<()> {
        let Some(p) = &mut self.prefs else {
            return Ok(());
        };
        if m.hwnd != p.window.hwnd {
            return Ok(());
        }
        match m.message {
            window::CLOSE => {
                self.prefs = None;
                self.r.request_trim(now);
            }
            window::DISPLAY => p.panel.invalidate(),
            WM_CHAR if p.panel.picker => {
                if let Some(ch) = char::from_u32(m.wParam.0 as u32) {
                    if p.panel.type_char(ch) == Action::Search {
                        self.sky.search(p.panel.query.clone());
                    }
                }
            }
            WM_LBUTTONUP => {
                let (x, y) = window::cursor(m.lParam, p.window.scale());
                let previous = self.r.state.config.persist_shelf;
                let action = p.panel.click(
                    &mut self.r.state.config,
                    self.r.shelf.entries.len(),
                    now,
                    x,
                    y,
                );
                match action {
                    Action::Change | Action::Reset => {
                        if action == Action::Reset && self.autostart {
                            self.command(TrayCommand::ToggleAutostart)?;
                        }
                        self.storage_change(previous);
                        self.sync_config(true)?;
                    }
                    Action::Startup => self.command(TrayCommand::ToggleAutostart)?,
                    Action::Clear => {
                        self.r.shelf = Shelf::default();
                        self.save_shelf();
                    }
                    Action::Folder => window::launch(&self.dir, false),
                    Action::ConfigFile => window::launch(&self.dir.join("config.toml"), false),
                    Action::Search => self.sky.search(p.panel.query.clone()),
                    Action::Refresh => {
                        self.sky.update(&self.r.state.config, true);
                        self.sky_at = now + location::HALF_HOUR * 1000;
                    }
                    Action::None => {}
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn click(&mut self, hit: Hit, now: u64) -> Result<()> {
        match hit {
            Hit::Compact => self.r.state.open(self.r.state.compact_target(now)),
            Hit::Timer(ctrl) => self.r.state.live.timer.apply(ctrl, now),
            Hit::Dismiss(id) => self.r.state.live.dismiss(id),
            Hit::MoreLive => self.r.state.live.next_page(),
            Hit::Eject(id) => {
                let live = &mut self.r.state.live;
                if self.r.state.config.usb_alerts
                    && live.pending.is_none()
                    && live.drives.iter().any(|d| d.id == id)
                {
                    live.pending = Some(id);
                    self.devices.eject(id)
                }
            }
            Hit::Tab(tab) => {
                self.r.state.open(tab);
                self.r.shelf.armed_until = None;
            }
            Hit::Page(direction) => {
                self.r.state.cycle(direction);
                self.r.shelf.armed_until = None;
            }
            Hit::Qr => self.start_transfer(ShareMode::Wifi),
            Hit::ShareMode(mode) => self.start_transfer(mode),
            Hit::ShelfPrev => self.r.shelf.scroll(-4),
            Hit::ShelfNext => self.r.shelf.scroll(4),
            Hit::Stop => {
                self.stop_transfer();
                self.r.state.leave(now);
            }
            Hit::Gear => self.command(TrayCommand::Settings)?,
            Hit::SelectAll => self.r.shelf.toggle_select_all(),
            Hit::Check(i) => self.r.shelf.toggle_select(i),
            Hit::RemoveOrClear => {
                if self.r.shelf.remove_or_clear(now) {
                    self.save_shelf();
                }
            }
            Hit::Remove(i) => {
                self.r.shelf.remove(i);
                self.save_shelf();
            }
            Hit::Card(i) => {
                if let Some(e) = self.r.shelf.entries.get(i) {
                    window::launch(&e.path, false)
                }
            }
            Hit::Control(c) => {
                if self.r.media.has_session {
                    self.media.send_command(c)
                }
            }
        }
        self.r.dirty = true;
        Ok(())
    }
    fn pointer(&mut self, m: &MSG, now: u64) -> Result<()> {
        if self.r.state.hidden() {
            return Ok(());
        }
        let pos_px = window::cursor(m.lParam, 1.);
        let (x, y) = (pos_px.0 / self.r.scale, pos_px.1 / self.r.scale);
        let hit = if let Mode::Expanded(_) = self.r.state.mode {
            layout::hit(
                &self.r.state,
                self.r.shelf.first,
                self.r.shelf.entries.len(),
                x,
                y - self.r.top(),
            )
        } else if let Some(id) = self.r.state.live.usb().filter(|_| {
            !matches!(self.r.state.mode, Mode::Sliver | Mode::Boot)
                && layout::PILL_EJECT.contains(x, y - self.r.top())
        }) {
            Some(Hit::Eject(id))
        } else {
            Some(Hit::Compact)
        };
        match m.message {
            WM_MOUSEMOVE => {
                self.r.window.track();
                self.r.state.pointer_x = x - layout::CX;
                self.r.state.over(now);
                if self.r.hover != hit {
                    self.r.hover = hit;
                    self.r.dirty = true;
                }
                if m.wParam.0 & MK_LBUTTON.0 as usize == 0 {
                    self.cancel_press();
                }
                if let Some(Press {
                    target: Hit::Card(_),
                    start_px,
                    path,
                    ..
                }) = &self.pressed
                {
                    if dragged(*start_px, pos_px) {
                        let anchor = path.clone();
                        self.cancel_press();
                        if self.r.shelf.prune() {
                            self.save_shelf();
                        }
                        // Check the original card identity after pruning. A shifted index
                        // must never start a transfer of a neighboring file.
                        if let Some(path) = anchor {
                            if let Some(index) =
                                self.r.shelf.entries.iter().position(|e| e.path == path)
                            {
                                let paths = self.r.shelf.drag_paths(index);
                                if !paths.is_empty() {
                                    self.drop_target.set_in_drag_out(true);
                                    let _ = start_file_drag_out(&paths);
                                    self.drop_target.set_in_drag_out(false);
                                }
                            }
                        }
                        self.r.state.leave(now);
                        self.r.hover = None;
                        self.r.dirty = true;
                    }
                }
            }
            WM_LBUTTONDOWN => {
                self.pressed = hit.map(|h| Press {
                    target: h,
                    start_px: pos_px,
                    path: card_path(&self.r.shelf, h).cloned(),
                    ctrl: m.wParam.0 & MK_CONTROL.0 as usize != 0,
                });
                if self.pressed.is_some() {
                    unsafe {
                        SetCapture(self.r.window.hwnd);
                    }
                }
            }
            WM_LBUTTONUP => {
                unsafe {
                    let _ = ReleaseCapture();
                }
                if let Some(action) = self
                    .pressed
                    .take()
                    .and_then(|p| p.released(&self.r.shelf, hit))
                {
                    self.click(action, now)?
                }
            }
            WM_RBUTTONUP => {
                if let Some(Hit::Card(i)) = hit {
                    window::launch(&self.r.shelf.entries[i].path, true)
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn message(&mut self, m: MSG, now: u64) -> Result<()> {
        if m.hwnd != self.r.window.hwnd {
            return self.settings_event(&m, now);
        }
        match m.message {
            hardware::DEVICES => {
                let mask = m.lParam.0 as u32;
                if mask != 0 {
                    if self.usb_enabled {
                        self.devices
                            .volume(mask, m.wParam.0 as u32 == DBT_DEVICEARRIVAL)
                    }
                } else if self.r.state.config.bluetooth_alerts {
                    self.devices.bluetooth()
                }
            }
            window::CLOSE => self.exit = true,
            window::SYSTEM => self.clock_at = 0,
            window::DISPLAY => {
                self.r.window.place(self.r.scale)?;
                self.sync_config(false)?;
                self.refresh_monitor();
            }
            window::THEME => {
                if let Some(t) = &mut self.tray {
                    t.refresh();
                }
            }
            MONITOR_CHANGED => {
                self.watch.refresh();
                self.refresh_monitor();
            }
            TRAY_ACTION => match m.lParam.0 as u32 & 0xffff {
                WM_LBUTTONUP => self.command(TrayCommand::ToggleVisible)?,
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    if let Some(cmd) = self.tray.as_ref().and_then(|t| {
                        t.show_context_menu(
                            self.r.state.visible,
                            self.autostart,
                            self.r.state.config.hide_in_fullscreen,
                        )
                    }) {
                        self.command(cmd)?
                    }
                }
                _ => {}
            },
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MOUSEMOVE => self.pointer(&m, now)?,
            window::LEAVE => {
                self.r.state.leave(now);
                self.r.hover = None;
                self.r.dirty = true;
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL if matches!(self.r.state.mode, Mode::Expanded(_)) => {
                let horizontal = m.message == WM_MOUSEHWHEEL;
                let delta = (m.wParam.0 >> 16) as i16;
                let mut pos = m.pt;
                let over = unsafe {
                    windows::Win32::Graphics::Gdi::ScreenToClient(self.r.window.hwnd, &mut pos)
                        .as_bool()
                } && layout::CARD_ZONE.contains(
                    pos.x as f32 / self.r.scale,
                    pos.y as f32 / self.r.scale - self.r.top(),
                );
                if self.r.state.tab == Tab::Shelf
                    && self.r.state.share.is_none()
                    && (horizontal || over)
                {
                    let steps = self.wheel.steps(horizontal, delta);
                    if steps == 0 {
                        return Ok(());
                    }
                    let prior = self.r.shelf.first;
                    self.r.shelf.scroll(steps);
                    if self.r.shelf.first == prior {
                        return Ok(());
                    }
                } else if !horizontal && delta != 0 {
                    self.r.state.cycle(-i32::from(delta.signum()));
                    self.r.shelf.armed_until = None;
                } else {
                    return Ok(());
                }
                self.r.hover = None;
                self.cancel_press();
                self.r.dirty = true;
            }
            id if id == self.taskbar_created => {
                self.tray = None;
                self.tray = TrayIcon::create(m.hwnd).ok();
            }
            _ => {}
        }
        Ok(())
    }
    fn update(&mut self, now: u64) -> Result<u64> {
        if let Some(cmd) = self.r.state.live.finish(now, self.r.media.is_playing) {
            self.media.sleep_command(cmd)
        }
        let mut due = self.r.state.live.deadline(now, false);
        // Explorer may still be starting at sign-in. TaskbarCreated can
        // also arrive before the notification area accepts additions.
        if self.tray.is_none() {
            self.tray = TrayIcon::create(self.r.window.hwnd).ok();
            if self.tray.is_none() {
                due = due.min(now + 2500);
            }
        }
        if self.watch.fallback_needed() {
            self.refresh_monitor();
            due = due.min(now + 1000);
        }
        let hidden = self.r.state.hidden();
        if self.r.state.share.is_some()
            && (hidden || self.r.state.tab != Tab::Shelf || !self.r.state.is_open())
        {
            self.stop_transfer();
        }
        if !self.r.state.is_open() || self.r.state.tab != Tab::Shelf || self.r.state.share.is_some()
        {
            self.wheel = Wheel::default();
        }
        // Each session has its own bounded queue. Dropping it invalidates
        // even queued clipboard actions when switching transport or leaving.
        while let Some(event) = self
            .transfer
            .as_ref()
            .filter(|t| Instant::now() < t.end)
            .and_then(|t| t.events.try_recv().ok())
        {
            self.event(event, now)?;
        }
        if let Some(t) = &self.transfer {
            let ms = t.end.saturating_duration_since(Instant::now()).as_millis() as u64;
            if ms == 0 {
                self.stop_transfer();
                self.r.state.leave(now);
            } else if let Some(view) = &mut self.r.state.share {
                if let Some((_, until, _)) = view.feedback {
                    if until <= now {
                        view.feedback = None;
                    } else {
                        due = due.min(until);
                    }
                }
                view.seconds = ms.div_ceil(1000);
                due = due.min(now + (ms - 1) % 1000 + 1);
            }
        }
        if self.r.state.dragging {
            let mut pos = POINT::default();
            unsafe {
                if GetCursorPos(&mut pos).is_ok()
                    && windows::Win32::Graphics::Gdi::ScreenToClient(self.r.window.hwnd, &mut pos)
                        .as_bool()
                {
                    self.r.state.pointer_x = pos.x as f32 / self.r.scale - layout::CX;
                }
            }
            due = due.min(now + 32);
        }
        if !hidden || self.prefs.is_some() {
            if now >= self.sky_at {
                self.sky.update(&self.r.state.config, false);
                self.sky_at = now + location::HALF_HOUR * 1000;
            }
            due = due.min(self.sky_at);
        }
        let live_preview = self
            .prefs
            .as_ref()
            .is_some_and(|p| p.panel.page == Page::Appearance);
        if !hidden || live_preview {
            if now >= self.clock_at || (!hidden && self.r.state.mode == Mode::Hidden) {
                let (status, delay) = Status::sample();
                if status != self.r.status && live_preview {
                    if let Some(p) = &mut self.prefs {
                        p.panel.invalidate();
                    }
                }
                self.r.set_status(now, status);
                self.r
                    .state
                    .update_prayer(now, (location::epoch() / 60) as i64);
                self.clock_at = now + delay;
            }
            due = due.min(self.clock_at);
        }
        if !hidden {
            if self.r.state.mode == Mode::Expanded(Tab::Shelf) && !self.r.state.dragging {
                // WS_EX_NOACTIVATE keeps the current app focused. Inspect just Escape
                // while the shelf is open, without registering a system-wide hotkey.
                let down = unsafe { GetAsyncKeyState(VK_ESCAPE.0 as i32) } < 0;
                if down && !self.escape_down {
                    self.cancel_press();
                    if self.r.state.share.is_some() {
                        self.stop_transfer();
                        self.r.state.leave(now);
                    } else if shelf_escape(&mut self.r.shelf) {
                        self.r.state.close();
                        self.r.hover = None;
                    }
                    self.r.dirty = true;
                }
                self.escape_down = down;
                due = due.min(now + 40);
                if now >= self.prune_at {
                    if self.r.shelf.prune() {
                        self.save_shelf();
                    }
                    self.prune_at = now + 2000;
                }
            } else {
                self.prune_at = 0;
                self.escape_down = false;
            }
        }
        if let Some(p) = &mut self.prefs {
            due = due.min(p.update(&View::new(&self.r, self.autostart), now)?);
        }
        let idle = if self.r.state.hidden() {
            0
        } else {
            system::idle_ms()
        };
        let prior = self.r.state.mode;
        due = due.min(self.r.advance(now, idle)?);
        if self.r.state.mode == Mode::Expanded(Tab::Live)
            && prior != self.r.state.mode
            && self.r.state.config.bluetooth_alerts
        {
            self.devices.bluetooth();
        }
        Ok(due)
    }
}
fn dragged(a: (f32, f32), b: (f32, f32)) -> bool {
    (b.0 - a.0).hypot(b.1 - a.1) > 5.
}
fn run() -> Result<()> {
    let Some(_instance) = window::Instance::acquire()? else {
        return Ok(());
    };
    let _ole = window::Ole::init()?;
    let dir = config::directory().map_err(|_| windows::core::Error::from_hresult(E_FAIL))?;
    let cfg = Config::load(&dir);
    let scale = cfg.scale() * window::dpi();
    let (status, clock_at) = Status::sample();
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let shelf = Shelf::restore(&dir, cfg.persist_shelf).unwrap_or_else(|e| {
        tracing::error!(%e,"Could not remove saved shelf");
        Shelf::default()
    });
    let mut r = Ribbon::create(cfg, status, shelf, seed, scale, false)?;
    let hwnd = r.window.hwnd;
    let (tx, rx) = mpsc::channel();
    let icons = IconWorker::spawn(hwnd, tx.clone());
    icons.request_icons(r.shelf.entries.iter().map(|e| e.path.clone()).collect());
    r.state.window_state = system::primary_state([hwnd, HWND::default()], Default::default());
    let inbox = agents::bind(hwnd);
    let mut app = App {
        notifications: Default::default(),
        keyboard: Default::default(),
        devices: hardware::Worker::new(hwnd, tx.clone()),
        usb_enabled: false,
        drops: None,
        drop_target: register_drop_target(hwnd, tx.clone())?,
        icons,
        media: MediaWorker::spawn(hwnd, tx.clone()),
        enrichment: Enrichment::spawn(hwnd, tx.clone(), &dir),
        sky: SkyWorker::start(dir.clone(), tx.clone(), hwnd),
        sky_at: 0,
        transfer: None,
        wheel: Wheel::default(),
        shared_paths: Vec::new(),
        tx,
        native: Default::default(),
        watch: MonitorWatch::new(hwnd),
        tray: TrayIcon::create(hwnd).ok(),
        prefs: None,
        r,
        dir,
        autostart: tray::is_autostart_enabled(),
        pressed: None,
        escape_down: false,
        prune_at: 0,
        clock_at,
        taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
        exit: false,
    };
    app.sync_live();
    let start = Instant::now();
    let now = || start.elapsed().as_millis() as u64;
    'dispatch: loop {
        while let Ok(m) = inbox.try_recv() {
            app.event(AppEvent::Live(m), now())?;
        }
        while let Ok(e) = rx.try_recv() {
            app.event(e, now())?;
        }
        let due = app.update(now())?;
        window::schedule(hwnd, now(), due);
        let mut msg = MSG::default();
        unsafe {
            loop {
                if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                    return Ok(());
                }
                if msg.message != WM_INPUT {
                    break;
                }
                let change = app.keyboard.input(msg.lParam);
                if msg.wParam.0 == RIM_INPUT as usize {
                    DefWindowProcW(msg.hwnd, msg.message, msg.wParam, msg.lParam);
                }
                // Unrelated keystrokes go straight back to GetMessage. Do not
                // run update(), touch UI state or re-arm the window timer.
                if let Some(event) = change {
                    app.event(event, now())?;
                    continue 'dispatch;
                }
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        app.message(msg, now())?;
        if app.exit {
            break;
        }
    }
    Ok(())
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !args.is_empty() {
        let Some(msg) = args
            .into_iter()
            .map(|a| a.into_string().ok())
            .collect::<Option<Vec<_>>>()
            .and_then(|v| Message::parse(&v))
        else {
            std::process::exit(2)
        };
        std::process::exit(if agents::forward(&msg) { 0 } else { 1 })
    }
    if cfg!(debug_assertions) {
        tracing_subscriber::fmt()
            .with_max_level(tracing::Level::WARN)
            .init();
    }
    run()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_fractional_scrolling_keeps_axes_separate() {
        let mut w = Wheel::default();
        assert_eq!(w.steps(true, 55), 0);
        assert_eq!(w.steps(false, 60), 0);
        assert_eq!(w.steps(true, 65), 1);
        assert_eq!(w.steps(false, 60), -1);
        assert_eq!(w.steps(true, -300), -2);
        assert_eq!(w.steps(true, 30), 0);
        assert_eq!(w.steps(true, -90), -1);
        assert_eq!(Wheel::default().steps(false, -240), 2);
    }
    #[test]
    fn escape_deselects_before_dismissing() {
        let mut shelf = Shelf::default();
        shelf.entries.push(kubost::shelf_store::Entry {
            path: "sample.txt".into(),
            label: "Sample".into(),
            size: "1 KB".into(),
        });
        shelf.select_all();
        assert!(!shelf_escape(&mut shelf));
        assert_eq!(shelf.selection_count(), 0);
        assert!(shelf_escape(&mut shelf));
        assert_eq!(shelf.entries.len(), 1);
    }
    #[test]
    fn drag_uses_physical_pixel_threshold() {
        assert!(!dragged((101., 43.), (104., 47.)));
        assert!(!dragged((101., 43.), (106., 43.)));
        assert!(dragged((101., 43.), (106., 44.)));
    }
    #[test]
    fn ctrl_click_and_checkbox_never_open_a_card_or_a_shifted_path() {
        let mut shelf = Shelf::default();
        for label in ["A", "B"] {
            shelf.entries.push(kubost::shelf_store::Entry {
                path: label.into(),
                label: label.into(),
                size: "1 KB".into(),
            });
        }
        let click = |shelf: &Shelf, target, ctrl| {
            Press {
                target,
                start_px: (50., 90.),
                path: Some("A".into()),
                ctrl,
            }
            .released(shelf, Some(target))
        };
        assert_eq!(click(&shelf, Hit::Check(0), false), Some(Hit::Check(0)));
        assert_eq!(click(&shelf, Hit::Card(0), true), Some(Hit::Check(0)));
        assert_eq!(click(&shelf, Hit::Card(0), false), Some(Hit::Card(0)));
        shelf.toggle_select(0);
        assert_eq!(click(&shelf, Hit::Card(0), false), None);
        assert_eq!(click(&shelf, Hit::Card(0), true), Some(Hit::Check(0)));
        shelf.remove(0);
        assert_eq!(click(&shelf, Hit::Card(0), false), None);
        assert_eq!(click(&shelf, Hit::Remove(0), false), None);
    }
}
