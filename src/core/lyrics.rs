//! Pure millisecond LRC timeline. No wall clock, I/O or redraw timer.
use std::sync::Arc;

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Lyrics(Vec<(u64, Arc<str>)>);

fn timestamp(tag: &str) -> Option<i64> {
    let (minutes, rest) = tag.split_once(':')?;
    let (seconds, fraction) = rest.split_once('.').unwrap_or((rest, ""));
    if minutes.is_empty()
        || seconds.len() != 2
        || fraction.len() > 3
        || ![minutes, seconds, fraction]
            .iter()
            .all(|p| p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let sec = seconds.parse::<i64>().ok()?;
    if sec >= 60 {
        return None;
    }
    let ms = fraction.parse::<i64>().unwrap_or(0) * 10_i64.pow(3 - fraction.len() as u32);
    minutes
        .parse::<i64>()
        .ok()?
        .checked_mul(60000)?
        .checked_add(sec * 1000 + ms)
}
impl Lyrics {
    pub fn parse(input: &str) -> Self {
        let mut offset = 0_i64;
        let mut lines = vec![];
        for raw in input.trim_start_matches('\u{feff}').lines() {
            let mut tail = raw.trim();
            let mut times = Vec::new();
            while let Some((tag, rest)) = tail.strip_prefix('[').and_then(|s| s.split_once(']')) {
                tail = rest.trim_start();
                if let Some(t) = timestamp(tag) {
                    times.push(t)
                } else if let Some(n) = tag
                    .strip_prefix("offset:")
                    .and_then(|n| n.trim().parse().ok())
                {
                    offset = n
                }
            }
            if !times.is_empty() && !tail.is_empty() {
                let line: Arc<str> = tail.into();
                lines.extend(times.into_iter().map(|ms| (ms, line.clone())));
            }
        }
        // Positive LRC offset advances the display.
        let mut lines: Vec<_> = lines
            .into_iter()
            .map(|(ms, s)| (ms.saturating_sub(offset).max(0) as u64, s))
            .collect();
        lines.sort_by_key(|l| l.0);
        Self(lines)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    fn pair(&self, ms: u64) -> (Option<Arc<str>>, Option<Arc<str>>) {
        let i = self.0.partition_point(|l| l.0 <= ms);
        let line = |j| self.0.get(j).map(|l: &(u64, Arc<str>)| l.1.clone());
        (i.checked_sub(1).and_then(line), line(i))
    }
    pub fn next_lyric_change_ms(&self, now: u64, ms: u64, duration: u64, playing: bool) -> u64 {
        if !playing {
            return u64::MAX;
        }
        let i = self.0.partition_point(|l| l.0 <= ms);
        self.0
            .get(i)
            .filter(|l| l.0 <= duration)
            .map_or(u64::MAX, |l| now.saturating_add(l.0 - ms))
    }
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Cue {
    pub current: Option<Arc<str>>,
    pub next: Option<Arc<str>>,
    pub previous: Option<Arc<str>>,
    pub prior_next: Option<Arc<str>>,
    pub blend: f32,
}
#[derive(Default)]
pub struct Sync {
    pub lines: Lyrics,
    pub timeline: Option<(u64, u64)>,
    pub updated: u64,
    cue: Cue,
    changed: u64,
}
impl Sync {
    pub fn position(&self, now: u64, playing: bool) -> Option<(u64, u64)> {
        let (ms, total) = self.timeline?;
        let dt = if playing {
            now.saturating_sub(self.updated)
        } else {
            0
        };
        Some((ms.saturating_add(dt).min(total), total))
    }
    pub fn sample(&mut self, now: u64, playing: bool, visible: bool) -> (Cue, u64) {
        let Some((ms, total)) = self
            .position(now, playing)
            .filter(|_| visible && !self.lines.is_empty())
        else {
            self.cue = Cue::default();
            return (self.cue.clone(), u64::MAX);
        };
        let (current, next) = self.lines.pair(ms);
        if current != self.cue.current || next != self.cue.next {
            self.changed = now;
            self.cue.previous = std::mem::replace(&mut self.cue.current, current);
            self.cue.prior_next = std::mem::replace(&mut self.cue.next, next);
        }
        let mut due = self.lines.next_lyric_change_ms(now, ms, total, playing);
        let dt = now.saturating_sub(self.changed);
        self.cue.blend = super::motif::smooth(dt as f32 / 220.);
        if dt < 220 {
            due = due.min(now + 16).min(self.changed + 220)
        } else {
            self.cue.previous = None;
            self.cue.prior_next = None;
        }
        (self.cue.clone(), due)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fractions_multiple_tags_order_and_offset() {
        let l=Lyrics::parse("[ar:fixture]\n[00:12.50][01:02.50]North\n[00:02.123]East\n[00:12.50]West\n[00:02.00] \n[offset:+100]");
        assert_eq!(
            l.0,
            vec![
                (2023, "East".into()),
                (12400, "North".into()),
                (12400, "West".into()),
                (62400, "North".into())
            ]
        );
        assert_eq!(Lyrics::parse("[offset:-500]\n[00:00.10]Test").0[0].0, 600);
        assert!(Lyrics::parse(
            "[bad]skip\n[00:60.0]skip\n[ar:test]\n[999999999999999999:00.00]invalid"
        )
        .is_empty());
    }
    #[test]
    fn interpolates_seeks_and_stops_exactly_between_lines() {
        let mut sync = Sync {
            lines: Lyrics::parse("[00:01.00]North\n[00:09.142]South"),
            timeline: Some((500, 12000)),
            updated: 200,
            ..Default::default()
        };
        assert!(sync.sample(500, true, true).0.current.is_none());
        let (c, d) = sync.sample(700, true, true);
        assert_eq!(c.current.as_deref(), Some("North"));
        assert_eq!(d, 716);
        let (c, d) = sync.sample(920, true, true);
        assert_eq!(d, 8842);
        assert_eq!(sync.sample(8841, true, true).0, c);
        let c = sync.sample(8842, true, true).0;
        assert_eq!(c.previous.as_deref(), Some("North"));
        assert_eq!(c.current.as_deref(), Some("South"));
        assert_eq!(sync.position(20000, true), Some((12000, 12000)));
        sync.timeline = Some((1100, 12000));
        sync.sample(21000, false, true);
        assert_eq!(sync.sample(22000, false, true).1, u64::MAX);
        assert_eq!(sync.sample(23000, true, false), (Cue::default(), u64::MAX));
    }
}
