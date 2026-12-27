//! All lengths and positions are in pixels of the screen.
//!
//! The compositor draws the pointer on top of all windows. Thus a test moves
//! the pointer away from a part before it captures the part.

use std::fmt;
use std::ops::Range;

use crate::vnc::Image;

pub type Rgb = [u8; 3];

pub const DEFAULT_TOLERANCE: u8 = 2;

const NO_PIXEL: &str = "the probe examines no pixel";

#[must_use]
pub fn max_channel_difference(a: Rgb, b: Rgb) -> u8 {
    let [red, green, blue] = [0, 1, 2].map(|channel| a[channel].abs_diff(b[channel]));
    red.max(green).max(blue)
}

/// A part of the rectangle can be outside the screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    #[must_use]
    pub const fn of_size((width, height): (u32, u32)) -> Self {
        Self {
            x: 0,
            y: 0,
            width,
            height,
        }
    }

    #[must_use]
    pub const fn size(self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub(crate) fn from_probe_text(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace();
        let mut number_after = |key: &str| words.next()?.strip_prefix(key);
        Some(Self {
            x: number_after("x=")?.parse().ok()?,
            y: number_after("y=")?.parse().ok()?,
            width: number_after("w=")?.parse().ok()?,
            height: number_after("h=")?.parse().ok()?,
        })
    }

    #[must_use]
    pub fn center(self) -> (i32, i32) {
        (
            self.x.saturating_add_unsigned(self.width / 2),
            self.y.saturating_add_unsigned(self.height / 2),
        )
    }

    #[must_use]
    pub const fn top_left(self) -> (i32, i32) {
        (self.x, self.y)
    }

    #[must_use]
    pub const fn x_end(self) -> i32 {
        self.x.saturating_add_unsigned(self.width)
    }

    #[must_use]
    pub const fn y_end(self) -> i32 {
        self.y.saturating_add_unsigned(self.height)
    }

    #[must_use]
    pub const fn last_pixel(self) -> (i32, i32) {
        (self.x_end() - 1, self.y_end() - 1)
    }

    #[must_use]
    pub fn contains(self, (x, y): (i32, i32)) -> bool {
        (self.x..self.x_end()).contains(&x) && (self.y..self.y_end()).contains(&y)
    }

    #[must_use]
    pub fn area(self) -> usize {
        self.width as usize * self.height as usize
    }

    /// Moves each edge outward by `distance`.
    #[must_use]
    pub fn expand(self, distance: u32) -> Self {
        Self {
            x: self.x.saturating_sub_unsigned(distance),
            y: self.y.saturating_sub_unsigned(distance),
            width: self.width + 2 * distance,
            height: self.height + 2 * distance,
        }
    }

    /// Moves each edge inward by `distance`. The result is empty when the edges meet.
    #[must_use]
    pub fn shrink(self, distance: u32) -> Self {
        Self {
            x: self.x.saturating_add_unsigned(distance),
            y: self.y.saturating_add_unsigned(distance),
            width: self.width.saturating_sub(2 * distance),
            height: self.height.saturating_sub(2 * distance),
        }
    }

    /// The columns are relative to the left edge.
    #[must_use]
    pub fn columns(self, columns: Range<u32>) -> Self {
        Self {
            x: self.x.saturating_add_unsigned(columns.start),
            width: columns.end.saturating_sub(columns.start),
            ..self
        }
    }

    /// The rows are relative to the top edge.
    #[must_use]
    pub fn rows(self, rows: Range<u32>) -> Self {
        Self {
            y: self.y.saturating_add_unsigned(rows.start),
            height: rows.end.saturating_sub(rows.start),
            ..self
        }
    }

    /// The rows are relative to the bottom edge.
    #[must_use]
    pub fn rows_below(self, rows: Range<u32>) -> Self {
        self.rows(self.height + rows.start..self.height + rows.end)
    }

    #[must_use]
    pub fn centered_columns(self, count: u32) -> Self {
        let begin = self.width.saturating_sub(count) / 2;
        self.columns(begin..begin + count)
    }

    #[must_use]
    pub fn centered_rows(self, count: u32) -> Self {
        let begin = self.height.saturating_sub(count) / 2;
        self.rows(begin..begin + count)
    }

    #[must_use]
    pub fn last_columns(self, count: u32) -> Self {
        Self {
            x: self.x_end().saturating_sub_unsigned(count),
            width: count,
            ..self
        }
    }

    #[must_use]
    pub fn last_rows(self, count: u32) -> Self {
        Self {
            y: self.y_end().saturating_sub_unsigned(count),
            height: count,
            ..self
        }
    }

    #[must_use]
    pub fn without_last_columns(self, count: u32) -> Self {
        Self {
            width: self.width.saturating_sub(count),
            ..self
        }
    }

    #[must_use]
    pub fn without_last_rows(self, count: u32) -> Self {
        Self {
            height: self.height.saturating_sub(count),
            ..self
        }
    }

    /// The columns are relative to the left edge of the screen.
    #[must_use]
    pub fn screen_columns(self, columns: Range<i32>) -> Self {
        Self {
            x: columns.start,
            width: length(columns),
            ..self
        }
    }

    /// The rows are relative to the top edge of the screen.
    #[must_use]
    pub fn screen_rows(self, rows: Range<i32>) -> Self {
        Self {
            y: rows.start,
            height: length(rows),
            ..self
        }
    }

    #[must_use]
    pub fn sides(self, line_width: u32) -> Sides {
        Sides {
            top: self.rows(0..line_width),
            left: self.columns(0..line_width),
            bottom: self.last_rows(line_width),
            right: self.last_columns(line_width),
        }
    }

    fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    fn is_horizontal(self) -> bool {
        self.width >= self.height
    }

    fn long_side(self) -> u32 {
        self.width.max(self.height)
    }

    fn short_side(self) -> u32 {
        self.width.min(self.height)
    }

    fn point_on_long_side(self, along: u32, across: u32) -> (i32, i32) {
        let (column, row) = if self.is_horizontal() {
            (along, across)
        } else {
            (across, along)
        };
        (
            self.x.saturating_add_unsigned(column),
            self.y.saturating_add_unsigned(row),
        )
    }

    pub fn points_by_row(self) -> impl Iterator<Item = (i32, i32)> {
        (self.y..self.y_end()).flat_map(move |y| (self.x..self.x_end()).map(move |x| (x, y)))
    }
}

