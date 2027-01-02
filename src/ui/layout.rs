use crate::core::{
    events::MediaCommand,
    live::{Row, Volume},
    state::Tab,
    timer::Control,
};
use taffy::prelude::*;

pub const WIDTH: f32 = 488.;
pub const HEIGHT: f32 = 242.;
pub fn corners(h: f32, panel: f32) -> (f32, f32) {
    let ear = (9. + 3. * panel).min(h * 0.42);
    (ear, (16. + 10. * panel).min((h - ear).max(4.)))
}
pub fn shell(f: &crate::core::state::Frame) -> (f32, f32, f32) {
    let (e, r) = corners(f.h, f.panel);
    let island = (16. + 8. * f.panel).min(f.h / 2.);
    (
        e * (1. - f.floating),
        r + (island - r) * f.floating,
        island * f.floating,
    )
}
pub const CX: f32 = WIDTH / 2.;
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}
impl Rect {
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn inset(self, d: f32) -> Self {
        rect(self.x + d, self.y + d, self.w - 2. * d, self.h - 2. * d)
    }
    pub fn center(self) -> (f32, f32) {
        (self.x + self.w / 2., self.y + self.h / 2.)
    }
    pub fn intersects(self, r: Rect) -> bool {
        self.x < r.x + r.w && self.x + self.w > r.x && self.y < r.y + r.h && self.y + self.h > r.y
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Compact,
    Timer(Control),
    Eject(Volume),
    Dismiss(Option<u64>),
    MoreLive,
    ShelfPrev,
    ShelfNext,
    ShareMode(crate::core::state::ShareMode),
    Qr,
    Stop,
    Page(i32),
    Tab(Tab),
    Gear,
    SelectAll,
    RemoveOrClear,
    Check(usize),
    Card(usize),
    Remove(usize),
    Control(MediaCommand),
}
pub const TABS: [Rect; 5] = [
    rect(32., 12., 49., 26.),
    rect(81., 12., 50., 26.),
    rect(131., 12., 64., 26.),
    rect(195., 12., 56., 26.),
    rect(251., 12., 44., 26.),
];
pub const KUBO: Rect = rect(304., 12., 36., 26.);
pub const TICKS: Rect = rect(397., 20., 19., 9.);
pub const PILL_EJECT: Rect = rect(CX + 69., 4., 54., 22.);
pub const TIMER_TITLE: Rect = rect(41., 52., 182., 16.);
pub const DIGITS: Rect = rect(77., 69., 110., 39.);
pub const TIMER_BUTTONS: [(Control, Rect, &str); 8] = [
    (Control::Less, rect(41., 76., 34., 24.), "−5"),
    (Control::More, rect(189., 76., 34., 24.), "+5"),
    (Control::Preset(15), rect(41., 110., 58., 21.), "15m"),
    (Control::Preset(25), rect(103., 110., 58., 21.), "25m"),
    (Control::Preset(45), rect(165., 110., 58., 21.), "45m"),
    (Control::Sleep, rect(41., 134., 182., 21.), "Sleep music"),
    (Control::Toggle, rect(41., 158., 106., 26.), "Start"),
    (Control::Reset, rect(151., 158., 72., 26.), "Reset"),
];
pub const ACTIVITY: Rect = rect(249., 52., 103., 18.);
pub const MORE: Rect = rect(352., 51., 47., 20.);
pub const CLEAR: Rect = rect(401., 51., 47., 20.);
pub fn live_row(i: usize) -> Rect {
    rect(248., 74. + i as f32 * 37., 200., 34.)
}
pub fn live_action(i: usize) -> Rect {
    rect(396., live_row(i).y + 5., 48., 24.)
}
pub fn dismiss(i: usize) -> Rect {
    rect(420., live_row(i).y + 5., 24., 24.)
}
pub const GEAR: Rect = rect(428., 10., 29., 29.);
pub const CLOCK: Rect = rect(348., 12., 40., 26.);
pub const COUNT: Rect = rect(40., 52., 100., 24.);
pub const SHELF_PREV: Rect = rect(144., 52., 24., 24.);
pub const SHELF_NEXT: Rect = rect(172., 52., 24., 24.);
pub const CARD_ZONE: Rect = rect(40., 80., 408., 100.);
pub const SCROLLBAR: Rect = rect(42., 181., 404., 2.5);
pub fn scroll_thumb(first: usize, len: usize) -> Rect {
    let unit = SCROLLBAR.w / len.max(4) as f32;
    rect(
        SCROLLBAR.x + unit * first.min(len.saturating_sub(4)) as f32,
        SCROLLBAR.y,
        4. * unit,
        SCROLLBAR.h,
    )
}
pub const QR: Rect = rect(206., 52., 42., 24.);
pub const SELECT_ALL: Rect = rect(267., 52., 82., 24.);
pub const REMOVE_OR_CLEAR: Rect = rect(361., 52., 88., 24.);
pub const QR_CARD: Rect = rect(51., 53., 135., 135.);
pub const WIFI: Rect = rect(206., 53., 111., 26.);
pub const INTERNET: Rect = rect(319., 53., 122., 26.);
pub const SHARE_STATUS: Rect = rect(206., 82., 235., 19.);
pub const SHARE_SCOPE: Rect = rect(206., 101., 235., 18.);
pub const SHARE_HOST: Rect = rect(206., 120., 235., 15.);
pub const SHARE_KEY: Rect = rect(206., 135., 235., 15.);
pub const SHARE_TIME: Rect = rect(206., 153., 155., 32.);
pub const STOP: Rect = rect(365., 153., 76., 32.);
pub const BACK: Rect = rect(19., 91., 17., 34.);
pub const FORWARD: Rect = rect(452., 91., 17., 34.);
pub const CITY: Rect = rect(46., 56., 191., 22.);
pub const TEMPERATURE: Rect = rect(46., 80., 193., 56.);
pub const WEATHER_INFO: Rect = rect(46., 138., 193., 44.);
pub const WEATHER_SCENE: Rect = rect(244., 54., 205., 130.);
pub const DIAL: Rect = rect(66., 51., 120., 120.);
pub const ORBIT: f32 = 54.;
pub const DIAL_LABEL: Rect = rect(95., 76., 62., 13.);
pub const DIAL_NAME: Rect = rect(82., 89., 88., 24.);
pub const DIAL_TIME: Rect = rect(93., 114., 66., 17.);
pub const DIAL_COUNTDOWN: Rect = rect(88., 132., 76., 14.);
pub const DIAL_CITY: Rect = rect(43., 172., 166., 16.);
pub const DIAL_DIVIDER: Rect = rect(212., 55., 1., 127.);
pub fn schedule_row(i: usize) -> Rect {
    rect(227., 53. + 27. * i as f32, 220., 23.)
}
pub fn schedule_fields(i: usize) -> [Rect; 3] {
    let row = schedule_row(i);
    [
        rect(row.x + 10., row.y + 6.5, 10., 10.),
        rect(row.x + 27., row.y + 1., 111., 21.),
        rect(row.x + 155., row.y + 1., 60., 21.),
    ]
}
pub const CONTROLS: [(Rect, MediaCommand); 3] = [
    (rect(114., 104., 34., 32.), MediaCommand::Previous),
    (rect(154., 104., 56., 32.), MediaCommand::TogglePlayPause),
    (rect(216., 104., 34., 32.), MediaCommand::Next),
];
pub const COVER: Rect = rect(47., 63., 64., 64.);
pub const TITLE: Rect = rect(126., 49., 312., 28.);
pub const ARTIST: Rect = rect(126., 78., 312., 20.);
pub const SEEK: Rect = rect(45., 148., 398., 3.);
pub const LYRIC_ROWS: [Rect; 2] = [rect(45., 139., 398., 19.), rect(45., 159., 398., 17.)];
pub const STRIP: Rect = rect(111., 4., 194., 22.);
pub const STRIP_CLOCK: Rect = rect(312., 4., 50., 22.);
pub fn seek(band: f32) -> Rect {
    Rect {
        y: SEEK.y + 34. * band,
        ..SEEK
    }
}
pub fn check(r: Rect) -> Rect {
    rect(r.x + 5., r.y + 5., 16., 16.)
}
pub fn remove(r: Rect) -> Rect {
    rect(r.x + r.w - 22., r.y + 3., 19., 19.)
}
pub fn icon(r: Rect) -> Rect {
    rect(r.center().0 - 16., r.y + 10., 32., 32.)
}
pub fn name(r: Rect) -> Rect {
    rect(r.x + 6., r.y + 47., r.w - 12., 19.)
}
pub fn size(r: Rect) -> Rect {
    rect(r.x + 6., r.y + 67., r.w - 12., 16.)
}
/// Compute once in DIPs. Rendering and pointer dispatch use the same boxes.
pub fn cards() -> [Rect; 4] {
    static CARDS: std::sync::OnceLock<[Rect; 4]> = std::sync::OnceLock::new();
    *CARDS.get_or_init(compute_cards)
}
fn compute_cards() -> [Rect; 4] {
    let mut tree = TaffyTree::<()>::new();
    let nodes: [NodeId; 4] = std::array::from_fn(|_| {
        tree.new_leaf(Style {
            flex_grow: 1.,
            ..Default::default()
        })
        .unwrap()
    });
    let root = tree
        .new_with_children(
            Style {
                size: Size {
                    width: length(408_f32),
                    height: length(92_f32),
                },
                gap: Size {
                    width: length(8_f32),
                    height: zero(),
                },
                ..Default::default()
            },
            &nodes,
        )
        .unwrap();
    tree.compute_layout(root, Size::MAX_CONTENT).unwrap();
    nodes.map(|n| {
        let l = tree.layout(n).unwrap();
        rect(40. + l.location.x, 82., l.size.width, l.size.height)
    })
}
pub fn hit(
    state: &crate::core::state::State,
    first: usize,
    len: usize,
    x: f32,
    y: f32,
) -> Option<Hit> {
    let tab = state.tab;
    for (r, t) in TABS.into_iter().zip(crate::core::state::tabs(
        state.config.weather_enabled,
        state.config.prayer_enabled,
    )) {
        if r.contains(x, y) {
            return Some(Hit::Tab(t));
        }
    }
    for (r, target) in [
        (GEAR, Hit::Gear),
        (BACK, Hit::Page(-1)),
        (FORWARD, Hit::Page(1)),
    ] {
        if r.contains(x, y) {
            return Some(target);
        }
    }
    if tab == Tab::Live {
        for (control, r, _) in TIMER_BUTTONS {
            if r.contains(x, y) {
                return Some(Hit::Timer(control));
            }
        }
        let view = state.live.overview();
        if view.has_agents && CLEAR.contains(x, y) {
            return Some(Hit::Dismiss(None));
        }
        if view.pages > 1 && MORE.contains(x, y) {
            return Some(Hit::MoreLive);
        }
        for (i, row) in view.rows.iter().enumerate() {
            match row {
                Row::Agent(id, _) if dismiss(i).contains(x, y) => {
                    return Some(Hit::Dismiss(Some(*id)))
                }
                Row::Drive(d) if live_action(i).contains(x, y) && view.pending.is_none() => {
                    return Some(Hit::Eject(d.id))
                }
                _ => {}
            }
        }
        return None;
    }
    if tab == Tab::Music {
        return CONTROLS
            .iter()
            .find(|(r, _)| r.contains(x, y))
            .map(|(_, cmd)| Hit::Control(*cmd));
    }
    if tab != Tab::Shelf {
        return None;
    }
    if state.share.is_some() {
        use crate::core::state::ShareMode;
        for (r, mode) in [(WIFI, ShareMode::Wifi), (INTERNET, ShareMode::Internet)] {
            if r.contains(x, y) {
                return Some(Hit::ShareMode(mode));
            }
        }
        return STOP.contains(x, y).then_some(Hit::Stop);
    }
    if len > 4 {
        if first > 0 && SHELF_PREV.contains(x, y) {
            return Some(Hit::ShelfPrev);
        }
        if first + 4 < len && SHELF_NEXT.contains(x, y) {
            return Some(Hit::ShelfNext);
        }
    }
    if QR.contains(x, y) {
        return Some(Hit::Qr);
    }
    if len > 0 {
        if SELECT_ALL.contains(x, y) {
            return Some(Hit::SelectAll);
        }
        if REMOVE_OR_CLEAR.contains(x, y) {
            return Some(Hit::RemoveOrClear);
        }
    }
    for (i, r) in cards().into_iter().enumerate() {
        let index = first + i;
        if index < len && r.contains(x, y) {
            return Some(if check(r).contains(x, y) {
                Hit::Check(index)
            } else if remove(r).contains(x, y) {
                Hit::Remove(index)
            } else {
                Hit::Card(index)
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    fn disjoint(boxes: &[Rect]) {
        for (i, &a) in boxes.iter().enumerate() {
            assert!(a.x >= 12. && a.x + a.w <= 475. && a.y >= 0. && a.y + a.h <= 224.);
            for &b in &boxes[i + 1..] {
                assert!(!a.intersects(b), "{a:?} {b:?}")
            }
        }
    }
    #[test]
    fn live_header_rows_controls_and_tab_hit_boxes_are_disjoint() {
        let mut boxes = vec![
            GEAR,
            CLOCK,
            KUBO,
            BACK,
            FORWARD,
            TIMER_TITLE,
            DIGITS,
            ACTIVITY,
            MORE,
            CLEAR,
            rect(235., 55., 1., 126.),
            rect(214., 192., 60., 5.),
        ];
        boxes.extend((0..5).map(|i| rect(TICKS.x + 4. * i as f32, TICKS.y, 2.2, TICKS.h)));
        boxes.extend(TABS);
        boxes.extend(TIMER_BUTTONS.map(|v| v.1));
        boxes.extend((0..3).map(live_row));
        disjoint(&boxes);
        let mut s = crate::core::state::State::new(Default::default(), 1);
        s.open(Tab::Live);
        for weather in [true, false] {
            for prayer in [true, false] {
                s.config.weather_enabled = weather;
                s.config.prayer_enabled = prayer;
                for (r, t) in TABS
                    .into_iter()
                    .zip(crate::core::state::tabs(weather, prayer))
                {
                    let (x, y) = r.center();
                    assert_eq!(hit(&s, 0, 0, x, y), Some(Hit::Tab(t)));
                }
            }
        }
        for (ctrl, r, _) in TIMER_BUTTONS {
            let (x, y) = r.center();
            assert_eq!(hit(&s, 0, 0, x, y), Some(Hit::Timer(ctrl)));
        }
    }
    #[test]
    fn live_row_actions_follow_the_original_agent_and_volume() {
        use crate::core::{
            agents::Message,
            live::{Drive, Hardware},
            state::State,
        };
        let mut s = State::new(Default::default(), 1);
        s.open(Tab::Live);
        let id = Volume {
            letter: 'E',
            serial: 5,
        };
        let mut options = vec![Drive {
            id,
            label: "Test".into(),
        }];
        s.live.hardware(
            0,
            Hardware::Drives {
                mask: 16,
                attached: true,
                items: options.clone(),
            },
        );
        let action = |state: &State, r: Rect| {
            let (x, y) = r.center();
            hit(state, 0, 0, x, y)
        };
        assert_eq!(action(&s, live_action(0)), Some(Hit::Eject(id)));
        options[0].id.serial = 6;
        s.live.hardware(
            1,
            Hardware::Drives {
                mask: 16,
                attached: true,
                items: options,
            },
        );
        assert_ne!(action(&s, live_action(0)), Some(Hit::Eject(id)));
        s.live.message(
            2,
            0,
            Message::parse(&["--agent", "Codex", "--state", "done"].map(String::from)).unwrap(),
        );
        let Some(Hit::Dismiss(Some(agent))) = action(&s, dismiss(0)) else {
            panic!()
        };
        assert_eq!(action(&s, CLEAR), Some(Hit::Dismiss(None)));
        s.live.dismiss(Some(agent));
        assert_eq!(action(&s, CLEAR), None);
        assert!(matches!(action(&s, live_action(0)), Some(Hit::Eject(_))));
    }
    #[test]
    fn all_six_layouts_are_disjoint() {
        for (i, mut boxes) in [
            vec![
                COUNT,
                SHELF_PREV,
                SHELF_NEXT,
                QR,
                SELECT_ALL,
                REMOVE_OR_CLEAR,
                SCROLLBAR,
            ],
            vec![
                QR_CARD,
                WIFI,
                INTERNET,
                SHARE_STATUS,
                SHARE_SCOPE,
                SHARE_HOST,
                SHARE_KEY,
                SHARE_TIME,
                STOP,
            ],
            vec![COVER, TITLE, ARTIST, SEEK],
            vec![COVER, TITLE, ARTIST, seek(1.)],
            vec![CITY, TEMPERATURE, WEATHER_INFO, WEATHER_SCENE],
            vec![DIAL, DIAL_DIVIDER, DIAL_CITY],
        ]
        .into_iter()
        .enumerate()
        {
            if i == 0 {
                boxes.extend(cards())
            }
            if i == 2 || i == 3 {
                boxes.extend(CONTROLS.map(|v| v.0));
                let y = if i == 2 { 154. } else { 188. };
                boxes.extend([rect(45., y, 60., 21.), rect(390., y, 52., 21.)]);
            }
            if i == 3 {
                boxes.extend(LYRIC_ROWS)
            }
            if i == 5 {
                boxes.extend((0..5).map(schedule_row))
            }
            boxes.extend(TABS);
            boxes.extend([
                GEAR,
                CLOCK,
                BACK,
                FORWARD,
                KUBO,
                TICKS,
                rect(214., if i == 3 { 211. } else { 192. }, 60., 5.),
            ]);
            disjoint(&boxes)
        }
    }
    #[test]
    fn astrolabe_has_disjoint_labels_rows_arrows_and_page_dots() {
        let mut boxes = vec![
            DIAL,
            DIAL_DIVIDER,
            DIAL_CITY,
            GEAR,
            CLOCK,
            KUBO,
            TICKS,
            BACK,
            FORWARD,
            rect(207., 191., 74., 7.),
        ];
        boxes.extend(TABS);
        boxes.extend((0..5).map(schedule_row));
        disjoint(&boxes);
        let labels = [DIAL_LABEL, DIAL_NAME, DIAL_TIME, DIAL_COUNTDOWN];
        disjoint(&labels);
        let (x, y) = DIAL.center();
        for r in labels {
            for xx in [r.x, r.x + r.w] {
                for yy in [r.y, r.y + r.h] {
                    assert!((xx - x).hypot(yy - y) < ORBIT - 2.);
                }
            }
        }
        for i in 0..5 {
            let fields = schedule_fields(i);
            disjoint(&fields);
            let row = schedule_row(i);
            for field in fields {
                assert!(
                    field.x >= row.x
                        && field.y >= row.y
                        && field.x + field.w <= row.x + row.w
                        && field.y + field.h <= row.y + row.h
                );
            }
            if i > 0 {
                assert_eq!(row.y - schedule_row(i - 1).y - row.h, 4.)
            }
        }
    }
    #[test]
    fn header_text_and_transport_do_not_overlap() {
        let mut items = vec![GEAR, CLOCK, TICKS, KUBO, TITLE, ARTIST, COVER, SEEK];
        items.extend(TABS);
        items.extend(CONTROLS.map(|p| p.0));
        disjoint(&items)
    }
    #[test]
    fn lyrics_clear_transport_seek_text_clock_and_art() {
        let mut boxes = vec![COVER, TITLE, ARTIST, seek(1.), rect(45., 188., 372., 21.)];
        boxes.extend(LYRIC_ROWS);
        boxes.extend(CONTROLS.map(|c| c.0));
        disjoint(&boxes);
        disjoint(&[
            rect(85., 6., 20., 20.),
            STRIP,
            STRIP_CLOCK,
            rect(386., 7., 15., 18.),
        ]);
    }
    #[test]
    fn shelf_subheader_hit_targets_keep_the_gap_inert() {
        for (r, h) in [
            (SELECT_ALL, Hit::SelectAll),
            (REMOVE_OR_CLEAR, Hit::RemoveOrClear),
        ] {
            let (x, y) = r.center();
            assert_eq!(
                hit(
                    &crate::core::state::State::new(Default::default(), 1),
                    0,
                    4,
                    x,
                    y
                ),
                Some(h)
            );
            assert_eq!(
                hit(
                    &crate::core::state::State::new(Default::default(), 1),
                    0,
                    0,
                    x,
                    y
                ),
                None
            );
        }
        assert_eq!(
            hit(
                &crate::core::state::State::new(Default::default(), 1),
                0,
                4,
                354.,
                60.
            ),
            None
        );
    }
    #[test]
    fn shelf_hit_targets_gaps_and_thumb() {
        let mut state = crate::core::state::State::new(Default::default(), 1);
        let at = |s: &crate::core::state::State, r: Rect, first, len| {
            let (x, y) = r.center();
            hit(s, first, len, x, y)
        };
        for r in [SHELF_PREV, SHELF_NEXT] {
            assert_eq!(at(&state, r, 0, 4), None)
        }
        assert_eq!(at(&state, SHELF_NEXT, 0, 6), Some(Hit::ShelfNext));
        assert_eq!(at(&state, SHELF_NEXT, 2, 6), None);
        assert_eq!(at(&state, SHELF_PREV, 2, 6), Some(Hit::ShelfPrev));
        assert_eq!(at(&state, SHELF_PREV, 0, 6), None);
        for r in &cards()[..3] {
            assert!(CARD_ZONE.contains(r.x + r.w + 4., 120.))
        }
        assert!(!CARD_ZONE.contains(182., 24.));
        for n in 5..=64 {
            let thumb = scroll_thumb(n - 4, n);
            assert!((thumb.w / SCROLLBAR.w - 4. / n as f32).abs() < 0.00001);
            assert!((thumb.x + thumb.w - SCROLLBAR.x - SCROLLBAR.w).abs() < 0.001);
        }
        state.share = Some(crate::core::state::Share::new("test".into()));
        assert_eq!(at(&state, SHELF_NEXT, 0, 6), None);
        assert_eq!(
            at(&state, INTERNET, 0, 6),
            Some(Hit::ShareMode(crate::core::state::ShareMode::Internet))
        );
        assert_eq!(at(&state, STOP, 0, 6), Some(Hit::Stop));
    }
    #[test]
    fn shelf_checkbox_icon_and_remove_are_separate() {
        let cards = cards();
        let mut items = vec![COUNT, QR, SELECT_ALL, REMOVE_OR_CLEAR, GEAR];
        items.extend(TABS);
        items.extend(cards);
        disjoint(&items);
        for (i, r) in cards.into_iter().enumerate() {
            disjoint(&[icon(r), name(r), size(r), remove(r), check(r)]);
            for (area, expected) in [
                (check(r), Hit::Check(i + 3)),
                (name(r), Hit::Card(i + 3)),
                (remove(r), Hit::Remove(i + 3)),
            ] {
                let (x, y) = area.center();
                assert_eq!(
                    hit(
                        &crate::core::state::State::new(Default::default(), 1),
                        3,
                        7,
                        x,
                        y
                    ),
                    Some(expected)
                );
            }
        }
    }
}
