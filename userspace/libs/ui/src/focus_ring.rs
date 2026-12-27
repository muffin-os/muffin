use egui::{Context, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, pos2};
use muffin_theme::{Length, Role};

use crate::states::Element;
use crate::style;

/// Paints the ring around `control`, with a gap between them. This is for a
/// button, an input, or a different control with an edge.
///
/// # Panics
///
/// This function and the other functions of this module panic if the program
/// did not call [`style::apply`] before.
pub fn outside(painter: &Painter, control: Rect) {
    let ctx = painter.ctx();
    let appearance = style::appearance(ctx);
    let scale = appearance.scale();
    let outset = outset(ctx);
    let radius = match appearance.corner_radius() {
        CornerRadius::ZERO => CornerRadius::ZERO,
        radius => radius + CornerRadius::same(outset.round() as u8),
    };
    // The space above and below a button in a toolbar is as high as the ring and its gap. At
    // 125 % and 175 %, the ring and its gap are one display pixel larger than that space,
    // because each length is rounded alone. We add half a pixel for small rounding errors of
    // the places.
    let max_cut = 3.0 * appearance.scale().half_pixel();
    let ring = moved_into(ring, painter.clip_rect(), max_cut);
    painter.rect_stroke(
        move_near_edges_into(painter.clip_rect(), ring, max_cut),
        radius,
        stroke(ctx, Role::AccentBorder),
        StrokeKind::Inside,
    );
}

/// Moves each edge of `ring` that is outside `area` by `max_distance` or less to the edge
/// of `area`.
fn moved_into(ring: Rect, area: Rect, max_distance: f32) -> Rect {
    let min = |edge: f32, limit: f32| {
        let is_near = edge < limit && limit - edge <= max_distance;
        if is_near { limit } else { edge }
    };
    let max = |edge: f32, limit: f32| -min(-edge, -limit);
    Rect::from_min_max(
        pos2(min(ring.left(), area.left()), min(ring.top(), area.top())),
        pos2(
            max(ring.right(), area.right()),
            max(ring.bottom(), area.bottom()),
        ),
    )
}

pub fn inside(painter: &Painter, rect: Rect, element: Element) {
    let ctx = painter.ctx();
    let appearance = style::appearance(ctx);
    let role = match element {
        Element::Accent => Role::OnAccent,
        Element::NoFill | Element::Fill => Role::AccentBorder,
    };
    painter.rect_stroke(
        appearance.scale().round_rect(rect),
        appearance.corner_radius(),
        stroke(ctx, role),
        StrokeKind::Inside,
    );
}

pub fn around_circle(painter: &Painter, center: Pos2, outer_radius: f32) {
    let ctx = painter.ctx();
    let gap = style::appearance(ctx).length(Length::LineFocusGap);
    // egui draws the line of a circle outside the radius, so the gap is the full distance.
    painter.circle_stroke(center, outer_radius + gap, stroke(ctx, Role::AccentBorder));
}

/// The distance from the edge of a control to the outer edge of the ring that
/// [`outside`] paints.
pub(crate) fn distance(ctx: &Context) -> f32 {
    let appearance = style::appearance(ctx);
    appearance.length(Length::LineFocus) + appearance.length(Length::LineFocusGap)
}

fn stroke(ctx: &Context, role: Role) -> Stroke {
    Stroke::new(
        style::appearance(ctx).length(Length::LineFocus),
        style::color(ctx, role),
    )
}

#[cfg(test)]
mod tests {
    use egui::epaint::{CircleShape, RectShape};
    use egui::{RawInput, Shape, pos2, vec2};
    use muffin_settings::Scale;
    use muffin_theme::Focus;

    use super::*;
    use crate::style::Appearance;
    use crate::style::tests::{appearance_with, context, painted_shapes, window_input};

    const CONTROL: Rect = Rect::from_min_max(pos2(40.0, 28.0), pos2(136.0, 56.0));

    fn painted(appearance: Appearance, input: RawInput, paint: impl Fn(&Painter)) -> Shape {
        painted_shapes(&context(appearance), input, |ui| paint(ui.painter()))
            .into_iter()
            .find(|shape| matches!(shape, Shape::Rect(_) | Shape::Circle(_)))
            .expect("the ring is a shape")
    }

    fn ring_rect(shape: Shape) -> RectShape {
        match shape {
            Shape::Rect(rect) => rect,
            shape => panic!("{shape:?} is not a rectangle"),
        }
    }

    #[test]
    fn given_control_when_ring_painted_then_2_pixels_after_a_gap_of_2_pixels() {
        let appearance = appearance_with("");
        let accent = appearance.color(Role::AccentBorder, Focus::Focused);

        let ring = ring_rect(painted(appearance, window_input(), |painter| {
            outside(painter, CONTROL);
        }));

        assert_eq!(ring.rect, CONTROL.expand(4.0));
        assert_eq!(ring.stroke, Stroke::new(2.0, accent));
        assert_eq!(ring.stroke_kind, StrokeKind::Inside);
        assert_eq!(ring.corner_radius, CornerRadius::ZERO);
    }

    #[test]
    fn given_round_corners_when_ring_painted_then_ring_follows_the_corner() {
        let ring = ring_rect(painted(
            appearance_with("radius: 6"),
            window_input(),
            |painter| outside(painter, CONTROL),
        ));

        assert_eq!(ring.corner_radius, CornerRadius::same(10));
    }

    #[test]
    fn given_scale_when_ring_painted_then_full_display_pixels() {
        let mut appearance = appearance_with("");
        appearance.settings.scale = Scale::Percent150;

        let ring = ring_rect(painted(appearance, window_input(), |painter| {
            outside(painter, CONTROL);
        }));

        assert_eq!(ring.rect * 1.5, (CONTROL * 1.5).expand(6.0));
        assert_eq!(ring.stroke.width * 1.5, 3.0);
    }

    #[test]
    fn given_row_when_ring_painted_then_inside_the_edge_with_a_color_for_the_fill() {
        let appearance = appearance_with("");
        let color = |role, focus| appearance.color(role, focus);
        for (element, focus, expected) in [
            (
                Element::NoFill,
                Focus::Focused,
                color(Role::AccentBorder, Focus::Focused),
            ),
            (
                Element::Accent,
                Focus::Focused,
                color(Role::OnAccent, Focus::Focused),
            ),
            (
                Element::NoFill,
                Focus::Unfocused,
                color(Role::BorderStrong, Focus::Focused),
            ),
        ] {
            let input = RawInput {
                focused: focus == Focus::Focused,
                ..window_input()
            };

            let ring = ring_rect(painted(appearance.clone(), input, |painter| {
                inside(painter, CONTROL, element);
            }));

            assert_eq!(ring.rect, CONTROL);
            assert_eq!(ring.stroke, Stroke::new(2.0, expected));
            assert_eq!(ring.stroke_kind, StrokeKind::Inside);
        }
    }

    #[test]
    fn given_circle_when_ring_painted_then_round_with_the_same_gap() {
        let center = CONTROL.min + vec2(8.0, 8.0);

        let ring = painted(appearance_with("radius: 6"), window_input(), |painter| {
            around_circle(painter, center, 8.0);
        });

        let Shape::Circle(CircleShape {
            center: ring_center,
            radius: inner_radius,
            stroke,
            ..
        }) = ring
        else {
            panic!("{ring:?} is not a circle");
        };
        assert_eq!(ring_center, center);
        assert_eq!((inner_radius, stroke.width), (8.0 + 2.0, 2.0));
    }
}
