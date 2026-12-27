use egui_muffin::{Anchor, Bounds, Placement, ScreenRect};
use muffin_settings::Corner;
use muffin_theme::Length;
use muffin_ui::style::Appearance;

use crate::list;

fn menu_bar_height(appearance: &Appearance) -> u32 {
    appearance.display_pixels(Length::SizeRow)
}

fn distance_between_positions(appearance: &Appearance) -> u32 {
    appearance.display_pixels(Length::SizeNotificationHeight)
        + appearance.display_pixels(Length::Space8)
}

#[must_use]
pub fn of_notification(appearance: &Appearance, position: usize) -> Placement {
    let edge_margin = appearance.display_pixels(Length::Space12);
    let horizontal = (
        edge_margin,
        appearance.display_pixels(Length::SizeNotificationWidth),
    );
    let vertical = (
        edge_margin + position as u32 * distance_between_positions(appearance),
        appearance.display_pixels(Length::SizeNotificationHeight),
    );
    let start = |(margin, length)| Anchor::Start { margin, length };
    let end = |(margin, length)| Anchor::End { margin, length };
    let (horizontal, vertical) = match appearance.settings.notification_corner {
        Corner::TopLeft => (start(horizontal), start(vertical)),
        Corner::TopRight => (end(horizontal), start(vertical)),
        Corner::BottomLeft => (start(horizontal), end(vertical)),
        Corner::BottomRight => (end(horizontal), end(vertical)),
    };
    Placement {
        bounds: Bounds::WorkArea,
        horizontal,
        vertical,
    }
}

/// The result is 1 for a screen that has no space for a full notification.
#[must_use]
pub fn position_count(appearance: &Appearance, screen_height_pixels: u32) -> usize {
    let edge_margins = 2 * appearance.display_pixels(Length::Space12);
    let free_height =
        screen_height_pixels.saturating_sub(menu_bar_height(appearance) + edge_margins);
    // The last notification has no gap after it.
    let gap = appearance.display_pixels(Length::Space8);
    let count = (free_height + gap).checked_div(distance_between_positions(appearance));
    count.unwrap_or(1).max(1) as usize
}

/// `anchor` is the part of the screen that the user pressed. The list is below it, or in the top
/// right corner when the user opened the list without a press.
#[must_use]
pub fn of_list(
    appearance: &Appearance,
    notification_count: usize,
    anchor: Option<ScreenRect>,
    screen_height_pixels: u32,
) -> Placement {
    let width = appearance.display_pixels(Length::SizeNotificationWidth);
    let height_points = list::height_points(appearance, notification_count);
    let full_height = (height_points * appearance.scale().factor()).round() as u32;
    let bottom_margin = appearance.display_pixels(Length::Space12);
    let height_below = |top: u32| {
        let height_to_edge = screen_height_pixels.saturating_sub(top);
        let max_height = height_to_edge.saturating_sub(bottom_margin).max(1);
        full_height.min(max_height)
    };
    let Some(anchor) = anchor else {
        return Placement {
            bounds: Bounds::WorkArea,
            horizontal: Anchor::End {
                margin: 0,
                length: width,
            },
            vertical: Anchor::Start {
                margin: 0,
                length: height_below(menu_bar_height(appearance)),
            },
        };
    };
    let anchor_bottom = anchor.y.saturating_add(anchor.height);
    Placement {
        bounds: Bounds::Screen {
            exclusive_zone: None,
        },
        // The compositor moves the list to the left when it does not fit on the screen.
        horizontal: Anchor::Start {
            margin: anchor.x,
            length: width,
        },
        vertical: Anchor::Start {
            margin: anchor_bottom,
            length: height_below(anchor_bottom),
        },
    }
}

#[cfg(test)]
mod tests {
    use muffin_settings::{Scale, Settings};
    use muffin_theme::{Base, Theme};

    use super::*;

    const SCREEN_HEIGHT_PIXELS: u32 = 800;

    fn appearance(scale: Scale, notification_corner: Corner) -> Appearance {
        Appearance {
            settings: Settings {
                scale,
                notification_corner,
                ..Settings::default()
            },
            theme: Theme::built_in(Base::Light),
        }
    }