impl fmt::Display for Rect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            x,
            y,
            width,
            height,
        } = self;
        write!(f, "x={x} y={y} w={width} h={height}")
    }
}

fn length(range: Range<i32>) -> u32 {
    if range.is_empty() {
        0
    } else {
        range.end.abs_diff(range.start)
    }
}

/// The lines along the inside of the four edges of a rectangle. Each line has the full length of
/// its edge, so two adjacent lines have a common corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sides {
    pub top: Rect,
    pub left: Rect,
    pub bottom: Rect,
    pub right: Rect,
}

impl Sides {
    #[must_use]
    pub fn to_array(self) -> [Rect; 4] {
        [self.top, self.left, self.bottom, self.right]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dashes {
    pub dash_length: u32,
    pub gap_length: u32,
    pub dash_color: Rgb,
    pub gap_color: Rgb,
}

impl Dashes {
    fn period(&self) -> u32 {
        self.dash_length + self.gap_length
    }

    fn has_dashes_and_gaps(&self) -> bool {
        self.dash_length > 0 && self.gap_length > 0
    }

    fn color_at(&self, distance_from_dash_start: u32) -> Rgb {
        if distance_from_dash_start % self.period() < self.dash_length {
            self.dash_color
        } else {
            self.gap_color
        }
    }
}

struct Mismatch {
    point: (i32, i32),
    expected: Rgb,
    found: Found,
}

enum Found {
    Color(Rgb),
    OutsideImage,
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (x, y) = self.point;
        let [r, g, b] = self.expected;
        write!(f, "pixel ({x},{y}): expected #{r:02x}{g:02x}{b:02x}, ")?;
        match self.found {
            Found::Color([r, g, b]) => write!(f, "found #{r:02x}{g:02x}{b:02x}"),
            Found::OutsideImage => write!(f, "but the pixel is outside the image"),
        }
    }
}

struct DashMismatch {
    matching_length: u32,
    first_mismatch: Mismatch,
}

/// The probes `fill`, `border`, and `dashed_line` fail when they examine no pixel, because such a
/// probe proves nothing.
#[derive(Clone, Copy)]
pub struct ScreenProbe<'a> {
    image: &'a Image,
    max_channel_difference: u8,
}

