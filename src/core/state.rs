//! The UI owns one state machine. All times are monotonic milliseconds.
use super::{
    color::{mix, Rgb, NEUTRAL},
    motif::{self, Pose, Scheduler},
    power::{Effect, Power},
};
use crate::config::{Config, IdleStyle};

pub const BOOT: u64 = 1350;
pub const NEVER: u64 = u64::MAX;
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MediaState {
    pub title: String,
    pub artist: String,
    pub is_playing: bool,
    pub has_session: bool,
    pub thumbnail_key: Option<String>,
    pub timeline: Option<(u64, u64)>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Shelf,
    Music,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Boot,
    Active,
    Idle,
    DeepIdle,
    Media,
    Expanded(Tab),
    Hidden,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub w: f32,
    pub h: f32,
    pub slide: f32,
    pub panel: f32,
    pub companion: f32,
    pub style: IdleStyle,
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
    pub config: Config,
    pub mode: Mode,
    pub tab: Tab,
    pub dragging: bool,
    pub fullscreen: bool,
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
            mode: Mode::Boot,
            tab: Tab::Shelf,
            dragging: false,
            fullscreen: false,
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
            companion: Spring::new(flag(config.idle_style != IdleStyle::Minimal)),
            sleep: zero,
            media: zero,
            bars: zero,
            wash: zero,
            tint: NEUTRAL.map(Spring::new),
            config,
        }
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
        if !self.hover && !self.expanded {
            self.dwell = now + u64::from(self.config.hover_delay_ms)
        }
        self.next = 0;
        self.hover = true;
        self.leave = NEVER;
    }
    pub fn leave(&mut self, now: u64) {
        self.hover = false;
        self.dwell = NEVER;
        if self.expanded && !self.dragging {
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
    pub fn close(&mut self) {
        self.expanded = false;
        self.dragging = false;
        self.hover = false;
        self.dwell = NEVER;
        self.leave = NEVER;
    }
    pub fn drag(&mut self, active: bool, now: u64) {
        self.dragging = active;
        if active {
            self.open(Tab::Shelf)
        } else {
            self.leave(now)
        }
    }
    pub fn hidden(&self) -> bool {
        !self.visible || (self.fullscreen && self.config.hide_in_fullscreen)
    }
    pub fn step(&mut self, now: u64, idle_ms: u64) -> Frame {
        let delay = self.config.idle_delay_secs as u64 * 1000;
        if self.hidden() {
            self.close()
        } else if now >= self.dwell {
            self.open(if self.playing { Tab::Music } else { self.tab })
        } else if now >= self.leave {
            self.close()
        }
        let mode = if self.hidden() {
            Mode::Hidden
        } else if self.expanded {
            Mode::Expanded(self.tab)
        } else if now < BOOT {
            Mode::Boot
        } else if self.playing || now < self.hold {
            Mode::Media
        } else if !self.hover && idle_ms >= delay {
            match self.config.idle_style {
                IdleStyle::Minimal => Mode::Active,
                IdleStyle::Prism if idle_ms >= 180_000 => Mode::DeepIdle,
                _ => Mode::Idle,
            }
        } else {
            Mode::Active
        };
        self.mode = mode;
        let mut due = self.dwell.min(self.leave);
        let slide = 1.
            - self
                .show
                .drive(flag(mode != Mode::Hidden), now, 360, &mut due);
        let panel = self.wide.drive(flag(self.expanded), now, 410, &mut due);
        let style = self.config.idle_style;
        let resting = matches!(mode, Mode::Idle | Mode::DeepIdle);
        let sleep = self
            .sleep
            .drive(flag(mode == Mode::DeepIdle), now, 430, &mut due);
        let wake = mode == Mode::Boot
            && style != IdleStyle::Minimal
            && (now < BOOT - 220 || (idle_ms >= delay && !self.playing));
        let companion = self
            .companion
            .drive(flag(resting || wake), now, 220, &mut due);
        let media = self
            .media
            .drive(flag(mode == Mode::Media), now, 320, &mut due);
        let bars = self.bars.drive(flag(self.playing), now, 270, &mut due);
        let dynamic = self.config.dynamic_album_color && self.playing && self.accent != NEUTRAL;
        let target = if dynamic { self.accent } else { NEUTRAL };
        let tint = std::array::from_fn(|i| self.tint[i].drive(target[i], now, 480, &mut due));
        let wash = self.wash.drive(flag(dynamic), now, 480, &mut due);
        let mut pose = Pose::default();
        if resting {
            let (current, deadline) = self.scheduler.sample(now, style, mode == Mode::DeepIdle);
            due = due.min(deadline);
            pose = current;
        } else {
            self.scheduler.reset();
        }
        match mode {
            Mode::Boot => {
                due = due.min(now + 16);
                pose = motif::boot(now, style);
            }
            Mode::Media if self.playing => due = due.min(now + 16),
            Mode::Media => due = due.min(self.hold),
            Mode::Active if self.config.idle_style != IdleStyle::Minimal && !self.hover => {
                due = due.min(now + delay.saturating_sub(idle_ms))
            }
            _ => {}
        }
        let (power, deadline) = self.power.sample(
            now,
            self.config.power_animations && (mode == Mode::Active || resting) && media == 0.,
        );
        due = due.min(deadline);
        if style == IdleStyle::Prism && companion > 0. {
            pose.express(self.power.tone(), power, sleep);
        }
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
        let compact = 156.;
        let w = compact + (208. - compact) * media;
        let w = 58. + (w + (416. - w) * panel - 58.) * growth;
        let h = (32. + 158. * panel) * growth;
        let sweep = if mode == Mode::Boot && (285..585).contains(&now) {
            (now - 285) as f32 / 300.
        } else {
            -1.
        };
        let levels = if media > 0. && bars > 0. {
            std::array::from_fn(|i| {
                let t = now as f32 * 0.008;
                4. + bars * (6. + 4. * (t * (1. + i as f32 * 0.24) + i as f32 * 2.3).sin())
            })
        } else {
            [4.; 3]
        };
        Frame {
            w,
            h,
            slide,
            panel,
            companion,
            style,
            sleep,
            pose,
            sweep,
            // Hand off the lip once the boot sweep has passed. Fade into the
            // first part of expansion, before the header takes over.
            edge_opacity: motif::smooth((now as f32 - 585.) / 285.)
                * (1. - 4. * panel).max(0.)
                * (1. - 4. * media).max(0.),
            media,
            bars: levels,
            tint: mix(NEUTRAL, tint, wash),
            wash,
            power,
        }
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
        s.config.idle_style = IdleStyle::Minimal;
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
            assert_eq!(s.next, NEVER);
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
        assert_eq!(f.edge_opacity, 0.);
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
        s.fullscreen = true;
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
        s.fullscreen = false;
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
        s.fullscreen = true;
        s.step(2010, 0);
        let partial = s.step(2100, 0).slide;
        assert!(partial > 0. && partial < 1.);
        s.fullscreen = false;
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
    fn all_presets_require_stillness_and_yield_to_input() {
        for style in IdleStyle::ALL {
            let mut s = State::new(
                Config {
                    idle_style: style,
                    ..Config::default()
                },
                1,
            );
            assert_eq!(s.step(490, 0).companion, flag(style != IdleStyle::Minimal));
            s.step(1130, 0);
            s.step(1600, 0);
            assert_eq!(s.step(11000, 9999).companion, 0.);
            s.step(11001, 10000);
            let f = s.step(11501, 10500);
            assert_eq!(f.companion, flag(style != IdleStyle::Minimal));
            if style == IdleStyle::Minimal {
                assert_eq!(s.next, NEVER)
            }
            s.step(12000, 0);
            assert_eq!(s.mode, Mode::Active);
            assert_eq!(s.step(12250, 250).companion, 0.);
        }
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
    fn power_and_motif_deadlines_coexist_and_are_suppressed_in_media() {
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
        assert_eq!(s.step(15500, 15500).power, Effect::Still);
        s.open(Tab::Music);
        s.step(16000, 0);
        s.step(17000, 0);
        assert_eq!(s.next, NEVER);
    }
}
