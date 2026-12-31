//! Power events are independent of companion motion and never run a steady frame timer.
use super::motif::smooth;
use std::f32::consts::PI;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Silver,
    Emerald,
    Amber,
    Coral,
}
impl Tone {
    pub fn for_level(percent: u8, plugged: bool) -> Self {
        match (percent, plugged) {
            (100.., _) | (_, true) => Self::Emerald,
            (0..=10, _) => Self::Coral,
            (11..=19, _) => Self::Amber,
            _ => Self::Silver,
        }
    }
    pub fn color(self) -> u32 {
        match self {
            Self::Silver => 0xf2f4f8,
            Self::Emerald => 0x30d158,
            Self::Amber => 0xff9f0a,
            Self::Coral => 0xff453a,
        }
    }
    fn interval(self) -> Option<u64> {
        match self {
            Self::Coral => Some(4500),
            Self::Amber => Some(8000),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Effect {
    #[default]
    Still,
    Completion(f32),
    Surge(f32),
    Heartbeat(f32),
}
#[derive(Clone, Copy)]
enum Burst {
    Completion,
    Surge,
    Heartbeat,
}
impl Burst {
    fn duration(self) -> u64 {
        match self {
            Self::Completion => 1100,
            Self::Surge => 800,
            Self::Heartbeat => 600,
        }
    }
    fn at(self, elapsed: u64) -> Effect {
        let t = elapsed as f32 / self.duration() as f32;
        match self {
            Self::Completion => Effect::Completion(smooth(t)),
            Self::Surge => Effect::Surge(smooth(t)),
            Self::Heartbeat => {
                let beat = |x: f32| {
                    if x > 0. && x < 1. {
                        (x * PI).sin().powi(2)
                    } else {
                        0.
                    }
                };
                Effect::Heartbeat(beat(t / 0.40) + 0.82 * beat((t - 0.45) / 0.55))
            }
        }
    }
}
#[derive(Default)]
pub struct Power {
    reading: Option<(u8, bool)>,
    event: Option<(Burst, u64)>,
    repeat: Option<u64>,
}
impl Power {
    pub fn tone(&self) -> Tone {
        self.reading
            .map_or(Tone::Silver, |(n, p)| Tone::for_level(n, p))
    }
    pub fn observe(&mut self, now: u64, level: Option<u8>, plugged: bool) {
        let old = self.reading;
        self.reading = level.map(|n| (n.min(100), plugged));
        if self.reading == old {
            return;
        }
        let Some((n, _)) = self.reading else {
            *self = Self::default();
            return;
        };
        let tone = Tone::for_level(n, plugged);
        let connected = plugged && old.is_some_and(|(_, p)| !p);
        let full = n == 100 && old.is_some_and(|(prev, _)| prev < 100 || connected);
        let prior = old.map(|(v, p)| Tone::for_level(v, p));
        if !full
            && !connected
            && prior == Some(tone)
            && !old.is_some_and(|(v, _)| v == 100 && n < 100)
        {
            return;
        }
        self.repeat = None;
        self.event = if full {
            Some(Burst::Completion)
        } else if connected {
            Some(Burst::Surge)
        } else {
            tone.interval().map(|_| Burst::Heartbeat)
        }
        .map(|b| (b, now));
    }
    pub fn sample(&mut self, now: u64, animate: bool) -> (Effect, u64) {
        let rest = (Effect::Still, u64::MAX);
        let Some((n, p)) = self.reading else {
            return rest;
        };
        let cadence = Tone::for_level(n, p).interval();
        if !animate {
            self.event = None;
            self.repeat = None;
            return rest;
        }
        if let Some(interval) = cadence {
            if self.event.is_none() && self.repeat.is_none_or(|t| now >= t) {
                self.event = Some((Burst::Heartbeat, now));
            }
            if let Some((_, start)) = self.event {
                self.repeat = Some(start + interval)
            }
        }
        if let Some((burst, start)) = self.event {
            let end = start + burst.duration();
            if now < end {
                return (burst.at(now.saturating_sub(start)), (now + 16).min(end));
            }
            self.event = None;
        }
        (Effect::Still, self.repeat.unwrap_or(u64::MAX))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_completion_is_one_shot_on_arrival_and_on_replug() {
        let mut b = Power::default();
        b.observe(0, Some(99), true);
        assert_eq!(b.sample(1, true), (Effect::Still, u64::MAX));
        b.observe(100, Some(100), true);
        assert_eq!(b.sample(650, true).0, Effect::Completion(0.5));
        b.observe(700, Some(100), true);
        assert_eq!(b.sample(1200, true), (Effect::Still, u64::MAX));
        b.observe(1300, Some(100), false);
        b.observe(1400, Some(100), true);
        assert_eq!(b.sample(1950, true).0, Effect::Completion(0.5));
        assert_eq!(b.sample(2600, true), (Effect::Still, u64::MAX));
    }
    #[test]
    fn plug_surge_is_transient_and_suppresses_warnings() {
        let mut b = Power::default();
        b.observe(0, Some(8), false);
        b.observe(100, Some(8), true);
        b.observe(300, Some(9), true);
        assert_eq!(b.sample(500, true).0, Effect::Surge(0.5));
        assert_eq!(b.sample(900, true), (Effect::Still, u64::MAX));
        assert_eq!(b.sample(9900, true), (Effect::Still, u64::MAX));
    }
    #[test]
    fn low_crossings_have_two_beats_and_no_redraw_deadline_in_between() {
        let mut b = Power::default();
        b.observe(0, Some(20), false);
        assert_eq!(b.sample(0, true), (Effect::Still, u64::MAX));
        for (start, level, interval) in [(100, 19, 8000), (9300, 10, 4500)] {
            b.observe(start, Some(level), false);
            assert_eq!(b.sample(start + 120, true).0, Effect::Heartbeat(1.));
            assert_eq!(b.sample(start + 255, true).0, Effect::Heartbeat(0.));
            assert!(matches!(b.sample(start+435,true).0,Effect::Heartbeat(v) if v>0.8));
            b.observe(start + 460, Some(level - 1), false);
            assert_eq!(
                b.sample(start + 600, true),
                (Effect::Still, start + interval)
            );
            assert_eq!(
                b.sample(start + interval - 1, true),
                (Effect::Still, start + interval)
            );
            assert_eq!(b.sample(start + interval, true).1, start + interval + 16);
        }
        assert_eq!(b.sample(14000, false), (Effect::Still, u64::MAX));
        b.observe(14001, None, false);
        assert_eq!(b.sample(14001, true), (Effect::Still, u64::MAX));
    }
}
