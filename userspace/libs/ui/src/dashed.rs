use std::f32::consts::{FRAC_PI_2, TAU};

use egui::{Context, Mesh, Painter, Pos2, Rangef, Rect, Shape, Stroke, Vec2, pos2, vec2};
use muffin_theme::{Length, Role};

use crate::arc::arc;
use crate::style;

struct DashedLine {
    dash_length: f32,
    space_length: f32,
    stroke: Stroke,
}

impl DashedLine {
    fn new(ctx: &Context) -> Self {
        let appearance = style::appearance(ctx);
        let scale = appearance.scale();
        let lengths = appearance.theme.dash();
        Self {
            dash_length: scale.round_line(lengths.dash),
            space_length: scale.round_line(lengths.space),
            stroke: Stroke::new(
                appearance.length(Length::LineWidth),
                style::color(ctx, Role::BorderStrong),
            ),
        }
    }

    const fn period(&self) -> f32 {
        self.dash_length + self.space_length
    }

    fn dashes(&self, line_length: f32, phase: f32) -> impl Iterator<Item = Rangef> {
        let first_begin = -phase.rem_euclid(self.period());
        let dash_count = ((line_length - first_begin) / self.period())
            .ceil()
            .max(0.0) as u32;
        (0..dash_count).filter_map(move |index| {
            let begin = first_begin + index as f32 * self.period();
            let visible = Rangef::new(begin.max(0.0), (begin + self.dash_length).min(line_length));
            (visible.min < visible.max).then_some(visible)
        })
    }

    fn paint_dashes(&self, painter: &Painter, dashes: impl Iterator<Item = Rect>) {
        let mut mesh = Mesh::default();
        for dash in dashes {
            mesh.add_colored_rect(dash, self.stroke.color);
        }
        painter.add(Shape::mesh(mesh));
    }

    fn paint_square_outline(&self, painter: &Painter, rect: Rect) {
        let width = self.stroke.width;
        let horizontal = |top: f32, x: Rangef, phase: f32| {
            self.dashes(x.span(), phase).map(move |dash| {
                Rect::from_min_max(
                    pos2(x.min + dash.min, top),
                    pos2(x.min + dash.max, top + width),
                )
            })
        };
        let vertical = |left: f32, phase: f32| {
            let y = Rangef::new(rect.top() + width, rect.bottom());
            self.dashes(y.span(), phase).map(move |dash| {
                Rect::from_min_max(
                    pos2(left, y.min + dash.min),
                    pos2(left + width, y.min + dash.max),
                )
            })
        };
        let inner_right = rect.right() - width;
        let inner_bottom = rect.bottom() - width;
        // The pattern starts at the top left corner and goes along the two sides to the opposite
        // corner. The two ways have the same length, so the pattern has no break at a corner.
        let dashes = horizontal(rect.top(), rect.x_range(), 0.0)
            .chain(vertical(rect.left(), width))
            .chain(vertical(inner_right, inner_right - rect.left() + width))
            .chain(horizontal(
                inner_bottom,
                Rangef::new(rect.left() + width, inner_right),
                inner_bottom - rect.top() + width,
            ));
        self.paint_dashes(painter, dashes);
    }

    fn paint_closed_path(&self, painter: &Painter, path: &[Pos2]) {
        let path_length = length_of(path);
        // The end of the path is its start. We stretch the pattern so that a full number of dashes
        // fits, because a part of a dash looks like an error at that point.
        let dash_count = (path_length / self.period()).round().max(1.0);
        let stretched_period = path_length / dash_count;
        let stretched_dash_length = self.dash_length * stretched_period / self.period();
        // egui adds a soft end to each end of a line, which covers as much as half a display
        // pixel. We make each line shorter by that amount, so the painted dash has the length of
        // the pattern. A very short dash keeps one half of its length.
        let half_pixel = style::appearance(painter.ctx()).scale().half_pixel();
        let soft_end = half_pixel.min(stretched_dash_length / 4.0);
        painter.extend((0..dash_count as u32).map(|index| {
            let begin = index as f32 * stretched_period;
            let line = Rangef::new(begin + soft_end, begin + stretched_dash_length - soft_end);
            Shape::line(part_of_path(path, line), self.stroke)
        }));
    }
}

pub fn outline(painter: &Painter, control: Rect) {
    let ctx = painter.ctx();
    let appearance = style::appearance(ctx);
    let line = DashedLine::new(ctx);
    let control = appearance.scale().round_rect(control);
    let radius = f32::from(appearance.corner_radius().nw).min(control.size().min_elem() / 2.0);
    if radius > 0.0 {
        let corners = control.shrink(radius);
        let line_radius = (radius - line.stroke.width / 2.0).max(0.0);
        line.paint_closed_path(painter, &round_outline(corners, line_radius));
    } else {
        line.paint_square_outline(painter, control);
    }
}

