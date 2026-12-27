use std::time::Duration;

use muffin_theme::{Base, Length, Role, TextStyle};
use test_look::{ANTIALIASED_TOLERANCE, Look, MAX_SIDE_BEARING, Screen, check_shot};
use test_support::screen::Rect;
use test_support::ui::{MouseButton, UiRun, UiSession};
use test_support::{check_eq, host_env};

// This width is the maximum width of a menu in `docs/design/components/menu.md`. The theme has no
// token for it.
const COMMAND_SEARCH_WIDTH: u32 = 360;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sidebar {
    BesideContent,
    Hidden,
}

impl Sidebar {
    fn width(self, look: &Look, window_width: u32) -> u32 {
        match self {
            Self::BesideContent => (window_width / 4).clamp(
                look.length(Length::SizeSidebarMin),
                look.length(Length::SizeSidebarMax),
            ),
            Self::Hidden => 0,
        }
    }
}

fn select_next_window_size(ui: &mut UiSession, printed_size: &str) -> Result<(), String> {
    ui.key("f6")?;
    ui.wait_for(&format!("app-frame: size {printed_size}"))
}

fn left_side_of_focus_ring(look: &Look, control: Rect) -> Rect {
    look.focus_ring_around(control)
        .screen_rows(control.y..control.y_end())
        .columns(0..look.length(Length::LineFocus))
}

fn shrink_window_and_check_ring_of_new_focus(
    ui: &mut UiSession,
    look: &Look,
) -> Result<(), String> {
    ui.click_widget("first-note")?;
    // This place is in the empty part of the content before and after the new size. Thus the
    // window gets no event of the pointer, and it must draw the ring without an event. We do this
    // check at the first use of F6, because only then the size changes one time: each later use
    // starts the new strip before it stops the old strip.
    let content = ui.widget("content")?;
    ui.move_to((content.x + 100, content.y_end() - 50))?;
    select_next_window_size(ui, "w=400 ")?;
    let name = "app-frame-ring-after-new-size";
    check_shot(ui, name, look, ["print"], |screen, [print]| {
        screen.check_fill(left_side_of_focus_ring(look, print), Role::AccentBorder)
    })
}

struct Areas {
    menu_row: Rect,
    toolbar: Rect,
    tab_strip: Rect,
    content: Rect,
    status_line: Rect,
}

impl Areas {
    fn read(ui: &mut UiSession) -> Result<Self, String> {
        let names = ["menu-row", "toolbar", "tab-strip", "content", "status-line"];
        let [menu_row, toolbar, tab_strip, content, status_line] = ui.widgets(names)?;
        Ok(Self {
            menu_row,
            toolbar,
            tab_strip,
            content,
            status_line,
        })
    }

    fn check_places(&self, look: &Look, sidebar: Sidebar) -> Result<(), String> {
        let row_height = look.length(Length::SizeRow);
        check_eq("height of the menu row", self.menu_row.height, row_height)?;
        let toolbar_end = row_height + look.length(Length::SizeRowLarge);
        let toolbar = self.menu_row.rows(row_height..toolbar_end);
        check_eq("toolbar", self.toolbar, toolbar)?;
        let tab_strip = self.menu_row.rows(toolbar_end..toolbar_end + row_height);
        check_eq("tab strip", self.tab_strip, tab_strip)?;
        let content = self
            .menu_row
            .screen_rows(tab_strip.y_end()..self.content.y_end())
            .columns(sidebar.width(look, self.menu_row.width)..self.menu_row.width);
        check_eq("content", self.content, content)?;
        let status_line_height = look.length(Length::SizeStatusLine);
        let status_line = Rect {
            y: self.content.y_end(),
            height: status_line_height,
            ..self.menu_row
        };
        check_eq("status line", self.status_line, status_line)
    }

