//! Monotonic burst timing. Only sampled poses change the rendered frame.
use super::power::{Effect, Tone};
use crate::config::IdleStyle;
use std::f32::consts::{FRAC_PI_2, PI};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub unfold: f32,
    pub turn: f32,
    pub tilt: f32,
    pub breath: f32,
    pub blink: f32,
    pub hop: f32,
    pub glance: f32,
    pub happy: f32,
    pub orbit: f32,
    pub wave: Option<f32>,
}
impl Default for Pose {
    fn default() -> Self {
        Self {
            unfold: 1.,
            turn: 0.,
            tilt: 0.,
            breath: 0.,
            blink: 0.,
            hop: 0.,
            glance: 0.,
            happy: 0.,
            orbit: 0.,
            wave: None,
        }
    }
}

pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
// Smoothstep with a restrained, single spring overshoot near the detent.
fn magnetic(t: f32) -> f32 {
    smooth(t / 0.78) + 0.044 * envelope((t - 0.63) / 0.37)
}
fn envelope(t: f32) -> f32 {
    if t > 0. && t < 1. {
        (PI * t).sin().powi(2)
    } else {
        0.
    }
}
fn double_blink(t: f32) -> f32 {
    envelope((t - 0.06) / 0.36) + envelope((t - 0.53) / 0.36)
}
fn bounce(t: f32) -> f32 {
    2. * envelope(t / 0.80) - 0.18 * envelope((t - 0.8) / 0.2)
}
pub fn boot(now: u64, style: IdleStyle) -> Pose {
    let ms = now as f32;
    if style == IdleStyle::Prism {
        return Pose {
            unfold: smooth((ms - 195.) / 260.),
            hop: bounce((ms - 455.) / 370.),
            blink: double_blink((ms - 465.) / 345.),
            glance: 18_f32.to_radians()
                * (envelope((ms - 760.) / 178.) - envelope((ms - 939.) / 178.)),
            tilt: 0.055 * envelope((ms - 760.) / 357.),
            ..Default::default()
        };
    }
    let mut p = Pose {
        unfold: smooth((ms - 205.) / 330.),
        ..Default::default()
    };
    if (550..1030).contains(&now) {
        p.animate(style, (ms - 550.) / 480., false, Gesture::Turn);
    }
    p
}
pub fn preview(t: u64, style: IdleStyle) -> Pose {
    let mut p = Pose::default();
    if t < 480 {
        p.animate(style, t as f32 / 480., false, Gesture::Look(1.));
    }
    p
}
#[derive(Clone, Copy)]
enum Gesture {
    Look(f32),
    Turn,
    DoubleBlink,
}
impl Pose {
    fn animate(&mut self, style: IdleStyle, t: f32, deep: bool, gesture: Gesture) {
        match style {
            IdleStyle::Prism if deep => self.breath = envelope(t),
            IdleStyle::Prism => match gesture {
                Gesture::Look(direction) => {
                    self.glance = direction * 16_f32.to_radians() * envelope(t);
                    self.tilt = 0.095 * envelope(t);
                    self.blink = envelope((t - 0.38) / 0.30);
                }
                Gesture::Turn => {
                    self.turn = FRAC_PI_2 * magnetic(t);
                    self.hop = bounce(t);
                }
                Gesture::DoubleBlink => self.blink = double_blink(t),
            },
            IdleStyle::Orbit => self.orbit = PI * magnetic(t),
            IdleStyle::Silk => self.wave = Some(smooth(t)),
            IdleStyle::Minimal => {}
        }
    }
    /// Borrow the power and sleep timelines. Mood never sets its own timer.
    pub fn express(&mut self, tone: Tone, effect: Effect, sleep: f32) {
        if matches!(tone, Tone::Amber | Tone::Coral) {
            self.tilt += 0.11 * (1. - sleep);
            self.blink += 0.48 * (1. - self.blink);
        }
        if let Effect::Completion(t) | Effect::Surge(t) = effect {
            self.happy = envelope(t);
            self.hop += (1.65 - self.hop) * self.happy;
        }
        self.blink = (self.blink + (1. - self.blink) * sleep) * (1. - self.happy);
    }
}

