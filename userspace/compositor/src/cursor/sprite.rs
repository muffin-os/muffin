use compositor_protocol::seat::CursorShape;
use gfx::api::Rect;

use crate::figure::{Figure, Grid, Part};

const SAMPLES_PER_AXIS: usize = 4;
const SAMPLES_PER_PIXEL: usize = SAMPLES_PER_AXIS * SAMPLES_PER_AXIS;

const TRANSPARENT: u32 = 0;

/// Each color is opaque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorColors {
    pub fill_argb: u32,
    pub outline_argb: u32,
    pub accent_argb: u32,
}

impl CursorColors {
    /// Returns the color of `part`. A place outside the shape is transparent.
    fn color_of(self, part: Option<Part>) -> u32 {
        match part {
            Some(Part::Fill) => self.fill,
            Some(Part::Outline) => self.outline,
            Some(Part::Accent) => self.accent,
            None => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sprite {
    side_px: u32,
    pixels: Vec<u32>,
    hotspot: (u32, u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisiblePart {
    /// This rectangle is relative to the top-left corner of the picture.
    pub source: Rect,
    /// The top-left pixel of `source` is at this position of the screen.
    pub screen_position: (u32, u32),
}

impl VisiblePart {
    #[must_use]
    pub fn screen_rect(self) -> Rect {
        let (x, y) = self.screen_position;
        Rect {
            x,
            y,
            ..self.source
        }
    }

    /// Returns `None` when the part does not contain the pixel `(column, row)` of the picture.
    #[must_use]
    pub fn screen_position_of(self, (column, row): (u32, u32)) -> Option<(u32, u32)> {
        let Rect {
            x,
            y,
            width,
            height,
        } = self.source;
        let (dx, dy) = (column.checked_sub(x)?, row.checked_sub(y)?);
        let (screen_x, screen_y) = self.screen_position;
        (dx < width && dy < height).then(|| (screen_x + dx, screen_y + dy))
    }
}

impl Sprite {
    /// Makes the picture of `shape`. `scale` multiplies each size of the design.
    /// Each shape has the picture of the arrow.
    #[must_use]
    pub fn new(shape: CursorShape, scale: f32, colors: CursorColors) -> Self {
        let grid = PixelGrid::new(scale);
        let figure = Figure::new(shape, &grid);
        let side = grid.side_px();
        let sample_center = |pixel: u32, sample_on_axis: usize| {
            pixel as f32 + (sample_on_axis as f32 + 0.5) / SAMPLES_PER_AXIS as f32
        };
        let pixels = (0..side_px)
            .flat_map(|y| (0..side_px).map(move |x| (x, y)))
            .map(|(x, y)| {
                let (mut fill, mut outline) = (0, 0);
                for sample in 0..SAMPLES * SAMPLES {
                    let at = |pixel: u32, sample: u32| {
                        (pixel as f32 + (sample as f32 + 0.5) / SAMPLES as f32) / scale
                    };
                    let point = [at(x, sample % SAMPLES), at(y, sample / SAMPLES)];
                    if distance_to_edge(corners, point) <= HALF_OUTLINE {
                        outline += 1;
                    } else if is_inside(corners, point) {
                        fill += 1;
                    }
                }
                mix(colors, fill, outline)
            })
            .collect();
        Self {
            side_px,
            pixels,
            active_point: (0, 0),
        }
    }

    #[must_use]
    pub fn side_px(&self) -> u32 {
        self.side_px
    }

    /// Returns `0xAARRGGBB` pixels with premultiplied alpha, row by row.
    #[must_use]
    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    #[must_use]
    pub fn hotspot(&self) -> (u32, u32) {
        self.hotspot
    }

    #[must_use]
    pub fn visible_part_at(
        &self,
        pointer: (u32, u32),
        (screen_width, screen_height): (u32, u32),
    ) -> Option<VisiblePart> {
        let columns = VisibleSpan::new(pointer.0, self.hotspot.0, self.side_px, screen_width)?;
        let rows = VisibleSpan::new(pointer.1, self.hotspot.1, self.side_px, screen_height)?;
        Some(VisiblePart {
            source: Rect {
                x: columns.source_start,
                y: rows.source_start,
                width: columns.length,
                height: rows.length,
            },
            screen_position: (columns.screen_start, rows.screen_start),
        })
    }

    #[must_use]
    pub fn first_pixel_of(&self, argb: u32) -> Option<(u32, u32)> {
        let index = self.pixels.iter().position(|&pixel| pixel == argb)?;
        Some(self.position_of_index(index))
    }

    fn position_of_index(&self, index: usize) -> (u32, u32) {
        let index = index as u32;
        (index % self.side_px, index / self.side_px)
    }
}

struct VisibleSpan {
    source_start: u32,
    screen_start: u32,
    length: u32,
}

/// Returns the pixel in which `fill` and `outline` samples have these colors and
/// the other samples are transparent.
fn mix(colors: CursorColors, fill: u32, outline: u32) -> u32 {
    let (fill_color, outline_color) = (colors.fill.to_be_bytes(), colors.outline.to_be_bytes());
    // The fill and the outline colors are opaque. When we scale all four channels
    // by the share of the samples, we get a color with premultiplied alpha.
    u32::from_be_bytes(std::array::from_fn(|channel| {
        let sum =
            u32::from(fill_color[channel]) * fill + u32::from(outline_color[channel]) * outline;
        (sum / (SAMPLES * SAMPLES)) as u8
    }))
}

/// Returns each edge of a polygon as its two ends.
fn edges(corners: &[[f32; 2]]) -> impl Iterator<Item = ([f32; 2], [f32; 2])> {
    corners
        .iter()
        .copied()
        .zip(corners.iter().copied().cycle().skip(1))
}

/// A line from the point to the right crosses an odd number of edges when the
/// point is inside the polygon.
fn is_inside(corners: &[[f32; 2]], [x, y]: [f32; 2]) -> bool {
    edges(corners)
        .filter(|&([ax, ay], [bx, by])| {
            (ay > y) != (by > y) && x < ax + (y - ay) / (by - ay) * (bx - ax)
        })
        .count()
        % 2
        == 1
}

fn distance_to_edge(corners: &[[f32; 2]], [x, y]: [f32; 2]) -> f32 {
    edges(corners)
        .map(|([ax, ay], [bx, by])| {
            let (dx, dy) = (bx - ax, by - ay);
            let along = ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy);
            let along = along.clamp(0.0, 1.0);
            (x - ax - along * dx).hypot(y - ay - along * dy)
        })
        .fold(f32::INFINITY, f32::min)
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLORS: CursorColors = CursorColors {
        fill_argb: 0xFF10_2030,
        outline_argb: 0xFFFF_FFFF,
        accent_argb: 0xFFFF_8000,
    };

    fn pixel_at(sprite: &Sprite, (x, y): (u32, u32)) -> u32 {
        sprite.pixels()[(y * sprite.side_px() + x) as usize]
    }

    #[test]
    fn the_arrow_has_an_outline_and_a_fill_at_each_scale() {
        for scale in [1, 2] {
            let sprite = Sprite::new(CursorShape::Arrow, scale as f32, COLORS);
            let pixel = |x: u32, y: u32| sprite.pixels()[(y * sprite.width() + x) as usize];
            assert_eq!((sprite.width(), sprite.height()), (20 * scale, 20 * scale));
            assert_eq!(pixel(0, 8 * scale), COLORS.outline);
            assert_eq!(pixel(scale - 1, 8 * scale), COLORS.outline);
            assert_eq!(pixel(scale, 8 * scale), COLORS.fill);
            assert_eq!(pixel(14 * scale, 0), 0);
        }
    }

    #[test]
    fn a_soft_edge_has_premultiplied_colors() {
        assert_eq!(mix(COLORS, 0, 0), 0);
        assert_eq!(mix(COLORS, 4, 0), 0x3F04_080C);
        assert_eq!(mix(COLORS, 8, 8), 0xFF87_8F97);
    }

    #[test]
    fn the_screen_edges_cut_the_sprite() {
        let sprite = Sprite {
            side_px: 20,
            pixels: vec![TRANSPARENT; 400],
            hotspot: (10, 10),
        };
        let visible_part = |pointer| {
            sprite.visible_part_at(pointer, (800, 600)).map(|part| {
                let Rect {
                    x,
                    y,
                    width,
                    height,
                } = part.source;
                (part.screen_position, (x, y), (width, height))
            })
        };
        assert_eq!(visible_part((100, 50)), Some(((90, 40), (0, 0), (20, 20))));
        assert_eq!(visible_part((0, 4)), Some(((0, 0), (10, 6), (10, 14))));
        assert_eq!(
            visible_part((799, 599)),
            Some(((789, 589), (0, 0), (11, 11)))
        );
        assert_eq!(visible_part((810, 50)), None);
    }

    #[test]
    fn only_a_pixel_of_the_visible_part_has_a_screen_position() {
        let part = VisiblePart {
            source: Rect {
                x: 10,
                y: 6,
                width: 10,
                height: 14,
            },
            screen_position: (3, 0),
        };
        assert_eq!(part.screen_position_of((10, 6)), Some((3, 0)));
        assert_eq!(part.screen_position_of((19, 19)), Some((12, 13)));
        for outside in [(9, 6), (10, 5), (20, 6), (10, 20)] {
            assert_eq!(part.screen_position_of(outside), None, "{outside:?}");
        }
    }

    #[test]
    fn the_first_pixel_of_a_color_has_that_color() {
        let sprite = Sprite::new(CursorShape::Arrow, 1.0, COLORS);
        let position = sprite.first_pixel_of(COLORS.fill_argb).unwrap();
        assert_eq!(pixel_at(&sprite, position), COLORS.fill_argb);
        assert_eq!(sprite.first_pixel_of(0xFF00_FF00), None);
    }
}