impl<'a> ScreenProbe<'a> {
    #[must_use]
    pub fn new(image: &'a Image) -> Self {
        Self {
            image,
            max_channel_difference: DEFAULT_TOLERANCE,
        }
    }

    #[must_use]
    pub fn tolerance(self, max_channel_difference: u8) -> Self {
        Self {
            max_channel_difference,
            ..self
        }
    }

    #[must_use]
    pub fn full_screen(&self) -> Rect {
        Rect::of_size(self.image.size())
    }

    pub fn pixel(&self, point: (i32, i32), expected: Rgb) -> Result<(), String> {
        self.expect_pixels([(point, expected)])
    }

    pub fn fill(&self, rect: Rect, expected: Rgb) -> Result<(), String> {
        self.expect_pixels(rect.points_by_row().map(|point| (point, expected)))
    }

    /// The border is inside `rect`.
    pub fn border(&self, rect: Rect, border_width: u32, expected: Rgb) -> Result<(), String> {
        let interior = rect.shrink(border_width);
        self.expect_pixels(
            rect.points_by_row()
                .filter(|&point| !interior.contains(point))
                .map(|point| (point, expected)),
        )
    }

    /// The dashes are along the longer side of `line`. The line can start at each position of the
    /// pattern, and it must have the length of one dash and one gap or more.
    pub fn dashed_line(&self, line: Rect, dashes: &Dashes) -> Result<(), String> {
        if line.is_empty() {
            return Err(NO_PIXEL.to_owned());
        }
        if !dashes.has_dashes_and_gaps() || line.long_side() < dashes.period() {
            return Err(format!("{line:?} cannot show one period of {dashes:?}"));
        }
        // We do not know at which position of the pattern the line starts. The position with the
        // longest match is most probably the correct one, so we report its first wrong pixel.
        let Some(mut closest) = self.dash_mismatch(line, dashes, 0) else {
            return Ok(());
        };
        for start in 1..dashes.period() {
            let Some(candidate) = self.dash_mismatch(line, dashes, start) else {
                return Ok(());
            };
            if candidate.matching_length > closest.matching_length {
                closest = candidate;
            }
        }
        Err(format!(
            "{line:?} is not a dashed line: {}",
            closest.first_mismatch
        ))
    }

    #[must_use]
    pub fn bounding_box(&self, within: Rect, color: Rgb) -> Option<Rect> {
        let mut points = self.points_with_color(within, color);
        let (x, y) = points.next()?;
        let (mut min_x, mut max_x, min_y, mut max_y) = (x, x, y, y);
        for (x, y) in points {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            max_y = y;
        }
        Some(Rect {
            x: min_x,
            y: min_y,
            width: min_x.abs_diff(max_x) + 1,
            height: min_y.abs_diff(max_y) + 1,
        })
    }

    #[must_use]
    pub fn count(&self, within: Rect, color: Rgb) -> usize {
        self.points_with_color(within, color).count()
    }

    #[must_use]
    pub fn distinct_color_count(&self, within: Rect) -> usize {
        let on_screen = |position: i32| position.max(0).unsigned_abs();
        self.image.distinct_colours(
            on_screen(within.x)..on_screen(within.x_end()),
            on_screen(within.y)..on_screen(within.y_end()),
        )
    }

    fn points_with_color(&self, within: Rect, color: Rgb) -> impl Iterator<Item = (i32, i32)> {
        within
            .points_by_row()
            .filter(move |&point| self.mismatch(point, color).is_none())
    }

    /// Returns `None` for a point outside the image.
    #[must_use]
    pub fn color_at(&self, (x, y): (i32, i32)) -> Option<Rgb> {
        self.image
            .pixel(u32::try_from(x).ok()?, u32::try_from(y).ok()?)
    }