pub fn circle(painter: &Painter, center: Pos2, outer_radius: f32) {
    let line = DashedLine::new(painter.ctx());
    let radii = Vec2::splat(outer_radius - line.stroke.width / 2.0);
    let path: Vec<_> = arc(center, radii, 0.0, TAU).collect();
    line.paint_closed_path(painter, &path);
}

/// `label` has the full line height of the text. Thus the line, which is inside the bottom edge
/// of `label`, does not touch the letters.
pub fn below_label(painter: &Painter, label: Rect) {
    let line_width = style::appearance(painter.ctx()).length(Length::LineWidth);
    horizontal_line(painter, label.with_min_y(label.bottom() - line_width));
}

pub fn below_icon(painter: &Painter, icon: Rect) {
    let appearance = style::appearance(painter.ctx());
    let top = icon.bottom() + appearance.length(Length::Space2);
    let size = vec2(icon.width(), appearance.length(Length::LineWidth));
    horizontal_line(painter, Rect::from_min_size(pos2(icon.left(), top), size));
}

pub fn horizontal_line(painter: &Painter, rect: Rect) {
    let ctx = painter.ctx();
    let rect = style::appearance(ctx).scale().round_rect(rect);
    let line = DashedLine::new(ctx);
    let dashes = line.dashes(rect.width(), 0.0).map(|dash| {
        Rect::from_x_y_ranges(
            rect.left() + dash.min..=rect.left() + dash.max,
            rect.y_range(),
        )
    });
    line.paint_dashes(painter, dashes);
}

fn round_outline(corner_centers: Rect, corner_radius: f32) -> Vec<Pos2> {
    let clockwise_from_right_bottom = [
        corner_centers.right_bottom(),
        corner_centers.left_bottom(),
        corner_centers.left_top(),
        corner_centers.right_top(),
    ];
    let mut path: Vec<_> = (0u16..)
        .zip(clockwise_from_right_bottom)
        .flat_map(|(quarter, center)| {
            let start_radians = f32::from(quarter) * FRAC_PI_2;
            arc(center, Vec2::splat(corner_radius), start_radians, FRAC_PI_2)
        })
        .collect();
    path.extend(path.first().copied());
    path
}

fn length_of(path: &[Pos2]) -> f32 {
    path.array_windows()
        .map(|[start, end]| start.distance(*end))
        .sum()
}

