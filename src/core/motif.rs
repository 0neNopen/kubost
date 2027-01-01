//! Monotonic burst timing. Only sampled poses change the rendered frame.
use super::power::{Effect, Tone};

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
    pub stretch: f32,
    pub headphones: f32,
    pub nod: f32,
    pub night: bool,
    pub curious: f32,
    pub dream: f32,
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
            stretch: 0.,
            headphones: 0.,
            nod: 0.,
            night: false,
            curious: 0.,
            dream: 0.,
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
pub fn boot(now: u64) -> Pose {
    let ms = now as f32;
    Pose {
        unfold: smooth((ms - 195.) / 260.),
        hop: bounce((ms - 455.) / 370.),
        blink: double_blink((ms - 465.) / 345.),
        glance: 18_f32.to_radians() * (envelope((ms - 760.) / 178.) - envelope((ms - 939.) / 178.)),
        tilt: 0.055 * envelope((ms - 760.) / 357.),
        ..Default::default()
    }
}
pub fn preview(t: u64) -> Pose {
    let mut p = Pose::default();
    if t < 480 {
        p.animate(t as f32 / 480., Gesture::Look(1.));
    }
    p
}
#[derive(Clone, Copy)]
enum Gesture {
    Look(f32),
    Turn,
    DoubleBlink,
    Stretch,
}
impl Pose {
    fn animate(&mut self, t: f32, gesture: Gesture) {
        match gesture {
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
            Gesture::Stretch => {
                self.stretch = envelope(t);
                self.tilt = -0.105 * self.stretch;
                self.blink = if self.night { 0.95 * self.stretch } else { 0. };
                self.hop = 0.55 * self.stretch;
            }
        }
    }
    pub fn listen(&mut self, now: u64, nod_start: Option<u64>) {
        let t = (now % 2800) as f32 * 2. * PI / 2800.;
        self.nod = nod_start.map_or(0., |s| envelope(now.saturating_sub(s) as f32 / 220.));
        self.glance = 0.125 * t.sin();
        self.tilt = 0.038 * (2. * t).sin() + 0.14 * self.nod;
        self.hop = 0.58 * (2. * t).cos() - 1.2 * self.nod;
    }
    pub fn nap(&mut self, t: f32) {
        self.dream = t;
        self.breath = envelope(t);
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
    context: Option<bool>,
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
    pub fn sample(&mut self, now: u64, deep: bool, night: bool) -> (Pose, u64) {
        let mut pose = Pose {
            night,
            ..Default::default()
        };
        if self.context != Some(deep) {
            self.reset();
            self.context = Some(deep);
            self.schedule(now, deep);
        }
        if now < self.next {
            return (pose, self.next);
        }
        if self.burst.is_none() {
            let duration = if deep { 840 } else { 320 + self.random() % 181 };
            let gesture = match self.random() % 6 {
                0 => Gesture::Look(-1.),
                1 => Gesture::Look(1.),
                2 | 3 => Gesture::Turn,
                4 => Gesture::DoubleBlink,
                _ => Gesture::Stretch,
            };
            self.burst = Some((
                now,
                if night && matches!(gesture, Gesture::Stretch) && !deep {
                    500
                } else {
                    duration
                },
                gesture,
            ));
        }
        let (start, duration, gesture) = self.burst.unwrap();
        let elapsed = now - start;
        if elapsed >= duration {
            self.burst = None;
            self.schedule(now, deep);
            return (pose, self.next);
        }
        let t = elapsed as f32 / duration as f32;
        if deep {
            pose.nap(t)
        } else {
            pose.animate(t, gesture)
        }
        (pose, (now + 16).min(start + duration))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wake_unfolds_hops_blinks_twice_and_looks_both_ways() {
        let p = |t| boot(t);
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
    fn gestures_settle_and_rest_more_than_ninety_percent() {
        let mut scheduler = Scheduler::new(41);
        let (mut now, mut active, mut seen) = (0, 0, [false; 4]);
        for _ in 0..300 {
            let (rest, d) = scheduler.sample(now, false, true);
            assert!((4500..=8500).contains(&(d - now)));
            assert_eq!(scheduler.sample(d - 1, false, true), (rest, d));
            scheduler.sample(d, false, true);
            let len = scheduler.burst.unwrap().1;
            assert!((320..=500).contains(&len));
            let (p, _) = scheduler.sample(d + len / 2, false, true);
            seen[if p.glance != 0. {
                0
            } else if p.turn > 0. {
                1
            } else if p.stretch > 0. {
                assert!(p.blink > 0.9);
                2
            } else {
                3
            }] = true;
            now = d + len;
            active += len;
            assert_eq!(scheduler.sample(now, false, true).0, rest);
        }
        assert!(seen.into_iter().all(|b| b) && active * 10 < now);
    }
    #[test]
    fn sleep_has_infrequent_dreams_and_music_nods_once() {
        let mut s = Scheduler::new(9);
        let (_, d) = s.sample(0, true, false);
        assert!((9000..=13000).contains(&d));
        s.sample(d, true, false);
        let (mut p, _) = s.sample(d + 420, true, false);
        assert_eq!((p.breath, p.dream), (1., 0.5));
        assert_eq!(s.sample(d + 840, true, false).0, Pose::default());
        p.listen(310, Some(200));
        assert_eq!(p.nod, 1.);
        p.listen(420, Some(200));
        assert_eq!(p.nod, 0.);
    }
}