    fn check_colors(&self, screen: &Screen) -> Result<(), String> {
        let look = screen.look;
        let line_width = look.length(Length::LineWidth);
        for area in [self.menu_row, self.toolbar, self.tab_strip] {
            screen.check_fill(area.last_rows(line_width), Role::Border)?;
        }
        screen.check_fill(self.status_line.rows(0..line_width), Role::Border)?;
        let below_line = self.status_line.rows(line_width..2 * line_width);
        screen.check_fill(below_line, Role::SurfaceRaised)?;
        screen.check_fill(self.tab_strip.rows(0..line_width), Role::SurfaceRaised)?;
        let above_controls = self.toolbar.rows(0..look.length(Length::Space4));
        screen.check_fill(above_controls, Role::Surface)?;

        let padding = look.length(Length::Space24);
        screen.check_fill(self.content.rows(0..padding), Role::Surface)?;
        // The ring of a control with the focus is in the last part of the padding.
        let before_ring = padding - look.focus_ring_outset();
        screen.check_fill(self.content.columns(0..before_ring), Role::Surface)
    }

    fn check_sidebar(
        &self,
        screen: &Screen,
        sidebar: Rect,
        first_note: Rect,
    ) -> Result<(), String> {
        let look = screen.look;
        let expected = self.content.screen_columns(self.menu_row.x..self.content.x);
        check_eq("sidebar", sidebar, expected)?;
        let line_width = look.length(Length::LineWidth);
        screen.check_fill(sidebar.last_columns(line_width), Role::Border)?;
        let inside = sidebar.without_last_columns(line_width);
        let padding = look.length(Length::Space4);
        screen.check_fill(inside.rows(0..padding), Role::SurfaceRaised)?;
        let first_row = inside.rows(padding..padding + look.length(Length::SizeRow));
        check_eq("first note", first_note, first_row)?;
        let bar = first_note.columns(0..look.length(Length::Space2));
        screen.check_fill(bar, Role::OnAccent)
    }
}

fn check_window(
    ui: &mut UiSession,
    name: &str,
    look: &Look,
    sidebar: Sidebar,
) -> Result<(), String> {
    let image = ui.shot(name)?;
    let screen = Screen::new(&image, look);
    let areas = Areas::read(ui)?;
    areas.check_places(look, sidebar)?;
    areas.check_colors(&screen)?;
    if sidebar == Sidebar::BesideContent {
        let [sidebar_area, first_note] = ui.widgets(["sidebar", "first-note"])?;
        areas.check_sidebar(&screen, sidebar_area, first_note)?;
    }

    let [search, command_search] = ui.widgets(["search", "command-search"])?;
    let search_end = areas.toolbar.x_end() - look.length(Length::Space8) as i32;
    check_eq("end of the search", search.x_end(), search_end)?;
    let search_top = areas.toolbar.y + look.length(Length::Space4) as i32;
    check_eq("top of the search", search.y, search_top)?;
    check_status_line(&screen, areas.status_line)?;
    check_command_search_title(&screen, areas.menu_row, command_search)
}

fn check_status_line(screen: &Screen, area: Rect) -> Result<(), String> {
    let look = screen.look;
    let padding = look.length(Length::Space12);
    let distances = padding..=padding + MAX_SIDE_BEARING;
    let find_text = |half| {
        let text = screen.find_ink(half, Role::TextMuted, ANTIALIASED_TOLERANCE)?;
        look.check_text_height(text, TextStyle::Caption)?;
        Ok::<_, String>(text)
    };
    let start = find_text(area.columns(0..area.width / 2))?;
    if !distances.contains(&start.x.abs_diff(area.x)) {
        return Err(format!("the start of the status line is at {start}"));
    }
    let end = find_text(area.last_columns(area.width / 2))?;
    if !distances.contains(&area.x_end().abs_diff(end.x_end())) {
        return Err(format!("the end of the status line is at {end}"));
    }
    Ok(())
}

