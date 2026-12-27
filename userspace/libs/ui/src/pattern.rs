use egui::{Mesh, Painter, Rect, Shape, Vec2, vec2};
use muffin_theme::{DesktopPattern, Role};

use crate::style;

const DOT_SIDE_POINTS: u16 = 2;
const DOT_SPACING_POINTS: u16 = 16;

pub fn paint_desktop(painter: &Painter, rect: Rect) {
    let ctx = painter.ctx();
    painter.rect_filled(rect, 0.0, style::color(ctx, Role::Desktop));
    match style::appearance(ctx).theme.desktop_pattern() {
        DesktopPattern::Dots => {
            painter
                .with_clip_rect(rect.intersect(painter.clip_rect()))
                .add(dots(painter, rect));
        }
        DesktopPattern::None => {}
    }
}

fn dots(painter: &Painter, rect: Rect) -> Shape {
    let ctx = painter.ctx();
    let scale = style::appearance(ctx).scale();
    let color = style::color(ctx, Role::DesktopPattern);
    let dot_size = Vec2::splat(scale.round(DOT_SIDE_POINTS));
    let spacing = scale.round(DOT_SPACING_POINTS);
    let margin = scale.round((DOT_SPACING_POINTS - DOT_SIDE_POINTS) / 2);
    let first_dot = rect.min + Vec2::splat(margin);
    let column_count = (rect.width() / spacing).ceil() as u32;
    let row_count = (rect.height() / spacing).ceil() as u32;

    // A screen has thousands of dots. One mesh for all of them costs egui much less than one shape
    // for each dot.
    let mut mesh = Mesh::default();
    let dot_count = column_count as usize * row_count as usize;
    mesh.reserve_vertices(4 * dot_count);
    mesh.reserve_triangles(2 * dot_count);
    for row in 0..row_count {
        for column in 0..column_count {
            let corner = first_dot + vec2(column as f32, row as f32) * spacing;
            mesh.add_colored_rect(Rect::from_min_size(corner, dot_size), color);
        }
    }
    Shape::mesh(mesh)
}

#[cfg(test)]
mod tests {
    use egui::{Color32, Context, pos2};
    use muffin_settings::Scale;
    use muffin_theme::Focus;

    use super::*;
    use crate::style::tests::{appearance_with, context, painted_shapes, window_input};

    fn painted_pixels_and_colors(ctx: &Context, desktop: Rect) -> Vec<(Rect, Color32)> {
        let shapes = painted_shapes(ctx, window_input(), |ui| {
            paint_desktop(ui.painter(), desktop);
        });
        let scale = ctx.pixels_per_point();
        let mut rects = Vec::new();
        for shape in shapes {
            match shape {
                Shape::Rect(shape) => rects.push((shape.rect * scale, shape.fill)),
                Shape::Mesh(mesh) => {
                    rects.extend(mesh.vertices.as_chunks::<4>().0.iter().map(|corners| {
                        let rect = Rect::from_points(&corners.map(|corner| corner.pos));
                        (rect * scale, corners[0].color)
                    }))
                }
                _ => {}
            }
        }
        rects
    }

    #[test]
    fn given_dots_at_two_scales_when_painted_then_one_dot_in_the_center_of_each_square() {
        for (scale, dot_side, spacing, margin) in [
            (Scale::Percent100, 2.0, 16.0, 7.0),
            (Scale::Percent200, 4.0, 32.0, 14.0),
        ] {
            let mut appearance = appearance_with("");
            appearance.settings.scale = scale;
            let back = appearance.color(Role::Desktop, Focus::Focused);
            let ink = appearance.color(Role::DesktopPattern, Focus::Focused);
            let desktop = Rect::from_min_size(pos2(8.0, 4.0), vec2(40.0, 32.0));

            let rects = painted_pixels_and_colors(&context(appearance), desktop);

            let desktop = desktop * scale.factor();
            let dots = (0..2).flat_map(|row| {
                (0..3).map(move |column| {
                    let corner = desktop.min
                        + vec2(column as f32, row as f32) * spacing
                        + Vec2::splat(margin);
                    (Rect::from_min_size(corner, Vec2::splat(dot_side)), ink)
                })
            });
            let expected: Vec<_> = std::iter::once((desktop, back)).chain(dots).collect();
            assert_eq!(rects, expected);
        }
    }

    #[test]
    fn given_theme_without_pattern_when_painted_then_one_plain_color() {
        let appearance = appearance_with("desktop.pattern: none");
        let back = appearance.color(Role::Desktop, Focus::Focused);
        let desktop = Rect::from_min_size(pos2(0.0, 0.0), vec2(640.0, 400.0));

        let rects = painted_pixels_and_colors(&context(appearance), desktop);

        assert_eq!(rects, [(desktop, back)]);
    }
}
