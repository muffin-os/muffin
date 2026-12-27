use egui::{CornerRadius, Painter, Pos2, Rect, Ui, pos2, vec2};
use muffin_theme::{Focus, Length, Role, TextStyle};
use muffin_ui::icons::{self, Icon};
use muffin_ui::states::{Element, State};
use muffin_ui::style::{self, Appearance};
use muffin_ui::text;

use crate::sizes::{BORDER_WIDTH, TITLE_BAR_HEIGHT};

// The compositor copies a frame without a blend. A round corner would show the color of the empty
// content area in the place of the desktop, so a frame ignores the radius of the theme.
const SQUARE: CornerRadius = CornerRadius::ZERO;

#[derive(Debug, Clone, Copy)]
pub struct Caption<'a> {
    pub icon: Icon,
    pub title: &'a str,
    pub has_unsaved_changes: bool,
    pub is_unresponsive: bool,
}

impl Caption<'_> {
    fn title_with_mark(&self) -> String {
        let mark = if self.has_unsaved_changes { "• " } else { "" };
        format!("{mark}{}", self.title)
    }

    fn unresponsive_note(&self) -> Option<&'static str> {
        self.is_unresponsive.then_some(" (no answer)")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    /// The window or one of its menus has the keyboard.
    pub has_focus: bool,
    pub close_button: State,
}

/// The places of the parts of a title bar, relative to the top-left corner of the tile. An
/// [`egui::Rect`] is in points, and a [`gfx::api::Rect`] is in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parts<R = gfx::api::Rect> {
    pub title_bar: R,
    pub icon: R,
    pub visible_title: R,
    pub close_button: R,
}

impl Parts<Rect> {
    #[must_use]
    pub fn in_pixels(self, pixels_per_point: f32) -> Parts {
        let in_pixels = |rect: Rect| {
            let rect = rect * pixels_per_point;
            gfx::api::Rect {
                x: rect.left().round() as u32,
                y: rect.top().round() as u32,
                width: rect.width().round() as u32,
                height: rect.height().round() as u32,
            }
        };
        Parts {
            title_bar: in_pixels(self.title_bar),
            icon: in_pixels(self.icon),
            visible_title: in_pixels(self.visible_title),
            close_button: in_pixels(self.close_button),
        }
    }
}

struct FrameStyle {
    line_role: Role,
    title_bar_role: Role,
    text_role: Role,
    title_style: TextStyle,
}

impl FrameStyle {
    const fn new(focus: Focus) -> Self {
        match focus {
            Focus::Focused => Self {
                line_role: Role::AccentBorder,
                title_bar_role: Role::Accent,
                text_role: Role::OnAccent,
                title_style: TextStyle::BodyStrong,
            },
            Focus::Unfocused => Self {
                line_role: Role::Border,
                title_bar_role: Role::SurfaceRaised,
                text_role: Role::Text,
                title_style: TextStyle::Body,
            },
        }
    }
}

struct Layout {
    tile: Rect,
    inside_border: Rect,
    title_bar: Rect,
    title_bar_line: Rect,
    icon: Rect,
    title: Rect,
    close_button: Rect,
    close_icon: Rect,
}

impl Layout {
    fn new(appearance: &Appearance, tile: Rect) -> Self {
        let length = |length| appearance.length(length);
        let title_bar_height = length(TITLE_BAR_HEIGHT);
        let inside_border = tile.shrink(length(BORDER_WIDTH));
        let title_bar = Rect::from_min_size(
            inside_border.min,
            vec2(inside_border.width(), title_bar_height),
        );
        let title_bar_line = Rect::from_min_max(
            pos2(
                title_bar.left(),
                title_bar.bottom() - length(Length::LineWidth),
            ),
            title_bar.max,
        );
        let close_button = Rect::from_min_max(
            pos2(title_bar.right() - title_bar_height, title_bar.top()),
            title_bar.max,
        );
        let title = Rect::from_min_max(
            pos2(title_bar.left() + length(Length::Space32), title_bar.top()),
            close_button.left_bottom(),
        );

        let icon_side = length(Length::SizeIcon);
        let space_above_icon = appearance
            .scale()
            .round((title_bar_height - icon_side) / 2.0);
        let icon_at = |left| {
            Rect::from_min_size(
                pos2(left, title_bar.top() + space_above_icon),
                vec2(icon_side, icon_side),
            )
        };
        Self {
            tile,
            inside_border,
            title_bar,
            title_bar_line,
            icon: icon_at(title_bar.left() + length(Length::Space8)),
            title,
            close_button,
            close_icon: icon_at(close_button.left() + space_above_icon),
        }
    }

