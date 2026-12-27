use std::ops::Range;

use muffin_theme::{Base, Focus, Length, Role, TextStyle};
use muffin_ui::controls::list::{EnabledState, RowLook};
use pictures::RowPicture;
use test_look::{ANTIALIASED_TOLERANCE, Look, MAX_SIDE_BEARING, Screen, check_shot};
use test_support::screen::Rect;
use test_support::ui::{MouseButton, UiRun, UiSession};
use test_support::{check_eq, host_env};

/// The edge of a letter can cover only a part of a pixel, so its color is
/// between two colors.
const SOFT_EDGE_TOLERANCE: u8 = 24;

/// The pointer covers no part of the demo here.
const PARKED_POINTER: (i32, i32) = (
    DEFAULT_SCREEN_SIZE.0 as i32 - 1,
    DEFAULT_SCREEN_SIZE.1 as i32 - 1,
);

/// The pointer is in a box with this side. The active point is the top left
/// corner of the box.
const POINTER_SIDE: i32 = 20;

/// The width of the column `Size` in the demo.
const SIZE_COLUMN_WIDTH: u32 = 80;
const NAME_TITLE_SEARCH_WIDTH: u32 = 60;
const FILE_NAME_SEARCH_WIDTH: u32 = 200;
const MIN_DISABLED_NAME_WIDTH: u32 = 40;

const FILE_COUNT: usize = 12;
const LARGEST_FILE: &str = "file-0";

// The pixels that the folder of `docs/design/mocks/list.svg` covers in the square of its icon.
const FOLDER_DRAWING_COLUMNS: Range<u32> = 1..15;
const FOLDER_DRAWING_ROWS: Range<u32> = 3..13;

struct RowRoles {
    fill: Role,
    text: Role,
    bar: Option<Role>,
    ring: Option<Role>,
}

impl RowRoles {
    fn edge(&self) -> Role {
        self.ring.unwrap_or(self.fill)
    }

    fn bar_column(&self) -> Role {
        self.bar.unwrap_or(self.edge())
    }
}

// We copy the roles from `docs/design/components/list.md`. If we took them from the toolkit, a
// wrong role there would also be in the test, and the test would pass.
fn row_roles(focus: Focus, row: RowLook) -> RowRoles {
    let (state, is_selected, has_focus) = match row {
        RowLook::Enabled {
            state,
            is_selected,
            has_focus,
        } => (state, is_selected, has_focus),
        RowLook::Disabled { is_selected: false } => {
            return RowRoles {
                fill: Role::Surface,
                text: Role::TextDisabled,
                bar: None,
                ring: None,
            };
        }
        RowLook::Disabled { is_selected: true } => {
            return RowRoles {
                fill: Role::Fill,
                text: Role::TextDisabled,
                bar: Some(Role::BorderStrong),
                ring: None,
            };
        }
    };
    if !is_selected {
        let fill = match state {
            EnabledState::Default => Role::Surface,
            EnabledState::Hover => Role::Fill,
            EnabledState::Pressed => Role::FillHover,
        };
        let ring = match focus {
            Focus::Focused => Role::AccentBorder,
            Focus::Unfocused => Role::BorderStrong,
        };
        return RowRoles {
            fill,
            text: Role::Text,
            bar: None,
            ring: has_focus.then_some(ring),
        };
    }
    let (text, bar) = match focus {
        Focus::Focused => (Role::OnAccent, Role::OnAccent),
        Focus::Unfocused => (Role::Text, Role::BorderStrong),
    };
    let fill = match (focus, state) {
        (Focus::Focused, EnabledState::Default) => Role::Accent,
        (Focus::Focused, EnabledState::Hover) => Role::AccentHover,
        (Focus::Focused, EnabledState::Pressed) => Role::AccentPressed,
        (Focus::Unfocused, EnabledState::Default) => Role::Fill,
        (Focus::Unfocused, EnabledState::Hover) => Role::FillHover,
        (Focus::Unfocused, EnabledState::Pressed) => Role::FillPressed,
    };
    RowRoles {
        fill,
        text,
        bar: Some(bar),
        ring: has_focus.then_some(text),
    }
}

