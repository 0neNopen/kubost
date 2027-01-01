//! A monotonic countdown. Only the dispatcher consumes completion effects.
use super::{events::MediaCommand, state::NEVER};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    Preset(u8),
    Less,
    More,
    Sleep,
    Toggle,
    Reset,
}

#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Clock {
    pub seconds: u64,
    pub minutes: u8,
    pub running: bool,
    pub sleep_music: bool,
}
impl Clock {
    pub fn display(self) -> String {
        format!("{:02}:{:02}", self.seconds / 60, self.seconds % 60)
    }
    pub fn fraction(self) -> f32 {
        self.seconds as f32 / (60. * self.minutes as f32)
    }
}
#[derive(Debug)]
pub struct Timer {
    minutes: u8,
    remaining: u64,
    end: Option<u64>,
    sleep_music: bool,
}
impl Default for Timer {
    fn default() -> Self {
        Self {
            minutes: 25,
            remaining: 25 * 60000,
            end: None,
            sleep_music: false,
        }
    }
}
impl Timer {
    fn left(&self, now: u64) -> u64 {
        self.end.map_or(self.remaining, |e| e.saturating_sub(now))
    }
    pub fn clock(&self, now: u64) -> Clock {
        Clock {
            seconds: self.left(now).div_ceil(1000),
            minutes: self.minutes,
            running: self.end.is_some(),
            sleep_music: self.sleep_music,
        }
    }
    pub fn deadline(&self, now: u64, visible: bool) -> u64 {
        match self.end {
            Some(end) if visible && end > now => now + 1 + (end - now - 1) % 1000,
            Some(end) => end,
            None => NEVER,
        }
    }
    pub fn apply(&mut self, control: Control, now: u64) {
        match control {
            Control::Sleep => self.sleep_music ^= true,
            Control::Toggle => {
                self.remaining = self.left(now);
                if self.end.take().is_none() {
                    if self.remaining == 0 {
                        self.remaining = self.minutes as u64 * 60000
                    }
                    self.end = Some(now + self.remaining)
                }
            }
            Control::Preset(n) => {
                self.minutes = n.clamp(5, 95);
                self.apply(Control::Reset, now)
            }
            Control::Reset => {
                self.end = None;
                self.remaining = self.minutes as u64 * 60000;
            }
            Control::Less | Control::More => {
                let next = if control == Control::Less {
                    self.minutes.saturating_sub(5).max(5)
                } else {
                    (self.minutes + 5).min(95)
                };
                let delta = (next as i64 - self.minutes as i64) * 60000;
                if self.left(now) as i64 + delta <= 0 {
                    return;
                }
                self.remaining = (self.left(now) as i64 + delta) as u64;
                self.minutes = next;
                self.end = self.end.map(|_| now + self.remaining);
            }
        }
    }
    pub fn finish(&mut self, now: u64, playing: bool) -> Option<Completion> {
        if now < self.end? {
            return None;
        }
        self.end = None;
        self.remaining = 0;
        Some(Completion {
            command: (playing && self.sleep_music).then_some(MediaCommand::TogglePlayPause),
        })
    }
}
#[derive(Debug, PartialEq)]
pub struct Completion {
    pub command: Option<MediaCommand>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pause_keeps_fraction_and_adjustment_tracks_original_deadline() {
        let mut t = Timer::default();
        assert_eq!(t.clock(0).display(), "25:00");
        t.apply(Control::Preset(15), 0);
        t.apply(Control::Toggle, 17);
        t.apply(Control::More, 300);
        assert_eq!(t.deadline(320, true), 1017);
        t.apply(Control::Toggle, 520);
        assert_eq!(t.deadline(2000, true), NEVER);
        t.apply(Control::Toggle, 2000);
        assert_eq!(t.deadline(2000, true), 2497);
        t.apply(Control::Less, 2000);
        assert_eq!(t.deadline(2000, false), 901497);
        t.apply(Control::Reset, 3000);
        assert_eq!(t.clock(3000).display(), "15:00");
        assert!(t.finish(2000000, true).is_none());
    }
    #[test]
    fn completion_consumes_a_single_pause_only_during_opted_in_playback() {
        for (sleep, playing) in [(false, true), (true, false), (true, true), (false, false)] {
            let mut t = Timer::default();
            if sleep {
                t.apply(Control::Sleep, 0)
            }
            t.apply(Control::Toggle, 0);
            assert_eq!(t.finish(1499999, playing), None);
            assert_eq!(
                t.finish(1500000, playing).unwrap().command,
                (sleep && playing).then_some(MediaCommand::TogglePlayPause)
            );
            assert_eq!(t.finish(1500001, playing), None);
            assert_eq!(t.deadline(1500001, true), NEVER);
        }
    }
}
