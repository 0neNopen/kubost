use crate::core::{events::MediaCommand, state::Tab};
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
pub const TABS: [Rect; 4] = [
    rect(32., 12., 56., 26.),
    rect(88., 12., 56., 26.),
    rect(144., 12., 64., 26.),
    rect(208., 12., 60., 26.),
];
pub const GEAR: Rect = rect(428., 10., 29., 29.);
pub const CLOCK: Rect = rect(343., 12., 78., 26.);
pub const COUNT: Rect = rect(39., 52., 151., 24.);
pub const QR: Rect = rect(206., 52., 42., 24.);
pub const SELECT_ALL: Rect = rect(267., 52., 82., 24.);
pub const REMOVE_OR_CLEAR: Rect = rect(361., 52., 88., 24.);
pub const QR_CARD: Rect = rect(51., 53., 135., 135.);
pub const STOP: Rect = rect(365., 146., 76., 33.);
pub const BACK: Rect = rect(19., 91., 17., 34.);
pub const FORWARD: Rect = rect(452., 91., 17., 34.);
pub const CITY: Rect = rect(46., 56., 191., 22.);
pub const TEMPERATURE: Rect = rect(46., 80., 193., 56.);
pub const WEATHER_INFO: Rect = rect(46., 138., 193., 44.);
pub const WEATHER_SCENE: Rect = rect(244., 54., 205., 130.);
pub const PRAYER_NAME: Rect = rect(39., 83., 158., 40.);
pub const PRAYER_TIME: Rect = rect(39., 126., 158., 26.);
pub const PRAYER_PROGRESS: Rect = rect(39., 167., 153., 3.);
pub const ARC: Rect = rect(212., 56., 239., 87.);
pub fn milestone(i: usize) -> Rect {
    rect(212. + i as f32 * 48., 144., 47., 40.)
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
        return STOP.contains(x, y).then_some(Hit::Stop);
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
    fn all_six_layouts_are_disjoint() {
        for (i, mut boxes) in [
            vec![COUNT, QR, SELECT_ALL, REMOVE_OR_CLEAR],
            vec![
                QR_CARD,
                STOP,
                rect(208., 58., 236., 83.),
                rect(208., 147., 146., 31.),
            ],
            vec![COVER, TITLE, ARTIST, SEEK],
            vec![COVER, TITLE, ARTIST, seek(1.)],
            vec![CITY, TEMPERATURE, WEATHER_INFO, WEATHER_SCENE],
            vec![
                PRAYER_NAME,
                PRAYER_TIME,
                PRAYER_PROGRESS,
                ARC,
                rect(39., 51., 162., 15.),
                rect(39., 66., 155., 16.),
                rect(201., 55., 1., 125.),
            ],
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
                boxes.extend((0..5).map(milestone))
            }
            boxes.extend(TABS);
            boxes.extend([
                GEAR,
                CLOCK,
                BACK,
                FORWARD,
                rect(285., 12., 36., 26.),
                rect(214., if i == 3 { 211. } else { 192. }, 60., 5.),
            ]);
            disjoint(&boxes)
        }
    }
    #[test]
    fn header_text_and_transport_do_not_overlap() {
        let mut items = vec![GEAR, CLOCK, TITLE, ARTIST, COVER, SEEK];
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
