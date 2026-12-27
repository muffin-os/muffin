use muffin_theme::{Base, Focus, Length, Role};
use test_look::{Look, Screen};
use test_support::screen::Rect;
use test_support::ui::{DEFAULT_SCREEN, MouseButton, POPUP_CLOSED, UiRun, UiSession};
use test_support::{check_eq, host_env};

const SHOWN: &str = "compositor: layer shortcut-sheet shown";
const HIDDEN: &str = "compositor: layer shortcut-sheet hidden";
const WINDOW_FOCUSED: &str = "sheet-notes: focus=true";
const WINDOW_UNFOCUSED: &str = "sheet-notes: focus=false";
const FIRST_ROW_SHOWN: &str = "shortcut-sheet: widget label-focus-window ";
const PRINT_ROW_SHOWN: &str = "shortcut-sheet: widget label-command-print ";

const TOGGLE_SHEET: [&str; 2] = ["meta_l", "slash"];

// We take these sizes from `docs/design/mocks/shortcut-sheet.svg`, because the theme has no
// token for them.
const SEARCH_WIDTH_DESIGN_PIXELS: u16 = 240;
const KEYS_WIDTH_DESIGN_PIXELS: u16 = 216;
const CARET_HEIGHT_DESIGN_PIXELS: u16 = 18;

fn open(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(|ui| ui.chord(&TOGGLE_SHEET), &[SHOWN, WINDOW_UNFOCUSED])
        .map(drop)
}

fn close(ui: &mut UiSession, chord: &[&str]) -> Result<(), String> {
    ui.act_and_wait(|ui| ui.chord(chord), &[HIDDEN, WINDOW_FOCUSED])
        .map(drop)
}

fn park_pointer_in_the_sheet(ui: &mut UiSession) -> Result<(), String> {
    // The test examines the border of the sheet, which goes to the last pixel of the screen. A
    // pointer that is parked there covers a part of the border.
    let sheet = ui.widget("sheet")?;
    ui.move_to(Look::built_in(Base::Light).pointer_inside_bottom_right_corner(sheet))
}

fn check_search_place(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let sheet = ui.widget("sheet")?;
    let expected = sheet
        .shrink(look.length(Length::Space32))
        .last_columns(look.pixels(SEARCH_WIDTH_DESIGN_PIXELS))
        .rows(0..look.length(Length::SizeRow));
    check_eq("search", ui.widget("search")?, expected)
}

fn check_row_places(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let sheet = ui.widget("sheet")?;
    let cap = ui.widget("key-focus-window-0")?;
    let next_cap = ui.widget("key-focus-window-1")?;
    let label = ui.widget("label-focus-window")?;
    let next_label = ui.widget("label-move-window")?;

    let cap_x = sheet.x + look.length(Length::Space32) as i32;
    check_eq("left edge of the keys", cap.x, cap_x)?;
    let gap = look.length(Length::Space4) as i32;
    check_eq("left edge of the next cap", next_cap.x, cap.x_end() + gap)?;
    let label_x = cap.x + look.pixels(KEYS_WIDTH_DESIGN_PIXELS) as i32;
    check_eq("left edge of the label", label.x, label_x)?;
    let row_distance = look.length(Length::SizeRow) as i32;
    check_eq(
        "top edge of the next label",
        next_label.y,
        label.y + row_distance,
    )
}

fn row_of(label: Rect, look: &Look) -> Rect {
    let height = look.length(Length::SizeRow);
    let space_above = (height as i32 - label.height as i32) / 2;
    Rect {
        y: label.y - space_above,
        height,
        ..label
    }
}

fn check_group_places(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let [group, next_group] = ui.widgets(["group-windows", "group-system"])?;
    let first_row = row_of(ui.widget("label-focus-window")?, look);
    let last_row = row_of(ui.widget("label-resize-window")?, look);
    let space_with_line = 2 * look.length(Length::Space8) + look.length(Length::LineWidth);
    let rows_y = group.y_end() + space_with_line as i32;
    check_eq("top edge of the rows of a group", first_row.y, rows_y)?;
    let next_group_y = last_row.y_end() + look.length(Length::Space32) as i32;
    check_eq("top edge of the next group", next_group.y, next_group_y)
}

fn check_colors(ui: &mut UiSession, screen: &Screen) -> Result<(), String> {
    let look = screen.look;
    let sheet = ui.widget("sheet")?;
    let border_width = look.length(Length::LineWindow);
    screen.check_border(sheet, border_width, Role::AccentBorder)?;
    let content = sheet.shrink(border_width);
    let above_the_title = content
        .rows(0..look.length(Length::Space24))
        .columns(0..content.width / 2);
    screen.check_fill(above_the_title, Role::Surface)?;

    let group = ui.widget("group-windows")?;
    let gap = look.length(Length::Space8);
    let start_of_group_line = group
        .rows_below(gap..gap + look.length(Length::LineWidth))
        .columns(0..look.length(Length::Space48));
    screen.check_fill(start_of_group_line, Role::Border)?;

    screen.check_key_cap(ui.widget("key-focus-window-0")?)?;
    screen.check_focus_ring(ui.widget("search")?, Role::Surface)
}