fn check_command_search_title(screen: &Screen, menu_row: Rect, title: Rect) -> Result<(), String> {
    let look = screen.look;
    check_eq("command search", title, menu_row.last_columns(title.width))?;
    let padding = look.length(Length::Space12);
    let icon_end = padding + look.length(Length::SizeIcon);
    let label_begin = icon_end + look.length(Length::Space8);
    let before_padding = title.without_last_columns(padding);
    for part in [
        title.columns(padding..icon_end),
        before_padding.columns(label_begin..before_padding.width),
    ] {
        screen.find_ink(part, Role::TextMuted, ANTIALIASED_TOLERANCE)?;
    }
    let above_line = title.without_last_rows(look.length(Length::LineWidth));
    screen.check_fill(above_line.columns(0..padding), Role::SurfaceRaised)?;
    screen.check_fill(above_line.last_columns(padding), Role::SurfaceRaised)
}

fn open_note_from_sidebar_in_place_of_content(
    ui: &mut UiSession,
    look: &Look,
) -> Result<(), String> {
    let [toolbar, content, new] = ui.widgets(["toolbar", "content", "new"])?;
    let row_height = look.length(Length::SizeRow);
    check_eq(
        "size of `New`",
        (new.width, new.height),
        (row_height, row_height),
    )?;
    let sidebar_button = Rect {
        x: toolbar.x + look.length(Length::Space8) as i32,
        ..new
    };
    ui.move_to(sidebar_button.center())?;
    ui.click(MouseButton::Left)?;
    ui.wait_for("app-frame: widget sidebar ")?;
    check_eq("sidebar", ui.widget("sidebar")?, content)?;
    check_shot(ui, "app-frame-400-sidebar", look, [], |screen, []| {
        screen.check_fill(content.last_rows(row_height), Role::SurfaceRaised)
    })?;

    ui.click_widget("first-note")?;
    ui.click(MouseButton::Left)?;
    ui.wait_for("app-frame: widget content ")?;
    move_pointer_to_unexamined_place(ui)
}

fn move_pointer_to_unexamined_place(ui: &mut UiSession) -> Result<(), String> {
    let content = ui.widget("content")?;
    ui.move_to(content.center())
}

fn open_command_search(ui: &mut UiSession) -> Result<(), String> {
    ui.chord(&["ctrl", "slash"])?;
    ui.wait_for("app-frame: widget command-search-input ")
}

fn search_command_and_check_panel(
    ui: &mut UiSession,
    name: &str,
    look: &Look,
) -> Result<(), String> {
    open_command_search(ui)?;
    ui.type_text("pref")?;
    ui.wait_for("app-frame: widget settings ")?;
    let widgets = [
        "menu-row",
        "command-search-panel",
        "command-search-input",
        "settings",
    ];
    check_shot(ui, name, look, widgets, |screen, places| {
        let [menu_row, panel, input, result] = places;
        let line_width = look.length(Length::LineWidth);
        let row_height = look.length(Length::SizeRow);
        let padding = look.length(Length::Space8);
        let result_begin = padding + row_height + padding;
        let result_end = result_begin + row_height;
        let expected_panel = menu_row
            .last_columns(COMMAND_SEARCH_WIDTH)
            .rows(0..result_end + look.length(Length::Space4));
        check_eq("panel", panel, expected_panel)?;
        let expected_input = panel.shrink(padding).rows(0..row_height);
        check_eq("input", input, expected_input)?;
        let inside = panel.shrink(line_width);
        let expected_result = panel
            .rows(result_begin..result_end)
            .screen_columns(inside.x..inside.x_end());
        check_eq("result", result, expected_result)?;

        screen.check_outline(panel, Role::BorderStrong)?;
        let bar_width = look.length(Length::Space2);
        screen.check_fill(result.columns(0..bar_width), Role::OnAccent)?;
        let before_label = result.columns(bar_width..look.length(Length::Space12));
        screen.check_fill(before_label, Role::Accent)?;
        screen.check_fill(left_side_of_focus_ring(look, input), Role::AccentBorder)
    })
}

