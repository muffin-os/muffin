use compositor_protocol::seat::CursorShape;
use gfx::api::Rect;

use crate::figure::{Figure, Part, PixelGrid};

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
    fn argb_of(self, part: Part) -> u32 {
        match part {
            Part::Fill => self.fill_argb,
            Part::Outline => self.outline_argb,
            Part::Accent => self.accent_argb,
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
    #[must_use]
    pub fn new(shape: CursorShape, scale: f32, colors: CursorColors) -> Self {
        let grid = PixelGrid::new(scale);
        let figure = Figure::new(shape, &grid);
        let side_px = grid.side_px();
        let sample_center = |pixel: u32, sample_on_axis: usize| {
            pixel as f32 + (sample_on_axis as f32 + 0.5) / SAMPLES_PER_AXIS as f32
        };
        let pixels = (0..side_px)
            .flat_map(|y| (0..side_px).map(move |x| (x, y)))
            .map(|(x, y)| {
                premultiplied_average(std::array::from_fn(|sample| {
                    let point = [
                        sample_center(x, sample % SAMPLES_PER_AXIS),
                        sample_center(y, sample / SAMPLES_PER_AXIS),
                    ];
                    figure
                        .part_at(point)
                        .map_or(TRANSPARENT, |part| colors.argb_of(part))
                }))
            })
            .collect();
        Self {
            side_px,
            pixels,
            hotspot: grid.hotspot(shape),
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

impl VisibleSpan {
    fn new(pointer: u32, hotspot: u32, sprite_length: u32, screen_length: u32) -> Option<Self> {
        let source_start = hotspot.saturating_sub(pointer);
        let screen_start = pointer.saturating_sub(hotspot);
        let length = sprite_length
            .saturating_sub(source_start)
            .min(screen_length.saturating_sub(screen_start));
        (length > 0).then_some(Self {
            source_start,
            screen_start,
            length,
        })
    }
}

fn premultiplied_average(samples: [u32; SAMPLES_PER_PIXEL]) -> u32 {
    let samples = samples.map(u32::to_be_bytes);
    u32::from_be_bytes(std::array::from_fn(|channel| {
        let sum: usize = samples
            .iter()
            .map(|sample| usize::from(sample[channel]))
            .sum();
        (sum / SAMPLES_PER_PIXEL) as u8
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pictures::{self, picture};

    const COLORS: CursorColors = CursorColors {
        fill_argb: 0xFF10_2030,
        outline_argb: 0xFFFF_FFFF,
        accent_argb: 0xFFFF_8000,
    };

    fn pixel_at(sprite: &Sprite, (x, y): (u32, u32)) -> u32 {
        sprite.pixels()[(y * sprite.side_px() + x) as usize]
    }

    #[test]
    fn each_shape_agrees_with_the_mock() {
        for shape in CursorShape::ALL {
            for scale in [1, 2] {
                let sprite = Sprite::new(shape, scale as f32, COLORS);
                for (index, &pixel) in sprite.pixels().iter().enumerate() {
                    let (x, y) = sprite.position_of_index(index);
                    let row = picture(shape)[(y / scale) as usize];
                    let expected = match row.as_bytes()[(x / scale) as usize] {
                        pictures::OUTLINE => COLORS.outline_argb,
                        pictures::FILL => COLORS.fill_argb,
                        pictures::ACCENT => COLORS.accent_argb,
                        pictures::TRANSPARENT => TRANSPARENT,
                        pictures::SOFT_EDGE => continue,
                        other => panic!("{shape:?}: unknown character {:?}", char::from(other)),
                    };
                    assert_eq!(pixel, expected, "{shape:?} at {scale}: ({x},{y})");
                }
            }
        }
    }

    struct PixelSizes {
        scale: f32,
        side_px: u32,
        outline_width: usize,
        finger_tip: (u32, u32),
        center: (u32, u32),
    }

    const SIZES_AT_EACH_SCALE: [PixelSizes; 5] = [
        PixelSizes {
            scale: 1.0,
            side_px: 20,
            outline_width: 1,
            finger_tip: (8, 0),
            center: (10, 10),
        },
        PixelSizes {
            scale: 1.25,
            side_px: 25,
            outline_width: 1,
            finger_tip: (10, 0),
            center: (12, 12),
        },
        PixelSizes {
            scale: 1.5,
            side_px: 30,
            outline_width: 2,
            finger_tip: (12, 0),
            center: (15, 15),
        },
        PixelSizes {
            scale: 1.75,
            side_px: 35,
            outline_width: 2,
            finger_tip: (14, 0),
            center: (17, 17),
        },
        PixelSizes {
            scale: 2.0,
            side_px: 40,
            outline_width: 2,
            finger_tip: (16, 0),
            center: (20, 20),
        },
    ];

    #[test]
    fn each_shape_has_its_size_and_its_hotspot_at_each_scale() {
        for sizes in SIZES_AT_EACH_SCALE {
            for (shape, hotspot) in [
                (CursorShape::Arrow, (0, 0)),
                (CursorShape::Link, sizes.finger_tip),
                (CursorShape::Text, sizes.center),
                (CursorShape::ResizeHorizontal, sizes.center),
                (CursorShape::ResizeVertical, sizes.center),
                (CursorShape::Move, sizes.center),
                (CursorShape::NotAllowed, sizes.center),
                (CursorShape::Progress, (0, 0)),
            ] {
                let sprite = Sprite::new(shape, sizes.scale, COLORS);
                let context = format!("{shape:?} at {}", sizes.scale);
                assert_eq!(sprite.side_px(), sizes.side_px, "{context}");
                assert_eq!(sprite.hotspot(), hotspot, "{context}");
            }
        }
    }

    #[test]
    fn each_shape_has_an_outline_of_full_pixels_at_each_scale() {
        const LEFT: (i32, i32) = (-1, 0);
        const RIGHT: (i32, i32) = (1, 0);
        const UP: (i32, i32) = (0, -1);
        const DOWN: (i32, i32) = (0, 1);
        for (shape, design_point_in_fill, (dx, dy)) in [
            (CursorShape::Arrow, [2.0, 8.0], LEFT),
            (CursorShape::Link, [8.0, 4.0], UP),
            (CursorShape::Text, [10.0, 10.0], RIGHT),
            (CursorShape::ResizeHorizontal, [10.0, 10.0], DOWN),
            (CursorShape::ResizeVertical, [10.0, 10.0], RIGHT),
            (CursorShape::Move, [10.0, 7.0], RIGHT),
            (CursorShape::NotAllowed, [10.0, 2.0], UP),
            (CursorShape::Progress, [2.0, 8.0], LEFT),
        ] {
            for sizes in SIZES_AT_EACH_SCALE {
                let sprite = Sprite::new(shape, sizes.scale, COLORS);
                let [start_x, start_y] =
                    design_point_in_fill.map(|coordinate: f32| (coordinate * sizes.scale) as i32);
                let outline_width = (0..)
                    .map_while(|distance| {
                        let x = u32::try_from(start_x + distance * dx).ok()?;
                        let y = u32::try_from(start_y + distance * dy).ok()?;
                        Some(pixel_at(&sprite, (x, y)))
                    })
                    .skip_while(|&pixel| pixel == COLORS.fill_argb)
                    .take_while(|&pixel| pixel == COLORS.outline_argb)
                    .count();
                assert_eq!(
                    outline_width, sizes.outline_width,
                    "{shape:?} at {}",
                    sizes.scale
                );
            }
        }
    }

    #[test]
    fn each_shape_has_a_pixel_of_the_fill_and_a_pixel_of_the_outline_at_each_scale() {
        for shape in CursorShape::ALL {
            for PixelSizes { scale, .. } in SIZES_AT_EACH_SCALE {
                let sprite = Sprite::new(shape, scale, COLORS);
                for color in [COLORS.fill_argb, COLORS.outline_argb] {
                    assert!(
                        sprite.first_pixel_of(color).is_some(),
                        "{shape:?} at {scale}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_symmetric_shape_stays_symmetric_between_two_full_scales() {
        for shape in [
            CursorShape::Text,
            CursorShape::ResizeHorizontal,
            CursorShape::ResizeVertical,
            CursorShape::Move,
            CursorShape::NotAllowed,
        ] {
            for scale in [1.25, 1.5, 1.75] {
                let sprite = Sprite::new(shape, scale, COLORS);
                let turned_by_180_degrees: Vec<u32> =
                    sprite.pixels().iter().rev().copied().collect();
                assert_eq!(
                    sprite.pixels(),
                    turned_by_180_degrees,
                    "{shape:?} at {scale}"
                );
            }
        }
    }

    #[test]
    fn a_soft_edge_has_premultiplied_colors() {
        let pixel = |fill_count: usize, outline_count: usize| {
            premultiplied_average(std::array::from_fn(|sample| {
                if sample < fill_count {
                    COLORS.fill_argb
                } else if sample < fill_count + outline_count {
                    COLORS.outline_argb
                } else {
                    TRANSPARENT
                }
            }))
        };
        assert_eq!(pixel(0, 0), TRANSPARENT);
        assert_eq!(pixel(4, 0), 0x3F04_080C);
        assert_eq!(pixel(8, 8), 0xFF87_8F97);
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