fn find_text(screen: &Screen, area: Rect, role: Role) -> Result<Rect, String> {
    // The soft edge of a letter in `Role::Text` can have the color of a lighter role. Thus a text
    // in a lighter role must also have no pixel in `Role::Text`.
    if matches!(role, Role::TextMuted | Role::TextDisabled)
        && screen
            .find_ink(area, Role::Text, ANTIALIASED_TOLERANCE)
            .is_ok()
    {
        return Err(format!("{area} has text in Role::Text, not in {role:?}"));
    }
    screen.find_ink(area, role, ANTIALIASED_TOLERANCE)
}

fn icon_columns(look: &Look) -> Range<u32> {
    let begin = look.length(Length::Space12);
    begin..begin + look.length(Length::SizeIcon)
}

fn name_columns(look: &Look) -> Range<u32> {
    let begin = icon_columns(look).end + look.length(Length::Space8);
    begin..begin + MIN_DISABLED_NAME_WIDTH
}

fn check_folder_row(screen: &Screen, row: Rect, row_look: RowLook) -> Result<(), String> {
    let look = screen.look;
    check_eq("row height", row.height, look.length(Length::SizeRow))?;
    let roles = row_roles(look.focus(), row_look);
    check_row_background(screen, row, &roles)?;
    check_folder_icon(screen, row, roles.text)?;
    check_folder_name(screen, row, &roles)
}

fn rows_inside_ring(look: &Look, area: Rect) -> Rect {
    let inside = area.shrink(look.length(Length::LineFocus));
    area.screen_rows(inside.y..inside.y_end())
}

fn check_row_background(screen: &Screen, row: Rect, roles: &RowRoles) -> Result<(), String> {
    let look = screen.look;
    let ring_width = look.length(Length::LineFocus);
    let bar_width = look.length(Length::Space2);
    screen.check_fill(row.columns(0..bar_width), roles.bar_column())?;
    let sides = row.columns(bar_width..row.width).sides(ring_width);
    for side in [sides.top, sides.right, sides.bottom] {
        screen.check_fill(side, roles.edge())?;
    }
    let inside = rows_inside_ring(look, row);
    let icon = icon_columns(look);
    screen.check_fill(inside.columns(bar_width..icon.start), roles.fill)?;
    let gap = icon.end..name_columns(look).start;
    screen.check_fill(inside.columns(gap), roles.fill)
}

fn check_folder_icon(screen: &Screen, row: Rect, role: Role) -> Result<(), String> {
    let look = screen.look;
    let square = look.icon_in_row(row, icon_columns(look).start);
    find_text(screen, square, role)?;
    // The outer lines of the drawing have no soft edge. In the dark theme, a disabled icon has
    // almost the same color as its fill, so a larger tolerance would also find the fill.
    let drawing = screen.probe.bounding_box(square, look.color(role));
    let expected = square
        .columns(FOLDER_DRAWING_COLUMNS)
        .rows(FOLDER_DRAWING_ROWS);
    check_eq("drawing of the icon", drawing, Some(expected))
}

fn check_folder_name(screen: &Screen, row: Rect, roles: &RowRoles) -> Result<(), String> {
    let look = screen.look;
    let name = row.columns(name_columns(look));
    find_text(screen, rows_inside_ring(look, name), roles.text)?;
    let below_text = look
        .centered_line_box(name, TextStyle::Body)
        .last_rows(look.length(Length::LineWidth));
    if roles.text == Role::TextDisabled {
        screen.check_dashed_line(below_text, roles.fill)
    } else {
        screen.check_fill(below_text, roles.fill)
    }
}

fn size_cell(look: &Look, row: Rect) -> Rect {
    row.without_last_columns(look.length(Length::Space12))
        .last_columns(SIZE_COLUMN_WIDTH)
}

fn column_titles(look: &Look, view: Rect) -> Rect {
    let header_height = look.length(Length::SizeRow);
    let header_top = view.y - (header_height + look.length(Length::LineWidth)) as i32;
    view.screen_rows(header_top..header_top + header_height as i32)
}