fn check_sheet(ui: &mut UiSession, shot: &str, look: &Look) -> Result<(), String> {
    park_pointer_in_the_sheet(ui)?;
    let image = ui.shot(shot)?;
    let sheet = ui.widget("sheet")?;
    check_eq("sheet", sheet, look.work_area_below_bar(DEFAULT_SCREEN))?;
    check_search_place(ui, look)?;
    check_row_places(ui, look)?;
    check_group_places(ui, look)?;
    check_colors(ui, &Screen::new(&image, look)).map_err(|e| format!("{shot}: {e}"))
}

fn search_and_close_with_esc(ui: &mut UiSession) -> Result<(), String> {
    let open_and_type = |ui: &mut UiSession| {
        ui.chord(&TOGGLE_SHEET)?;
        ui.type_text("print")
    };
    ui.act_and_wait(open_and_type, &[SHOWN, PRINT_ROW_SHOWN])?;
    park_pointer_in_the_sheet(ui)?;
    ui.shot("shortcut-sheet-search")?;
    ui.act_and_wait(
        |ui| ui.type_text("er"),
        &["shortcut-sheet: widget no-shortcut "],
    )?;
    ui.act_and_wait(
        |ui| ui.key("esc"),
        &[HIDDEN, WINDOW_FOCUSED, FIRST_ROW_SHOWN],
    )
    .map(drop)
}

fn check_accents(ui: &mut UiSession, shot: &str, look: &Look) -> Result<(), String> {
    let image = ui.shot(shot)?;
    let screen = Screen::new(&image, look);
    let search = ui.widget("search")?;
    let sides = ui.widget("sheet")?.sides(look.length(Length::LineWindow));
    // The menu of the bar covers a part of the top side.
    screen
        .check_fill(sides.left, Role::AccentBorder)
        .and_then(|()| screen.check_focus_ring(search, Role::Surface))
        .map_err(|e| format!("{shot}: {e}"))?;

    let inside_the_outline = search.shrink(look.length(Length::LineWidth));
    let caret_pixel_count = screen.pixel_count(inside_the_outline, Role::AccentBorder);
    let caret_area = look.length(Length::Space2) * look.pixels(CARET_HEIGHT_DESIGN_PIXELS);
    if caret_pixel_count < caret_area as usize {
        return Err(format!("{shot}: the caret has {caret_pixel_count} pixels"));
    }
    Ok(())
}

fn open_a_menu_above_the_sheet(ui: &mut UiSession) -> Result<(), String> {
    let look = Look::built_in(Base::Light);
    let unfocused = look.clone().with_focus(Focus::Unfocused);
    ui.act_and_wait(|ui| ui.click_widget("bar"), &["compositor: popup menu"])?;
    check_accents(ui, "shortcut-sheet-below-menu", &unfocused)?;
    ui.act_and_wait(|ui| ui.key("esc"), &[POPUP_CLOSED])?;
    check_accents(ui, "shortcut-sheet-after-menu", &look)
}

fn open_with_the_menu_item(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(
        |ui| ui.click_widget("menu-title-0"),
        &["sheet-notes: widget keyboard-shortcuts "],
    )?;
    ui.act_and_wait(
        |ui| ui.click_widget("keyboard-shortcuts"),
        &[POPUP_CLOSED, SHOWN, WINDOW_UNFOCUSED],
    )
    .map(drop)
}

fn keep_the_sheet_after_a_press(ui: &mut UiSession) -> Result<(), String> {
    let first_line_index = ui.transcript().len();
    open_a_menu_above_the_sheet(ui)?;
    park_pointer_in_the_sheet(ui)?;
    ui.click(MouseButton::Left)?;
    ui.act_and_wait(
        |ui| ui.type_text("ctrl+n"),
        &["shortcut-sheet: widget label-command-new "],
    )?;
    ui.check_no_line(first_line_index, HIDDEN)
}

fn hide_with_a_window_shortcut(ui: &mut UiSession) -> Result<(), String> {
    open(ui)?;
    ui.act_and_wait(|ui| ui.type_text("print"), &[PRINT_ROW_SHOWN])?;
    let first_line_index = ui.transcript().len();
    close(ui, &["meta_l", "left"])?;
    open(ui)?;
    ui.wait_for_lines(first_line_index, &[FIRST_ROW_SHOWN])
}

#[test]
fn the_sheet_shows_the_shortcuts_of_the_settings() {
    UiRun::new("shortcut_sheet", host_env!())
        .run(|ui| {
            let ready = [
                "shortcut-sheet: ready",
                FIRST_ROW_SHOWN,
                "sheet-bar: ready",
                "sheet-notes: ready",
                WINDOW_FOCUSED,
            ];
            ui.wait_for_lines(0, &ready)?;

            open(ui)?;
            check_sheet(ui, "shortcut-sheet-light", &Look::built_in(Base::Light))?;
            close(ui, &["esc"])?;
            search_and_close_with_esc(ui)?;
            open_with_the_menu_item(ui)?;
            keep_the_sheet_after_a_press(ui)?;
            close(ui, &TOGGLE_SHEET)?;

            let third_key_of_the_new_shortcut = "shortcut-sheet: widget key-close-window-2 ";
            ui.act_and_wait(|ui| ui.key("f5"), &[third_key_of_the_new_shortcut])?;
            hide_with_a_window_shortcut(ui)?;
            check_sheet(ui, "shortcut-sheet-dark", &Look::built_in(Base::Dark))?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
