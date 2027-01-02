use super::{
    glass_effect::Desktop,
    layout::Hit,
    notch::{self, Scene},
    renderer::Renderer,
};
use crate::{
    config::Config,
    core::{
        color::{accent, NEUTRAL},
        state::{Frame, MediaState, Mode, State, Tab, NEVER},
    },
    platform::{system::Status, window::Window},
    shelf_store::Shelf,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
use windows::{
    core::Result,
    Win32::{
        System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize},
        UI::Input::KeyboardAndMouse::EnableWindow,
    },
};

/// UI-thread owner of the desktop composition target and bounded CPU copies for device loss.
pub struct Ribbon {
    pub gpu: Option<Renderer>,
    desktop: std::rc::Rc<Desktop>,
    pub window: Window,
    pub state: State,
    pub shelf: Shelf,
    pub media: MediaState,
    pub status: Status,
    pub hover: Option<Hit>,
    pub dirty: bool,
    pub frames: u64,
    pub scale: f32,
    images: HashMap<PathBuf, (u32, u32, Vec<u8>)>,
    shown: bool,
    disabled: bool,
    previous: Option<Frame>,
    progress: u64,
    trim_at: u64,
    last_trim: Option<u64>,
    media_initialized: bool,
    glass_initialized: bool,
}
impl Ribbon {
    pub fn create(
        cfg: Config,
        status: Status,
        shelf: Shelf,
        seed: u64,
        scale: f32,
        probe: bool,
    ) -> Result<Self> {
        let window = Window::overlay(scale, probe)?;
        let mut state = State::new(cfg, seed);
        state.night = status.night();
        state.battery(0, status.battery, status.charging);
        let desktop = std::rc::Rc::new(Desktop::new(window.hwnd)?);
        let gpu = Renderer::overlay(window.hwnd, scale, desktop.clone())?;
        Ok(Self {
            gpu: Some(gpu),
            desktop,
            window,
            state,
            shelf,
            media: MediaState::default(),
            status,
            hover: None,
            dirty: true,
            frames: 0,
            scale,
            images: HashMap::new(),
            shown: false,
            disabled: false,
            previous: None,
            progress: 0,
            trim_at: 1750,
            last_trim: None,
            media_initialized: false,
            glass_initialized: false,
        })
    }
    /// Coalesce close events. If a trim just ran, defer rather than discard the request.
    pub fn request_trim(&mut self, now: u64) {
        self.trim_at = (now + 800).max(self.last_trim.map_or(0, |t| t + 30_000));
    }
    pub fn rebuild(&mut self, scale: f32) -> Result<()> {
        self.gpu = None;
        self.scale = scale;
        self.window.place(scale)?;
        let mut gpu = Renderer::overlay(self.window.hwnd, scale, self.desktop.clone())?;
        for (key, (w, h, bytes)) in &self.images {
            gpu.upload(key.clone(), *w, *h, bytes)?;
        }
        self.gpu = Some(gpu);
        self.dirty = true;
        Ok(())
    }
    pub fn upload(&mut self, path: PathBuf, w: u32, h: u32, bytes: Vec<u8>) -> Result<()> {
        if !path.to_string_lossy().starts_with("media:thumb:")
            && !self.shelf.entries.iter().any(|e| e.path == path)
        {
            return Ok(());
        }
        self.gpu
            .as_mut()
            .unwrap()
            .upload(path.clone(), w, h, &bytes)?;
        self.images.insert(path, (w, h, bytes));
        self.dirty = true;
        Ok(())
    }
    pub fn evict(&mut self) {
        let key = self.media.thumbnail_key.as_deref().map(Path::new);
        let entries = &self.shelf.entries;
        let keep = |path: &Path| Some(path) == key || entries.iter().any(|e| e.path == path);
        self.images.retain(|p, _| keep(p));
        self.gpu.as_mut().unwrap().retain(keep);
    }
    pub fn set_status(&mut self, now: u64, status: Status) {
        let power =
            (status.battery, status.charging) != (self.status.battery, self.status.charging);
        if power {
            self.state.battery(now, status.battery, status.charging);
        }
        self.dirty |= match self.state.mode {
            Mode::Active | Mode::Expanded(_) => self.status != status,
            Mode::Idle | Mode::DeepIdle => power,
            _ => false,
        };
        self.dirty |= (power && matches!(self.state.mode, Mode::Sliver | Mode::Media))
            || (self.state.mode == Mode::Media && self.status.clock != status.clock)
            || self.state.night != status.night();
        self.state.night = status.night();
        self.status = status;
    }
    pub fn track(&mut self, now: u64, m: MediaState) {
        let identity = (&m.title, &m.artist, m.has_session, m.external)
            != (
                &self.media.title,
                &self.media.artist,
                self.media.has_session,
                self.media.external,
            );
        if identity {
            self.state.new_track(now);
        }
        if m.has_session && !self.media.has_session {
            // The very first session brings in codecs and a new set of font
            // pages even if glass just settled. Later sessions share the cooldown.
            if self.media_initialized {
                self.request_trim(now);
            } else {
                self.media_initialized = true;
                self.trim_at = now + 800;
            }
        }
        self.state.playback(now, m.is_playing);
        if self.state.mode == Mode::Expanded(Tab::Music)
            && self.media.timeline.map(|t| t.1) != m.timeline.map(|t| t.1)
        {
            self.dirty = true;
        }
        // A render stream has no transport position. Anchor LRC to first sound
        // and freeze at pause. Never show this estimate as a native seek bar.
        self.state.lyrics.timeline = if m.external {
            Some(
                self.state
                    .lyrics
                    .position(now, self.media.is_playing)
                    .unwrap_or((0, u64::MAX)),
            )
        } else {
            m.timeline
        };
        self.state.lyrics.updated = now;
        let changed = m.thumbnail_key != self.media.thumbnail_key;
        self.dirty |= identity || self.media.is_playing != m.is_playing || changed;
        self.media = m;
        if changed {
            self.cover(self.media.thumbnail_key.clone());
        }
    }
    pub fn cover(&mut self, key: Option<String>) {
        self.media.thumbnail_key = key;
        self.dirty = true;
        self.evict();
        self.state.accent = self
            .media
            .thumbnail_key
            .as_deref()
            .and_then(|k| self.images.get(Path::new(k)))
            .map_or(NEUTRAL, |(_, _, data)| accent(data));
    }
    pub fn snapshot(&mut self, f: &Frame, now: u64, capture: bool) -> Result<Vec<u8>> {
        if f.slide >= 1. || f.h < 0.5 {
            self.desktop.hide()?;
        }
        let mut media = self.media.clone();
        if !media.external {
            media.timeline = self.state.lyrics.position(now, media.is_playing);
        }
        let scene = Scene {
            frame: f,
            status: &self.status,
            media: &media,
            shelf: &self.shelf,
            tab: self.state.tab,
            hover: self.hover,
            drag: self.state.dragging,
        };
        self.gpu
            .as_mut()
            .unwrap()
            .draw(capture, |c| notch::draw(c, &scene))
    }
    pub fn top(&self) -> f32 {
        self.previous.as_ref().map_or(0., |f| f.top)
    }
    pub fn advance(&mut self, now: u64, idle: u64) -> Result<u64> {
        // Between bursts a poll only needs to observe a wake or a sleep boundary.
        let prior = self.state.mode;
        if matches!(prior, Mode::Idle | Mode::DeepIdle)
            && !self.dirty
            && !self.state.hidden()
            && !self.state.playing
            && now < self.state.next
            && now < self.trim_at
            && idle >= self.state.config.idle_delay_secs as u64 * 1000
            && (prior != Mode::Idle || idle < 180000)
            && !(self.state.window_state == crate::platform::system::PrimaryWindowState::Maximized
                && self.state.config.shrink_on_maximized)
        {
            return Ok((now + 250).min(self.state.next).min(self.trim_at));
        }
        let frame = self.state.step(now, idle);
        let mode = self.state.mode;
        if frame.glass && !self.glass_initialized {
            // Effect compilation is one-time work. Re-enabling glass reuses
            // the graph and must not cause repeated working-set trims.
            self.glass_initialized = true;
            if self.last_trim.is_some() {
                self.trim_at = now + 800;
            }
        }
        if mode != prior {
            if matches!(prior, Mode::Expanded(_)) {
                self.request_trim(now);
                self.shelf.armed_until = None;
            }
            self.dirty = true;
        }
        let hidden = mode == Mode::Hidden;
        if self.disabled != hidden {
            unsafe {
                let _ = EnableWindow(self.window.hwnd, !hidden);
            }
            self.disabled = hidden;
        }
        self.desktop.set_hidden(hidden)?;
        if hidden && frame.slide >= 1. {
            if self.shown {
                self.window.show(false);
                self.shown = false;
            }
            self.previous = None;
            return Ok(NEVER);
        }
        let mut due = self.state.next;
        if matches!(mode, Mode::Idle | Mode::DeepIdle) {
            due = due.min(now + 250)
        }
        let position = self.state.lyrics.position(now, self.media.is_playing);

        if mode == Mode::Expanded(Tab::Music) && frame.band == 0. && !self.media.external {
            if let Some((ms, total)) = position {
                self.dirty |= self.progress != ms / 1000;
                if self.media.is_playing && ms < total {
                    due = due.min(now + 1000 - ms % 1000)
                }
            }
        }
        self.progress = position.map_or(0, |(ms, _)| ms / 1000);
        if let Some(end) = self.shelf.armed_until {
            if now >= end {
                self.shelf.armed_until = None;
                self.dirty = true
            } else {
                due = due.min(end)
            }
        }
        if self.dirty || self.previous.as_ref() != Some(&frame) {
            self.window.region(&frame, self.scale);
            if self.snapshot(&frame, now, false).is_err() {
                self.rebuild(self.scale)?;
                self.snapshot(&frame, now, false)?;
            }
            self.frames += 1;
            self.dirty = false;
            self.previous = Some(frame);
            if !self.shown && now > 0 {
                self.window.show(true);
                self.shown = true;
            }
        }
        // Return cold startup / expanded pages once, never on periodic motif bursts.
        if self.trim_at != NEVER
            && matches!(
                mode,
                Mode::Active | Mode::Idle | Mode::DeepIdle | Mode::Sliver | Mode::Media
            )
        {
            if now >= self.trim_at {
                unsafe {
                    let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
                }
                self.last_trim = Some(now);
                self.trim_at = NEVER;
            } else {
                due = due.min(self.trim_at);
            }
        }
        Ok(due)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installed_composition_clip_has_no_pixels_outside_shell() -> Result<()> {
        let _ole = crate::platform::window::Ole::init()?;
        let mut r = Ribbon::create(
            Config::default(),
            Status {
                clock: "09:41".into(),
                battery: Some(68),
                charging: false,
            },
            Shelf::default(),
            1,
            1.5,
            true,
        )?;
        let mut frame = r.state.step(2000, 0);
        frame.glass = true;
        for (w, h, floating, top, lean, slide) in [
            (156., 32., 0., 0., 0., 0.),
            (156., 32., 1., 7., 0., 0.),
            (104., 11., 0., 0., 0., 0.),
            (118., 10., 1., 4., 0., 0.),
            (460., 206., 0., 0., 4., 0.),
            (460., 224., 1., 7., -4., 0.35),
        ] {
            frame.w = w;
            frame.h = h;
            frame.floating = floating;
            frame.top = top;
            frame.slide = slide;
            frame.lean = lean;
            frame.panel = if h > 100. { 1. } else { 0. };
            let data = r.snapshot(&frame, 2000, true)?;
            assert_eq!(
                r.gpu.as_mut().unwrap().check_glass_mask(&frame, &data)?,
                0,
                "{w} × {h}"
            );
        }
        r.desktop.set_hidden(true)?;
        r.snapshot(&frame, 2000, true)?;
        assert!(!r.desktop.is_visible());
        r.desktop.set_hidden(false)?;
        r.snapshot(&frame, 2000, true)?;
        assert!(r.desktop.is_visible());
        frame.glass = false;
        r.snapshot(&frame, 2000, true)?;
        assert!(!r.desktop.is_visible());
        Ok(())
    }
}
