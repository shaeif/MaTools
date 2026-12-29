//! Where widgets go on the screen: snapping a widget that was dragged, and
//! finding a free place for one that opens. All in physical pixels, like
//! [`Position`] and [`Area`].

use crate::{Area, Position};

/// A dragged widget let go this close to an edge or a neighbour moves to it.
pub const SNAP_DISTANCE: i32 = 12;
/// The space left between widgets that snap side by side, and between a
/// widget and the screen edge it opens against.
pub const GAP: i32 = 12;

/// A widget window on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn at(position: Position, width: u32, height: u32) -> Rect {
        Rect {
            x: position.x,
            y: position.y,
            width,
            height,
        }
    }

    fn right(&self) -> i32 {
        self.x.saturating_add(self.width as i32)
    }

    fn bottom(&self) -> i32 {
        self.y.saturating_add(self.height as i32)
    }

    fn grown(&self, by: i32) -> Rect {
        Rect {
            x: self.x - by,
            y: self.y - by,
            width: (self.width as i32 + 2 * by).max(0) as u32,
            height: (self.height as i32 + 2 * by).max(0) as u32,
        }
    }

    pub(crate) fn overlaps(&self, other: &Rect) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    fn inside(&self, area: &Area) -> bool {
        self.x >= area.x
            && self.y >= area.y
            && self.right() <= area.x + area.width as i32
            && self.bottom() <= area.y + area.height as i32
    }
}

fn area_rect(area: &Area) -> Rect {
    Rect {
        x: area.x,
        y: area.y,
        width: area.width,
        height: area.height,
    }
}

/// The closest of `candidates` to `now`, if it is within [`SNAP_DISTANCE`].
fn nearest(now: i32, candidates: &[i32]) -> i32 {
    candidates
        .iter()
        .copied()
        .filter(|c| (c - now).abs() <= SNAP_DISTANCE)
        .min_by_key(|c| (c - now).abs())
        .unwrap_or(now)
}

/// Where a widget let go at `moving` settles: flush against a screen edge
/// it is near, a [`GAP`] away from a neighbouring widget, or lined up with
/// that neighbour's edges. Each axis snaps on its own; a widget near
/// nothing stays where it was let go.
pub fn snap(moving: Rect, others: &[Rect], screens: &[Area]) -> Position {
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    let w = moving.width as i32;
    let h = moving.height as i32;

    for screen in screens.iter().map(area_rect) {
        if !moving.overlaps(&screen) {
            continue;
        }
        xs.extend([screen.x, screen.right() - w]);
        ys.extend([screen.y, screen.bottom() - h]);
    }
    let reach = moving.grown(GAP + SNAP_DISTANCE);
    for other in others.iter().filter(|o| reach.overlaps(o)) {
        // Beside it, a gap apart, or lined up with its sides.
        xs.extend([
            other.right() + GAP,
            other.x - GAP - w,
            other.x,
            other.right() - w,
        ]);
        ys.extend([
            other.bottom() + GAP,
            other.y - GAP - h,
            other.y,
            other.bottom() - h,
        ]);
    }
    Position {
        x: nearest(moving.x, &xs),
        y: nearest(moving.y, &ys),
    }
}

/// Where the Toolbox opens the first time: the bottom-right corner of the
/// screen, just above the taskbar and its tray icon.
pub fn corner(width: u32, height: u32, screen: &Area) -> Position {
    Position {
        x: screen.x + screen.width as i32 - width as i32 - GAP,
        y: screen.y + screen.height as i32 - height as i32 - GAP,
    }
}

