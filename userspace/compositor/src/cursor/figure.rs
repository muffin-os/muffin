use std::f32::consts::FRAC_1_SQRT_2;

use compositor_protocol::seat::CursorShape;

pub(crate) type Point = [f32; 2];

const DESIGN_SIDE: f32 = 20.0;

const TOP_LEFT: Point = [0.0, 0.0];
const CENTER: Point = [DESIGN_SIDE / 2.0, DESIGN_SIDE / 2.0];
const FINGER_TIP: Point = [8.0, 0.0];

const ARROW: [Point; 7] = [
    [0.5, 0.5],
    [0.5, 16.5],
    [4.5, 12.5],
    [7.5, 19.0],
    [10.0, 18.0],
    [7.0, 11.5],
    [12.5, 11.5],
];

const PROGRESS_SQUARE: [Point; 4] = [[11.5, 12.5], [18.5, 12.5], [18.5, 19.5], [11.5, 19.5]];

const HAND: [Point; 10] = [
    [6.5, 0.5],
    [9.5, 0.5],
    [9.5, 7.5],
    [16.5, 7.5],
    [16.5, 13.5],
    [14.5, 19.5],
    [6.5, 19.5],
    [2.5, 14.0],
    [2.5, 10.5],
    [6.5, 10.5],
];

// The design has this shape 2 px more to the left. We put it in the center of the box, because
// the hotspot is there.
const I_BEAM: [Point; 12] = [
    [6.5, 0.5],
    [13.5, 0.5],
    [13.5, 3.5],
    [11.5, 3.5],
    [11.5, 16.5],
    [13.5, 16.5],
    [13.5, 19.5],
    [6.5, 19.5],
    [6.5, 16.5],
    [8.5, 16.5],
    [8.5, 3.5],
    [6.5, 3.5],
];

const RESIZE_HORIZONTAL: [Point; 10] = [
    [0.5, 10.0],
    [5.5, 5.0],
    [5.5, 8.5],
    [14.5, 8.5],
    [14.5, 5.0],
    [19.5, 10.0],
    [14.5, 15.0],
    [14.5, 11.5],
    [5.5, 11.5],
    [5.5, 15.0],
];

const MOVE: [Point; 24] = [
    [10.0, 0.5],
    [13.5, 4.5],
    [11.5, 4.5],
    [11.5, 8.5],
    [15.5, 8.5],
    [15.5, 6.5],
    [19.5, 10.0],
    [15.5, 13.5],
    [15.5, 11.5],
    [11.5, 11.5],
    [11.5, 15.5],
    [13.5, 15.5],
    [10.0, 19.5],
    [6.5, 15.5],
    [8.5, 15.5],
    [8.5, 11.5],
    [4.5, 11.5],
    [4.5, 13.5],
    [0.5, 10.0],
    [4.5, 6.5],
    [4.5, 8.5],
    [8.5, 8.5],
    [8.5, 4.5],
    [6.5, 4.5],
];

const PROHIBITION_BODY_WIDTH: f32 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    Fill,
    Outline,
    Accent,
}

pub(crate) struct PixelGrid {
    side_px: f32,
}

impl PixelGrid {
    pub(crate) fn new(scale: f32) -> Self {
        Self {
            side_px: (DESIGN_SIDE * scale).round(),
        }
    }

    pub(crate) fn side_px(&self) -> u32 {
        self.side_px as u32
    }

    fn scale(&self) -> f32 {
        self.side_px / DESIGN_SIDE
    }

    fn outline_width_px(&self) -> f32 {
        self.scale().round().max(1.0)
    }

    pub(crate) fn hotspot(&self, shape: CursorShape) -> (u32, u32) {
        let [x, y] = match shape {
            CursorShape::Arrow | CursorShape::Progress => TOP_LEFT,
            CursorShape::Link => FINGER_TIP,
            CursorShape::Text
            | CursorShape::ResizeHorizontal
            | CursorShape::ResizeVertical
            | CursorShape::Move
            | CursorShape::NotAllowed => CENTER,
        };
        ((x * self.scale()) as u32, (y * self.scale()) as u32)
    }

    fn snap_outline_to_pixels(&self, design_coordinate: f32) -> f32 {
        let pixels = design_coordinate * self.scale();
        // The outline is 1 px wide in the design, so the middle of each horizontal and each
        // vertical line is at a half pixel. Only the end of a diagonal line is at a full pixel.
        // A diagonal line has soft edges at each position, so its end does not need to move.
        if design_coordinate.fract() == 0.0 {
            return pixels;
        }
        let offset = (self.outline_width_px() / 2.0).fract();
        // Two positions can be equally near. We use the one that is farther from the center of
        // the box, because one direction for all lines makes a symmetric shape asymmetric.
        let rounded = if design_coordinate < DESIGN_SIDE / 2.0 {
            (pixels - offset - 0.5).ceil()
        } else {
            (pixels - offset + 0.5).floor()
        };
        rounded + offset
    }

    fn polygon(&self, design_corners: &[Point]) -> Polygon {
        Polygon {
            corners: design_corners
                .iter()
                .map(|corner| corner.map(|coordinate| self.snap_outline_to_pixels(coordinate)))
                .collect(),
            half_outline_width: self.outline_width_px() / 2.0,
        }
    }

