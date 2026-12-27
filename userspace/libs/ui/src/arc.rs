use std::f32::consts::FRAC_PI_2;

use egui::{Pos2, Vec2};

// egui makes a corner between two pieces a little wider than the line. With fewer pieces, the
// narrow end of the ellipse in `Icon::Globe` puts some color into the margin of the icon.
const PIECES_PER_QUARTER: u16 = 16;

/// The angles increase clockwise from the right side, as in [`Vec2::angled`].
pub(crate) fn arc(
    center: Pos2,
    radii: Vec2,
    start_radians: f32,
    sweep_radians: f32,
) -> impl Iterator<Item = Pos2> {
    let piece_count = (sweep_radians / FRAC_PI_2 * f32::from(PIECES_PER_QUARTER)).ceil() as u16;
    // An even count puts one point in the middle of the arc. Thus an open circle reaches the
    // lowest point of the full circle.
    let piece_count = piece_count.next_multiple_of(2);
    (0..=piece_count).map(move |index| {
        let angle = start_radians + sweep_radians * f32::from(index) / f32::from(piece_count);
        center + radii * Vec2::angled(angle)
    })
}
