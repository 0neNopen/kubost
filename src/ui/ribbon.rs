use super::{
    layout::{Hit, HEIGHT, WIDTH},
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

/// UI-thread owner of the DComp target and bounded CPU copies for device loss.
pub struct Ribbon {
    pub gpu: Option<Renderer>,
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
    updated: u64,
    progress: u64,
    trim_at: u64,
    last_trim: Option<u64>,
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
        state.battery(0, status.battery, status.charging);
        let gpu = Renderer::new(window.hwnd, WIDTH, HEIGHT, scale, false)?;
        Ok(Self {
            gpu: Some(gpu),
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
            updated: 0,
            progress: 0,
            trim_at: 1750,
            last_trim: None,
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
        let mut gpu = Renderer::new(self.window.hwnd, WIDTH, HEIGHT, scale, false)?;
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
        self.status = status;
    }
    pub fn track(&mut self, now: u64, m: MediaState) {
        self.state.playback(now, m.is_playing);
        self.updated = now;
        let changed = m.thumbnail_key != self.media.thumbnail_key;
        self.media = m;
        if changed {
            self.evict();
            self.state.accent = self
                .media
                .thumbnail_key
                .as_deref()
                .and_then(|k| self.images.get(Path::new(k)))
                .map_or(NEUTRAL, |(_, _, data)| accent(data));
        }
        self.dirty |= matches!(self.state.mode, Mode::Expanded(Tab::Music) | Mode::Media);
    }
    pub fn snapshot(&mut self, f: &Frame, capture: bool) -> Result<Vec<u8>> {
        let mut media = self.media.clone();
        if let Some((elapsed, total)) = &mut media.timeline {
            *elapsed = (*elapsed + self.progress).min(*total);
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
            && (prior != Mode::Idle
                || self.state.config.idle_style != crate::config::IdleStyle::Prism
                || idle < 180000)
        {
            return Ok((now + 250).min(self.state.next).min(self.trim_at));
        }
        let frame = self.state.step(now, idle);
        let mode = self.state.mode;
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
        if mode == Mode::Expanded(Tab::Music)
            && self.media.is_playing
            && self.media.timeline.is_some()
        {
            let dt = now.saturating_sub(self.updated);
            self.dirty |= self.progress != dt / 1000;
            self.progress = dt / 1000;
            due = due.min(now + 1000 - dt % 1000);
        } else {
            self.progress = 0;
        }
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
            if self.snapshot(&frame, false).is_err() {
                self.rebuild(self.scale)?;
                self.snapshot(&frame, false)?;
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
        if self.trim_at != NEVER && matches!(mode, Mode::Active | Mode::Idle | Mode::DeepIdle) {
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
