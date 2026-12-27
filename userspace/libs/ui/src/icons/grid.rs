use std::f32::consts::{FRAC_PI_2, PI, TAU};

use egui::{Color32, Mesh, Pos2, Rect, Shape, Stroke, Vec2, vec2};

use crate::arc::arc;

const CELLS_PER_SIDE: f32 = 16.0;

type Cells = f32;

// A line is one cell wide, so the middle of a horizontal or a vertical line is a half number. A
// whole number is the edge between two cells.
type CellPoint = (Cells, Cells);

#[derive(Debug, Clone, Copy)]
pub(super) enum Part {
    Line(&'static [CellPoint]),
    ClosedLine(&'static [CellPoint]),
    Frame {
        top_left: CellPoint,
        bottom_right: CellPoint,
    },
    SolidRect {
        top_left: CellPoint,
        bottom_right: CellPoint,
    },
    SolidCell {
        center: CellPoint,
    },
    Circle {
        center: CellPoint,
        radius: Cells,
    },
    Ellipse {
        center: CellPoint,
        radius_x: Cells,
        radius_y: Cells,
    },
    CircleOpenAtTop {
        center: CellPoint,
        radius: Cells,
        gap_width: Cells,
    },
    Arch {
        top_left: CellPoint,
        bottom_right: CellPoint,
        corner_radius: Cells,
    },
}

pub(super) struct Grid {
    top_left_px: Pos2,
    cell_side_px: f32,
    line_width_px: f32,
    pixels_per_point: f32,
}

impl Grid {
    pub(super) fn new(square_in_points: Rect, pixels_per_point: f32) -> Self {
        let side_px = (square_in_points.width() * pixels_per_point).round();
        let cell_side_px = side_px / CELLS_PER_SIDE;
        Self {
            top_left_px: (square_in_points.min * pixels_per_point).round(),
            cell_side_px,
            line_width_px: cell_side_px.round().max(1.0),
            pixels_per_point,
        }
    }

    pub(super) fn shape(&self, part: &Part, color: Color32) -> Shape {
        match *part {
            Part::Line(points) => self.line(
                points.iter().map(|&point| self.snap(point)).collect(),
                color,
            ),
            Part::ClosedLine(points) => {
                self.closed_line(points.iter().map(|&point| self.snap(point)), color)
            }
            Part::Frame {
                top_left,
                bottom_right,
            } => {
                let frame = Rect::from_min_max(self.snap(top_left), self.snap(bottom_right));
                let corners = [
                    frame.left_top(),
                    frame.right_top(),
                    frame.right_bottom(),
                    frame.left_bottom(),
                ];
                self.closed_line(corners, color)
            }
            Part::SolidRect {
                top_left,
                bottom_right,
            } => self.solid_rect(
                Rect::from_min_max(self.snap(top_left), self.snap(bottom_right)),
                color,
            ),
            Part::SolidCell { center } => {
                let size = Vec2::splat(self.line_width_px);
                self.solid_rect(Rect::from_center_size(self.snap(center), size), color)
            }
            Part::Circle { center, radius } => self.ellipse(center, radius, radius, color),
            Part::Ellipse {
                center,
                radius_x,
                radius_y,
            } => self.ellipse(center, radius_x, radius_y, color),
            Part::CircleOpenAtTop {
                center,
                radius,
                gap_width,
            } => {
                let radii = Vec2::splat(self.snap_length(radius));
                let gap_radians = 2.0 * (gap_width / (2.0 * radius)).asin();
                let start_radians = (gap_radians - PI) / 2.0;
                let points = arc(self.snap(center), radii, start_radians, TAU - gap_radians);
                self.line(points.collect(), color)
            }
            Part::Arch {
                top_left,
                bottom_right,
                corner_radius,
            } => {
                let arch = Rect::from_min_max(self.snap(top_left), self.snap(bottom_right));
                let radius = (corner_radius * self.cell_side_px).min(arch.width() / 2.0);
                let radii = Vec2::splat(radius);
                let left = arch.left_top() + vec2(radius, radius);
                let right = arch.right_top() + vec2(-radius, radius);
                let mut points: Vec<_> = std::iter::once(arch.left_bottom())
                    .chain(arc(left, radii, -PI, FRAC_PI_2))
                    .chain(arc(right, radii, -FRAC_PI_2, FRAC_PI_2))
                    .chain([arch.right_bottom()])
                    .collect();
                // The two corners have a common point if the arch has no straight top.
                points.dedup();
                self.line(points, color)
            }
        }
    }

    fn snap(&self, (x, y): CellPoint) -> Pos2 {
        self.top_left_px + vec2(self.snap_length(x), self.snap_length(y))
    }

    // We also snap a radius with this function, because a circle has its center or its edge in the
    // middle of a cell.
    fn snap_length(&self, length: Cells) -> f32 {
        let is_middle_of_line = length.fract() != 0.0;
        let offset = if is_middle_of_line {
            (self.line_width_px / 2.0).fract()
        } else {
            0.0
        };
        let distance_px = length * self.cell_side_px - offset;
        // When two positions are equally near, we use the one that is nearer to the edge of the
        // icon. Thus a symmetric drawing stays symmetric.
        let rounded = if length < CELLS_PER_SIDE / 2.0 {
            (distance_px - 0.5).ceil()
        } else {
            (distance_px + 0.5).floor()
        };
        rounded + offset
    }

    fn ellipse(
        &self,
        center: CellPoint,
        radius_x: Cells,
        radius_y: Cells,
        color: Color32,
    ) -> Shape {
        let radii = vec2(self.snap_length(radius_x), self.snap_length(radius_y));
        // The arc of a full turn ends at its first point, and a closed line connects its ends.
        let points = arc(self.snap(center), radii, 0.0, TAU).skip(1);
        self.closed_line(points, color)
    }

    fn line(&self, mut points_px: Vec<Pos2>, color: Color32) -> Shape {
        // A line covers the full cell at each end, so it is longer by half its width there. egui
        // already adds a soft edge of half a pixel, so we add the rest.
        let extension = (self.line_width_px - 1.0) / 2.0;
        if let [first, second, ..] = points_px[..] {
            points_px[0] += (first - second).normalized() * extension;
        }
        if let [.., before_last, last] = points_px[..] {
            let last_index = points_px.len() - 1;
            points_px[last_index] += (last - before_last).normalized() * extension;
        }
        Shape::line(self.to_points(points_px), self.stroke(color))
    }

    fn closed_line(&self, points_px: impl IntoIterator<Item = Pos2>, color: Color32) -> Shape {
        Shape::closed_line(self.to_points(points_px), self.stroke(color))
    }

    fn solid_rect(&self, rect_px: Rect, color: Color32) -> Shape {
        // egui gives a rectangle shape a soft edge. The edges of a mesh are sharp.
        let mut mesh = Mesh::default();
        mesh.add_colored_rect(rect_px / self.pixels_per_point, color);
        Shape::mesh(mesh)
    }

    fn stroke(&self, color: Color32) -> Stroke {
        Stroke::new(self.line_width_px / self.pixels_per_point, color)
    }

    fn to_points(&self, positions_px: impl IntoIterator<Item = Pos2>) -> Vec<Pos2> {
        positions_px
            .into_iter()
            .map(|position| position / self.pixels_per_point)
            .collect()
    }
}