fn check_table(screen: &Screen, view: Rect, files: &[Rect]) -> Result<(), String> {
    let look = screen.look;
    let padding = look.length(Length::Space12);
    let column_gap = look.length(Length::Space16) as i32;

    let titles = column_titles(look, view);
    let line_below_titles = view.screen_rows(titles.y_end()..view.y);
    screen.check_fill(line_below_titles, Role::Border)?;
    let name_title = titles.columns(padding..padding + NAME_TITLE_SEARCH_WIDTH);
    for title_area in [name_title, size_cell(look, titles)] {
        let title = find_text(screen, title_area, Role::TextMuted)?;
        look.check_text_height(title, TextStyle::Caption)?;
    }

    for &row in files {
        let size_cell = size_cell(look, row);
        let before_size = row.screen_columns(size_cell.x - column_gap..size_cell.x);
        screen.check_fill(before_size, Role::Surface)?;
        screen.check_fill(row.last_columns(padding), Role::Surface)?;
        let name = row.columns(padding..padding + FILE_NAME_SEARCH_WIDTH);
        find_text(screen, name, Role::Text)?;
        let size = find_text(screen, size_cell, Role::TextMuted)?;
        if size_cell.x_end().abs_diff(size.x_end()) > MAX_SIDE_BEARING {
            return Err(format!("the size at {size} is not at the right edge"));
        }
    }
    Ok(())
}

fn check_lists_with_projects_selected(
    ui: &mut UiSession,
    name: &str,
    look: &Look,
) -> Result<(), String> {
    ui.park_pointer()?;
    let mut rows: Vec<_> = RowPicture::all()
        .map(|picture| (picture.widget_name(), picture.look()))
        .collect();
    for folder in ["Pictures", "Music", "Backup", "Projects", "Bin"] {
        let is_current = folder == "Projects";
        let row_look = if folder == "Backup" {
            RowLook::Disabled { is_selected: false }
        } else {
            RowLook::Enabled {
                state: EnabledState::Default,
                is_selected: is_current,
                has_focus: is_current,
            }
        };
        rows.push((format!("folder-{folder}"), row_look));
    }
    let places = rows
        .iter()
        .map(|(row, _)| ui.widget(row))
        .collect::<Result<Vec<_>, _>>()?;
    check_shot(ui, name, look, ["notes"], |screen, [empty_list]| {
        for ((row, row_look), place) in rows.into_iter().zip(places) {
            check_folder_row(screen, place, row_look).map_err(|e| format!("{row}: {e}"))?;
        }
        find_text(screen, empty_list, Role::TextMuted).map(drop)
    })
}

fn check_table_before_use(ui: &mut UiSession, name: &str, look: &Look) -> Result<(), String> {
    let widgets = ["files", "file-0", "file-1", "file-2", "file-3", "file-4"];
    check_shot(ui, name, look, widgets, |screen, [view, files @ ..]| {
        check_table(screen, view, &files)
    })
}

fn check_records(ui: &mut UiSession) -> Result<(), String> {
    for name in ["Pictures", "Name", "Size", "Bread.txt"] {
        ui.check_audit_record(&["Control", &format!("{name:?}"), "availability: Enabled"])?;
    }
    ui.check_audit_record(&[
        "Control",
        "\"Backup\"",
        "availability: Disabled { reason: Some(\"Connect the backup disk first.\") }",
    ])?;
    ui.check_audit_record(&["text: \"There are no notes. Press Ctrl+N to make a note.\""])
}

fn click_row(ui: &mut UiSession, look: &Look, row: &str) -> Result<(), String> {
    let row = ui.widget(row)?;
    ui.move_to(look.pointer_at_right_end(row))?;
    ui.click(MouseButton::Left)
}

fn check_hover_and_select_on_press(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let music = ui.widget("folder-Music")?;
    ui.move_to(look.pointer_at_right_end(music))?;
    let hover = RowLook::Enabled {
        state: EnabledState::Hover,
        is_selected: false,
        has_focus: false,
    };
    check_shot(ui, "list-hover", look, [], |screen, []| {
        check_folder_row(screen, music, hover)
    })?;
    ui.press(MouseButton::Left)?;
    ui.wait_for("list: selected Music")?;
    let pressed = RowLook::Enabled {
        state: EnabledState::Pressed,
        is_selected: true,
        has_focus: true,
    };
    check_shot(ui, "list-pressed", look, [], |screen, []| {
        check_folder_row(screen, music, pressed)
    })?;
    ui.release(MouseButton::Left)
}

