//! Event-driven Live model. Deadlines use monotonic milliseconds.
use super::{
    agents::{self, Message, Stage, Tone},
    events::MediaCommand,
    state::NEVER,
    timer::{Clock, Timer},
};
use crate::config::Config;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Volume {
    pub letter: char,
    pub serial: u32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    pub id: Volume,
    pub label: String,
}
impl Drive {
    pub fn title(&self) -> String {
        format!("{} ({}:)", self.label, self.id.letter)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Battery {
    pub id: String,
    pub name: String,
    pub level: u8,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Hardware {
    Drives {
        mask: u32,
        attached: bool,
        items: Vec<Drive>,
    },
    Removed(u32),
    Batteries(Vec<Battery>),
    Ejected(Volume, bool),
}
pub fn letters(mask: u32) -> impl Iterator<Item = char> {
    (0..26)
        .filter(move |i| mask & (1 << i) != 0)
        .map(|i| (b'A' + i) as char)
}
pub fn battery_percent(bytes: &[u8]) -> Option<u8> {
    match bytes {
        [level @ 0..=100] => Some(*level),
        _ => None,
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Usb(Volume),
    Result,
    Caps(bool),
    Bluetooth(u8),
    Agent(String, Stage),
    Timer,
    Notice,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Pill {
    pub kind: Kind,
    pub title: String,
    pub tone: Tone,
}
impl Pill {
    pub fn width(&self) -> f32 {
        match self.kind {
            Kind::Usb(_) => 274.,
            Kind::Caps(_) => 164.,
            Kind::Bluetooth(_) => 248.,
            Kind::Notice => 322.,
            _ if self.title.chars().count() < 18 => 188.,
            _ => 256.,
        }
    }
}
#[derive(Clone, Debug)]
struct Transient {
    pill: Pill,
    start: u64,
    end: u64,
    hover: Option<u64>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Agent(u64, agents::Status),
    Drive(Drive),
    Battery(Battery),
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    pub rows: Vec<Row>,
    pub page: usize,
    pub pages: usize,
    pub has_agents: bool,
    pub pending: Option<Volume>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub clock: Option<Clock>,
    pub pill: Option<Pill>,
    pub pulse: Option<(Kind, f32)>,
    pub overview: Option<Overview>,
    pub compact_clock: bool,
}
#[derive(Default)]
pub struct Live {
    pub timer: Timer,
    pub drives: Vec<Drive>,
    pub batteries: Vec<Battery>,
    agents: Vec<(u64, agents::Status, u64)>,
    serial: u64,
    current: Option<Transient>,
    deferred_completion: Option<Pill>,
    page: usize,
    pub pending: Option<Volume>,
}
impl Live {
    fn show(&mut self, now: u64, duration: u64, kind: Kind, title: String, tone: Tone) {
        let pill = Pill { kind, title, tone };
        // Never replace an Eject button under the pointer with an unrelated target.
        if !matches!(pill.kind, Kind::Result)
            && self.current.as_ref().is_some_and(|p| p.hover.is_some())
        {
            if pill.kind == Kind::Timer {
                self.deferred_completion = Some(pill)
            }
            return;
        }
        self.current = Some(Transient {
            pill,
            start: now,
            end: now + duration,
            hover: None,
        })
    }
    pub fn sync(&mut self, cfg: &Config) {
        if !cfg.usb_alerts {
            self.drives.clear()
        }
        if !cfg.bluetooth_alerts {
            self.batteries.clear()
        }
        if !cfg.agent_monitor {
            self.agents.clear()
        }
        self.current = self.current.take().filter(|p| match p.pill.kind {
            Kind::Usb(_) | Kind::Result => cfg.usb_alerts,
            Kind::Caps(_) => cfg.caps_alerts,
            Kind::Bluetooth(_) => cfg.bluetooth_alerts,
            Kind::Agent(..) => cfg.agent_monitor,
            _ => true,
        });
    }
    pub fn beam(&mut self, now: u64, text: &str, copied: bool) -> &'static str {
        let text = text.trim();
        let link = !text.contains(char::is_whitespace)
            && text.split_once("://").is_some_and(|(scheme, host)| {
                (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
                    && !host.is_empty()
            });
        let title = match (link, copied) {
            (_, false) => "Clipboard unavailable",
            (true, true) => "Link received · Copied",
            _ => "Note received · Copied",
        };
        self.show(
            now,
            3500,
            Kind::Notice,
            title.into(),
            if copied { Tone::Success } else { Tone::Warn },
        );
        title
    }
    pub fn caps(&mut self, now: u64, on: bool) {
        self.show(
            now,
            1800,
            Kind::Caps(on),
            if on { "Caps Lock ON" } else { "Caps Lock OFF" }.into(),
            if on { Tone::Warn } else { Tone::Info },
        )
    }
    pub fn hardware(&mut self, now: u64, event: Hardware) {
        match event {
            Hardware::Drives {
                mask,
                attached,
                items,
            } => {
                self.remove(mask);
                if attached {
                    if let Some(d) = items.first() {
                        self.show(
                            now,
                            4500,
                            Kind::Usb(d.id),
                            format!("USB · {}", d.title()),
                            Tone::Info,
                        )
                    }
                }
                self.drives.extend(items);
                self.drives.sort_by_key(|d| d.id.letter);
            }
            Hardware::Removed(mask) => self.remove(mask),
            Hardware::Batteries(items) => {
                if let Some(b) = items
                    .iter()
                    .find(|b| !self.batteries.iter().any(|prior| prior.id == b.id))
                {
                    self.show(
                        now,
                        3500,
                        Kind::Bluetooth(b.level),
                        format!("{} · {}%", b.name, b.level),
                        Tone::Info,
                    )
                }
                self.batteries = items
            }
            Hardware::Ejected(id, success) => {
                self.pending = None;
                if success {
                    self.drives.retain(|d| d.id != id)
                }
                self.show(
                    now,
                    2600,
                    Kind::Result,
                    if success {
                        format!("Ejected {}:", id.letter)
                    } else {
                        "Drive busy".into()
                    },
                    if success { Tone::Success } else { Tone::Warn },
                )
            }
        }
    }
    fn remove(&mut self, mask: u32) {
        let removed = |id: Volume| letters(mask).any(|x| x == id.letter);
        self.drives.retain(|d| !removed(d.id));
        if self.usb().is_some_and(removed) {
            self.current = None
        }
    }
    pub fn opens_live(&self, now: u64) -> bool {
        self.timer.clock(now).running
            || self.current.as_ref().is_some_and(|p| {
                (p.hover.is_some() || p.end > now)
                    && !matches!(p.pill.kind, Kind::Caps(_) | Kind::Notice)
            })
    }
    pub fn usb(&self) -> Option<Volume> {
        match self.current.as_ref()?.pill.kind {
            Kind::Usb(id) => Some(id),
            _ => None,
        }
    }
    pub fn hover(&mut self, now: u64, over: bool) {
        if let Some(p) = &mut self.current {
            if over && matches!(p.pill.kind, Kind::Usb(_)) && now < p.end {
                p.hover.get_or_insert(now);
            }
            if !over {
                if let Some(t) = p.hover.take() {
                    p.end += now.saturating_sub(t)
                }
            }
        }
    }
    pub fn message(&mut self, now: u64, epoch: u64, msg: Message) {
        match msg {
            Message::Notify {
                mut title,
                detail,
                tone,
            } => {
                if !detail.is_empty() {
                    title.push_str(" · ");
                    title.push_str(&detail)
                }
                self.show(now, 3500, Kind::Notice, title, tone)
            }
            Message::Clear(name) => self.clear_name(&name),
            Message::Agent(a) => {
                let age = a.age(epoch);
                if age >= agents::TTL {
                    return;
                }
                let expiry = if a.state == Stage::Working {
                    now + (agents::TTL - age) * 1000
                } else {
                    NEVER
                };
                let changed = !self.agents.iter().any(|(_, old, _)| {
                    old.name.eq_ignore_ascii_case(&a.name)
                        && (old.state, old.step, old.total) == (a.state, a.step, a.total)
                });
                self.agents
                    .retain(|(_, old, _)| !old.name.eq_ignore_ascii_case(&a.name));
                if changed {
                    self.show(
                        now,
                        3500,
                        Kind::Agent(a.name.clone(), a.state),
                        format!("{} · {}", a.name, a.label()),
                        Tone::Info,
                    );
                    self.page = 0;
                }
                self.serial += 1;
                self.agents.insert(0, (self.serial, a, expiry));
                self.agents.truncate(16)
            }
        }
    }
    fn clear_name(&mut self, name: &str) {
        let matches = |n: &str| name.is_empty() || n.eq_ignore_ascii_case(name);
        self.agents.retain(|(_, a, _)| !matches(&a.name));
        if matches!(self.current.as_ref().map(|p|&p.pill.kind),Some(Kind::Agent(n,_)) if matches(n))
        {
            self.current = None
        }
    }
    pub fn dismiss(&mut self, id: Option<u64>) {
        if let Some(id) = id {
            if let Some((_, a, _)) = self.agents.iter().find(|(i, _, _)| *i == id) {
                self.clear_name(&a.name.clone())
            }
        } else {
            self.clear_name("")
        }
    }
    pub fn finish(&mut self, now: u64, playing: bool) -> Option<MediaCommand> {
        let done = self.timer.finish(now, playing)?;
        self.show(
            now,
            6000,
            Kind::Timer,
            if done.command.is_some() {
                "Music paused · Timer done"
            } else {
                "Timer done"
            }
            .into(),
            Tone::Success,
        );
        done.command
    }
    pub fn next_page(&mut self) {
        self.page = (self.page + 1) % self.pages()
    }
    fn pages(&self) -> usize {
        (self.agents.len() + self.drives.len() + self.batteries.len())
            .div_ceil(3)
            .max(1)
    }
    pub fn overview(&self) -> Overview {
        let pages = self.pages();
        let page = self.page.min(pages - 1);
        let rows = self
            .agents
            .iter()
            .map(|(id, a, _)| Row::Agent(*id, a.clone()))
            .chain(self.drives.iter().cloned().map(Row::Drive))
            .chain(self.batteries.iter().cloned().map(Row::Battery))
            .skip(page * 3)
            .take(3)
            .collect();
        Overview {
            rows,
            page,
            pages,
            has_agents: !self.agents.is_empty(),
            pending: self.pending,
        }
    }
    pub fn deadline(&self, now: u64, visible: bool) -> u64 {
        self.agents
            .iter()
            .map(|a| a.2)
            .fold(self.timer.deadline(now, visible), u64::min)
    }
    pub fn sample(
        &mut self,
        now: u64,
        compact: bool,
        panel: bool,
        ribbon: bool,
        due: &mut u64,
    ) -> View {
        self.agents.retain(|a| a.2 > now);
        self.page = self.page.min(self.pages() - 1);
        *due = (*due).min(self.deadline(now, panel || ribbon));
        let clock = self.timer.clock(now);
        let mut view = View {
            clock: (panel || (ribbon && clock.running)).then_some(clock),
            compact_clock: compact && clock.running,
            overview: panel.then(|| self.overview()),
            ..Default::default()
        };
        self.current = self
            .current
            .take()
            .filter(|p| p.hover.is_some() || now < p.end);
        if self.current.is_none() {
            if let Some(pill) = self.deferred_completion.take() {
                self.show(now, 6000, pill.kind, pill.title, pill.tone)
            }
        }
        if let Some(p) = &self.current {
            if p.hover.is_none() {
                *due = (*due).min(p.end)
            }
            if compact || (panel && matches!(p.pill.kind, Kind::Timer | Kind::Result)) {
                view.pill = Some(p.pill.clone())
            }
            let duration = match p.pill.kind {
                Kind::Timer => 1100,
                Kind::Agent(_, Stage::Waiting | Stage::Done | Stage::Error) => 720,
                _ => 0,
            };
            let dt = now.saturating_sub(p.start);
            if (ribbon || panel) && dt < duration {
                view.pulse = Some((p.pill.kind.clone(), dt as f32 / duration as f32));
                *due = (*due).min(now + 16);
            }
        }
        view
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn masks_battery_bounds_and_hovered_usb_lifetime() {
        assert_eq!(letters(0x82000011).collect::<String>(), "AEZ");
        for (raw, result) in [
            (&[0][..], Some(0)),
            (&[100], Some(100)),
            (&[101], None),
            (&[10, 2], None),
        ] {
            assert_eq!(battery_percent(raw), result)
        }
        let mut l = Live::default();
        l.hardware(
            0,
            Hardware::Drives {
                mask: 16,
                attached: true,
                items: vec![Drive {
                    id: Volume {
                        letter: 'E',
                        serial: 5,
                    },
                    label: "Disk".into(),
                }],
            },
        );
        l.hover(4000, true);
        l.caps(4200, true);
        assert_eq!(l.usb().unwrap().letter, 'E');
        let mut due = NEVER;
        assert!(l.sample(9000, true, false, true, &mut due).pill.is_some());
        assert_eq!(due, NEVER);
        l.hover(9000, false);
        assert!(l.sample(9499, true, false, true, &mut due).pill.is_some());
        assert_eq!(due, 9500);
        assert!(l.sample(9500, true, false, true, &mut due).pill.is_none());
    }
    #[test]
    fn completion_waits_for_the_hovered_eject_button_then_rests() {
        use crate::core::timer::Control;
        let mut l = Live::default();
        l.timer.apply(Control::Toggle, 0);
        l.show(
            1499000,
            4500,
            Kind::Usb(Volume {
                letter: 'E',
                serial: 1,
            }),
            "USB".into(),
            Tone::Info,
        );
        l.hover(1499500, true);
        assert_eq!(l.finish(1500000, false), None);
        l.hover(1501000, false);
        let mut due = NEVER;
        let view = l.sample(1505000, true, false, true, &mut due);
        assert_eq!(view.pill.unwrap().title, "Timer done");
        assert!(view.pulse.is_some());
        due = NEVER;
        assert!(l
            .sample(1506100, true, false, true, &mut due)
            .pulse
            .is_none());
        assert_eq!(due, 1511000);
        due = NEVER;
        assert!(l
            .sample(1511000, true, false, true, &mut due)
            .pill
            .is_none());
        assert_eq!(due, NEVER);
    }
    #[test]
    fn beam_titles_and_expiry_do_not_reveal_content() {
        let mut l = Live::default();
        assert_eq!(
            l.beam(100, "https://fixture.invalid/abcd", true),
            "Link received · Copied"
        );
        let mut due = u64::MAX;
        assert!(l.sample(3599, true, false, false, &mut due).pill.is_some());
        assert!(l.sample(3600, true, false, false, &mut due).pill.is_none());
        assert_eq!(l.beam(3600, "private", true), "Note received · Copied");
        assert_eq!(l.beam(3600, "private", false), "Clipboard unavailable");
    }
    #[test]
    fn caps_and_connected_battery_pills_return_to_exact_rest() {
        let mut live = Live::default();
        let sample = |l: &mut Live, now| {
            let mut due = NEVER;
            let view = l.sample(now, true, false, true, &mut due);
            (view.pill.is_some(), due)
        };
        live.caps(0, true);
        assert_eq!(sample(&mut live, 1799), (true, 1800));
        assert_eq!(sample(&mut live, 1800), (false, NEVER));
        let event = |level| {
            Hardware::Batteries(vec![Battery {
                id: "one".into(),
                name: "Headset".into(),
                level,
            }])
        };
        live.hardware(3000, event(85));
        assert_eq!(sample(&mut live, 3000), (true, 6500));
        live.hardware(6000, event(84));
        assert_eq!(sample(&mut live, 6500), (false, NEVER));
        live.hardware(7000, Hardware::Batteries(vec![]));
        live.hardware(8000, event(90));
        assert_eq!(sample(&mut live, 8000), (true, 11500));
        live.sync(&Config {
            bluetooth_alerts: false,
            ..Default::default()
        });
        assert!(live.overview().rows.is_empty());
        assert_eq!(sample(&mut live, 8001), (false, NEVER));
    }
    #[test]
    fn edge_pulse_ends_and_dismissal_preserves_neighbor_identity() {
        let mut l = Live::default();
        for n in ["Claude Code", "Codex", "Antigravity", "Fixture"] {
            l.message(
                100,
                0,
                Message::parse(&["--agent", n, "--state", "waiting"].map(String::from)).unwrap(),
            )
        }
        let mut due = NEVER;
        assert!(l.sample(819, true, false, true, &mut due).pulse.is_some());
        assert!(l.sample(820, true, false, true, &mut due).pulse.is_none());
        assert_eq!(l.overview().pages, 2);
        l.next_page();
        let Row::Agent(id, a) = l.overview().rows.remove(0) else {
            panic!()
        };
        assert_eq!(a.name, "Claude");
        assert_eq!(a.label(), "Needs input");
        l.dismiss(Some(id));
        assert_eq!(l.overview().rows.len(), 3);
        l.dismiss(None);
        assert!(l.overview().rows.is_empty());
        assert_eq!(l.deadline(1000, false), NEVER);
    }
    #[test]
    fn working_entries_refresh_then_expire_without_a_poll() {
        let mut l = Live::default();
        let m =
            Message::parse(&["--agent", "Codex", "--state", "working"].map(String::from)).unwrap();
        l.message(0, 0, m.clone());
        l.message(4000, 4, m);
        assert_eq!(l.deadline(4000, false), 1804000);
        let mut due = NEVER;
        assert!(l.sample(4000, true, false, true, &mut due).pill.is_none());
        assert!(l
            .sample(1804000, false, true, false, &mut due)
            .overview
            .unwrap()
            .rows
            .is_empty());
    }
}
