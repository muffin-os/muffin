use std::num::NonZeroU32;

use muffin_settings::Corner;
use muffin_theme::{Base, DesktopPattern, Focus, Length, Role, Scale, TextStyle, Theme};
use test_support::check_eq;
use test_support::screen::{Dashes, Rect, Rgb};

// The pages in `docs/design/components` give these lengths, and the theme has no token for them.
const DOT_SIDE: u16 = 2;
const DOT_SPACING: u16 = 16;
const SCROLL_THUMB_THICKNESS_AT_REST: u16 = 4;

#[must_use]
pub const fn rgb(color: muffin_theme::Rgb) -> Rgb {
    [color.red, color.green, color.blue]
}

/// All lengths are in pixels of the screen.
#[derive(Debug, Clone)]
pub struct Look {
    theme: Theme,
    scale: Scale,
    focus: Focus,
}

impl Look {
    /// The scale is 100 %, and the window has the focus.
    #[must_use]
    pub fn new(theme: Theme) -> Self {
        Self {
            theme,
            scale: Scale::Percent100,
            focus: Focus::Focused,
        }
    }

    #[must_use]
    pub fn built_in(base: Base) -> Self {
        Self::new(Theme::built_in(base))
    }

    #[must_use]
    pub fn with_scale(self, scale: Scale) -> Self {
        Self { scale, ..self }
    }

    #[must_use]
    pub fn with_focus(self, focus: Focus) -> Self {
        Self { focus, ..self }
    }

    #[must_use]
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    #[must_use]
    pub fn focus(&self) -> Focus {
        self.focus
    }

    #[must_use]
    pub fn color(&self, role: Role) -> Rgb {
        rgb(self.theme.color(role, self.focus))
    }

    #[must_use]
    pub fn length(&self, length: Length) -> u32 {
        let design_pixels = self.theme.length(length);
        match length {
            Length::LineWidth | Length::LineWindow | Length::LineFocus => {
                self.scale.line_to_display_pixels(design_pixels) as u32
            }
            _ => self.pixels(design_pixels),
        }
    }

    /// Scales a length of the design that has no token in the theme.
    #[must_use]
    pub fn pixels(&self, design_pixels: u16) -> u32 {
        self.scale.to_display_pixels(design_pixels) as u32
    }

    #[must_use]
    pub fn line_height(&self, style: TextStyle) -> u32 {
        self.pixels(self.theme.text_metrics(style).line_height)
    }

    #[must_use]
    pub fn text_size(&self, style: TextStyle) -> f32 {
        f32::from(self.theme.text_metrics(style).size) * self.scale.factor()
    }

    #[must_use]
    pub fn dashes(&self, gap_role: Role) -> Dashes {
        let dash = self.theme.dash();
        Dashes {
            dash_length: self.pixels(dash.dash),
            gap_length: self.pixels(dash.space),
            dash_color: self.color(Role::BorderStrong),
            gap_color: self.color(gap_role),
        }
    }

    #[must_use]
    pub fn menu_bar(&self, screen: Rect) -> Rect {
        screen.rows(0..self.length(Length::SizeRow))
    }

    #[must_use]
    pub fn left_padding_above_bottom_line(&self, bar_item: Rect) -> Rect {
        bar_item
            .columns(0..self.length(Length::Space4))
            .without_last_rows(self.length(Length::Space2))
    }

    #[must_use]
    pub fn work_area_below_bar(&self, screen: Rect) -> Rect {
        screen.screen_rows(self.menu_bar(screen).y_end()..screen.y_end())
    }

    #[must_use]
    pub fn only_tile(&self, work_area: Rect) -> Rect {
        work_area.shrink(self.length(Length::GapWindow))
    }

    #[must_use]
    pub fn equally_wide_tiles(&self, work_area: Rect, count: NonZeroU32) -> Vec<Rect> {
        let gap = self.length(Length::GapWindow);
        let inside = self.only_tile(work_area);
        let width = inside.width.saturating_sub((count.get() - 1) * gap) / count;
        (0..count.get())
            .map(|index| index * (width + gap))
            .map(|left| inside.columns(left..left + width))
            .collect()
    }

    #[must_use]
    pub fn title_bar(&self, tile: Rect) -> Rect {
        self.inside_border(tile)
            .rows(0..self.length(Length::SizeRow))
    }

    #[must_use]
    pub fn window_content(&self, tile: Rect) -> Rect {
        let inside = self.inside_border(tile);
        inside.screen_rows(self.title_bar(tile).y_end()..inside.y_end())
    }

    #[must_use]
    pub fn window_border(&self) -> Role {
        // Without the focus, `Theme::color` gives `BorderStrong` for `AccentBorder`, but a window
        // then has a border in the fainter `Border`.
        match self.focus {
            Focus::Focused => Role::AccentBorder,
            Focus::Unfocused => Role::Border,
        }
    }

    #[must_use]
    pub fn title_bar_fill(&self) -> Role {
        match self.focus {
            Focus::Focused => Role::Accent,
            Focus::Unfocused => Role::SurfaceRaised,
        }
    }

    #[must_use]
    pub fn title_bar_ink(&self) -> Role {
        match self.focus {
            Focus::Focused => Role::OnAccent,
            Focus::Unfocused => Role::Text,
        }
    }

    fn inside_border(&self, tile: Rect) -> Rect {
        tile.shrink(self.length(Length::LineWindow))
    }