    #[test]
    fn given_corner_when_placed_then_12_from_the_edges_and_8_between_two() {
        let start = |margin, length| Anchor::Start { margin, length };
        let end = |margin, length| Anchor::End { margin, length };
        for (corner, horizontal, vertical) in [
            (Corner::BottomLeft, start(12, 356), end(12 + 2 * 88, 80)),
            (Corner::BottomRight, end(12, 356), end(12 + 2 * 88, 80)),
            (Corner::TopLeft, start(12, 356), start(12 + 2 * 88, 80)),
            (Corner::TopRight, end(12, 356), start(12 + 2 * 88, 80)),
        ] {
            let place = of_notification(&appearance(Scale::Percent100, corner), 2);

            let expected = Placement {
                bounds: Bounds::WorkArea,
                horizontal,
                vertical,
            };
            assert_eq!(place, expected, "{corner:?}");
        }
    }

    #[test]
    fn given_scale_when_placed_then_each_size_is_a_full_number_of_display_pixels() {
        let place = of_notification(&appearance(Scale::Percent125, Corner::BottomLeft), 1);

        let expected = (
            Anchor::Start {
                margin: 15,
                length: 445,
            },
            Anchor::End {
                margin: 15 + 100 + 10,
                length: 100,
            },
        );
        assert_eq!((place.horizontal, place.vertical), expected);
    }

    #[test]
    fn given_scale_when_positions_counted_then_all_of_them_are_on_the_screen() {
        for (scale, expected) in [(Scale::Percent100, 8), (Scale::Percent200, 4)] {
            let appearance = appearance(scale, Corner::BottomLeft);
            let count = position_count(&appearance, SCREEN_HEIGHT_PIXELS);
            assert_eq!(count, expected, "{scale:?}");
        }
    }

    #[test]
    fn given_screen_lower_than_a_notification_when_positions_counted_then_one() {
        let appearance = appearance(Scale::Percent200, Corner::BottomLeft);
        assert_eq!(position_count(&appearance, 50), 1);
    }

    #[test]
    fn given_theme_with_notifications_of_no_height_when_positions_counted_then_one() {
        let tokens = "{ size.notification-height: 0, space.8: 0 }";
        let yaml = format!("name: x\nbase: light\ntokens: {tokens}\n");
        let appearance = Appearance {
            settings: Settings::default(),
            theme: Theme::from_yaml(&yaml).unwrap(),
        };

        assert_eq!(position_count(&appearance, SCREEN_HEIGHT_PIXELS), 1);
    }

    #[test]
    fn given_anchor_when_list_placed_then_directly_below_it_and_above_the_bottom_margin() {
        let appearance = appearance(Scale::Percent150, Corner::BottomLeft);
        let bell = ScreenRect {
            x: 1100,
            y: 0,
            width: 60,
            height: 42,
        };
        let (header, row, outline, bottom_margin) = (66, 120, 2, 18);
        let height_of_one_row = outline + header + row + outline;
        let max_height = SCREEN_HEIGHT_PIXELS - bell.height - bottom_margin;
        for (notification_count, height) in [(1, height_of_one_row), (20, max_height)] {
            let place = of_list(
                &appearance,
                notification_count,
                Some(bell),
                SCREEN_HEIGHT_PIXELS,
            );

            let expected = Placement {
                bounds: Bounds::Screen {
                    exclusive_zone: None,
                },
                horizontal: Anchor::Start {
                    margin: 1100,
                    length: 534,
                },
                vertical: Anchor::Start {
                    margin: 42,
                    length: height,
                },
            };
            assert_eq!(place, expected);
        }
    }

    #[test]
    fn given_anchor_outside_the_screen_when_list_placed_then_height_of_one_pixel() {
        let appearance = appearance(Scale::Percent100, Corner::BottomLeft);
        let anchor = ScreenRect {
            x: 0,
            y: u32::MAX,
            width: 60,
            height: 42,
        };

        let place = of_list(&appearance, 1, Some(anchor), SCREEN_HEIGHT_PIXELS);

        let expected = Anchor::Start {
            margin: u32::MAX,
            length: 1,
        };
        assert_eq!(place.vertical, expected);
    }
}
