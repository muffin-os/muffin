use std::iter;
use std::num::NonZeroU32;

use muffin_settings::Corner;
use muffin_theme::{Focus, Length, Role};
use test_look::{ANTIALIASED_TOLERANCE, Look, Screen};
use test_support::check_eq;
use test_support::screen::Rect;
use test_support::ui::{DEFAULT_SCREEN, UiSession};
use test_support::vnc::Image;

#[derive(Debug, Clone, Copy)]
pub struct ShownWindows {
    pub app_ids_left_of_focused: &'static [&'static str],
    pub focused_app_id: &'static str,
    pub app_ids_right_of_focused: &'static [&'static str],
}

impl ShownWindows {
    fn count(&self) -> NonZeroU32 {
        let unfocused_count =
            self.app_ids_left_of_focused.len() + self.app_ids_right_of_focused.len();
        NonZeroU32::MIN.saturating_add(unfocused_count as u32)
    }

    fn focused_index(&self) -> u32 {
        self.app_ids_left_of_focused.len() as u32
    }

    fn app_ids_with_focus(&self) -> impl Iterator<Item = (&'static str, Focus)> {
        let unfocused = |&app_id: &&'static str| (app_id, Focus::Unfocused);
        let left = self.app_ids_left_of_focused.iter().map(unfocused);
        let right = self.app_ids_right_of_focused.iter().map(unfocused);
        left.chain(iter::once((self.focused_app_id, Focus::Focused)))
            .chain(right)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ShownWorkspace {
    pub number: u32,
    pub windows: Option<ShownWindows>,
}

impl ShownWorkspace {
    fn cell(&self) -> WorkspaceCell {
        WorkspaceCell {
            number: self.number,
            window_count: self.windows.map_or(0, |windows| windows.count().get()),
            is_shown: true,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct HiddenWorkspace {
    pub number: u32,
    pub window_count: NonZeroU32,
}

impl HiddenWorkspace {
    fn cell(&self) -> WorkspaceCell {
        WorkspaceCell {
            number: self.number,
            window_count: self.window_count.get(),
            is_shown: false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Workspaces {
    pub before_shown: &'static [HiddenWorkspace],
    pub shown: ShownWorkspace,
    pub after_shown: &'static [HiddenWorkspace],
}

impl Workspaces {
    fn cells(&self) -> impl Iterator<Item = WorkspaceCell> {
        let before = self.before_shown.iter().map(HiddenWorkspace::cell);
        let after = self.after_shown.iter().map(HiddenWorkspace::cell);
        before.chain(iter::once(self.shown.cell())).chain(after)
    }
}

struct WorkspaceCell {
    number: u32,
    window_count: u32,
    is_shown: bool,
}

struct CellStyle {
    fill: Role,
    ink: Role,
    bottom_line_width: Length,
    bottom_line_role: Role,
}

impl WorkspaceCell {
    fn style(&self) -> CellStyle {
        if self.is_shown {
            CellStyle {
                fill: Role::Accent,
                ink: Role::OnAccent,
                bottom_line_width: Length::Space2,
                bottom_line_role: Role::OnAccent,
            }
        } else {
            CellStyle {
                fill: Role::SurfaceRaised,
                ink: Role::Text,
                bottom_line_width: Length::LineWidth,
                bottom_line_role: Role::Border,
            }
        }
    }

    fn name(&self) -> String {
        format!("workspace-{}", self.number)
    }

    fn number_name(&self) -> String {
        format!("{}-number", self.name())
    }

    fn icon_name(&self, index: u32) -> String {
        format!("{}-icon-{index}", self.name())
    }
}

pub struct SessionScreen<'a, 'ui> {
    ui: &'a mut UiSession<'ui>,
    screen: Screen<'a>,
}

impl<'a, 'ui> SessionScreen<'a, 'ui> {
    pub fn new(ui: &'a mut UiSession<'ui>, image: &'a Image, look: &'a Look) -> Self {
        Self {
            ui,
            screen: Screen::new(image, look),
        }
    }

    fn length(&self, length: Length) -> u32 {
        self.screen.look.length(length)
    }

    fn check_ink(&self, what: &str, area: Rect, role: Role) -> Result<(), String> {
        // The soft edge of a letter in the color of `Role::Text` has pixels near the color of
        // `Role::TextMuted`. Thus a muted text must also have no pixel in the color of
        // `Role::Text`.
        if role == Role::TextMuted && self.screen.pixel_count(area, Role::Text) > 0 {
            return Err(format!("{what} at {area:?} is not muted"));
        }
        self.screen
            .find_ink(area, role, ANTIALIASED_TOLERANCE)
            .map(drop)
            .map_err(|e| format!("{what}: {e}"))
    }

    fn check_key_cap(&mut self, program: &str, name: &str) -> Result<Rect, String> {
        let cap = self.ui.widget_of(program, name)?;
        self.screen
            .check_key_cap(cap)
            .map_err(|e| format!("{name}: {e}"))?;
        Ok(cap)
    }

    fn check_icon(&self, what: &str, icon: Rect, role: Role) -> Result<(), String> {
        self.screen
            .look
            .check_icon_size(icon)
            .map_err(|e| format!("{what}: {e}"))?;
        self.check_ink(what, icon, role)
    }

    /// The pointer must be in the last pixel of the screen.
    pub fn check_workspace(&mut self, workspaces: &Workspaces) -> Result<(), String> {
        self.check_bar(workspaces)?;
        match &workspaces.shown.windows {
            Some(windows) => self.check_windows(windows)?,
            None => self.check_empty_workspace()?,
        }
        self.check_focused_window_in_bar(&workspaces.shown)
    }

    pub fn check_bar(&mut self, workspaces: &Workspaces) -> Result<(), String> {
        let look = self.screen.look;
        let bar = look.menu_bar(DEFAULT_SCREEN);
        check_eq("bar", self.ui.widget_of("bar", "bar")?, bar)?;
        let launcher = self.ui.widget_of("bar", "launcher")?;
        check_eq("launcher button", launcher, bar.columns(0..bar.height))?;
        self.check_ink("launcher button", launcher, Role::Text)?;

        let mut cells_end = launcher.x_end();
        for cell in workspaces.cells() {
            let free_bar = bar.screen_columns(cells_end..bar.x_end());
            cells_end = self.check_cell(&cell, free_bar)?.x_end();
        }
        let clock = self.ui.widget_of("bar", "clock")?;
        check_eq("right edge of the clock", clock.x_end(), bar.x_end())?;

        // If the bar has one more cell, the number of its workspace is here.
        let after_cells = Rect {
            x: cells_end,
            width: self.length(Length::Space32),
            ..bar
        };
        let line_width = self.length(Length::LineWidth);
        for (area, role) in [
            (
                after_cells.without_last_rows(line_width),
                Role::SurfaceRaised,
            ),
            (
                look.left_padding_above_bottom_line(clock),
                Role::SurfaceRaised,
            ),
            (after_cells.last_rows(line_width), Role::Border),
            (clock.last_rows(line_width), Role::Border),
        ] {
            self.screen
                .check_fill(area, role)
                .map_err(|e| format!("bar: {e}"))?;
        }
        Ok(())
    }

    fn check_cell(&mut self, cell: &WorkspaceCell, free_bar: Rect) -> Result<Rect, String> {
        let name = cell.name();
        let found = self.ui.widget_of("bar", &name)?;
        let number = self.ui.widget_of("bar", &cell.number_name())?;
        let padding = self.length(Length::Space8) as i32;
        check_eq(&name, found, free_bar.columns(0..found.width))?;
        check_eq("left edge of the number", number.x, found.x + padding)?;
        let style = cell.style();
        let left_padding = self.screen.look.left_padding_above_bottom_line(found);
        self.screen
            .check_fill(left_padding, style.fill)
            .and_then(|()| {
                let bottom_line = found.last_rows(self.length(style.bottom_line_width));
                self.screen.check_fill(bottom_line, style.bottom_line_role)
            })
            .map_err(|e| format!("{name}: {e}"))?;
        self.check_ink(&name, number, style.ink)?;

        let mut last_part = number;
        for index in 0..cell.window_count {
            let icon_name = cell.icon_name(index);
            let icon = self.ui.widget_of("bar", &icon_name)?;
            self.check_icon(&icon_name, icon, style.ink)?;
            if index > 0 {
                let gap = self.length(Length::Space4) as i32;
                check_eq(&icon_name, icon.x, last_part.x_end() + gap)?;
            }
            last_part = icon;
        }
        // The cell has no space for one more icon. The width of the number has a fraction of
        // a pixel, so a cell without an icon can be one pixel wider.
        let expected_x_end = last_part.x_end() + padding;
        if found.x_end().abs_diff(expected_x_end) > 1 {
            return Err(format!(
                "{name} at {found:?} does not end at {expected_x_end}"
            ));
        }
        Ok(found)
    }

    fn check_windows(&mut self, windows: &ShownWindows) -> Result<(), String> {
        let look = self.screen.look;
        let tiles = look.equally_wide_tiles(self.work_area(), windows.count());
        for ((app_id, focus), &tile) in windows.app_ids_with_focus().zip(&tiles) {
            self.check_frame(app_id, tile, focus)
                .map_err(|e| format!("{app_id}: {e}"))?;
        }
        self.check_desktop(tiles)
    }

    fn work_area(&self) -> Rect {
        self.screen.look.work_area_below_bar(DEFAULT_SCREEN)
    }

    fn check_frame(&mut self, app_id: &str, tile: Rect, focus: Focus) -> Result<(), String> {
        let ui = &mut *self.ui;
        let mut frame_widget =
            |suffix: &str| ui.widget_of("compositor", &format!("{app_id}-frame{suffix}"));
        let look = self.screen.look;
        let row_height = look.length(Length::SizeRow);
        let title_bar = look.title_bar(tile);
        let content = look.window_content(tile);
        let close_button = title_bar.last_columns(row_height);
        for (suffix, expected) in [
            ("", tile),
            ("-title-bar", title_bar),
            ("-content", content),
            ("-close-button", close_button),
        ] {
            check_eq(&format!("frame{suffix}"), frame_widget(suffix)?, expected)?;
        }
        let icon = frame_widget("-icon")?;
        let title = frame_widget("-title")?;

        let window_look = look.clone().with_focus(focus);
        let line_role = window_look.window_border();
        let fill = window_look.title_bar_fill();
        let ink = window_look.title_bar_ink();
        self.screen
            .check_border(tile, look.length(Length::LineWindow), line_role)
            .map_err(|e| format!("border: {e}"))?;
        let line_width = look.length(Length::LineWidth);
        // The width of the title has a fraction of a pixel, and a letter can color the column
        // next to its place. Thus the empty part starts two columns after the title.
        let after_title = title_bar
            .screen_columns(title.x_end() + 2..close_button.x)
            .without_last_rows(line_width);
        self.screen
            .check_fill(title_bar.last_rows(line_width), line_role)
            .and_then(|()| self.screen.check_fill(after_title, fill))
            .map_err(|e| format!("title bar: {e}"))?;
        self.check_icon("icon", icon, ink)?;
        self.check_ink("title", title, ink)?;
        self.check_ink("close button", close_button, ink)?;

        // The menu row has the full width of the content only after the program has the new size
        // of its window.
        let menu_row = self.ui.widget_of(app_id, "menu-row")?;
        check_eq("menu row", menu_row, content.rows(0..row_height))?;
        let above_titles = menu_row.rows(0..self.length(Length::Space4));
        self.screen
            .check_fill(above_titles, Role::SurfaceRaised)
            .map_err(|e| format!("menu row: {e}"))
    }

    fn check_focused_window_in_bar(&mut self, workspace: &ShownWorkspace) -> Result<(), String> {
        let Some(windows) = &workspace.windows else {
            return Ok(());
        };
        let title = self.ui.widget_of("bar", "window-title")?;
        let application = self.ui.widget_of("bar", "window-application")?;
        for text in [title, application] {
            self.check_ink("title in the menu bar", text, Role::Text)?;
        }
        // The widths of the texts have a fraction of a pixel.
        let center = (title.x + application.x_end()) / 2;
        if center.abs_diff(DEFAULT_SCREEN.center().0) > 1 {
            return Err(format!("the center of the title is at {center}"));
        }

        // The cell of the workspace and the title bar have the same fill, so the two pictures of
        // the icon are equal.
        let app_id = windows.focused_app_id;
        let name_in_cell = workspace.cell().icon_name(windows.focused_index());
        let in_cell = self.ui.widget_of("bar", &name_in_cell)?;
        let name_in_title_bar = format!("{app_id}-frame-icon");
        let in_title_bar = self.ui.widget_of("compositor", &name_in_title_bar)?;
        let probe = self.screen.probe;
        for (title_bar_point, cell_point) in
            in_title_bar.points_by_row().zip(in_cell.points_by_row())
        {
            let expected = probe
                .color_at(title_bar_point)
                .ok_or("the title bar is outside the screen")?;
            probe
                .pixel(cell_point, expected)
                .map_err(|e| format!("the icon of {app_id} in the menu bar: {e}"))?;
        }
        Ok(())
    }

    fn check_desktop(&self, mut covered: Vec<Rect>) -> Result<(), String> {
        let pointer = DEFAULT_SCREEN.last_rows(1).last_columns(1);
        covered.push(pointer);
        self.screen.check_desktop(self.work_area(), &covered)
    }

    fn check_empty_workspace(&mut self) -> Result<(), String> {
        let mut covered = Vec::new();
        for (name, role) in [
            ("hint-title", Role::Text),
            ("hint-launcher", Role::TextMuted),
            ("hint-shortcut-sheet", Role::TextMuted),
        ] {
            let text = self.ui.widget_of("desktop", name)?;
            self.check_ink(name, text, role)?;
            // A letter can cover a part of the pixel next to its place.
            covered.push(text.expand(1));
        }
        for key_cap in [
            "hint-launcher-key-0",
            "hint-launcher-key-1",
            "hint-shortcut-sheet-key-0",
            "hint-shortcut-sheet-key-1",
        ] {
            covered.push(self.check_key_cap("desktop", key_cap)?);
        }
        self.check_desktop(covered)
    }

    pub fn check_launcher(&mut self, first_result_widget_name: &str) -> Result<(), String> {
        let launcher = self.ui.widget_of("launcher", "launcher")?;
        let look = self.screen.look;
        let expected = look.launcher_place(DEFAULT_SCREEN, launcher.height);
        check_eq("launcher", launcher, expected)?;

        let border_width = self.length(Length::LineWindow);
        let gap = self.length(Length::Space4);
        let row_height = self.length(Length::SizeRow);
        let inside = launcher.shrink(border_width);
        let input = inside.rows(0..self.length(Length::SizeRowInput));
        let hints = inside.last_rows(row_height);
        let results =
            inside.rows(input.height + gap..inside.height.saturating_sub(row_height + gap));
        // The number of the results depends on the names of the files on the disk.
        let result_height = self.length(Length::SizeRowLarge);
        if results.height == 0 || !results.height.is_multiple_of(result_height) {
            return Err(format!("{launcher:?} has no full rows"));
        }
        let first_row = results.rows(0..result_height);
        for (name, expected) in [
            (first_result_widget_name, first_row),
            ("current", first_row),
            ("hints", hints),
        ] {
            check_eq(name, self.ui.widget_of("launcher", name)?, expected)?;
        }

        let bar_width = self.length(Length::Space2);
        let beside_bar = bar_width..bar_width + self.length(Length::Space8);
        let input_line = input.last_rows(self.length(Length::LineWidth));
        for (what, area, role) in [
            (
                "bar of the current result",
                first_row.columns(0..bar_width),
                Role::OnAccent,
            ),
            (
                "current result",
                first_row.columns(beside_bar),
                Role::Accent,
            ),
            ("line below the input", input_line, Role::Border),
        ] {
            self.screen
                .check_fill(area, role)
                .map_err(|e| format!("{what}: {e}"))?;
        }
        self.screen
            .check_border(launcher, border_width, Role::AccentBorder)
            .map_err(|e| format!("border: {e}"))?;
        let result_name_text = self.ui.widget_of("launcher", "result-0-name")?;
        self.check_ink("name of the result", result_name_text, Role::OnAccent)?;
        for key_cap in ["key-Enter", "key-Tab", "key-Esc"] {
            self.check_key_cap("launcher", key_cap)?;
        }
        Ok(())
    }

    /// The notification must have the id 1, and no other notification can be on the screen.
    pub fn check_only_notification(&mut self) -> Result<(), String> {
        let place = self.ui.widget_of("notifications", "notification-1")?;
        let look = self.screen.look;
        let expected = look.notification_place(DEFAULT_SCREEN, Corner::default(), 0);
        check_eq("notification", place, expected)?;
        let line_width = self.length(Length::LineWidth);
        let above_text = place
            .shrink(line_width)
            .rows(0..self.length(Length::Space4));
        self.screen
            .check_outline(place, Role::BorderStrong)
            .and_then(|()| self.screen.check_fill(above_text, Role::SurfaceRaised))
            .map_err(|e| format!("notification: {e}"))?;
        for (name, role) in [
            ("title-1", Role::Text),
            ("text-1", Role::Text),
            ("source-1", Role::TextMuted),
        ] {
            let text = self.ui.widget_of("notifications", name)?;
            self.check_ink(name, text, role)?;
        }

        let icon = self.ui.widget_of("notifications", "icon-1")?;
        self.check_icon("icon of the notification", icon, Role::SuccessText)?;

        let action = self.ui.widget_of("notifications", "action-1")?;
        check_eq("action", action.height, self.length(Length::SizeRow))?;
        let inside = place.shrink(self.length(Length::Space12));
        check_eq("action", action.last_pixel(), inside.last_pixel())?;

        let number = self.ui.widget_of("bar", "notifications-text")?;
        self.check_ink("number beside the bell", number, Role::Text)
    }

    pub fn check_shortcut_sheet(&mut self, accent: Role) -> Result<(), String> {
        let sheet = self.ui.widget_of("shortcut-sheet", "sheet")?;
        check_eq("sheet", sheet, self.work_area())?;
        let border_width = self.length(Length::LineWindow);
        let padding_columns = 0..self.length(Length::Space24);
        // A menu of the menu bar can cover a part of the top border.
        for (area, role) in [
            (sheet.columns(0..border_width), accent),
            (sheet.last_rows(border_width), accent),
            (
                sheet.shrink(border_width).columns(padding_columns),
                Role::Surface,
            ),
        ] {
            self.screen
                .check_fill(area, role)
                .map_err(|e| format!("sheet: {e}"))?;
        }

        let search = self.ui.widget_of("shortcut-sheet", "search")?;
        let ring = self.screen.look.focus_ring_around(search);
        // The menu can also cover the left part of the ring.
        self.screen
            .check_fill(ring.last_columns(self.length(Length::LineFocus)), accent)
            .map_err(|e| format!("focus ring of the search field: {e}"))?;

        let first_cap = self.check_key_cap("shortcut-sheet", "key-focus-window-0")?;
        let first_key_indent = self.length(Length::Space32) as i32;
        check_eq(
            "left edge of the first key",
            first_cap.x,
            sheet.x + first_key_indent,
        )?;
        for name in ["group-windows", "label-focus-window"] {
            let text = self.ui.widget_of("shortcut-sheet", name)?;
            self.check_ink(name, text, Role::Text)?;
        }
        Ok(())
    }
}
