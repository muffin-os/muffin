use compositor_protocol::popup::{AnchorRect, PopupPlacement, Side};
use gfx::api::Rect;

#[must_use]
pub fn place(
    placement: &PopupPlacement,
    parent_origin_on_screen: (u32, u32),
    screen_size: (u32, u32),
) -> Rect {
    let &PopupPlacement {
        anchor:
            AnchorRect {
                x,
                y,
                width: anchor_width,
                height: anchor_height,
            },
        side,
        gap,
        width,
        height,
    } = placement;
    let (parent_x, parent_y) = parent_origin_on_screen;
    let columns = Axis::new(parent_x, (x, anchor_width), width, screen_size.0);
    let rows = Axis::new(parent_y, (y, anchor_height), height, screen_size.1);
    let (x, y) = match side {
        Side::Above => (
            columns.aligned_with_anchor(),
            rows.beside_anchor(Direction::BeforeAnchor, gap),
        ),
        Side::Below => (
            columns.aligned_with_anchor(),
            rows.beside_anchor(Direction::AfterAnchor, gap),
        ),
        Side::Left => (
            columns.beside_anchor(Direction::BeforeAnchor, gap),
            rows.aligned_with_anchor(),
        ),
        Side::Right => (
            columns.beside_anchor(Direction::AfterAnchor, gap),
            rows.aligned_with_anchor(),
        ),
    };
    Rect {
        x,
        y,
        width: columns.popup_length,
        height: rows.popup_length,
    }
}

#[derive(Clone, Copy)]
enum Direction {
    BeforeAnchor,
    AfterAnchor,
}

struct Axis {
    anchor_start: i64,
    anchor_length: u32,
    popup_length: u32,
    screen_length: u32,
}

impl Axis {
    fn new(
        parent_start: u32,
        (anchor_start_in_parent, anchor_length): (i32, u32),
        popup_length: u32,
        screen_length: u32,
    ) -> Self {
        Self {
            anchor_start: i64::from(parent_start) + i64::from(anchor_start_in_parent),
            anchor_length,
            popup_length: popup_length.max(1).min(screen_length),
            screen_length,
        }
    }

    fn aligned_with_anchor(&self) -> u32 {
        self.nearest_start_on_screen(self.anchor_start)
    }

    fn beside_anchor(&self, preferred: Direction, gap: u32) -> u32 {
        let gap = i64::from(gap);
        let before = self.anchor_start - gap - i64::from(self.popup_length);
        let after = self.anchor_start + i64::from(self.anchor_length) + gap;
        let (preferred, opposite) = match preferred {
            Direction::BeforeAnchor => (before, after),
            Direction::AfterAnchor => (after, before),
        };
        if !self.is_popup_on_screen(preferred) && self.is_popup_on_screen(opposite) {
            self.nearest_start_on_screen(opposite)
        } else {
            self.nearest_start_on_screen(preferred)
        }
    }

    fn is_popup_on_screen(&self, popup_start: i64) -> bool {
        (0..=i64::from(self.last_start_on_screen())).contains(&popup_start)
    }

    fn nearest_start_on_screen(&self, popup_start: i64) -> u32 {
        let last = self.last_start_on_screen();
        u32::try_from(popup_start.max(0)).map_or(last, |start| start.min(last))
    }

