use compositor_seat::FramePart;
use gfx::api::Rect;
use muffin_theme::Length;
use muffin_ui::style::Appearance;

pub(crate) const BORDER_WIDTH: Length = Length::LineWindow;
pub(crate) const TITLE_BAR_HEIGHT: Length = Length::SizeRow;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameSizes {
    border_width: u32,
    title_bar_height: u32,
}

impl FrameSizes {
    #[must_use]
    pub fn new(appearance: &Appearance) -> Self {
        Self {
            border_width: appearance.display_pixels(BORDER_WIDTH),
            title_bar_height: appearance.display_pixels(TITLE_BAR_HEIGHT),
        }
    }

    /// Returns the place of the content in `tile`. A side is 0 when the frame uses all pixels
    /// of the tile.
    #[must_use]
    pub fn content(self, tile: Rect) -> Rect {
        let inside = self.without_border(tile);
        let title_bar_height = self.title_bar_height.min(inside.height);
        Rect {
            y: inside.y + title_bar_height,
            height: inside.height - title_bar_height,
            ..inside
        }
    }

    /// The button is a square. In a small `tile`, the result is its visible part.
    #[must_use]
    pub fn close_button(self, tile: Rect) -> Rect {
        let inside = self.without_border(tile);
        let width = self.title_bar_height.min(inside.width);
        Rect {
            x: inside.x + inside.width - width,
            y: inside.y,
            width,
            height: self.title_bar_height.min(inside.height),
        }
    }

    /// Returns `None` for a position outside `tile`.
    #[must_use]
    pub fn part_at(self, tile: Rect, (x, y): (u32, u32)) -> Option<FramePart> {
        let pixel = Rect {
            x,
            y,
            width: 1,
            height: 1,
        };
        if !tile.intersects(pixel) {
            None
        } else if self.close_button(tile).intersects(pixel) {
            Some(FramePart::CloseButton)
        } else if self.content(tile).intersects(pixel) {
            Some(FramePart::EmptyContent)
        } else if self.without_border(tile).intersects(pixel) {
            Some(FramePart::TitleBar)
        } else {
            Some(FramePart::Border)
        }
    }

    fn without_border(self, tile: Rect) -> Rect {
        let left = self.border_width.min(tile.width);
        let top = self.border_width.min(tile.height);
        Rect {
            x: tile.x + left,
            y: tile.y + top,
            width: (tile.width - left).saturating_sub(self.border_width),
            height: (tile.height - top).saturating_sub(self.border_width),
        }
    }
}

#[cfg(test)]
mod tests {
    use muffin_settings::{Scale, Settings};
    use muffin_theme::{Base, Theme};

    use super::*;

    const fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    const TILE: Rect = rect(4, 32, 300, 200);

    fn sizes(scale: Scale) -> FrameSizes {
        FrameSizes::new(&Appearance {
            settings: Settings {
                scale,
                ..Settings::default()
            },
            theme: Theme::built_in(Base::Light),
        })
    }

    // The numbers come from the table `Sizes` of `docs/design/components/window.md`: a border
    // of 2 px, a title bar of 28 px, and a close button of 28 px x 28 px.
    #[test]
    fn the_frame_has_the_sizes_of_the_design_at_each_scale() {
        let sizes_100 = sizes(Scale::Percent100);
        assert_eq!(sizes_100.content(TILE), rect(6, 62, 296, 168));
        assert_eq!(sizes_100.close_button(TILE), rect(274, 34, 28, 28));

        let sizes_125 = sizes(Scale::Percent125);
        assert_eq!(sizes_125.content(TILE), rect(7, 70, 294, 159));
        assert_eq!(sizes_125.close_button(TILE), rect(266, 35, 35, 35));

        let sizes_200 = sizes(Scale::Percent200);
        assert_eq!(sizes_200.content(TILE), rect(8, 92, 292, 136));
        assert_eq!(sizes_200.close_button(TILE), rect(244, 36, 56, 56));
    }

    #[test]
    fn each_position_in_the_tile_belongs_to_one_part() {
        let sizes = sizes(Scale::Percent100);
        for (position, part) in [
            ((4, 32), FramePart::Border),
            ((5, 100), FramePart::Border),
            ((302, 100), FramePart::Border),
            ((100, 230), FramePart::Border),
            ((6, 34), FramePart::TitleBar),
            ((273, 61), FramePart::TitleBar),
            ((274, 34), FramePart::CloseButton),
            ((301, 61), FramePart::CloseButton),
            ((302, 61), FramePart::Border),
            ((6, 62), FramePart::EmptyContent),
            ((301, 229), FramePart::EmptyContent),
        ] {
            assert_eq!(sizes.part_at(TILE, position), Some(part), "{position:?}");
        }
        for outside in [(3, 100), (304, 100), (100, 31), (100, 232)] {
            assert_eq!(sizes.part_at(TILE, outside), None, "{outside:?}");
        }
    }

    #[test]
    fn a_tile_smaller_than_its_frame_has_no_content() {
        let sizes = sizes(Scale::Percent100);
        for (tile, close_button) in [
            (rect(10, 10, 100, 20), rect(80, 12, 28, 16)),
            (rect(10, 10, 100, 3), rect(80, 12, 28, 0)),
            (rect(10, 10, 100, 0), rect(80, 10, 28, 0)),
            (rect(10, 10, 14, 32), rect(12, 12, 10, 28)),
        ] {
            assert_eq!(sizes.close_button(tile), close_button);
            assert_eq!(sizes.content(tile).height, 0, "{tile:?}");
        }
        assert_eq!(sizes.content(rect(10, 10, 3, 200)).width, 0);
        assert_eq!(
            sizes.part_at(rect(10, 10, 3, 200), (12, 100)),
            Some(FramePart::Border)
        );
    }
}
