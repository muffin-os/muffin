use compositor_protocol::layer::{Anchor, Bounds, Edge, ExclusiveZone, Placement};
use gfx::api::Rect;

pub(crate) fn work_area(screen: Rect, zones: impl IntoIterator<Item = ExclusiveZone>) -> Rect {
    let (mut top, mut bottom, mut left, mut right) = (0, 0, 0, 0);
    for ExclusiveZone { edge, depth } in zones {
        let deepest = match edge {
            Edge::Top => &mut top,
            Edge::Bottom => &mut bottom,
            Edge::Left => &mut left,
            Edge::Right => &mut right,
        };
        *deepest = depth.max(*deepest);
    }
    rect_of(
        columns_of(screen).without_ends(left, right),
        rows_of(screen).without_ends(top, bottom),
    )
}

pub(crate) fn place(placement: &Placement, screen: Rect, work_area: Rect) -> Rect {
    let bounds = match placement.bounds {
        Bounds::Screen { exclusive_zone: _ } => screen,
        Bounds::WorkArea => work_area,
    };
    rect_of(
        columns_of(bounds).place(placement.horizontal),
        rows_of(bounds).place(placement.vertical),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    start: u32,
    length: u32,
}

fn columns_of(rect: Rect) -> Span {
    Span {
        start: rect.x,
        length: rect.width,
    }
}

fn rows_of(rect: Rect) -> Span {
    Span {
        start: rect.y,
        length: rect.height,
    }
}

fn rect_of(columns: Span, rows: Span) -> Rect {
    Rect {
        x: columns.start,
        y: rows.start,
        width: columns.length,
        height: rows.length,
    }
}

impl Span {
    fn without_ends(self, start_depth: u32, end_depth: u32) -> Self {
        let start_depth = start_depth.min(self.length.saturating_sub(1));
        let length = self.length - start_depth;
        Self {
            start: self.start + start_depth,
            length: length - end_depth.min(length.saturating_sub(1)),
        }
    }

    fn place(self, anchor: Anchor) -> Self {
        let fit = |length: u32| length.max(1).min(self.length);
        let (offset, length) = match anchor {
            Anchor::Start { margin, length } => {
                let length = fit(length);
                (margin.min(self.length - length), length)
            }
            Anchor::Center { length } => {
                let length = fit(length);
                ((self.length - length) / 2, length)
            }
            Anchor::End { margin, length } => {
                let length = fit(length);
                ((self.length - length).saturating_sub(margin), length)
            }
            Anchor::Fill => (0, self.length),
        };
        Self {
            start: self.start + offset,
            length,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = rect(0, 0, 100, 80);

    const fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    const fn zone(edge: Edge, depth: u32) -> ExclusiveZone {
        ExclusiveZone { edge, depth }
    }

    #[test]
    fn the_deepest_zone_at_each_edge_decreases_the_work_area() {
        assert_eq!(work_area(SCREEN, []), SCREEN);
        let zones = [
            zone(Edge::Top, 28),
            zone(Edge::Top, 10),
            zone(Edge::Bottom, 2),
            zone(Edge::Left, 3),
            zone(Edge::Right, 7),
        ];
        assert_eq!(work_area(SCREEN, zones), rect(3, 28, 90, 50));
    }

    #[test]
    fn zones_that_cover_the_screen_leave_one_pixel() {
        assert_eq!(
            work_area(SCREEN, [zone(Edge::Top, u32::MAX)]),
            rect(0, 79, 100, 1)
        );
        assert_eq!(
            work_area(SCREEN, [zone(Edge::Left, 60), zone(Edge::Right, 60)]),
            rect(60, 0, 1, 80)
        );
    }

    #[test]
    fn an_empty_screen_has_an_empty_work_area() {
        let empty = rect(0, 0, 0, 0);
        let area = work_area(empty, [zone(Edge::Top, 28), zone(Edge::Right, 7)]);
        assert_eq!(area, empty);
        let placement = Placement {
            bounds: Bounds::WorkArea,
            horizontal: Anchor::Center { length: 50 },
            vertical: Anchor::End {
                margin: 5,
                length: 10,
            },
        };
        assert_eq!(place(&placement, empty, area), empty);
    }

    #[test]
    fn a_surface_is_relative_to_its_bounds() {
        let area = work_area(SCREEN, [zone(Edge::Top, 20)]);
        let place_in = |bounds| {
            let placement = Placement {
                bounds,
                horizontal: Anchor::Center { length: 50 },
                vertical: Anchor::Start {
                    margin: 5,
                    length: 10,
                },
            };
            place(&placement, SCREEN, area)
        };
        let screen = Bounds::Screen {
            exclusive_zone: None,
        };
        assert_eq!(place_in(screen), rect(25, 5, 50, 10));
        assert_eq!(place_in(Bounds::WorkArea), rect(25, 25, 50, 10));
    }

    #[test]
    fn a_surface_stays_inside_its_bounds() {
        let span = |start, length| Span { start, length };
        let bounds = span(20, 60);
        let start = |margin, length| bounds.place(Anchor::Start { margin, length });
        let end = |margin, length| bounds.place(Anchor::End { margin, length });
        assert_eq!(start(12, 30), span(32, 30));
        assert_eq!(end(12, 30), span(38, 30));
        assert_eq!(start(50, 30), span(50, 30), "the margin is too large");
        assert_eq!(end(50, 30), span(20, 30), "the margin is too large");
        assert_eq!(start(5, 90), span(20, 60), "the surface is too long");
        assert_eq!(end(5, 0), span(74, 1), "the surface has no length");
        assert_eq!(bounds.place(Anchor::Fill), bounds);
    }

    #[test]
    fn a_centered_window_fits_into_the_work_area() {
        assert_eq!(center(SCREEN, (50, 41)), rect(25, 19, 50, 41));
        assert_eq!(center(SCREEN, (0, u32::MAX)), rect(49, 0, 1, 80));
        let below_bar = rect(0, 20, 100, 60);
        assert_eq!(center(below_bar, (101, 40)), rect(0, 30, 100, 40));
    }
}