fn check_records(ui: &mut UiSession) -> Result<(), String> {
    let first_line_index = ui.act_and_wait(|ui| ui.key("f7"), &["app-frame: end of records"])?;
    let records = ui.values_after(first_line_index, "app-frame: ");
    for expected in [
        "toolbar control New",
        "toolbar control Search the notes",
        "primary button Print",
        "menus [\"Notes\", \"Note\", \"Selection\", \"Window\"]",
    ] {
        let count = records.iter().filter(|record| *record == expected).count();
        check_eq(expected, count, 1)?;
    }
    Ok(())
}

fn open_empty_note(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let row_height = look.length(Length::SizeRow);
    let second_note = ui.widget("first-note")?.rows(row_height..2 * row_height);
    ui.move_to(second_note.center())?;
    ui.click(MouseButton::Left)?;
    ui.key("f7")?;
    ui.wait_for("app-frame: message This note is empty.")
}

fn run_command_in_tiny_window(ui: &mut UiSession) -> Result<(), String> {
    select_next_window_size(ui, "w=100 h=60")?;
    ui.shot("app-frame-100x60")?;
    open_command_search(ui)?;
    ui.type_text("rename")?;
    ui.wait_for("app-frame: widget rename ")?;
    ui.key("ret")?;
    ui.wait_for("app-frame: command rename")?;
    ui.wait_for_closed_popups()
}

fn open_settings_with_keys_and_leave_them(ui: &mut UiSession) -> Result<(), String> {
    ui.key("ret")?;
    ui.wait_for("app-frame: widget page-header ")?;
    ui.wait_for_closed_popups()?;
    ui.shot("app-frame-settings")?;
    leave_settings_with_focused_button(ui)?;
    ui.wait_for("app-frame: widget toolbar ")?;
    ui.chord(&["ctrl", "comma"])?;
    ui.wait_for("app-frame: widget page-header ")?;
    ui.click_widget("back")?;
    ui.wait_for("app-frame: widget toolbar ")?;
    move_pointer_to_unexamined_place(ui)
}

fn leave_settings_with_focused_button(ui: &mut UiSession) -> Result<(), String> {
    ui.key("spc")
}

fn request_shortcut_sheet(ui: &mut UiSession) -> Result<(), String> {
    open_command_search(ui)?;
    ui.type_text("keyboard")?;
    ui.wait_for("app-frame: widget keyboard-shortcuts ")?;
    ui.key("ret")?;
    // The disk of this test has no program for the shortcut sheet.
    ui.wait_for("compositor: no layer surface has the role shortcut-sheet")?;
    ui.wait_for_closed_popups()
}

fn open_launcher(ui: &mut UiSession) -> Result<(), String> {
    ui.chord(&["meta_l", "spc"])?;
    ui.wait_for("compositor: layer launcher shown")
}

fn request_in_launcher(ui: &mut UiSession, command_ids: &str) -> Result<(), String> {
    ui.type_text(command_ids)?;
    ui.key("ret")
}

fn close_launcher(ui: &mut UiSession) -> Result<(), String> {
    ui.key("esc")?;
    ui.wait_for("compositor: layer launcher hidden")
}

fn change_status_from_launcher(ui: &mut UiSession) -> Result<(), String> {
    request_in_launcher(ui, "rename select-all")?;
    ui.wait_for("app-frame: command rename")?;
    ui.wait_for("app-frame: command select-all")?;
    // The program changes its status after `AppFrame::show` in the frame that runs the command.
    // The window gets no input event while the launcher has the keyboard, so the toolkit must ask
    // for the frame that shows the new status.
    ui.wait_for("app-frame: status 5 notes selected")
}

fn open_settings_from_launcher(ui: &mut UiSession) -> Result<(), String> {
    // The settings replace the sidebar, so the command `sidebar` is then disabled.
    request_in_launcher(ui, "settings sidebar keyboard-shortcuts")?;
    ui.wait_for("app-frame: widget page-header ")?;
    ui.wait_for("compositor: no layer surface has the role shortcut-sheet")?;
    close_launcher(ui)?;
    leave_settings_with_focused_button(ui)?;
    ui.wait_for("app-frame: widget sidebar ")
}