pub struct Scheduler {
    seed: u64,
    context: Option<(IdleStyle, bool)>,
    next: u64,
    burst: Option<(u64, u64, Gesture)>,
}
impl Scheduler {
    pub fn new(seed: u64) -> Self {
        Self {
            seed: seed.max(1),
            context: None,
            next: u64::MAX,
            burst: None,
        }
    }
    fn random(&mut self) -> u64 {
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.seed = x;
        x
    }
    pub fn reset(&mut self) {
        self.context = None;
        self.burst = None;
        self.next = u64::MAX;
    }
    fn schedule(&mut self, now: u64, deep: bool) {
        self.next = now
            + if deep {
                9000 + self.random() % 4001
            } else {
                4500 + self.random() % 4001
            };
    }
    pub fn sample(&mut self, now: u64, style: IdleStyle, deep: bool) -> (Pose, u64) {
        let mut pose = Pose::default();
        if style == IdleStyle::Minimal {
            self.reset();
            return (pose, u64::MAX);
        }
        if self.context != Some((style, deep)) {
            self.reset();
            self.context = Some((style, deep));
            self.schedule(now, deep);
        }
        if now < self.next {
            return (pose, self.next);
        }
        if self.burst.is_none() {
            let duration = if deep {
                480
            } else {
                320 + self.random() % if style == IdleStyle::Prism { 181 } else { 161 }
            };
            let gesture = match self.random() % 6 {
                0 => Gesture::Look(-1.),
                1 => Gesture::Look(1.),
                2 | 3 => Gesture::Turn,
                _ => Gesture::DoubleBlink,
            };
            self.burst = Some((now, duration, gesture));
        }
        let (start, duration, gesture) = self.burst.unwrap();
        let elapsed = now - start;
        if elapsed >= duration {
            self.burst = None;
            self.schedule(now, deep);
            return (pose, self.next);
        }
        pose.animate(style, elapsed as f32 / duration as f32, deep, gesture);
        (pose, (now + 16).min(start + duration))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wake_unfolds_hops_blinks_twice_and_looks_both_ways() {
        let p = |t| boot(t, IdleStyle::Prism);
        assert_eq!(p(195).unfold, 0.);
        assert_eq!(p(325).unfold, 0.5);
        assert_eq!(p(455).unfold, 1.);
        assert!(p(603).hop > 1.99);
        assert!(p(548).blink > 0.99 && p(710).blink > 0.99);
        assert_eq!(p(620).blink, 0.);
        assert!(p(849).glance > 0.31 && p(1028).glance < -0.31);
        assert_eq!(p(1120), Pose::default());
    }
    #[test]
    fn power_expressions_use_the_existing_timeline_and_settle() {
        for effect in [Effect::Surge(0.5), Effect::Completion(0.5)] {
            let mut p = Pose::default();
            p.express(Tone::Emerald, effect, 0.);
            assert_eq!(p.happy, 1.);
            assert!(p.hop > 1.5);
        }
        for tone in [Tone::Coral, Tone::Amber] {
            let mut p = Pose::default();
            p.express(tone, Effect::Still, 0.);
            assert!(p.tilt > 0. && (0.4..0.6).contains(&p.blink));
            p.express(tone, Effect::Still, 1.);
            assert_eq!(p.blink, 1.);
        }
        for effect in [Effect::Surge(1.), Effect::Completion(1.), Effect::Still] {
            let mut p = Pose::default();
            p.express(Tone::Emerald, effect, 0.);
            assert_eq!(p, Pose::default());
        }
    }
    #[test]
    fn each_motif_rests_over_ninety_percent_and_only_wakes_at_deadlines() {
        for style in [IdleStyle::Prism, IdleStyle::Orbit, IdleStyle::Silk] {
            let mut scheduler = Scheduler::new(41);
            let mut now = 0;
            let mut animated = 0;
            let mut turns = 0;
            let mut tilts = 0;
            let mut doubles = 0;
            for _ in 0..300 {
                let (rest, due) = scheduler.sample(now, style, false);
                assert_eq!(rest, Pose::default());
                assert!((4500..=8500).contains(&(due - now)));
                assert_eq!(scheduler.sample(due - 1, style, false), (rest, due));
                scheduler.sample(due, style, false);
                let (p, _) = scheduler.sample(due + 165, style, false);
                match style {
                    IdleStyle::Prism => {
                        turns += u32::from(p.turn > 0.);
                        tilts += u32::from(p.tilt > 0.);
                        if p.turn == 0. && p.tilt == 0. {
                            doubles += 1;
                            let duration = scheduler.burst.unwrap().1;
                            for fraction in [0.24, 0.71] {
                                let mut pose = Pose::default();
                                pose.animate(style, fraction, false, scheduler.burst.unwrap().2);
                                assert!(pose.blink > 0.99 && pose.turn == 0.);
                            }
                            assert!(duration >= 320);
                        } else if p.turn > 0. {
                            assert!(p.hop > 1.4)
                        } else {
                            assert!(p.glance.abs() > 0.1)
                        }
                    }
                    IdleStyle::Orbit => assert!(p.orbit > 0.),
                    IdleStyle::Silk => assert!(p.wave.is_some()),
                    _ => unreachable!(),
                }
                now = due + 165;
                loop {
                    let (pose, next) = scheduler.sample(now, style, false);
                    if next > now + 16 {
                        assert_eq!(pose, rest);
                        break;
                    }
                    now = next;
                }
                let duration = now - due;
                assert!((320..=500).contains(&duration));
                animated += duration;
            }
            if style == IdleStyle::Prism {
                assert!(turns > 0 && tilts > 0 && doubles > 0)
            }
            assert!(animated * 10 < now);
        }
    }
    #[test]
    fn deep_prism_only_breathes_and_minimal_has_no_timer() {
        let mut s = Scheduler::new(11);
        let (_, d) = s.sample(0, IdleStyle::Prism, true);
        assert!((9000..=13000).contains(&d));
        s.sample(d, IdleStyle::Prism, true);
        let (p, _) = s.sample(d + 240, IdleStyle::Prism, true);
        assert_eq!(p.breath, 1.);
        assert_eq!(p.turn, 0.);
        assert_eq!(
            s.sample(d + 250, IdleStyle::Minimal, false),
            (Pose::default(), u64::MAX)
        );
    }
}
