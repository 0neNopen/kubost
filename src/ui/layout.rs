use crate::core::{events::MediaCommand, state::Tab};
use taffy::prelude::*;

pub const WIDTH: f32 = 440.;
pub const HEIGHT: f32 = 226.;
pub fn corners(h: f32, panel: f32) -> (f32, f32) {
    let ear = (9. + 3. * panel).min(h * 0.42);
    (ear, (16. + 10. * panel).min((h - ear).max(4.)))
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
    Tab(Tab),
    Gear,
    SelectAll,
    RemoveOrClear,
    Check(usize),
    Card(usize),
    Remove(usize),
    Control(MediaCommand),
}
pub const TABS: [Rect; 2] = [rect(32., 12., 64., 25.), rect(96., 12., 64., 25.)];
pub const GEAR: Rect = rect(382., 10., 29., 29.);
pub const COUNT: Rect = rect(34., 49., 199., 24.);
pub const SELECT_ALL: Rect = rect(245., 49., 77., 24.);
pub const REMOVE_OR_CLEAR: Rect = rect(330., 49., 80., 24.);
pub const CONTROLS: [(Rect, MediaCommand); 3] = [
    (rect(114., 104., 34., 32.), MediaCommand::Previous),
    (rect(154., 104., 56., 32.), MediaCommand::TogglePlayPause),
    (rect(216., 104., 34., 32.), MediaCommand::Next),
];
pub const COVER: Rect = rect(36., 63., 64., 64.);
pub const TITLE: Rect = rect(120., 49., 282., 28.);
pub const ARTIST: Rect = rect(120., 78., 282., 20.);
pub const SEEK: Rect = rect(36., 148., 368., 3.);
pub const LYRIC_ROWS: [Rect; 2] = [rect(36., 139., 368., 19.), rect(36., 159., 368., 17.)];
pub const STRIP: Rect = rect(87., 4., 194., 22.);
pub const STRIP_CLOCK: Rect = rect(288., 4., 50., 22.);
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
                    width: length(380_f32),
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
        rect(30. + l.location.x, 77., l.size.width, l.size.height)
    })
}
pub fn hit(tab: Tab, first: usize, len: usize, x: f32, y: f32) -> Option<Hit> {
    for (r, target) in [
        (TABS[0], Hit::Tab(Tab::Shelf)),
        (TABS[1], Hit::Tab(Tab::Music)),
        (GEAR, Hit::Gear),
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
            assert!(a.x >= 12. && a.x + a.w <= 428. && a.y >= 0. && a.y + a.h <= 224.);
            for &b in &boxes[i + 1..] {
                assert!(!a.intersects(b), "{a:?} {b:?}")
            }
        }
    }
    #[test]
    fn header_text_and_transport_do_not_overlap() {
        let mut items = vec![GEAR, rect(246., 12., 130., 25.), TITLE, ARTIST, COVER, SEEK];
        items.extend(TABS);
        items.extend(CONTROLS.map(|p| p.0));
        disjoint(&items)
    }
    #[test]
    fn lyrics_clear_transport_seek_text_clock_and_art() {
        let mut boxes = vec![COVER, TITLE, ARTIST, seek(1.), rect(36., 188., 372., 21.)];
        boxes.extend(LYRIC_ROWS);
        boxes.extend(CONTROLS.map(|c| c.0));
        disjoint(&boxes);
        disjoint(&[
            rect(61., 6., 20., 20.),
            STRIP,
            STRIP_CLOCK,
            rect(362., 7., 15., 18.),
        ]);
    }
    #[test]
    fn shelf_subheader_hit_targets_keep_the_gap_inert() {
        for (r, h) in [
            (SELECT_ALL, Hit::SelectAll),
            (REMOVE_OR_CLEAR, Hit::RemoveOrClear),
        ] {
            let (x, y) = r.center();
            assert_eq!(hit(Tab::Shelf, 0, 4, x, y), Some(h));
            assert_eq!(hit(Tab::Shelf, 0, 0, x, y), None);
        }
        assert_eq!(hit(Tab::Shelf, 0, 4, 326., 60.), None);
    }
    #[test]
    fn shelf_checkbox_icon_and_remove_are_separate() {
        let cards = cards();
        let mut items = vec![COUNT, SELECT_ALL, REMOVE_OR_CLEAR, GEAR];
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
                assert_eq!(hit(Tab::Shelf, 3, 7, x, y), Some(expected));
            }
        }
    }
}