    fn border_edges(&self) -> [Rect; 4] {
        let Self {
            tile,
            inside_border: inside,
            ..
        } = self;
        [
            Rect::from_min_max(tile.min, pos2(tile.right(), inside.top())),
            Rect::from_min_max(pos2(tile.left(), inside.bottom()), tile.max),
            Rect::from_min_max(tile.min, pos2(inside.left(), tile.bottom())),
            Rect::from_min_max(pos2(inside.right(), tile.top()), tile.max),
        ]
    }
}

pub fn show_empty_content(ui: &Ui) {
    let ctx = ui.ctx();
    ui.painter()
        .rect_filled(ctx.content_rect(), SQUARE, style::color(ctx, Role::Surface));
}

/// Draws a frame with an empty content area into the full `ui`. A small `ui` has the border and
/// the part of the title bar that fits.
pub fn show(ui: &Ui, caption: Caption<'_>, close_button: State) -> Parts<Rect> {
    let ctx = ui.ctx();
    let appearance = style::appearance(ctx);
    let color = |role| style::color(ctx, role);
    let frame_style = FrameStyle::new(style::window_focus(ctx));
    // egui rounds the size of the area to 1/32 point, which can be between two pixels.
    let tile = appearance.scale().round_rect(ctx.content_rect());
    let layout = Layout::new(&appearance, tile);

    show_empty_content(ui);
    let painter = ui.painter().with_clip_rect(layout.inside_border);
    painter.rect_filled(layout.title_bar, SQUARE, color(frame_style.title_bar_role));
    icons::paint(
        &painter,
        layout.icon,
        caption.icon,
        color(frame_style.text_role),
    );
    let visible_title = show_title(ui, caption, &frame_style, layout.title);
    paint_close_button(&painter, &layout, close_button, frame_style.text_role);

    let line_color = color(frame_style.line_role);
    painter.rect_filled(layout.title_bar_line, SQUARE, line_color);
    for edge in layout.border_edges() {
        ui.painter().rect_filled(edge, SQUARE, line_color);
    }
    Parts {
        title_bar: layout.title_bar,
        icon: layout.icon,
        visible_title,
        close_button: layout.close_button,
    }
}

fn paint_close_button(painter: &Painter, layout: &Layout, state: State, title_bar_text: Role) {
    let ctx = painter.ctx();
    let element = Element::NoFill;
    let icon_role = match element.fill(ctx, state) {
        Some(fill) => {
            let corner_radius = style::appearance(ctx).corner_radius();
            painter.rect_filled(layout.close_button, corner_radius, fill);
            element.text_role(state)
        }
        None => title_bar_text,
    };
    icons::paint(
        painter,
        layout.close_icon,
        Icon::Close,
        style::color(ctx, icon_role),
    );
}

fn show_title(ui: &Ui, caption: Caption<'_>, frame_style: &FrameStyle, place: Rect) -> Rect {
    let ctx = ui.ctx();
    let FrameStyle {
        title_style,
        text_role,
        ..
    } = *frame_style;
    let cut_end =
        |text: String, width: f32| text::cut_end(ctx, text, title_style, text_role, width.max(0.0));
    // The words after the name get their space first. Without them, the user does not know why
    // the window does not react.
    let after_name = caption
        .unresponsive_note()
        .map(|note| cut_end(note.to_owned(), place.width()));
    let width_after_name = after_name.as_ref().map_or(0.0, |text| text.size().x);
    let name = cut_end(caption.title_with_mark(), place.width() - width_after_name);

    let color = style::color(ctx, text_role);
    let space_above = style::appearance(ctx)
        .scale()
        .round((place.height() - name.size().y) / 2.0);
    let painter = ui.painter().with_clip_rect(place.intersect(ui.clip_rect()));
    let start = Pos2::new(place.left(), place.top() + space_above);
    let mut drawn = Rect::from_min_size(start, name.size());
    painter.galley(start, name, color);
    if let Some(text) = after_name {
        let start = drawn.right_top();
        drawn.max.x += width_after_name;
        painter.galley(start, text, color);
    }
    drawn
}