    /// Returns the outer edge of the ring. A gap is between the ring and `control`.
    #[must_use]
    pub fn focus_ring_around(&self, control: Rect) -> Rect {
        control.expand(self.focus_ring_outset())
    }

    #[must_use]
    pub fn focus_ring_outset(&self) -> u32 {
        self.length(Length::LineFocusGap) + self.length(Length::LineFocus)
    }

    #[must_use]
    pub fn centered_line_box(&self, row: Rect, style: TextStyle) -> Rect {
        row.centered_rows(self.line_height(style))
    }

    pub fn check_text_height(&self, text: Rect, style: TextStyle) -> Result<(), String> {
        let max_height = self.text_size(style);
        if text.height as f32 > max_height {
            return Err(format!("the text at {text} is higher than {max_height} px"));
        }
        Ok(())
    }

    #[must_use]
    pub fn launcher_place(&self, screen: Rect, height: u32) -> Rect {
        // `docs/design/components/launcher.md` puts the top edge at 20 % of the height of the
        // screen.
        let top = screen.height / 5;
        screen
            .centered_columns(self.length(Length::SizeLauncherWidth))
            .rows(top..top + height)
    }

    #[must_use]
    pub fn notification_place(&self, area: Rect, corner: Corner, index_from_corner: u32) -> Rect {
        let width = self.length(Length::SizeNotificationWidth);
        let height = self.length(Length::SizeNotificationHeight);
        let inside = area.shrink(self.length(Length::Space12));
        let distance = index_from_corner * (height + self.length(Length::Space8));
        let columns = match corner {
            Corner::TopLeft | Corner::BottomLeft => inside.columns(0..width),
            Corner::TopRight | Corner::BottomRight => inside.last_columns(width),
        };
        match corner {
            Corner::TopLeft | Corner::TopRight => columns.rows(distance..distance + height),
            Corner::BottomLeft | Corner::BottomRight => {
                columns.last_rows(distance + height).rows(0..height)
            }
        }
    }

    #[must_use]
    pub fn icon_in_row(&self, row: Rect, left_padding: u32) -> Rect {
        let side = self.length(Length::SizeIcon);
        row.columns(left_padding..left_padding + side)
            .centered_rows(side)
    }

    pub fn check_icon_size(&self, icon: Rect) -> Result<(), String> {
        let side = self.length(Length::SizeIcon);
        check_eq("size of the icon", icon.size(), (side, side))
    }

    /// The position is a row or a column of the screen. The desktop starts at the top left pixel of
    /// the screen.
    #[must_use]
    pub fn has_dots_at(&self, row_or_column: i32) -> bool {
        let position_in_square = row_or_column
            .rem_euclid(self.pixels(DOT_SPACING) as i32)
            .unsigned_abs();
        let dot_begin = self.pixels((DOT_SPACING - DOT_SIDE) / 2);
        let dot_end = dot_begin + self.pixels(DOT_SIDE);
        match self.theme.desktop_pattern() {
            DesktopPattern::Dots => (dot_begin..dot_end).contains(&position_in_square),
            DesktopPattern::None => false,
        }
    }

    #[must_use]
    pub fn desktop_role_at(&self, (x, y): (i32, i32)) -> Role {
        if self.has_dots_at(x) && self.has_dots_at(y) {
            Role::DesktopPattern
        } else {
            Role::Desktop
        }
    }

    #[must_use]
    pub fn scroll_thumb_thickness_at_rest(&self) -> u32 {
        self.pixels(SCROLL_THUMB_THICKNESS_AT_REST)
    }

    /// The thumb is wide while the pointer is on the scrollbar and while the user drags the thumb.
    #[must_use]
    pub fn wide_scroll_thumb_thickness(&self) -> u32 {
        self.length(Length::SizeScrollbar) - 2 * self.length(Length::Space2)
    }

    /// The scrollbar is at the right edge of `view`.
    pub fn check_vertical_scroll_thumb(
        &self,
        view: Rect,
        thumb: Rect,
        thickness: u32,
    ) -> Result<(), String> {
        check_eq("width of the thumb", thumb.width, thickness)?;
        check_eq(
            "right edge of the thumb",
            thumb.x_end(),
            view.x_end()
                .saturating_sub_unsigned(self.length(Length::Space2)),
        )
    }

    /// At this position, the picture of the pointer is completely inside `area` and does not touch
    /// its edges.
    #[must_use]
    pub fn pointer_inside_bottom_right_corner(&self, area: Rect) -> (i32, i32) {
        let distance = 2 * self.length(Length::SizeCursor);
        (
            area.x_end().saturating_sub_unsigned(distance),
            area.y_end().saturating_sub_unsigned(distance),
        )
    }

    /// At this position, the picture of the pointer covers only the right end of `control`, which
    /// is one row high or higher.
    #[must_use]
    pub fn pointer_at_right_end(&self, control: Rect) -> (i32, i32) {
        let margin = self.length(Length::Space4);
        let distance = margin + self.length(Length::SizeCursor);
        (
            control.x_end().saturating_sub_unsigned(distance),
            control.y.saturating_add_unsigned(margin),
        )
    }

    pub fn check_tooltip_below(&self, control: Rect, tooltip: Rect) -> Result<(), String> {
        let top = control
            .y_end()
            .saturating_add_unsigned(self.length(Length::Space4));
        check_eq(
            "corner of the tooltip",
            tooltip.top_left(),
            (control.x, top),
        )
    }
}