/// A free place for a new widget of this size: beside the widgets already
/// open (`open`, the Toolbox first), a [`GAP`] apart, on a screen and
/// covering none of them. The Toolbox's sides are tried first, then each
/// other widget's, in the order left, above, below, right. When nothing is
/// free it opens left of the Toolbox anyway, on that screen. `None` only
/// when no widget is open.
pub fn place_new(width: u32, height: u32, open: &[Rect], screens: &[Area]) -> Option<Position> {
    let w = width as i32;
    let h = height as i32;
    if open.is_empty() {
        return None;
    }
    // The Toolbox's sides first, then the next widget's, each in a fixed
    // order: left, above, below, right.
    let mut candidates: Vec<Rect> = Vec::new();
    for beside in open {
        let spots = [
            (beside.x - GAP - w, beside.y),
            (beside.x - GAP - w, beside.bottom() - h),
            (beside.x, beside.y - GAP - h),
            (beside.right() - w, beside.y - GAP - h),
            (beside.x, beside.bottom() + GAP),
            (beside.right() + GAP, beside.y),
        ];
        candidates.extend(spots.into_iter().map(|(x, y)| Rect {
            x,
            y,
            width,
            height,
        }));
    }
    let free = candidates.iter().find(|spot| {
        screens.iter().any(|s| spot.inside(s))
            && open.iter().all(|o| !spot.grown(GAP - 1).overlaps(o))
    });
    // No free place: left of the Toolbox anyway, kept on its screen.
    let spot = free.copied().unwrap_or_else(|| {
        let first = candidates[0];
        match screens.iter().find(|s| open[0].overlaps(&area_rect(s))) {
            Some(screen) => Rect {
                x: first.x.clamp(screen.x, screen.x + screen.width as i32 - w),
                y: first.y.clamp(screen.y, screen.y + screen.height as i32 - h),
                ..first
            },
            None => first,
        }
    });
    Some(Position {
        x: spot.x,
        y: spot.y,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Area = Area {
        x: 0,
        y: 0,
        width: 1920,
        height: 1032,
    };

    fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn a_widget_let_go_near_nothing_stays_where_it_is() {
        let moving = rect(500, 300, 376, 180);
        assert_eq!(snap(moving, &[], &[SCREEN]), Position { x: 500, y: 300 });
    }

    #[test]
    fn a_widget_let_go_near_the_screen_edges_moves_flush_to_them() {
        // 8 px from the left, 5 px from the bottom.
        let moving = rect(8, 1032 - 180 - 5, 376, 180);
        assert_eq!(snap(moving, &[], &[SCREEN]), Position { x: 0, y: 852 });
    }

    #[test]
    fn a_widget_let_go_beside_another_sits_a_gap_away_with_tops_aligned() {
        let toolbox = rect(1532, 468, 376, 552);
        // 5 px from the Toolbox's left side, 7 px below its top.
        let moving = rect(1532 - 376 - 5, 475, 376, 180);
        assert_eq!(
            snap(moving, &[toolbox], &[SCREEN]),
            Position {
                x: 1532 - 376 - GAP,
                y: 468
            }
        );
    }

    #[test]
    fn a_far_away_widget_does_not_pull() {
        let toolbox = rect(1532, 468, 376, 552);
        let moving = rect(200, 470, 376, 180);
        assert_eq!(
            snap(moving, &[toolbox], &[SCREEN]),
            Position { x: 200, y: 470 }
        );
    }

    #[test]
    fn the_toolbox_first_opens_in_the_bottom_right_corner_above_the_tray() {
        assert_eq!(
            corner(376, 552, &SCREEN),
            Position {
                x: 1920 - 376 - GAP,
                y: 1032 - 552 - GAP
            }
        );
    }

    #[test]
    fn a_new_widget_opens_left_of_the_toolbox_with_tops_aligned() {
        let toolbox = rect(1532, 468, 376, 552);
        assert_eq!(
            place_new(376, 180, &[toolbox], &[SCREEN]),
            Some(Position {
                x: 1532 - GAP - 376,
                y: 468
            })
        );
    }

    #[test]
    fn the_next_new_widget_does_not_cover_the_first() {
        let toolbox = rect(1532, 468, 376, 552);
        let first = rect(1532 - GAP - 376, 468, 376, 180);
        let spot = place_new(376, 180, &[toolbox, first], &[SCREEN]).unwrap();
        let second = Rect::at(spot, 376, 180);
        assert!(!second.overlaps(&first) && !second.overlaps(&toolbox));
        assert!(second.inside(&SCREEN));
    }

    #[test]
    fn a_new_widget_never_opens_off_the_screen() {
        // The Toolbox against the left edge: nothing fits to its left.
        let toolbox = rect(0, 468, 376, 552);
        let spot = place_new(376, 180, &[toolbox], &[SCREEN]).unwrap();
        assert!(Rect::at(spot, 376, 180).inside(&SCREEN));
    }

    #[test]
    fn when_the_screen_is_full_a_new_widget_still_opens_on_it_beside_the_toolbox() {
        let toolbox = rect(1532, 468, 376, 552);
        let filler = rect(0, 0, 1520, 1032);
        let spot = place_new(376, 600, &[toolbox, filler], &[SCREEN]).unwrap();
        assert_eq!(
            spot,
            Position {
                x: 1532 - GAP - 376,
                y: 1032 - 600
            }
        );
    }

    #[test]
    fn with_no_widget_open_there_is_no_place_to_open_beside() {
        assert_eq!(place_new(376, 180, &[], &[SCREEN]), None);
    }
}