fn open_folder_with_double_click(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    ui.park_pointer()?;
    click_row(ui, look, "folder-Pictures")?;
    ui.wait_for("list: selected Pictures")?;
    ui.click(MouseButton::Left)?;
    ui.wait_for("list: opened folder Pictures")
}

fn select_folders_with_keys(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    // The user cannot select the disabled row, so `Down` starts at `Pictures`.
    click_row(ui, look, "folder-Backup")?;
    ui.wait_for("widget tooltip")?;
    ui.key("down")?;
    ui.wait_for("list: selected Music")?;
    ui.key("down")?;
    ui.wait_for("list: selected Projects")?;
    ui.chord(&["shift", "down"])?;
    ui.wait_for("list: selected Projects+Bin")?;
    ui.type_text("m")?;
    ui.wait_for("list: selected Music")?;
    ui.type_text("P")?;
    ui.wait_for("list: selected Pictures")
}

fn select_and_open_folders(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    check_hover_and_select_on_press(ui, look)?;
    open_folder_with_double_click(ui, look)?;
    select_folders_with_keys(ui, look)?;
    ui.key("ret")?;
    ui.wait_for("list: opened folder Pictures")?;
    for expected in ["Music", "Projects"] {
        ui.key("down")?;
        ui.wait_for(&format!("list: selected {expected}"))?;
    }
    let opened_count = ui.count_lines_with("list: opened");
    check_eq("count of the opened folders", opened_count, 2)
}

fn sort_files_by_size(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let view = ui.widget("files")?;
    let size_title = size_cell(look, column_titles(look, view));
    ui.move_to(size_title.center())?;
    ui.click(MouseButton::Left)?;
    ui.park_pointer()?;
    ui.shot("list-table-sorted")?;
    let row_height = look.length(Length::SizeRow);
    let files_by_size = ["file-1", "file-2", "file-3"];
    for (index, file) in (0..).zip(files_by_size) {
        let expected = view.rows(index * row_height..(index + 1) * row_height);
        check_eq(file, ui.widget(file)?.y, expected.y)?;
    }
    Ok(())
}

fn scroll_to_last_file_and_open_it(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    click_row(ui, look, "file-1")?;
    for _ in 1..FILE_COUNT {
        ui.key("down")?;
    }
    ui.shot("list-table-last")?;
    let [view, last] = ui.widgets(["files", LARGEST_FILE])?;
    if last.height != look.length(Length::SizeRow) || last.y_end() > view.y_end() {
        return Err(format!("the row {last} is not visible in {view}"));
    }
    ui.key("ret")?;
    ui.wait_for("list: opened file 0")
}

/// The strip takes the focus. After the shot, it closes and the demo gets the
/// focus again.
fn check_without_focus(ui: &mut UiSession, name: &str, base: Base) -> Result<(), String> {
    ui.key("f6")?;
    ui.wait_for("list-strip: ready")?;
    let strip = ui.widget("strip")?;
    ui.move_to(strip.center())?;
    ui.click(MouseButton::Left)?;
    ui.wait_for("list: window focus=false")?;
    check_lists(ui, name, &Look::new(base, Focus::Unfocused))?;
    ui.key("esc")?;
    ui.wait_for("list: window focus=true")
}

#[test]
fn lists_and_tables_have_the_design_and_obey_the_mouse_and_the_keyboard() {
    UiRun::new("list", host_env!())
        .run(|ui| {
            ui.wait_for("list: ready")?;
            check_records(ui)?;
            let light = Look::built_in(Base::Light);
            ui.park_pointer()?;
            check_table_before_use(ui, "list-table", &light)?;

            select_and_open_folders(ui, &light)?;
            check_lists_with_projects_selected(ui, "list-light", &light)?;
            check_lists_without_focus(ui, "list-no-focus", Base::Light)?;

            ui.key("f5")?;
            ui.wait_for("list: theme dark")?;
            let dark = Look::built_in(Base::Dark);
            check_lists_with_projects_selected(ui, "list-dark", &dark)?;
            check_table_before_use(ui, "list-dark-table", &dark)?;
            check_lists_without_focus(ui, "list-dark-no-focus", Base::Dark)?;

            sort_files_by_size(ui, &dark)?;
            scroll_to_last_file_and_open_it(ui, &dark)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
