//! The UI owns one state machine. All times are monotonic milliseconds.
use super::lyrics::{Cue, Sync};
use super::{
    color::{mix, Rgb, NEUTRAL},
    motif::{self, Pose, Scheduler},
    power::{Effect, Power},
};
use crate::{config::Config, platform::system::PrimaryWindowState};

pub const BOOT: u64 = 1350;
pub const NEVER: u64 = u64::MAX;
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MediaState {
    /// Window-derived metadata has no native position or duration.
    pub external: bool,
    pub title: String,
    pub artist: String,
    pub is_playing: bool,
    pub has_session: bool,
    pub thumbnail_key: Option<String>,
    /// Position and duration in milliseconds, sampled on receipt.
    pub timeline: Option<(u64, u64)>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Shelf,
    Music,
    Weather,
    Prayer,
    Live,
}
impl Tab {
    pub fn label(self) -> &'static str {
        match self {
            Self::Shelf => "Shelf",
            Self::Music => "Music",
            Self::Weather => "Weather",
            Self::Prayer => "Prayer",
            Self::Live => "Live",
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShareMode {
    #[default]
    Wifi,
    Internet,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Share {
    pub mode: ShareMode,
    pub files: usize,
    pub selected: bool,
    pub error: Option<&'static str>,
    pub feedback: Option<(&'static str, u64, bool)>,
    pub matrix: Option<std::sync::Arc<super::qr::Qr>>,
    pub url: String,
    pub seconds: u64,
    pub count: usize,
}
impl Share {
    pub fn pending(mode: ShareMode, files: usize, selected: bool) -> Self {
        Self {
            mode,
            files,
            selected,
            error: None,
            feedback: None,
            url: String::new(),
            matrix: None,
            seconds: 300,
            count: 0,
        }
    }
    pub fn new(url: String) -> Self {
        Self {
            matrix: super::qr::Qr::encode(url.as_bytes()).map(std::sync::Arc::new),
            url,
            ..Self::pending(ShareMode::Wifi, 0, false)
        }
    }
}
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Sky {
    pub offset: Option<i32>,
    pub city: Option<super::weather::City>,
    pub weather: Option<super::weather::Weather>,
    pub prayer: Option<super::prayer::Prayer>,
}
pub fn tabs(weather: bool, prayer: bool) -> impl Iterator<Item = Tab> {
    [
        Some(Tab::Shelf),
        Some(Tab::Music),
        weather.then_some(Tab::Weather),
        prayer.then_some(Tab::Prayer),
        Some(Tab::Live),
    ]
    .into_iter()
    .flatten()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Boot,
    Active,
    Idle,
    DeepIdle,
    Media,
    Sliver,
    Expanded(Tab),
    Hidden,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub live: super::live::View,
    pub floating: f32,
    pub top: f32,
    pub glass: bool,
    pub glint: Option<f32>,
    pub lean: f32,
    pub ripple: Option<(f32, f32)>,
    pub weather_tab: bool,
    pub prayer_tab: bool,
    pub sky: Sky,
    pub atmosphere: f32,
    pub orb: f32,
    pub reminder: bool,
    pub arrival: Option<String>,
    pub share: Option<Share>,
    pub w: f32,
    pub h: f32,
    pub slide: f32,
    pub panel: f32,
    pub companion: f32,
    pub slim: f32,
    pub strip: f32,
    pub band: f32,
    pub cue: Cue,
    pub shelf_pose: Option<Pose>,
    pub sleep: f32,
    pub pose: Pose,
    pub sweep: f32,
    pub edge_opacity: f32,
    pub media: f32,
    pub bars: [f32; 3],
    pub tint: Rgb,
    pub wash: f32,
    pub power: Effect,
}
#[derive(Clone, Copy)]
struct Spring {
    from: f32,
    to: f32,
    since: u64,
}
impl Spring {
    fn new(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            since: 0,
        }
    }
    fn at(self, now: u64, duration: u64) -> f32 {
        let dt = now.saturating_sub(self.since);
        if dt >= duration || self.from == self.to {
            return self.to;
        }
        let x = dt as f32 * 9.0 / duration as f32;
        self.to + (self.from - self.to) * (1. + x) * (-x).exp()
    }
    fn drive(&mut self, value: f32, now: u64, duration: u64, due: &mut u64) -> f32 {
        if self.to != value {
            self.from = self.at(now, duration);
            self.since = now;
            self.to = value;
        }
        let x = self.at(now, duration);
        if x != value {
            *due = (*due).min(now + 16)
        }
        x
    }
}
pub struct State {
    pub live: super::live::Live,
    pub config: Config,
    pub mode: Mode,
    pub tab: Tab,
    pub dragging: bool,
    pub window_state: PrimaryWindowState,
    pub lyrics: Sync,
    pub night: bool,
    pub sky: Sky,
    pub share: Option<Share>,
    pub pointer_x: f32,
    last_prayer: Option<i64>,
    arrival: Option<(u64, String)>,
    float: Spring,
    lean: Spring,
    drop_x: f32,
    orb: Spring,
    slim: Spring,
    strip: Spring,
    band: Spring,
    phones: Spring,
    nod: Option<u64>,
    drop_at: Option<u64>,
    pub visible: bool,
    pub playing: bool,
    pub accent: Rgb,
    pub next: u64,
    expanded: bool,
    hover: bool,
    dwell: u64,
    leave: u64,
    hold: u64,
    power: Power,
    scheduler: Scheduler,
    show: Spring,
    wide: Spring,
    companion: Spring,
    sleep: Spring,
    media: Spring,
    bars: Spring,
    wash: Spring,
    tint: [Spring; 3],
}
fn flag(value: bool) -> f32 {
    if value {
        1.
    } else {
        0.
    }
}
impl State {
    pub fn new(config: Config, seed: u64) -> Self {
        let zero = Spring::new(0.);
        Self {
            live: Default::default(),
            mode: Mode::Boot,
            tab: Tab::Shelf,
            dragging: false,
            window_state: PrimaryWindowState::Normal,
            lyrics: Sync::default(),
            night: false,
            sky: Sky::default(),
            share: None,
            pointer_x: 0.,
            arrival: None,
            last_prayer: None,
            float: Spring::new(flag(
                config.notch_shape == crate::config::NotchShape::Floating,
            )),
            lean: zero,
            drop_x: 0.,
            orb: zero,
            slim: zero,
            strip: zero,
            band: zero,
            phones: zero,
            nod: None,
            drop_at: None,
            visible: true,
            playing: false,
            accent: NEUTRAL,
            next: 0,
            expanded: false,
            hover: false,
            dwell: NEVER,
            leave: NEVER,
            hold: 0,
            power: Power::default(),
            scheduler: Scheduler::new(seed),
            show: Spring::new(1.),
            wide: zero,
            companion: Spring::new(1.),
            sleep: zero,
            media: zero,
            bars: zero,
            wash: zero,
            tint: NEUTRAL.map(Spring::new),
            config,
        }
    }
    pub fn update_prayer(&mut self, now: u64, utc: i64) {
        use super::prayer::{hhmm, Prayer, NAMES};
        self.sky.prayer = self
            .sky
            .city
            .as_ref()
            .filter(|_| self.config.prayer_enabled)
            .and_then(|c| {
                let offset = self
                    .sky
                    .offset
                    .or_else(|| self.sky.weather.map(|w| w.offset))
                    .unwrap_or_else(|| c.offset());
                let local = utc + offset as i64;
                Prayer::at(
                    local.div_euclid(1440),
                    local.rem_euclid(1440) as i32,
                    c.lat,
                    c.lon,
                    offset,
                    self.config.prayer_method,
                )
            });
        if let Some(p) = &self.sky.prayer {
            if let Some(i) = p.arrival {
                if self.last_prayer != Some(utc) {
                    self.last_prayer = Some(utc);
                    self.arrival =
                        Some((now + 15000, format!("{} · {}", NAMES[i], hhmm(p.today[i]))));
                }
            }
        } else {
            self.arrival = None
        }
        self.next = 0;
    }
    pub fn cycle(&mut self, direction: i32) {
        let list: Vec<_> = tabs(self.config.weather_enabled, self.config.prayer_enabled).collect();
        let index = list.iter().position(|t| *t == self.tab).unwrap_or(0);
        self.open(list[(index as i32 + direction).rem_euclid(list.len() as i32) as usize])
    }
    pub fn received(&mut self, now: u64) {
        self.drop_at = Some(now);
        self.drop_x = 0.;
        self.next = 0;
    }
    pub fn playback(&mut self, now: u64, playing: bool) {
        if self.playing && !playing {
            self.hold = now + 3000;
        }
        self.next = 0;
        self.playing = playing;
    }
    pub fn battery(&mut self, now: u64, level: Option<u8>, plugged: bool) {
        self.power.observe(now, level, plugged);
        self.next = 0;
    }
    pub fn over(&mut self, now: u64) {
        let usb = !self.expanded && self.live.usb().is_some() && self.mode != Mode::Sliver;
        self.live.hover(now, usb);
        if usb {
            self.dwell = NEVER;
        } else if !self.hover && !self.expanded {
            self.dwell = now + u64::from(self.config.hover_delay_ms)
        }
        self.next = 0;
        self.hover = true;
        self.leave = NEVER;
    }
    pub fn leave(&mut self, now: u64) {
        self.live.hover(now, false);
        self.hover = false;
        self.dwell = NEVER;
        if self.expanded && !self.dragging && self.share.is_none() {
            self.leave = now + 330
        }
    }
    pub fn open(&mut self, tab: Tab) {
        self.next = 0;
        self.tab = tab;
        self.expanded = true;
        self.dwell = NEVER;
        self.leave = NEVER;
    }
    pub fn is_open(&self) -> bool {
        self.expanded
    }
    pub fn close(&mut self) {
        self.drop_at = None;
        self.expanded = false;
        self.dragging = false;
        self.hover = false;
        self.dwell = NEVER;
        self.leave = NEVER;
    }
    pub fn drag(&mut self, active: bool, now: u64) {
        self.dragging = active;
        if active {
            self.drop_at = None;
            self.open(Tab::Shelf)
        } else {
            self.leave(now)
        }
    }
    pub fn dropped(&mut self, now: u64) {
        self.drag(false, now);
        self.drop_at = Some(now);
        self.drop_x = self.pointer_x;
        self.leave = now + 750;
    }
    pub fn new_track(&mut self, now: u64) {
        self.nod = (self.phones.to > 0. && self.mode == Mode::Media).then_some(now);
        self.lyrics = Sync::default();
    }
    pub fn hidden(&self) -> bool {
        !self.visible
            || (self.window_state == PrimaryWindowState::Fullscreen
                && self.config.hide_in_fullscreen)
    }
    pub fn compact_target(&self, now: u64) -> Tab {
        if self.live.opens_live(now) {
            Tab::Live
        } else if self.playing {
            Tab::Music
        } else {
            self.tab
        }
    }
    pub fn step(&mut self, now: u64, idle_ms: u64) -> Frame {
        if self.hidden()
            || self.expanded
            || self.window_state == PrimaryWindowState::Maximized && self.config.shrink_on_maximized
        {
            self.live.hover(now, false)
        } else if self.hover && self.live.usb().is_some() {
            self.dwell = NEVER;
            self.live.hover(now, true)
        }
        let delay = self.config.idle_delay_secs as u64 * 1000;
        if self.hidden() {
            self.close()
        } else if now >= self.dwell {
            self.open(self.compact_target(now))
        } else if now >= self.leave {
            self.close()
        }
        if !tabs(self.config.weather_enabled, self.config.prayer_enabled).any(|t| t == self.tab) {
            self.tab = Tab::Shelf;
        }
        let slim = self.window_state == PrimaryWindowState::Maximized
            && self.config.shrink_on_maximized
            && !self.expanded
            && !self.dragging;
        let media_slot = self.playing || now < self.hold;
        let still = !self.hover && idle_ms >= delay && !self.live.timer.clock(now).running;
        let mode = if self.hidden() {
            Mode::Hidden
        } else if self.expanded {
            Mode::Expanded(self.tab)
        } else if slim {
            Mode::Sliver
        } else if now < BOOT {
            Mode::Boot
        } else if media_slot {
            Mode::Media
        } else if still && idle_ms >= 180000 {
            Mode::DeepIdle
        } else if still {
            Mode::Idle
        } else {
            Mode::Active
        };
        self.mode = mode;
        let mut due = self.dwell.min(self.leave);
        let compact = matches!(
            mode,
            Mode::Active | Mode::Idle | Mode::DeepIdle | Mode::Media
        );
        let ribbon = compact || matches!(mode, Mode::Sliver | Mode::Expanded(_));
        let live = self.live.sample(
            now,
            compact,
            mode == Mode::Expanded(Tab::Live),
            ribbon,
            &mut due,
        );
        let occupied = live.pill.is_some() || live.compact_clock;
        let slide = 1.
            - self
                .show
                .drive(flag(mode != Mode::Hidden), now, 360, &mut due);
        let panel = self.wide.drive(flag(self.expanded), now, 410, &mut due);
        let slim = self
            .slim
            .drive(flag(mode == Mode::Sliver), now, 350, &mut due);
        // Turning off auto-slim keeps the clock over maximized title bars.
        // Only the expanded player may show lyrics there.
        let compact_music =
            !occupied && mode == Mode::Media && self.window_state != PrimaryWindowState::Maximized;
        let (cue, change) = self.lyrics.sample(
            now,
            self.playing,
            self.config.show_synced_lyrics && (compact_music || mode == Mode::Expanded(Tab::Music)),
        );
        due = due.min(change);
        let lyrics = compact_music && cue.current.is_some();
        let strip = self.strip.drive(flag(lyrics), now, 330, &mut due);
        let band = self.band.drive(
            flag(
                mode == Mode::Expanded(Tab::Music) && (cue.current.is_some() || cue.next.is_some()),
            ),
            now,
            330,
            &mut due,
        );
        let listening = compact_music && self.playing && !lyrics && still;
        let resting = !occupied && matches!(mode, Mode::Idle | Mode::DeepIdle);
        let sleep = self
            .sleep
            .drive(flag(mode == Mode::DeepIdle), now, 430, &mut due);
        let wake = mode == Mode::Boot && (now < BOOT - 220 || (still && !self.playing));
        let companion =
            self.companion
                .drive(flag(resting || wake || listening), now, 220, &mut due);
        let phones = self.phones.drive(flag(listening), now, 220, &mut due);
        let media = self.media.drive(
            flag(mode == Mode::Media || (mode == Mode::Sliver && self.playing)),
            now,
            320,
            &mut due,
        );
        let bars = self.bars.drive(flag(self.playing), now, 270, &mut due);
        let dynamic = self.config.dynamic_album_color && self.playing && self.accent != NEUTRAL;
        let target = if dynamic { self.accent } else { NEUTRAL };
        let tint = std::array::from_fn(|i| self.tint[i].drive(target[i], now, 480, &mut due));
        let wash = self.wash.drive(flag(dynamic), now, 480, &mut due);
        let mut pose = Pose::default();
        if resting {
            let (current, deadline) =
                self.scheduler
                    .sample(now, mode == Mode::DeepIdle, self.night);
            due = due.min(deadline);
            pose = current;
        } else {
            self.scheduler.reset();
        }
        let moving_bars = !occupied && mode == Mode::Media && self.playing && !lyrics;
        if now < BOOT {
            due = due.min(now + 16);
        }
        match mode {
            Mode::Boot => pose = motif::boot(now),
            Mode::Media if moving_bars => due = due.min(now + 16),
            Mode::Media if !self.playing => due = due.min(self.hold),
            Mode::Active if !self.hover && !live.compact_clock => {
                due = due.min(now + delay.saturating_sub(idle_ms))
            }
            _ => {}
        }
        if listening {
            pose.listen(now, self.nod)
        }
        pose.headphones = phones;
        let (power, deadline) = self.power.sample(
            now,
            self.config.power_animations
                && live.clock.is_none()
                && live.pulse.is_none()
                && (matches!(mode, Mode::Active | Mode::Media | Mode::Sliver) || resting),
        );
        due = due.min(deadline);
        if companion > 0. {
            pose.express(self.power.tone(), power, sleep);
        }
        let mut shelf_pose = None;
        if mode == Mode::Expanded(Tab::Shelf) {
            if self.dragging {
                shelf_pose = Some(Pose {
                    curious: 1.,
                    ..Default::default()
                });
            } else if let Some(start) = self.drop_at {
                let t = now.saturating_sub(start) as f32 / 560.;
                if t < 1. {
                    let joy = (std::f32::consts::PI * t).sin();
                    shelf_pose = Some(Pose {
                        happy: joy,
                        hop: joy * 2.,
                        ..Default::default()
                    });
                    due = due.min(now + 16);
                }
            }
        }
        // A short accent pulse replaces continuous EQ motion on the sliver.
        let mut pulse = 0.;
        if mode == Mode::Sliver && self.playing && live.clock.is_none() {
            let phase = now % 7200;
            if phase < 420 {
                pulse = (phase as f32 * std::f32::consts::PI / 420.).sin();
                due = due.min(now + 16)
            } else {
                due = due.min(now + 7200 - phase)
            }
        }
        let floating = self.float.drive(
            flag(self.config.notch_shape == crate::config::NotchShape::Floating),
            now,
            320,
            &mut due,
        );
        let top = floating * (7. - 3. * slim);
        let lean = self.lean.drive(
            if self.dragging {
                (self.pointer_x / 40.).clamp(-4., 4.)
            } else {
                0.
            },
            now,
            190,
            &mut due,
        );
        let ripple = self
            .drop_at
            .filter(|_| mode == Mode::Expanded(Tab::Shelf))
            .and_then(|t| {
                let dt = now.saturating_sub(t);
                (dt < 480).then_some((self.drop_x, dt as f32 / 480.))
            });
        let mut atmosphere = 0.;
        let sky_panel = mode == Mode::Expanded(Tab::Weather);
        if !occupied
            && self.sky.weather.is_some()
            && self.config.weather_enabled
            && self.config.weather_effects
            && (sky_panel
                || (matches!(mode, Mode::Idle | Mode::Active)
                    && self.window_state == PrimaryWindowState::Normal))
        {
            let interval = if sky_panel { 10500 } else { 14200 };
            let phase = now % interval;
            let span = if sky_panel { 1600 } else { 1080 };
            if phase < span {
                atmosphere = phase as f32 / span as f32;
                due = due.min(now + 16)
            } else {
                due = due.min(now + interval - phase)
            }
        }
        let orb = if mode == Mode::Expanded(Tab::Prayer) {
            self.orb.drive(
                self.sky.prayer.as_ref().map_or(0., |p| p.progress),
                now,
                680,
                &mut due,
            )
        } else {
            self.orb = Spring::new(0.);
            0.
        };
        let reminder = self.config.prayer_enabled
            && self.sky.prayer.as_ref().is_some_and(|p| {
                p.remaining > 0 && p.remaining <= self.config.prayer_reminder_mins as i32
            });
        self.arrival = self
            .arrival
            .take()
            .filter(|(end, _)| *end > now && self.config.prayer_enabled);
        let arrival = self
            .arrival
            .as_ref()
            .filter(|_| {
                matches!(
                    mode,
                    Mode::Active | Mode::Idle | Mode::DeepIdle | Mode::Media
                )
            })
            .map(|(end, label)| {
                due = due.min(*end);
                label.clone()
            });
        if slide == 1. && mode == Mode::Hidden {
            due = NEVER;
        }
        self.next = due;
        let growth = Spring {
            from: 0.,
            to: 1.,
            since: 0,
        }
        .at(now, 480);
        let base = if let Some(p) = &live.pill {
            p.width()
        } else if live.compact_clock {
            194. + 42. * media
        } else {
            156. + 52. * media + 148. * strip
        };
        let w = base + (104. + 14. * media - base) * slim;
        let w = 58. + (w + (460. - w) * panel - 58.) * growth;
        let compact_h = 32. - (21. + floating) * slim;
        let h = (compact_h + (206. + 18. * band - compact_h) * panel) * growth;
        let sweep = if mode == Mode::Boot && (285..585).contains(&now) {
            (now - 285) as f32 / 300.
        } else {
            -1.
        };
        let levels = if slim > 0. && !moving_bars {
            [2. + pulse, 3. + pulse, 2. + pulse]
        } else if lyrics || occupied {
            [7., 11., 8.]
        } else if media > 0. && bars > 0. {
            std::array::from_fn(|i| {
                let t = now as f32 * 0.008;
                4. + bars * (6. + 4. * (t * (1. + i as f32 * 0.24) + i as f32 * 2.3).sin())
            })
        } else {
            [4.; 3]
        };
        Frame {
            live,
            floating,
            top,
            glass: self.config.material == crate::config::SurfaceMaterial::LiquidGlass,
            glint: (self.hover
                && self.config.material == crate::config::SurfaceMaterial::LiquidGlass)
                .then_some(self.pointer_x),
            lean,
            ripple,
            weather_tab: self.config.weather_enabled,
            prayer_tab: self.config.prayer_enabled,
            sky: Sky {
                weather: self.sky.weather,
                city: matches!(mode, Mode::Expanded(Tab::Weather | Tab::Prayer))
                    .then(|| self.sky.city.clone())
                    .flatten(),
                prayer: if mode == Mode::Expanded(Tab::Prayer) {
                    self.sky.prayer.clone()
                } else {
                    None
                },
                offset: None,
            },
            atmosphere,
            orb,
            reminder,
            arrival,
            share: self.share.clone(),
            w,
            h,
            slide,
            panel,
            companion,
            slim,
            strip,
            band,
            cue,
            shelf_pose,
            sleep,
            pose,
            sweep,
            // Hand off the lip once the boot sweep has passed. Fade into the
            // first part of expansion, before the header takes over.
            edge_opacity: motif::smooth((now as f32 - 585.) / 285.) * (1. - 4. * panel).max(0.),
            media,
            bars: levels,
            tint: mix(NEUTRAL, tint, wash),
            wash,
            power,
        }
    }
}

#[cfg(test)]
mod sky_tests {
    use super::*;
    #[test]
    fn weather_bursts_rest_and_respect_visibility() {
        use super::super::weather::{Weather, WeatherMood};
        let mut s = State::new(Default::default(), 1);
        s.sky.weather = Some(Weather {
            mood: WeatherMood::Storm,
            code: 95,
            temp: 21,
            feels: 20,
            high: 25,
            low: 19,
            offset: 420,
        });
        s.step(1130, 0);
        let f = s.step(14000, 0);
        assert_eq!(f.atmosphere, 0.);
        assert_eq!(s.next, 14200);
        assert!(s.step(14740, 0).atmosphere > 0.);
        assert_eq!(s.step(15280, 0), f);
        s.config.weather_effects = false;
        assert_eq!(s.step(28900, 0).atmosphere, 0.);
        s.config.weather_effects = true;
        s.window_state = PrimaryWindowState::Maximized;
        assert_eq!(s.step(28900, 0).atmosphere, 0.);
        s.window_state = PrimaryWindowState::Fullscreen;
        s.step(29000, 0);
        s.step(29500, 0);
        assert_eq!(s.next, NEVER);
    }
    #[test]
    fn timer_uses_second_boundaries_even_with_music_and_suspends_ticks_hidden() {
        use crate::core::timer::Control;
        let mut s = State::new(Config::default(), 1);
        s.playback(1800, true);
        s.live.timer.apply(Control::Toggle, 2103);
        s.step(2103, 0);
        let frame = s.step(2750, 0);
        assert!(frame.live.compact_clock);
        assert_eq!(s.next, 3103);
        assert_eq!(s.step(3102, 0), frame);
        assert_eq!(s.step(3103, 0).live.clock.unwrap().seconds, 1499);
        s.window_state = PrimaryWindowState::Maximized;
        s.step(3200, 0);
        let sliver = s.step(3700, 0);
        assert!(!sliver.live.compact_clock && sliver.live.clock.is_some());
        assert_eq!(s.next, 4103);
        s.window_state = PrimaryWindowState::Fullscreen;
        s.step(4000, 0);
        s.step(4600, 0);
        assert_eq!(s.next, NEVER);
        assert_eq!(s.live.deadline(4600, false), 1502103);
        s.window_state = PrimaryWindowState::Normal;
        s.open(Tab::Live);
        s.live.timer.apply(Control::Toggle, 5000);
        s.step(5000, 0);
        s.step(5800, 0);
        assert_eq!(s.next, NEVER);
    }
    #[test]
    fn optional_navigation_and_arrival_deadlines() {
        let mut s = State::new(Config::default(), 1);
        s.cycle(-1);
        assert_eq!(s.tab, Tab::Live);
        s.cycle(-1);
        assert_eq!(s.tab, Tab::Prayer);
        s.config.weather_enabled = false;
        s.cycle(-1);
        assert_eq!(s.tab, Tab::Music);
        s.close();
        s.sky.city = Some(super::super::weather::City::curated(0));
        s.update_prayer(0, 1440 * 20000);
        let t = 1440 * 20000 + s.sky.prayer.as_ref().unwrap().today[1] as i64 - 420;
        s.update_prayer(2000, t - 10);
        assert!(s.step(2000, 0).reminder);
        s.update_prayer(3000, t);
        assert!(s.step(3000, 0).arrival.unwrap().starts_with("Dzuhur"));
        s.update_prayer(17000, t);
        assert!(s.step(18000, 0).arrival.is_none());
        s.open(Tab::Shelf);
        s.received(19000);
        assert!(s.step(19240, 0).ripple.is_some());
        assert!(s.step(19480, 0).ripple.is_none());
        assert!(s.step(19600, 0).shelf_pose.is_none());
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> State {
        State::new(Config::default(), 345)
    }
    #[test]
    fn startup_and_stillness_boundaries() {
        let mut s = state();
        assert_eq!(s.step(0, 0).h, 0.);
        let f = s.step(500, 0);
        assert_eq!(f.h, 32.);
        assert!(f.sweep > 0.);
        assert_eq!(f.edge_opacity, 0.);
        assert!((0.1..0.9).contains(&s.step(715, 0).edge_opacity));
        assert_eq!(s.step(900, 0).edge_opacity, 1.);
        s.step(1180, 0);
        let f = s.step(1400, 0);
        assert_eq!(s.mode, Mode::Active);
        assert_eq!(f.companion, 0.);
        s.step(9999, 9999);
        assert_eq!(s.next, 10000);
        s.step(10000, 10000);
        assert_eq!(s.mode, Mode::Idle);
        let f = s.step(10500, 10500);
        assert_eq!(f.companion, 1.);
        assert!(s.next > 13000);
        assert_eq!(s.step(10900, 10900), f);
        s.step(180000, 180000);
        assert_eq!(s.mode, Mode::DeepIdle);
        s.step(180250, 1);
        assert_eq!(s.mode, Mode::Active);
        assert_eq!(s.step(180600, 351).companion, 0.);
    }
    #[test]
    fn dwell_uses_the_selected_delay_and_drag_bypasses_it() {
        for delay in crate::config::HOVER_DELAYS {
            let mut s = state();
            s.config.hover_delay_ms = delay;
            s.over(2000);
            let deadline = 2000 + u64::from(delay);
            s.over(deadline - 1);
            s.step(deadline - 1, 0);
            assert_eq!(s.mode, Mode::Active);
            s.step(deadline, 0);
            assert_eq!(s.mode, Mode::Expanded(Tab::Shelf));
            s.close();
            s.drag(true, 3000);
            s.step(3000, 0);
            assert_eq!(s.mode, Mode::Expanded(Tab::Shelf));
        }
    }
    #[test]
    fn disabled_power_animation_cancels_events_and_repeats() {
        let mut s = state();

        s.step(1500, 0);
        s.battery(2000, Some(10), false);
        s.step(2100, 0);
        assert_eq!(s.next, 2116);
        s.config.power_animations = false;
        for (t, n, plugged) in [
            (2200, 10, false),
            (2300, 8, true),
            (3000, 100, true),
            (4000, 18, false),
            (13000, 18, false),
        ] {
            s.battery(t, Some(n), plugged);
            assert_eq!(s.step(t, 0).power, Effect::Still);
            assert_eq!(s.next, t + 10000);
        }
    }
    #[test]
    fn hover_dwell_leave_and_drag_are_exclusive() {
        let mut s = state();
        s.step(12000, 12000);
        s.over(12100);
        s.step(12219, 0);
        assert_eq!(s.mode, Mode::Active);
        s.leave(12219);
        s.step(12300, 0);
        assert_eq!(s.mode, Mode::Active);
        s.over(13000);
        s.step(13120, 0);
        assert_eq!(s.mode, Mode::Expanded(Tab::Shelf));
        s.leave(13300);
        s.step(13700, 0);
        assert_eq!(s.mode, Mode::Active);
        s.open(Tab::Music);
        s.drag(true, 14000);
        s.leave(14000);
        s.step(17000, 17000);
        assert_eq!(s.mode, Mode::Expanded(Tab::Shelf));
        s.drag(false, 17000);
        s.step(18000, 0);
        assert_eq!(s.mode, Mode::Active);
    }
    #[test]
    fn playing_preempts_sleep_pause_hold_and_color_spring() {
        let mut s = state();
        s.playback(2000, true);
        s.accent = [0.9, 0.4, 0.5];
        s.step(2000, 200000);
        let f = s.step(2500, 200000);
        assert_eq!(f.w, 208.);
        assert_eq!(f.edge_opacity, 1.);
        assert_eq!(s.mode, Mode::Media);
        assert_eq!(s.next, 2516);
        s.accent = [0.5, 0.8, 0.7];
        let a = s.step(2600, 200000);
        assert_eq!(a.tint, f.tint);
        assert_ne!(s.step(2800, 200000).tint, a.tint);
        s.playback(3000, false);
        s.step(3000, 0);
        let f = s.step(3600, 0);
        assert_eq!(s.next, 6000);
        assert_eq!(f.bars, [4.; 3]);
        assert_eq!(f.wash, 0.);
        s.step(6000, 0);
        assert_eq!(s.mode, Mode::Active);
    }
    #[test]
    fn hidden_cancels_all_deadlines_and_reverses() {
        let mut s = state();
        s.open(Tab::Music);
        s.step(2000, 0);
        s.window_state = PrimaryWindowState::Fullscreen;
        s.step(2600, 0);
        assert_eq!(s.mode, Mode::Hidden);
        s.playback(2800, true);
        assert_eq!(s.step(3100, 0).slide, 1.);
        assert_eq!(s.next, NEVER);
        s.config.hide_in_fullscreen = false;
        assert_eq!(s.step(3300, 0).slide, 1.);
        assert_eq!(s.step(3800, 0).slide, 0.);
        assert_eq!(s.mode, Mode::Media);
        s.visible = false;
        s.window_state = PrimaryWindowState::Normal;
        s.step(3900, 0);
        assert_eq!(s.mode, Mode::Hidden);
    }
    #[test]
    fn still_at_launch_does_not_flash_the_clock() {
        let mut state = state();
        for ms in (0..=1600).step_by(16) {
            assert_eq!(state.step(ms, 20000 + ms).companion, 1.);
        }
        assert_eq!(state.mode, Mode::Idle);
        state.over(1601);
        state.step(1601, 21601);
        assert_eq!(state.mode, Mode::Active);
    }

    #[test]
    fn interrupting_a_slide_keeps_its_position_and_rearms_motion() {
        let mut s = state();
        s.step(2000, 0);
        s.window_state = PrimaryWindowState::Fullscreen;
        s.step(2010, 0);
        let partial = s.step(2100, 0).slide;
        assert!(partial > 0. && partial < 1.);
        s.window_state = PrimaryWindowState::Normal;
        let restored = s.step(2100, 0);
        assert!((restored.slide - partial).abs() < 0.00001);
        assert!(s.next <= 2116);
        assert_eq!(s.step(2600, 0).slide, 0.);
    }

    #[test]
    fn configured_delay_and_charging_feedback_settle() {
        let mut state = state();
        state.config.idle_delay_secs = 30;
        state.step(2000, 10000);
        state.step(2500, 10500);
        assert_eq!(state.mode, Mode::Active);
        assert_eq!(state.next, 22000);
        state.battery(2500, Some(66), false);
        state.battery(3000, Some(66), true);
        assert!(matches!(state.step(3400, 11400).power, Effect::Surge(_)));
        assert_eq!(state.step(4000, 12000).power, Effect::Still);
        assert_eq!(state.next, 22000);
        state.step(22000, 30000);
        assert_eq!(state.mode, Mode::Idle);
    }
    #[test]
    fn sliver_has_no_idle_animation_and_blooms_on_entry() {
        let mut s = state();
        s.window_state = PrimaryWindowState::Maximized;
        s.step(2000, 2000);
        let f = s.step(2500, 2000);
        assert_eq!((f.w, f.h, f.companion, s.next), (104., 11., 0., NEVER));
        assert_eq!(s.step(50000, 50000), f);
        s.playback(51000, true);
        s.step(51000, 51000);
        let f = s.step(52000, 52000);
        assert_eq!((f.w, f.h, f.edge_opacity), (118., 11., 1.));
        assert!(s.next > 53000);
        s.over(53000);
        s.step(53119, 0);
        assert_eq!(s.mode, Mode::Sliver);
        s.step(53120, 0);
        assert_eq!(s.mode, Mode::Expanded(Tab::Music));
        assert_eq!(s.step(53600, 0).h, 206.);
        s.close();
        s.drag(true, 54000);
        assert!(s.step(54100, 0).shelf_pose.unwrap().curious > 0.);
        s.dropped(55000);
        assert!(s.step(55280, 0).shelf_pose.unwrap().happy > 0.9);
        s.close();
        s.config.shrink_on_maximized = false;
        s.step(56000, 0);
        assert_eq!(s.step(57000, 0).w, 208.);
    }
    #[test]
    fn maximized_without_shrinking_keeps_clock_and_reserves_lyrics_for_expansion() {
        let mut s = state();
        s.window_state = PrimaryWindowState::Maximized;
        s.config.shrink_on_maximized = false;
        s.config.show_synced_lyrics = true;
        s.playback(2000, true);
        s.step(2000, 12000);
        assert_eq!(s.step(2500, 12500).pose.headphones, 0.);
        s.lyrics.lines = super::super::lyrics::Lyrics::parse("[00:00.00]First\n[00:10.20]Next");
        s.lyrics.timeline = Some((0, 20000));
        s.lyrics.updated = 2500;
        s.step(2500, 12500);
        let f = s.step(3000, 13000);
        assert_eq!((f.w, f.h, f.companion, f.strip), (208., 32., 0., 0.));
        assert!(f.cue.current.is_none());
        s.open(Tab::Music);
        s.step(3100, 0);
        let f = s.step(3600, 0);
        assert_eq!(f.cue.current.as_deref(), Some("First"));
        assert_eq!(f.h, 224.);
    }
    #[test]
    fn music_headphones_yield_to_work_and_static_lyrics() {
        let mut s = state();
        s.playback(2000, true);
        s.step(2000, 12000);
        assert_eq!(s.step(2500, 12500).pose.headphones, 1.);
        s.new_track(2500);
        assert_eq!(s.step(2610, 12610).pose.nod, 1.);
        s.step(2700, 0);
        assert_eq!(s.step(3000, 300).companion, 0.);
        s.config.show_synced_lyrics = true;
        s.lyrics.lines = super::super::lyrics::Lyrics::parse("[00:00.00]First\n[00:10.20]Next");
        s.lyrics.timeline = Some((0, 20000));
        s.lyrics.updated = 3000;
        s.step(3000, 11000);
        let f = s.step(3500, 11500);
        assert_eq!(
            (f.w, f.edge_opacity, f.companion, s.next),
            (356., 1., 0., 13200)
        );
        assert_eq!(s.step(10000, 18000), f);
        s.open(Tab::Music);
        s.step(10000, 0);
        assert_eq!(s.step(11000, 0).h, 224.);
        s.config.show_synced_lyrics = false;
        s.step(12000, 0);
        assert_eq!(s.step(12500, 0).h, 206.);
    }
    #[test]
    fn kubo_shares_power_deadlines_and_never_replaces_the_working_clock() {
        let mut s = State::new(Config::default(), 1);
        s.battery(0, Some(70), false);
        s.step(1130, 0);
        s.battery(3000, Some(70), true);
        let active = s.step(3400, 0);
        assert_eq!((active.companion, active.pose.happy), (0., 0.));
        s.battery(4000, Some(70), false);
        s.step(10000, 10000);
        let rest = s.step(10500, 10500);
        let gesture = s.next;
        for (start, level, duration) in [(11000, 70, 800), (12000, 100, 1100)] {
            s.battery(start, Some(level), true);
            let frame = s.step(start + duration / 2, start + duration / 2);
            assert_eq!(frame.pose.happy, 1.);
            assert!(frame.pose.hop > 1. && frame.power != Effect::Still);
            let settled = s.step(start + duration, start + duration);
            assert_eq!(settled.pose, rest.pose);
            assert_eq!(s.next, gesture);
        }
        s.battery(14000, Some(18), false);
        let low = s.step(14600, 14600);
        assert!(low.pose.tilt > 0. && low.pose.blink > 0.4);
        s.config.power_animations = false;
        s.battery(14800, Some(18), true);
        assert_eq!(s.step(15200, 15200).pose, Pose::default());
        s.step(180000, 180000);
        let sleep = s.step(180500, 180500);
        assert_eq!(sleep.pose.blink, 1.);
        assert_eq!(sleep.sleep, 1.);
        assert!(s.next >= 189000);
        assert_eq!(s.step(186000, 186000), sleep);
    }

    #[test]
    fn power_and_motif_deadlines_coexist_and_continue_in_media() {
        let mut s = state();
        s.battery(0, Some(40), false);
        s.step(10000, 10000);
        s.battery(11000, Some(10), false);
        s.step(11000, 11000);
        assert_eq!(s.next, 11016);
        let f = s.step(11600, 11600);
        assert_eq!(f.power, Effect::Still);
        assert!(s.next > 12000 && s.next <= 15500);
        s.playback(12000, true);
        s.step(12000, 12000);
        assert!(matches!(s.step(15500, 15500).power, Effect::Heartbeat(_)));
        s.open(Tab::Music);
        s.step(16000, 0);
        s.step(17000, 0);
        assert_eq!(s.next, NEVER);
    }
}