#[cfg(test)]
mod tests {
    use egui::epaint::RectShape;
    use egui::{Color32, Context, RawInput, Shape, Vec2};
    use muffin_settings::{Scale, Settings};
    use muffin_theme::{Base, Theme};

    use super::*;

    const TILE_IN_POINTS: Vec2 = Vec2::new(300.0, 120.0);

    const CAPTION: Caption<'_> = Caption {
        icon: Icon::Note,
        title: "Shopping list",
        has_unsaved_changes: false,
        is_unresponsive: false,
    };

    const fn look(has_focus: bool, close_button: State) -> Look {
        Look {
            has_focus,
            close_button,
        }
    }

    fn appearance(base: Base, scale: Scale) -> Appearance {
        Appearance {
            settings: Settings {
                scale,
                ..Settings::default()
            },
            theme: Theme::built_in(base),
        }
    }

    struct DrawnText {
        rect: Rect,
        text: String,
        size: f32,
        line_height: Option<f32>,
        family: String,
        color: Color32,
    }

    struct IconLine {
        place: Rect,
        color: Color32,
    }

    struct Drawn {
        parts: Parts<Rect>,
        rects: Vec<RectShape>,
        texts: Vec<DrawnText>,
        icon_lines: Vec<IconLine>,
    }

    impl Drawn {
        fn new(
            appearance: &Appearance,
            tile_in_points: Vec2,
            caption: Caption<'_>,
            look: Look,
        ) -> Self {
            let ctx = Context::default();
            style::apply(&ctx, appearance.clone());
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    tile_in_points * appearance.scale().factor(),
                )),
                focused: look.has_focus,
                ..RawInput::default()
            };
            let mut parts = None;
            let mut output = ctx.run_ui(input, |ui| {
                parts = Some(show(ui, caption, look.close_button));
            });
            let shapes = std::mem::take(&mut output.shapes);
            output.drop_without_applying_deltas();
            let mut drawn = Self {
                parts: parts.unwrap(),
                rects: Vec::new(),
                texts: Vec::new(),
                icon_lines: Vec::new(),
            };
            for shape in shapes {
                drawn.add(shape.shape);
            }
            drawn
        }

        fn add(&mut self, shape: Shape) {
            let place = shape.visual_bounding_rect();
            match shape {
                Shape::Vec(shapes) => shapes.into_iter().for_each(|shape| self.add(shape)),
                Shape::Rect(rect) => self.rects.push(rect),
                Shape::Text(text) => {
                    let job = &text.galley.job;
                    let format = &job.sections[0].format;
                    self.texts.push(DrawnText {
                        rect: Rect::from_min_size(text.pos, text.galley.size()),
                        text: text.galley.rows.iter().map(|row| row.text()).collect(),
                        size: format.font_id.size,
                        line_height: format.line_height,
                        family: format.font_id.family.to_string(),
                        color: format.color,
                    });
                }
                Shape::Path(path) => {
                    let color = match path.stroke.color {
                        egui::epaint::ColorMode::Solid(color) if color != Color32::TRANSPARENT => {
                            color
                        }
                        _ => path.fill,
                    };
                    self.icon_lines.push(IconLine { place, color });
                }
                Shape::Mesh(mesh) => self.icon_lines.push(IconLine {
                    place,
                    color: mesh.vertices[0].color,
                }),
                _ => {}
            }
        }

        fn top_fill_at(&self, x: f32, y: f32) -> Color32 {
            self.rects
                .iter()
                .rfind(|shape| shape.rect.contains(pos2(x, y)))
                .unwrap()
                .fill
        }

        fn icon_colors_in(&self, rect: Rect) -> Vec<Color32> {
            let mut colors: Vec<_> = self
                .icon_lines
                .iter()
                .filter(|line| rect.contains_rect(line.place))
                .map(|line| line.color)
                .collect();
            colors.dedup();
            colors
        }

        fn title(&self) -> String {
            self.texts.iter().map(|text| text.text.as_str()).collect()
        }
    }

    // The roles come from the table `Colors` of `docs/design/components/window.md`, and the
    // positions from its table `Sizes`.
    #[test]
    fn the_frame_has_the_colors_and_the_places_of_the_design() {
        for base in [Base::Light, Base::Dark] {
            for (has_focus, line, title_bar, text, is_semibold) in [
                (true, Role::AccentBorder, Role::Accent, Role::OnAccent, true),
                (false, Role::Border, Role::SurfaceRaised, Role::Text, false),
            ] {
                let appearance = appearance(base, Scale::Percent100);
                let color = |role| appearance.color(role, Focus::Focused);
                let drawn = Drawn::new(
                    &appearance,
                    TILE_IN_POINTS,
                    CAPTION,
                    look(has_focus, State::Default),
                );

                for (x, y) in [
                    (0.5, 60.0),
                    (1.5, 60.0),
                    (298.5, 60.0),
                    (150.0, 1.5),
                    (150.0, 118.5),
                    (150.0, 29.5),
                ] {
                    assert_eq!(drawn.top_fill_at(x, y), color(line), "({x}, {y})");
                }
                for (x, y) in [(2.5, 2.5), (150.0, 28.5), (297.5, 28.5)] {
                    assert_eq!(drawn.top_fill_at(x, y), color(title_bar), "({x}, {y})");
                }
                for (x, y) in [(2.5, 30.5), (297.5, 117.5)] {
                    assert_eq!(drawn.top_fill_at(x, y), color(Role::Surface), "({x}, {y})");
                }

                let Parts {
                    icon, close_button, ..
                } = drawn.parts;
                assert_eq!(icon, Rect::from_min_size(pos2(10.0, 8.0), vec2(16.0, 16.0)));
                assert_eq!(
                    close_button,
                    Rect::from_min_size(pos2(270.0, 2.0), vec2(28.0, 28.0))
                );
                assert_eq!(drawn.icon_colors_in(icon), [color(text)]);
                assert_eq!(
                    drawn.icon_colors_in(close_button.shrink(6.0)),
                    [color(text)]
                );

                let [title] = &drawn.texts[..] else {
                    panic!("one text");
                };
                assert_eq!(title.text, "Shopping list");
                let (row_height, text_height) = (28.0, 20.0);
                assert_eq!(
                    title.rect.min,
                    pos2(34.0, 2.0 + (row_height - text_height) / 2.0)
                );
                assert_eq!((title.size, title.line_height), (14.0, Some(text_height)));
                assert_eq!(title.family.contains("semibold"), is_semibold);
                assert_eq!(title.color, color(text));
            }
        }
    }

    #[test]
    fn the_close_button_has_the_fills_of_an_icon_only_button() {
        for base in [Base::Light, Base::Dark] {
            for has_focus in [true, false] {
                let appearance = appearance(base, Scale::Percent100);
                let color = |role| appearance.color(role, Focus::Focused);
                for (state, fill) in [
                    (State::Hover, Role::Fill),
                    (State::Pressed, Role::FillHover),
                ] {
                    let drawn =
                        Drawn::new(&appearance, TILE_IN_POINTS, CAPTION, look(has_focus, state));
                    let close_button = drawn.parts.close_button;
                    assert_eq!(drawn.top_fill_at(270.5, 2.5), color(fill));
                    assert_eq!(drawn.top_fill_at(297.5, 28.5), color(fill));
                    assert_ne!(drawn.top_fill_at(269.5, 2.5), color(fill));
                    assert_eq!(
                        drawn.icon_colors_in(close_button.shrink(6.0)),
                        [color(Role::Text)]
                    );
                }
            }
        }
    }

    #[test]
    fn the_places_are_full_pixels_at_each_scale() {
        for scale in [
            Scale::Percent125,
            Scale::Percent150,
            Scale::Percent175,
            Scale::Percent200,
        ] {
            let appearance = appearance(Base::Light, scale);
            let factor = scale.factor();
            let tile_in_pixels = vec2(400.0, 200.0);
            let drawn = Drawn::new(
                &appearance,
                tile_in_pixels / factor,
                CAPTION,
                look(true, State::Hover),
            );
            let pixels = |points: f32| points * factor;
            let scaled = |design_length: f32| (design_length * factor).round();
            let near = |value: f32, expected: f32| {
                assert!((value - expected).abs() < 0.01, "{value} at {scale:?}");
            };

            let border = scaled(2.0);
            let row = scaled(28.0);
            let Parts {
                title_bar,
                icon,
                visible_title,
                close_button,
            } = drawn.parts;
            near(pixels(title_bar.left()), border);
            near(pixels(title_bar.top()), border);
            near(pixels(title_bar.height()), row);
            near(pixels(title_bar.right()), tile_in_pixels.x - border);
            near(pixels(icon.left()), border + scaled(8.0));
            near(pixels(icon.width()), scaled(16.0));
            near(pixels(icon.top()).fract(), 0.0);
            near(pixels(visible_title.left()), border + scaled(32.0));
            near(pixels(visible_title.top()).fract(), 0.0);
            near(pixels(close_button.width()), row);
            near(pixels(close_button.height()), row);
            near(pixels(close_button.right()), tile_in_pixels.x - border);

            let line = appearance.color(Role::AccentBorder, Focus::Focused);
            let line_width = scaled(1.0);
            let middle = 200.0 / factor;
            let line_top = (border + row - line_width + 0.5) / factor;
            assert_eq!(drawn.top_fill_at(middle, line_top), line);
            let above_line = (border + row - line_width - 0.5) / factor;
            assert_ne!(drawn.top_fill_at(middle, above_line), line);
            let bottom_border = (tile_in_pixels.y - border + 0.5) / factor;
            assert_eq!(drawn.top_fill_at(middle, bottom_border), line);
            let above_border = (tile_in_pixels.y - border - 0.5) / factor;
            assert_ne!(drawn.top_fill_at(middle, above_border), line);

            assert_eq!(drawn.texts[0].size, 14.0);
            near(pixels(drawn.texts[0].line_height.unwrap()), scaled(20.0));
        }
    }

    #[test]
    fn the_title_shows_the_mark_for_unsaved_changes_and_the_missing_answer() {
        let appearance = appearance(Base::Light, Scale::Percent100);
        for (has_unsaved_changes, is_unresponsive, expected) in [
            (false, false, "Shopping list"),
            (true, false, "• Shopping list"),
            (false, true, "Shopping list (no answer)"),
            (true, true, "• Shopping list (no answer)"),
        ] {
            let caption = Caption {
                has_unsaved_changes,
                is_unresponsive,
                ..CAPTION
            };
            let drawn = Drawn::new(
                &appearance,
                TILE_IN_POINTS,
                caption,
                look(true, State::Default),
            );
            assert_eq!(drawn.title(), expected);
        }
    }

    #[test]
    fn a_long_title_ends_before_the_close_button() {
        let appearance = appearance(Base::Light, Scale::Percent100);
        for (is_unresponsive, end) in [(false, "…"), (true, "… (no answer)")] {
            let caption = Caption {
                title: "Shopping list for the birthday of Sam in the garden",
                is_unresponsive,
                ..CAPTION
            };
            let drawn = Drawn::new(
                &appearance,
                TILE_IN_POINTS,
                caption,
                look(true, State::Default),
            );
            let title = drawn.title();
            assert!(title.starts_with("Shopping list"), "{title}");
            assert!(title.ends_with(end), "{title}");
            for text in &drawn.texts {
                assert!(text.rect.right() <= drawn.parts.close_button.left() + 0.1);
            }
        }
    }

    #[test]
    fn a_small_tile_has_a_full_border() {
        let appearance = appearance(Base::Light, Scale::Percent100);
        let line = appearance.color(Role::AccentBorder, Focus::Focused);
        for tile_in_points in [vec2(20.0, 12.0), vec2(3.0, 3.0), vec2(1.0, 1.0)] {
            let drawn = Drawn::new(
                &appearance,
                tile_in_points,
                CAPTION,
                look(true, State::Default),
            );
            for (x, y) in [
                (0.5, 0.5),
                (tile_in_points.x - 0.5, 0.5),
                (0.5, tile_in_points.y - 0.5),
                (tile_in_points.x - 0.5, tile_in_points.y - 0.5),
                (tile_in_points.x / 2.0, tile_in_points.y - 0.5),
            ] {
                assert_eq!(
                    drawn.top_fill_at(x, y),
                    line,
                    "({x}, {y}) of {tile_in_points:?}"
                );
            }
        }
    }

    #[test]
    fn the_parts_in_pixels_are_the_nearest_full_pixels() {
        let place = Rect::from_min_size(pos2(1.6, 8.0), vec2(22.4, 16.0));
        let parts = Parts {
            title_bar: place,
            icon: place,
            visible_title: place,
            close_button: place,
        };
        let pixels = gfx::api::Rect {
            x: 2,
            y: 10,
            width: 28,
            height: 20,
        };
        assert_eq!(
            parts.in_pixels(1.25),
            Parts {
                title_bar: pixels,
                icon: pixels,
                visible_title: pixels,
                close_button: pixels,
            }
        );
    }
}