    fn prohibition(&self) -> Prohibition {
        let body_width = (PROHIBITION_BODY_WIDTH * self.scale()).round();
        let center = self.side_px / 2.0;
        // The radius in the design is half a pixel smaller. With that radius, no pixel at a scale
        // of 1 has only the outline color, and `Sprite::first_pixel_of` finds nothing.
        let ring_radius = center - self.outline_width_px() - body_width / 2.0;
        let bar_offset = ring_radius * FRAC_1_SQRT_2;
        Prohibition {
            center: [center; 2],
            ring_radius,
            bar: Segment {
                start: [center - bar_offset; 2],
                end: [center + bar_offset; 2],
            },
            half_body_width: body_width / 2.0,
            outline_width: self.outline_width_px(),
        }
    }
}

pub(crate) enum Figure {
    Polygon(Polygon),
    Prohibition(Prohibition),
    ArrowBelowSquare { arrow: Polygon, square: Polygon },
}

impl Figure {
    pub(crate) fn new(shape: CursorShape, grid: &PixelGrid) -> Self {
        match shape {
            CursorShape::Arrow => Self::Polygon(grid.polygon(&ARROW)),
            CursorShape::Link => Self::Polygon(grid.polygon(&HAND)),
            CursorShape::Text => Self::Polygon(grid.polygon(&I_BEAM)),
            CursorShape::ResizeHorizontal => Self::Polygon(grid.polygon(&RESIZE_HORIZONTAL)),
            CursorShape::ResizeVertical => {
                Self::Polygon(grid.polygon(&RESIZE_HORIZONTAL.map(|[x, y]| [y, x])))
            }
            CursorShape::Move => Self::Polygon(grid.polygon(&MOVE)),
            CursorShape::NotAllowed => Self::Prohibition(grid.prohibition()),
            CursorShape::Progress => Self::ArrowBelowSquare {
                arrow: grid.polygon(&ARROW),
                square: grid.polygon(&PROGRESS_SQUARE),
            },
        }
    }

    pub(crate) fn part_at(&self, point: Point) -> Option<Part> {
        match self {
            Self::Polygon(polygon) => polygon.part_at(point),
            Self::Prohibition(prohibition) => prohibition.part_at(point),
            Self::ArrowBelowSquare { arrow, square } => match square.part_at(point) {
                // The design draws the outline of the square in the color of the arrow body.
                Some(Part::Outline) => Some(Part::Fill),
                Some(_) => Some(Part::Accent),
                None => arrow.part_at(point),
            },
        }
    }
}

pub(crate) struct Polygon {
    corners: Vec<Point>,
    half_outline_width: f32,
}

impl Polygon {
    fn part_at(&self, point: Point) -> Option<Part> {
        if self.is_on_outline(point) {
            Some(Part::Outline)
        } else {
            self.contains(point).then_some(Part::Fill)
        }
    }

    fn edges(&self) -> impl Iterator<Item = Segment> + Clone {
        let ends = self.corners.iter().cycle().skip(1);
        self.corners
            .iter()
            .zip(ends)
            .map(|(&start, &end)| Segment { start, end })
    }

    fn is_on_outline(&self, point: Point) -> bool {
        let mut adjacent_edges = self.edges().zip(self.edges().cycle().skip(1));
        adjacent_edges.any(|(edge, next_edge)| {
            edge.distance_to(point) <= self.half_outline_width
                || self.is_in_miter_join(edge, next_edge, point)
        })
    }

    fn is_in_miter_join(&self, edge: Segment, next_edge: Segment, point: Point) -> bool {
        [edge, next_edge]
            .into_iter()
            .all(|edge| edge.distance_of_infinite_line_to(point) <= self.half_outline_width)
    }

    fn contains(&self, point: Point) -> bool {
        let crossing_count = self
            .edges()
            .filter(|edge| edge.crosses_ray_to_the_right_of(point))
            .count();
        crossing_count % 2 == 1
    }
}

pub(crate) struct Prohibition {
    center: Point,
    ring_radius: f32,
    bar: Segment,
    half_body_width: f32,
    outline_width: f32,
}

impl Prohibition {
    fn part_at(&self, point: Point) -> Option<Part> {
        let [x, y] = point;
        let [center_x, center_y] = self.center;
        let distance_to_ring = ((x - center_x).hypot(y - center_y) - self.ring_radius).abs();
        let distance = distance_to_ring.min(self.bar.distance_to(point));
        if distance <= self.half_body_width {
            Some(Part::Fill)
        } else {
            (distance <= self.half_body_width + self.outline_width).then_some(Part::Outline)
        }
    }
}

#[derive(Clone, Copy)]
struct Segment {
    start: Point,
    end: Point,
}

impl Segment {
    fn direction(self) -> Point {
        let Self {
            start: [start_x, start_y],
            end: [end_x, end_y],
        } = self;
        [end_x - start_x, end_y - start_y]
    }

    fn distance_to(self, [x, y]: Point) -> f32 {
        let [start_x, start_y] = self.start;
        let [dx, dy] = self.direction();
        let nearest = ((x - start_x) * dx + (y - start_y) * dy) / (dx * dx + dy * dy);
        let nearest = nearest.clamp(0.0, 1.0);
        (x - start_x - nearest * dx).hypot(y - start_y - nearest * dy)
    }

    fn distance_of_infinite_line_to(self, [x, y]: Point) -> f32 {
        let [start_x, start_y] = self.start;
        let [dx, dy] = self.direction();
        ((x - start_x) * dy - (y - start_y) * dx).abs() / dx.hypot(dy)
    }

    fn crosses_ray_to_the_right_of(self, [x, y]: Point) -> bool {
        let [start_x, start_y] = self.start;
        let [_, end_y] = self.end;
        let [dx, dy] = self.direction();
        (start_y > y) != (end_y > y) && x < start_x + (y - start_y) / dy * dx
    }
}