    fn last_start_on_screen(&self) -> u32 {
        self.screen_length - self.popup_length
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (u32, u32) = (800, 600);
    const PARENT: (u32, u32) = (100, 50);

    const fn anchor(x: i32, y: i32) -> AnchorRect {
        AnchorRect {
            x,
            y,
            width: 60,
            height: 28,
        }
    }

    fn position_of_200_x_120_popup(anchor: AnchorRect, side: Side, gap: u32) -> (u32, u32) {
        let placement = PopupPlacement {
            anchor,
            side,
            gap,
            width: 200,
            height: 120,
        };
        let Rect {
            x,
            y,
            width,
            height,
        } = place(&placement, PARENT, SCREEN);
        assert_eq!((width, height), (200, 120));
        (x, y)
    }

    #[test]
    fn a_popup_is_beside_its_anchor_and_aligns_with_it() {
        let anchor = anchor(150, 200);
        assert_eq!(
            position_of_200_x_120_popup(anchor, Side::Below, 0),
            (250, 278)
        );
        assert_eq!(
            position_of_200_x_120_popup(anchor, Side::Below, 4),
            (250, 282)
        );
        assert_eq!(
            position_of_200_x_120_popup(anchor, Side::Above, 4),
            (250, 126)
        );
        assert_eq!(
            position_of_200_x_120_popup(anchor, Side::Right, 4),
            (314, 250)
        );
        assert_eq!(
            position_of_200_x_120_popup(anchor, Side::Left, 4),
            (46, 250)
        );
    }

    #[test]
    fn a_popup_without_space_goes_to_the_opposite_side() {
        assert_eq!(
            position_of_200_x_120_popup(anchor(0, 398), Side::Below, 4),
            (100, 480)
        );
        assert_eq!(
            position_of_200_x_120_popup(anchor(0, 399), Side::Below, 4),
            (100, 325)
        );
        assert_eq!(
            position_of_200_x_120_popup(anchor(0, 74), Side::Above, 4),
            (100, 0)
        );
        assert_eq!(
            position_of_200_x_120_popup(anchor(0, 73), Side::Above, 4),
            (100, 155)
        );
        assert_eq!(
            position_of_200_x_120_popup(anchor(440, 0), Side::Right, 0),
            (600, 50)
        );
        assert_eq!(
            position_of_200_x_120_popup(anchor(441, 0), Side::Right, 0),
            (341, 50)
        );
        assert_eq!(
            position_of_200_x_120_popup(anchor(100, 0), Side::Left, 0),
            (0, 50)
        );
        assert_eq!(
            position_of_200_x_120_popup(anchor(99, 0), Side::Left, 0),
            (259, 50)
        );
    }

    #[test]
    fn a_popup_moves_the_smallest_distance_when_no_side_has_space() {
        let tall = AnchorRect {
            height: 500,
            ..anchor(0, 0)
        };
        assert_eq!(
            position_of_200_x_120_popup(tall, Side::Below, 0),
            (100, 480)
        );
        assert_eq!(position_of_200_x_120_popup(tall, Side::Above, 0), (100, 0));
        let wide = AnchorRect {
            width: 640,
            ..anchor(0, 0)
        };
        assert_eq!(position_of_200_x_120_popup(wide, Side::Right, 0), (600, 50));
        assert_eq!(position_of_200_x_120_popup(wide, Side::Left, 0), (0, 50));
    }

    #[test]
    fn a_popup_moves_along_its_anchor_to_the_screen_edge() {
        assert_eq!(
            position_of_200_x_120_popup(anchor(650, 0), Side::Below, 0),
            (600, 78)
        );
        assert_eq!(
            position_of_200_x_120_popup(anchor(-130, 0), Side::Below, 0),
            (0, 78)
        );
        assert_eq!(
            position_of_200_x_120_popup(anchor(0, 500), Side::Right, 0),
            (160, 480)
        );
        assert_eq!(
            position_of_200_x_120_popup(anchor(0, -80), Side::Right, 0),
            (160, 0)
        );
    }

    #[test]
    fn a_popup_is_not_larger_than_the_screen() {
        let place_size = |width, height| {
            let placement = PopupPlacement {
                anchor: anchor(i32::MAX, i32::MIN),
                side: Side::Below,
                gap: u32::MAX,
                width,
                height,
            };
            place(&placement, PARENT, SCREEN)
        };
        let full_screen = Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        };
        assert_eq!(place_size(801, u32::MAX), full_screen);
        assert_eq!((place_size(0, 0).width, place_size(0, 0).height), (1, 1));
    }

    #[test]
    fn a_popup_on_an_empty_screen_is_empty() {
        let placement = PopupPlacement {
            anchor: anchor(0, 0),
            side: Side::Below,
            gap: 4,
            width: 200,
            height: 120,
        };
        let empty = Rect {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        };
        assert_eq!(place(&placement, PARENT, (0, 0)), empty);
    }
}