fn request_commands_during_dialog(ui: &mut UiSession) -> Result<(), String> {
    open_launcher(ui)?;
    request_in_launcher(ui, "delete new settings quit")?;
    ui.wait_for("app-frame: widget dialog ")?;
    close_launcher(ui)?;
    ui.key("esc")?;
    ui.wait_for("app-frame: dialog closed")
}

fn request_disabled_restore_and_zoom_out(ui: &mut UiSession) -> Result<(), String> {
    request_in_launcher(ui, "restore zoom-out")?;
    ui.wait_for("app-frame: command zoom-out")
}

fn run_commands_from_launcher(ui: &mut UiSession) -> Result<(), String> {
    let first_line_index = ui.transcript().len();
    open_launcher(ui)?;
    change_status_from_launcher(ui)?;
    request_disabled_restore_and_zoom_out(ui)?;
    open_settings_from_launcher(ui)?;
    request_commands_during_dialog(ui)?;
    open_launcher(ui)?;
    request_in_launcher(ui, "zoom-in")?;
    ui.wait_for("app-frame: command zoom-in")?;
    close_launcher(ui)?;

    for refused in ["command restore", "command new", "quit"] {
        ui.check_no_line(first_line_index, &format!("app-frame: {refused}"))?;
    }
    let settings = ui.values_after(first_line_index, "app-frame: widget page-header ");
    check_eq("count of the opened settings", settings.len(), 1)
}

fn print_error_of_forbidden_menu(ui: &mut UiSession) -> Result<(), String> {
    ui.key("f8")?;
    ui.wait_for("Notes: menu error: the menu title `Tools` names no object")
}

#[test]
fn an_application_window_has_the_design_at_each_size_and_runs_its_commands() {
    UiRun::new("app_frame", host_env!())
        .time_limit(Duration::from_secs(150))
        .run(|ui| {
            ui.wait_for("compositor: window \"Shopping list\" app=app-frame icon=note")?;
            ui.wait_for("commands=[\"settings\", \"keyboard-shortcuts\", \"about\", \"quit\"")?;
            let light = Look::built_in(Base::Light);
            let printed_sizes = ui.values_after(0, "app-frame: size ");
            let full_size = printed_sizes.first().ok_or("the window printed no size")?;
            check_records(ui)?;
            shrink_window_and_check_ring_of_new_focus(ui, &light)?;
            check_window(ui, "app-frame-400", &light, Sidebar::Hidden)?;
            open_note_from_sidebar_in_place_of_content(ui, &light)?;
            for (width, sidebar) in [
                (1000, Sidebar::BesideContent),
                (600, Sidebar::BesideContent),
                (240, Sidebar::Hidden),
            ] {
                select_next_window_size(ui, &format!("w={width} "))?;
                check_window(ui, &format!("app-frame-{width}"), &light, sidebar)?;
            }
            run_command_in_tiny_window(ui)?;

            select_next_window_size(ui, full_size)?;
            search_command_and_check_panel(ui, "app-frame-command-search", &light)?;
            open_settings_with_keys_and_leave_them(ui)?;
            ui.key("f5")?;
            ui.wait_for("app-frame: theme dark")?;
            let dark = Look::built_in(Base::Dark);
            check_window(ui, "app-frame-dark", &dark, Sidebar::BesideContent)?;
            search_command_and_check_panel(ui, "app-frame-dark-command-search", &dark)?;
            ui.key("esc")?;
            ui.wait_for_closed_popups()?;
            request_shortcut_sheet(ui)?;
            open_empty_note(ui, &dark)?;
            run_commands_from_launcher(ui)?;

            ui.check_no_failure()?;
            ui.check_no_line(0, "menu error")?;
            print_error_of_forbidden_menu(ui)?;
            ui.chord(&["ctrl", "q"])?;
            ui.wait_for("app-frame: quit")
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