    fn mismatch(&self, point: (i32, i32), expected: Rgb) -> Option<Mismatch> {
        let is_near =
            |color: Rgb| max_channel_difference(color, expected) <= self.max_channel_difference;
        let found = match self.color_at(point) {
            Some(color) if is_near(color) => return None,
            Some(color) => Found::Color(color),
            None => Found::OutsideImage,
        };
        Some(Mismatch {
            point,
            expected,
            found,
        })
    }

    fn dash_mismatch(
        &self,
        line: Rect,
        dashes: &Dashes,
        start_in_pattern: u32,
    ) -> Option<DashMismatch> {
        (0..line.long_side()).find_map(|along| {
            let expected = dashes.color_at(start_in_pattern + along);
            (0..line.short_side()).find_map(|across| {
                let point = line.point_on_long_side(along, across);
                Some(DashMismatch {
                    matching_length: along,
                    first_mismatch: self.mismatch(point, expected)?,
                })
            })
        })
    }

    fn expect_pixels(
        &self,
        pixels: impl IntoIterator<Item = ((i32, i32), Rgb)>,
    ) -> Result<(), String> {
        let mut has_pixels = false;
        for (point, expected) in pixels {
            has_pixels = true;
            if let Some(mismatch) = self.mismatch(point, expected) {
                return Err(mismatch.to_string());
            }
        }
        if has_pixels {
            Ok(())
        } else {
            Err(NO_PIXEL.to_owned())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BACK: Rgb = [10, 20, 30];
    const INK: Rgb = [200, 100, 50];

    fn image_of(width: u32, height: u32, color: impl Fn(u32, u32) -> Rgb) -> Image {
        let rgb = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| color(x, y))
            .collect();
        Image { width, height, rgb }
    }

    fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    const FRAME: Rect = Rect {
        x: 2,
        y: 1,
        width: 6,
        height: 5,
    };

    fn image_with_one_pixel_frame() -> Image {
        image_of(12, 9, |x, y| {
            let is_inside = (2..8).contains(&x) && (1..6).contains(&y);
            let is_hole = (3..7).contains(&x) && (2..5).contains(&y);
            if is_inside && !is_hole { INK } else { BACK }
        })
    }

    #[test]
    fn a_failed_probe_names_the_pixel_and_both_colors() {
        let image = image_with_one_pixel_frame();
        assert_eq!(
            ScreenProbe::new(&image).fill(rect(0, 1, 5, 1), BACK),
            Err("pixel (2,1): expected #0a141e, found #c86432".to_owned())
        );
    }

    #[test]
    fn a_pixel_outside_the_image_fails() {
        let image = image_with_one_pixel_frame();
        let probe = ScreenProbe::new(&image);
        for point in [(-1, 0), (0, -1), (12, 0), (0, 9)] {
            let error = probe.pixel(point, BACK).unwrap_err();
            assert!(error.contains("outside the image"), "{error}");
        }
    }

    #[test]
    fn the_tolerance_applies_to_each_channel() {
        let image = image_of(1, 1, |_, _| [100, 102, 98]);
        let probe = ScreenProbe::new(&image);
        assert_eq!(probe.pixel((0, 0), [100, 100, 100]), Ok(()));
        assert!(probe.pixel((0, 0), [100, 99, 100]).is_err());
        assert!(probe.tolerance(1).pixel((0, 0), [100, 100, 100]).is_err());
    }

    #[test]
    fn an_empty_rectangle_is_not_a_pass() {
        let image = image_with_one_pixel_frame();
        let probe = ScreenProbe::new(&image);
        assert!(probe.fill(rect(0, 0, 0, 3), BACK).is_err());
        assert!(probe.border(FRAME, 0, INK).is_err());
        for line in [rect(0, 0, 12, 0), rect(0, 0, 0, 9)] {
            assert_eq!(probe.dashed_line(line, &DASHES), Err(NO_PIXEL.to_owned()));
        }
    }

    #[test]
    fn a_border_has_the_exact_width() {
        let image = image_with_one_pixel_frame();
        let probe = ScreenProbe::new(&image);
        assert_eq!(probe.border(FRAME, 1, INK), Ok(()));
        assert!(probe.border(FRAME, 2, INK).is_err());
        assert!(probe.border(rect(2, 1, 5, 5), 1, INK).is_err());
    }

    #[test]
    fn the_bounding_box_and_the_count_ignore_other_colors() {
        let image = image_with_one_pixel_frame();
        let probe = ScreenProbe::new(&image);
        assert_eq!(probe.bounding_box(probe.full_screen(), INK), Some(FRAME));
        assert_eq!(
            probe.bounding_box(rect(-5, -5, 8, 20), INK),
            Some(rect(2, 1, 1, 5))
        );
        assert_eq!(probe.bounding_box(probe.full_screen(), [0, 0, 255]), None);
        assert_eq!(probe.count(probe.full_screen(), INK), 18);
    }

    #[test]
    fn a_rectangle_does_not_contain_the_points_after_its_last_pixel() {
        let area = FRAME;
        assert_eq!(area.last_pixel(), (7, 5));
        assert!(area.contains((2, 1)) && area.contains((7, 5)));
        assert!(!area.contains((8, 5)) && !area.contains((7, 6)));
    }

    #[test]
    fn a_rectangle_that_is_too_small_shrinks_to_an_empty_one() {
        assert_eq!(FRAME.shrink(2), rect(4, 3, 2, 1));
        assert!(FRAME.shrink(3).is_empty());
    }

    #[test]
    fn the_columns_of_a_part_count_from_the_rectangle_or_from_the_screen() {
        let area = FRAME;
        assert_eq!(area.columns(1..3), rect(3, 1, 2, 5));
        assert_eq!(area.screen_columns(3..5), rect(3, 1, 2, 5));
        assert_eq!(area.last_columns(2), rect(6, 1, 2, 5));
        assert!(area.screen_columns(area.x_end()..area.x).is_empty());
    }

    #[test]
    fn an_odd_pixel_beside_a_centered_part_is_after_the_part() {
        assert_eq!(FRAME.centered_columns(3), rect(3, 1, 3, 5));
        assert_eq!(FRAME.centered_rows(2), rect(2, 2, 6, 2));
    }

    #[test]
    fn each_side_has_the_full_length_of_its_edge() {
        assert_eq!(
            FRAME.sides(1).to_array(),
            [
                rect(2, 1, 6, 1),
                rect(2, 1, 1, 5),
                rect(2, 5, 6, 1),
                rect(7, 1, 1, 5),
            ]
        );
    }

    const DASHES: Dashes = Dashes {
        dash_length: 2,
        gap_length: 2,
        dash_color: INK,
        gap_color: BACK,
    };

    #[test]
    fn a_dashed_line_can_start_at_each_position_of_the_pattern() {
        for start in 0..DASHES.period() {
            let horizontal = image_of(11, 1, |x, _| DASHES.color_at(x + start));
            let vertical = image_of(1, 11, |_, y| DASHES.color_at(y + start));
            assert_eq!(
                ScreenProbe::new(&horizontal).dashed_line(rect(0, 0, 11, 1), &DASHES),
                Ok(())
            );
            assert_eq!(
                ScreenProbe::new(&vertical).dashed_line(rect(0, 0, 1, 11), &DASHES),
                Ok(())
            );
        }
    }

    #[test]
    fn a_line_with_a_different_pattern_is_not_dashed() {
        let solid = image_of(12, 1, |_, _| INK);
        let wide_gaps = image_of(12, 1, |x, _| if x % 5 < 2 { INK } else { BACK });
        assert!(
            ScreenProbe::new(&solid)
                .dashed_line(rect(0, 0, 12, 1), &DASHES)
                .is_err()
        );
        let error = ScreenProbe::new(&wide_gaps)
            .dashed_line(rect(0, 0, 12, 1), &DASHES)
            .unwrap_err();
        assert!(
            error.contains("pixel (4,0): expected #c86432, found #0a141e"),
            "{error}"
        );
        assert!(
            ScreenProbe::new(&solid)
                .dashed_line(rect(0, 0, 3, 1), &DASHES)
                .is_err(),
            "a line shorter than one period shows no pattern"
        );
    }
}