fn part_of_path(path: &[Pos2], distances: Rangef) -> Vec<Pos2> {
    let mut part = Vec::new();
    let mut segment_begin = 0.0;
    for [from, to] in path.array_windows() {
        let segment_length = from.distance(*to);
        let segment_end = segment_begin + segment_length;
        let begin = distances.min.max(segment_begin);
        let end = distances.max.min(segment_end);
        if begin < end {
            let point_at =
                |distance: f32| from.lerp(*to, (distance - segment_begin) / segment_length);
            if part.is_empty() {
                part.push(point_at(begin));
            }
            part.push(point_at(end));
        }
        segment_begin = segment_end;
    }
    part
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use egui::epaint::PathStroke;
    use muffin_settings::{Choice, Scale};
    use muffin_theme::Focus;

    use super::*;
    use crate::style::Appearance;
    use crate::style::tests::{appearance_with, context, painted_shapes, window_input};

    type Pixel = (i32, i32);

    fn shapes(appearance: Appearance, paint: impl Fn(&Painter)) -> Vec<Shape> {
        painted_shapes(&context(appearance), window_input(), |ui| {
            paint(ui.painter());
        })
    }

    fn pixels_of_dashes(appearance: Appearance, paint: impl Fn(&Painter)) -> BTreeSet<Pixel> {
        let factor = appearance.scale().factor();
        let color = appearance.color(Role::BorderStrong, Focus::Focused);
        let mut pixels = BTreeSet::new();
        for shape in shapes(appearance, paint) {
            let Shape::Mesh(mesh) = shape else {
                continue;
            };
            for corners in mesh.vertices.as_chunks::<4>().0 {
                assert_eq!(corners[0].color, color);
                let dash = Rect::from_points(&corners.map(|corner| corner.pos)) * factor;
                let full = dash.round();
                assert!(
                    dash.min.distance(full.min) < 0.01 && dash.max.distance(full.max) < 0.01,
                    "{dash:?} is not on full pixels"
                );
                for y in full.min.y as i32..full.max.y as i32 {
                    pixels.extend((full.min.x as i32..full.max.x as i32).map(|x| (x, y)));
                }
            }
        }
        pixels
    }

    fn pixel_rect(x: f32, y: f32, width: f32, height: f32, factor: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), vec2(width, height)) / factor
    }

    #[test]
    fn given_each_size_when_outline_painted_then_no_break_at_a_corner() {
        for (width, height) in [(80, 28), (81, 28), (82, 29), (83, 16)] {
            let rect = pixel_rect(4.0, 8.0, width as f32, height as f32, 1.0);

            let pixels = pixels_of_dashes(appearance_with(""), |painter| outline(painter, rect));

            let mut expected = BTreeSet::new();
            for y in 0..height {
                for x in 0..width {
                    let is_edge = x == 0 || y == 0 || x == width - 1 || y == height - 1;
                    if is_edge && (x + y) % 4 < 2 {
                        expected.insert((4 + x, 8 + y));
                    }
                }
            }
            assert_eq!(pixels, expected, "{width} x {height}");
        }
    }

    #[test]
    fn given_each_scale_when_line_painted_then_dashes_and_spaces_of_the_token() {
        for &scale in Scale::ALL {
            let mut appearance = appearance_with("");
            appearance.settings.scale = scale;
            let factor = scale.factor();
            let to_pixels = |length: u16| (f32::from(length) * factor).round() as i32;
            let label = pixel_rect(10.0, 20.0, 41.0, 30.0, factor);

            let pixels = pixels_of_dashes(appearance, |painter| below_label(painter, label));

            let mut expected = BTreeSet::new();
            for y in 50 - to_pixels(1)..50 {
                for x in 0..41 {
                    if x % to_pixels(4).max(2 * to_pixels(2)) < to_pixels(2) {
                        expected.insert((10 + x, y));
                    }
                }
            }
            assert_eq!(pixels, expected, "{scale:?}");
        }
    }

    #[test]
    fn given_icon_when_line_painted_then_2_pixels_below_it() {
        let icon = pixel_rect(10.0, 20.0, 16.0, 16.0, 1.0);

        let pixels = pixels_of_dashes(appearance_with(""), |painter| below_icon(painter, icon));

        let expected = (0..16).filter(|x| x % 4 < 2).map(|x| (10 + x, 38));
        assert_eq!(pixels, expected.collect());
    }

    #[test]
    fn given_round_outline_when_painted_then_full_number_of_dashes_at_the_edge() {
        let center = pos2(50.0, 50.0);
        let square = Rect::from_center_size(center, Vec2::splat(16.0));
        let color = appearance_with("").color(Role::BorderStrong, Focus::Focused);
        let circle_shapes = shapes(appearance_with(""), |painter| circle(painter, center, 8.0));
        let outline_of_the_same_circle = shapes(appearance_with("radius: 8"), |painter| {
            outline(painter, square);
        });

        const LINE_RADIUS: f32 = 7.5;
        const LINE_LENGTH: f32 = TAU * LINE_RADIUS;
        const DASH_AND_SPACE: f32 = 2.0 + 2.0;
        const SOFT_ENDS_OF_EGUI: f32 = 1.0;
        let dash_count = (LINE_LENGTH / DASH_AND_SPACE).round();
        let dash_length = LINE_LENGTH / dash_count / 2.0;
        for shapes in [circle_shapes, outline_of_the_same_circle] {
            assert_eq!(shapes.len(), dash_count as usize);
            for shape in &shapes {
                let Shape::Path(path) = shape else {
                    panic!("{shape:?} is not a dash");
                };
                assert!(!path.closed);
                assert_eq!(path.stroke, PathStroke::new(1.0, color));
                for point in &path.points {
                    let distance = point.distance(center);
                    assert!((distance - LINE_RADIUS).abs() < 0.05, "{distance}");
                }
                let covered = length_of(&path.points) + SOFT_ENDS_OF_EGUI;
                assert!((covered - dash_length).abs() < 0.05, "{covered}");
            }
        }
    }

    #[test]
    fn given_square_that_is_a_circle_when_outline_painted_then_each_point_is_on_the_line() {
        let center = pos2(50.0, 50.0);
        for side in (8..=24).step_by(2) {
            let square = Rect::from_center_size(center, Vec2::splat(side as f32));
            let shapes = shapes(appearance_with("radius: 12"), |painter| {
                outline(painter, square);
            });
            let line_radius = (side as f32 - 1.0) / 2.0;

            for shape in &shapes {
                let Shape::Path(path) = shape else {
                    panic!("{shape:?} is not a dash");
                };
                for point in &path.points {
                    let distance = point.distance(center);
                    assert!((distance - line_radius).abs() < 0.05, "{side}: {point}");
                }
            }
        }
    }

    #[test]
    fn given_dashes_of_one_pixel_when_circle_painted_then_no_dash_is_empty() {
        let appearance = appearance_with("line.dash: { dash: 1, space: 1 }");

        let shapes = shapes(appearance, |painter| circle(painter, pos2(50.0, 50.0), 8.0));

        assert_eq!(shapes.len(), 24);
        for shape in &shapes {
            let Shape::Path(path) = shape else {
                panic!("{shape:?} is not a dash");
            };
            assert!(length_of(&path.points) > 0.4, "{path:?}");
        }
    }
}
