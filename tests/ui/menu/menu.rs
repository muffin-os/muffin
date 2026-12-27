use muffin_theme::{Base, Length, Role, TextStyle};
use test_look::{Look, Screen, check_shot};
use test_support::screen::Rect;
use test_support::ui::{DEFAULT_SCREEN, MouseButton, UiRun, UiSession};
use test_support::{check_eq, host_env};

use muffin_theme::{Base, Focus, Length, Role, Theme};
use test_support::host_env;
use test_support::screen::{Dashes, Rect, Rgb, ScreenProbe};
use test_support::ui::{DEFAULT_SCREEN_SIZE, MouseButton, UiRun, UiSession};

/// A line of a letter can cover a pixel not fully, so its color is between two
/// colors. The disabled text and the fill of the current item differ by more than
/// this value in the two themes.
const LETTER_TOLERANCE: u8 = 12;

// `docs/design/components/menu.md` gives this width, and the theme has no token for it.
const MIN_MENU_WIDTH: u32 = 200;

const APPLICATION_TITLE: &str = "menu-title-0";
const NOTE_TITLE: &str = "menu-title-1";
const SELECTION_TITLE: &str = "menu-title-2";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NoteItem {
    New,
    Open,
    Rename,
    Duplicate,
    MoveTo,
    Pin,
    Restore,
    Export,
    Delete,
}

impl NoteItem {
    const ALL: [Self; 9] = [
        Self::New,
        Self::Open,
        Self::Rename,
        Self::Duplicate,
        Self::MoveTo,
        Self::Pin,
        Self::Restore,
        Self::Export,
        Self::Delete,
    ];
    const BELOW_SEPARATOR: [Self; 3] = [Self::Rename, Self::Pin, Self::Export];

    fn separator_count_above(self) -> u32 {
        let items_below_separator = Self::BELOW_SEPARATOR.into_iter();
        items_below_separator
            .filter(|&item| item as u32 <= self as u32)
            .count() as u32
    }
}

struct MenuLayout<'a> {
    look: &'a Look,
    opener: Rect,
}

impl MenuLayout<'_> {
    fn padding(&self) -> u32 {
        self.look.length(Length::Space4)
    }

    fn rows_inside_outline(&self, top: u32, height: u32) -> Rect {
        let outline = self.look.length(Length::LineWidth);
        self.opener
            .rows_below(top..top + height)
            .columns(outline..MIN_MENU_WIDTH - outline)
    }

    fn row_top(&self, index: u32, separator_count_above: u32) -> u32 {
        let separator_height = self.look.length(Length::LineWidth) + 2 * self.padding();
        self.padding()
            + index * self.look.length(Length::SizeRow)
            + separator_count_above * separator_height
    }

    fn row(&self, index: u32, separator_count_above: u32) -> Rect {
        let top = self.row_top(index, separator_count_above);
        self.rows_inside_outline(top, self.look.length(Length::SizeRow))
    }

    fn note_item(&self, item: NoteItem) -> Rect {
        self.row(item as u32, item.separator_count_above())
    }

    fn separators(&self) -> [Rect; NoteItem::BELOW_SEPARATOR.len()] {
        let line_width = self.look.length(Length::LineWidth);
        NoteItem::BELOW_SEPARATOR.map(|item| {
            let place = self.note_item(item);
            let line_end = place.y - self.padding() as i32;
            place.screen_rows(line_end - line_width as i32..line_end)
        })
    }

    fn note_menu(&self) -> Rect {
        let row_count = NoteItem::ALL.len() as u32;
        let separator_count = NoteItem::BELOW_SEPARATOR.len() as u32;
        let height = self.row_top(row_count, separator_count) + self.padding();
        self.opener.rows_below(0..height).columns(0..MIN_MENU_WIDTH)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ItemState {
    Default,
    Disabled,
    Current,
    CurrentPressed,
    CurrentDisabled,
}

struct ItemRoles {
    fill: Role,
    bar: Option<Role>,
    text: Role,
}

impl ItemRoles {
    fn bar_column(&self) -> Role {
        self.bar.unwrap_or(self.fill)
    }
}

impl ItemState {
    const fn roles(self) -> ItemRoles {
        let (fill, bar, text) = match self {
            Self::Default => (Role::SurfaceRaised, None, Role::Text),
            Self::Disabled => (Role::SurfaceRaised, None, Role::TextDisabled),
            Self::Current => (Role::Accent, Some(Role::OnAccent), Role::OnAccent),
            Self::CurrentPressed => (Role::AccentPressed, Some(Role::OnAccent), Role::OnAccent),
            Self::CurrentDisabled => (Role::Fill, Some(Role::BorderStrong), Role::TextDisabled),
        };
        ItemRoles { fill, bar, text }
    }
}

fn check_item(screen: &Screen, item: Rect, state: ItemState) -> Result<(), String> {
    let roles = state.roles();
    let bar_width = screen.look.length(Length::Space2);
    screen.check_fill(item.columns(0..bar_width), roles.bar_column())?;
    let padding = screen.look.length(Length::Space12);
    screen.check_fill(item.columns(bar_width..padding), roles.fill)?;
    let label_area = item.columns(padding..padding + item.width / 2);
    screen.find_ink(label_area, roles.text, LETTER_TOLERANCE)?;
    match state {
        ItemState::Disabled | ItemState::CurrentDisabled => {
            let before_pointer =
                item.without_last_columns(2 * screen.look.length(Length::SizeCursor));
            check_dashes_below_label(screen, before_pointer, roles.fill)
        }
        ItemState::Default | ItemState::Current | ItemState::CurrentPressed => Ok(()),
    }
}

fn check_dashes_below_label(screen: &Screen, area: Rect, gap: Role) -> Result<(), String> {
    let look = screen.look;
    let letters = screen.find_ink(area, Role::TextDisabled, LETTER_TOLERANCE)?;
    let line = look
        .centered_line_box(area, TextStyle::Body)
        .last_rows(look.length(Length::LineWidth))
        .screen_columns(letters.x..letters.x_end());
    screen.check_dashed_line(line, gap)
}

fn check_menu_row(screen: &Screen, row: Rect) -> Result<(), String> {
    let look = screen.look;
    check_eq(
        "height of the menu row",
        row.height,
        look.length(Length::SizeRow),
    )?;
    let line_width = look.length(Length::LineWidth);
    let after_titles = row.last_columns(row.width / 8);
    screen.check_fill(after_titles.last_rows(line_width), Role::Border)?;
    let above_line = after_titles.without_last_rows(line_width);
    screen.check_fill(above_line, Role::SurfaceRaised)
}

fn check_open_title(screen: &Screen, title: Rect) -> Result<(), String> {
    let bar_height = screen.look.length(Length::Space2);
    screen.check_fill(title.last_rows(bar_height), Role::OnAccent)?;
    let padding = title
        .columns(0..screen.look.length(Length::Space8))
        .without_last_rows(bar_height);
    screen.check_fill(padding, Role::Accent)?;
    screen
        .find_ink(title, Role::OnAccent, LETTER_TOLERANCE)
        .map(drop)
}

fn check_space_between_items(screen: &Screen, layout: &MenuLayout) -> Result<(), String> {
    let space = layout.padding();
    let line_width = screen.look.length(Length::LineWidth);
    let above_first = layout.rows_inside_outline(line_width, space - line_width);
    screen.check_fill(above_first, Role::SurfaceRaised)?;
    for separator in layout.separators() {
        screen.check_fill(separator, Role::Border)?;
        let around = separator
            .columns(0..screen.look.length(Length::Space12))
            .screen_rows(separator.y - space as i32..separator.y_end() + space as i32);
        screen.check_fill(around.rows(0..space), Role::SurfaceRaised)?;
        screen.check_fill(around.last_rows(space), Role::SurfaceRaised)?;
    }
    Ok(())
}

fn check_check_mark_and_right_padding(
    screen: &Screen,
    item: Rect,
    is_checked: bool,
) -> Result<(), String> {
    let look = screen.look;
    let padding = look.length(Length::Space12);
    let column = item.columns(padding..padding + look.length(Length::Space24));
    let icon = column.columns(0..look.length(Length::SizeIcon));
    let mark = screen.find_ink(column, Role::Text, LETTER_TOLERANCE);
    match (mark, is_checked) {
        (Ok(mark), true) if mark.x >= icon.x && mark.x_end() <= icon.x_end() => {}
        (Err(_), false) => {}
        (mark, _) => return Err(format!("the column of the check mark has {mark:?}")),
    }
    screen.check_fill(item.last_columns(padding), Role::SurfaceRaised)
}

fn check_note_item(screen: &Screen, layout: &MenuLayout, item: NoteItem) -> Result<(), String> {
    let place = layout.note_item(item);
    match item {
        NoteItem::Rename => check_item(screen, place, ItemState::Current),
        NoteItem::Restore => check_item(screen, place, ItemState::Disabled),
        // The arrow of a submenu is in the padding.
        NoteItem::MoveTo => check_item(screen, place, ItemState::Default),
        _ => {
            check_item(screen, place, ItemState::Default)?;
            check_check_mark_and_right_padding(screen, place, item == NoteItem::Pin)
        }
    }
}

/// This function captures the screen and examines it.
fn check_shot(
    ui: &mut UiSession,
    name: &str,
    look: &Look,
    check: impl FnOnce(&Screen) -> Result<(), String>,
) -> Result<(), String> {
    let image = ui.shot(name)?;
    let screen = Screen {
        probe: ScreenProbe::new(&image),
        look,
    };
    check(&screen).map_err(|e| format!("{name}: {e}"))
}

fn count_lines_with(ui: &mut UiSession, marker: &str) -> usize {
    let lines = ui.transcript().iter();
    lines.filter(|line| line.contains(marker)).count()
}

/// Waits until the compositor has no open menu and no tooltip. Until then, a press
/// outside the menu only closes the menu.
fn wait_for_closed_menus(ui: &mut UiSession) -> Result<(), String> {
    loop {
        let closed = count_lines_with(ui, "compositor: popup closed");
        // Each other line about a popup tells that a popup opens.
        if count_lines_with(ui, "compositor: popup ") == 2 * closed {
            return Ok(());
        }
        ui.sleep(Duration::from_millis(50))?;
    }
}

/// The program prints the line of a command before it removes the menu.
fn wait_for_command(ui: &mut UiSession, id: &str) -> Result<(), String> {
    ui.wait_for(&format!("command {id}"))?;
    wait_for_closed_menus(ui)
}

fn note_menu_layout<'a>(ui: &mut UiSession, look: &'a Look) -> Result<MenuLayout<'a>, String> {
    Ok(MenuLayout {
        look,
        opener: ui.widget(NOTE_TITLE)?,
    })
}

fn open_note_menu_on_press(ui: &mut UiSession, layout: &MenuLayout) -> Result<(), String> {
    ui.move_to(layout.opener.center())?;
    ui.press(MouseButton::Left)?;
    ui.wait_for("widget menu ")?;
    ui.release(MouseButton::Left)?;
    check_eq("place of the menu", ui.widget("menu")?, layout.note_menu())
}

fn run_rename_on_release(
    ui: &mut UiSession,
    name: &str,
    layout: &MenuLayout,
) -> Result<(), String> {
    let look = layout.look;
    let rename = layout.note_item(NoteItem::Rename);
    let count_before = ui.count_lines_with("command rename");
    ui.press(MouseButton::Left)?;
    check_shot(ui, &format!("{name}-pressed"), look, [], |screen, []| {
        check_item(screen, rename, ItemState::CurrentPressed)
    })?;
    let count_during_press = ui.count_lines_with("command rename");
    check_eq(
        "commands before the release",
        count_during_press,
        count_before,
    )?;
    ui.release(MouseButton::Left)?;
    wait_for_command(ui, "rename")?;
    check_shot(ui, &format!("{name}-closed"), look, [], |screen, []| {
        screen.check_fill(rename.columns(0..rename.width / 2), Role::Surface)
    })
}

fn check_note_menu_and_run_command_with_mouse(
    ui: &mut UiSession,
    name: &str,
    look: &Look,
) -> Result<(), String> {
    let layout = note_menu_layout(ui, look)?;
    open_note_menu_on_press(ui, &layout)?;
    let rename = layout.note_item(NoteItem::Rename);
    ui.move_to(look.pointer_at_right_end(rename))?;
    check_shot(ui, name, look, ["menu-row"], |screen, [row]| {
        check_menu_row(screen, row)?;
        check_open_title(screen, layout.opener)?;
        check_note_menu_with_current_rename(screen, &layout)
    })?;
    run_rename_on_release(ui, name, &layout)
}

fn toggle_record_log(ui: &mut UiSession) -> Result<(), String> {
    ui.key("f7")
}

fn check_records_of_note_menu(ui: &mut UiSession) -> Result<(), String> {
    // An open menu takes all keys, so we switch the record log on before we open the menu.
    toggle_record_log(ui)?;
    ui.click_widget(NOTE_TITLE)?;
    ui.wait_for("menu-demo: label Rename")?;
    ui.wait_for("menu-demo: label Move to")?;
    ui.wait_for("menu-demo: disabled Restore a version…: This note has no older version.")?;
    ui.wait_for("menu-demo: menus [\"Notes\", \"Note\", \"Selection\", \"Window\"]")?;
    ui.key("esc")?;
    ui.wait_for_closed_popups()?;
    toggle_record_log(ui)
}

fn check_disabled_item(ui: &mut UiSession, name: &str, look: &Look) -> Result<(), String> {
    let restore = note_menu_layout(ui, look)?.note_item(NoteItem::Restore);
    ui.click_widget(NOTE_TITLE)?;
    ui.move_to(look.pointer_at_right_end(restore))?;
    ui.wait_for("widget tooltip")?;
    let tooltip = ui.widget("tooltip")?;
    let expected_left = restore.x_end() + look.length(Length::Space4) as i32;
    check_eq("left edge of the tooltip", tooltip.x, expected_left)?;
    let (_, middle) = restore.center();
    check_eq("middle of the tooltip", tooltip.center().1, middle)?;
    check_shot(ui, name, look, [], |screen, []| {
        check_item(screen, restore, ItemState::CurrentDisabled)?;
        screen.check_outline(tooltip, Role::BorderStrong)
    })?;
    ui.click(MouseButton::Left)?;
    ui.key("esc")?;
    ui.key("f7")
}

fn check_current_garden(screen: &Screen, move_to: Rect, garden: Rect) -> Result<(), String> {
    check_eq("top of the first folder", garden.y, move_to.y)?;
    check_item(screen, move_to, ItemState::Current)?;
    check_item(screen, garden, ItemState::Current)
}

fn move_to_garden(ui: &mut UiSession, look: &Look, move_to: Rect) -> Result<[Rect; 2], String> {
    ui.move_to(look.pointer_at_right_end(move_to))?;
    ui.wait_for("widget submenu")?;
    let [submenu, garden] = ui.widgets(["submenu", "move-garden"])?;
    ui.move_to(look.pointer_at_right_end(garden))?;
    Ok([submenu, garden])
}

fn run_command_from_submenu(ui: &mut UiSession, name: &str, look: &Look) -> Result<(), String> {
    let layout = note_menu_layout(ui, look)?;
    let move_to = layout.note_item(NoteItem::MoveTo);
    ui.click_widget(NOTE_TITLE)?;
    let [submenu, garden] = move_to_garden(ui, look, move_to)?;
    let menu = layout.note_menu();
    check_eq("left edge of the submenu", submenu.x, menu.x_end())?;
    check_shot(ui, name, look, [], |screen, []| {
        screen.check_outline(submenu, Role::BorderStrong)?;
        check_current_garden(screen, move_to, garden)
    })?;
    ui.click(MouseButton::Left)?;
    ui.wait_for("command move-garden")
}

fn wait_for_context_menu(ui: &mut UiSession) -> Result<[Rect; 2], String> {
    // The program prints the lines of a frame in the order of the names.
    ui.wait_for("widget context-menu")?;
    ui.release(MouseButton::Right)?;
    check_eq("corner of the context menu", menu.top_left(), press)?;
    ui.move_to(look.pointer_at_right_end(delete))?;
    check_shot(ui, name, look, [], |screen, []| {
        screen.check_outline(menu, Role::BorderStrong)?;
        check_item(screen, delete, ItemState::Current)
    })?;
    ui.click(MouseButton::Left)?;
    ui.wait_for("command delete-picture")
}

fn switch_pin_off_and_on(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let pin = note_menu_layout(ui, look)?.note_item(NoteItem::Pin);
    let run_pin = |ui: &mut UiSession| {
        ui.move_to(pin.center())?;
        ui.click(MouseButton::Left)?;
        ui.wait_for("command pin")
    };
    ui.click_widget(NOTE_TITLE)?;
    run_pin(ui)?;
    ui.click_widget(NOTE_TITLE)?;
    check_shot(ui, "menu-switch-off", look, [], |screen, []| {
        check_item(screen, pin, ItemState::Default)?;
        check_check_mark_and_right_padding(screen, pin, false)
    })?;
    run_pin(ui)
}

fn run_command_with_one_press(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let [application, title] = ui.widgets([APPLICATION_TITLE, NOTE_TITLE])?;
    ui.move_to(application.center())?;
    ui.press(MouseButton::Left)?;
    ui.wait_for("widget settings")?;
    ui.move_to(title.center())?;
    ui.wait_for("widget open")?;
    let layout = MenuLayout {
        look,
        opener: title,
    };
    ui.move_to(layout.note_item(NoteItem::Open).center())?;
    ui.release(MouseButton::Left)?;
    ui.wait_for("command open")
}

fn check_disabled_title(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    ui.key("f8")?;
    let widgets = [SELECTION_TITLE];
    check_shot(
        ui,
        "menu-title-disabled",
        look,
        widgets,
        |screen, [title]| check_dashes_below_label(screen, title, Role::SurfaceRaised),
    )?;
    ui.key("f8")
}

fn open_note_menu_with_keys(ui: &mut UiSession) -> Result<(), String> {
    ui.key("alt")?;
    ui.wait_for("note focus=false")?;
    ui.key("right")?;
    ui.key("down")
}

fn run_command_with_keys(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    ui.park_pointer()?;
    ui.key("tab")?;
    ui.key("tab")?;
    ui.wait_for("note focus=true")?;
    ui.key("alt")?;
    ui.wait_for("note focus=false")?;
    let widgets = [APPLICATION_TITLE];
    check_shot(ui, "menu-row-focus", look, widgets, |screen, [title]| {
        screen.check_inner_focus_ring(title, Role::AccentBorder)
    })?;

    ui.key("right")?;
    ui.key("down")?;
    ui.key("down")?;
    let widgets = [NOTE_TITLE];
    check_shot(ui, "menu-keyboard", look, widgets, |screen, [title]| {
        check_open_title(screen, title)?;
        let layout = MenuLayout {
            look,
            opener: title,
        };
        check_item(screen, layout.note_item(NoteItem::Open), ItemState::Current)
    })?;
    ui.key("ret")?;
    wait_for_command(ui, "open")?;
    ui.wait_for("note focus=true")
}

fn close_levels_with_escape(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    ui.key("alt")?;
    ui.wait_for("note focus=false")?;
    ui.key("down")?;
    ui.key("esc")?;
    let widgets = [APPLICATION_TITLE];
    check_shot(
        ui,
        "menu-row-focus-again",
        look,
        widgets,
        |screen, [title]| screen.check_inner_focus_ring(title, Role::AccentBorder),
    )?;
    ui.key("esc")?;
    ui.wait_for("note focus=true")
}

fn click_without_move_on_item_from_keys(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let open = note_menu_layout(ui, look)?.note_item(NoteItem::Open);
    ui.move_to(look.pointer_at_right_end(open))?;
    open_note_menu_with_keys(ui)?;
    ui.key("down")?;
    check_shot(ui, "menu-pointer-at-rest", look, [], |screen, []| {
        check_item(screen, open, ItemState::Current)
    })?;
    ui.click(MouseButton::Left)?;
    ui.wait_for("command open")?;
    ui.wait_for("note focus=true")
}

fn open_submenu_left_of_menu_at_screen_edge(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    ui.click_widget(NOTE_TITLE)?;
    ui.wait_for("widget menu ")?;
    let [title, menu] = ui.widgets([NOTE_TITLE, "menu"])?;
    // The menu does not fit at the right of the left edge of its title, so the program moves it
    // to the left. The items keep their places in the menu.
    let layout = MenuLayout {
        look,
        opener: Rect { x: menu.x, ..title },
    };
    let move_to = layout.note_item(NoteItem::MoveTo);
    let [submenu, garden] = move_to_garden(ui, look, move_to)?;
    check_eq("right edge of the submenu", submenu.x_end(), menu.x)?;
    check_shot(ui, "menu-submenu-edge", look, [], |screen, []| {
        check_current_garden(screen, move_to, garden)
    })?;
    ui.click(MouseButton::Left)?;
    ui.wait_for("command move-garden")?;

    let picture = ui.widget("picture")?;
    let position = (picture.x_end() - 30, picture.y_end() - 10);
    let commands_before = count_lines_with(ui, "menu-demo: command");
    ui.move_to(position)?;
    ui.click(MouseButton::Right)?;
    ui.wait_for("widget context-menu")?;
    let menu = ui.widget("context-menu")?;
    let delete = ui.widget("delete-picture")?;
    let (width, height) = DEFAULT_SCREEN_SIZE;
    if menu.x_end() > width as i32 || menu.y_end() > height as i32 {
        return Err(format!("the menu {menu:?} is not fully on the screen"));
    }
    let is_covered = (delete.x..delete.x_end()).contains(&position.0)
        && (delete.y..delete.y_end()).contains(&position.1);
    if !is_covered {
        return Err(format!(
            "{delete:?} does not cover the press at {position:?}"
        ));
    }
    ui.click(MouseButton::Left)?;
    check_shot(ui, "menu-context-edge", look, |screen| {
        screen.check_item(delete, Role::SurfaceRaised, None, Role::Text)
    })?;
    if count_lines_with(ui, "menu-demo: command") != commands_before {
        return Err("a click without a move must not start a command".to_owned());
    }
    ui.press(MouseButton::Left)?;
    ui.move_to((position.0 - 1, position.1))?;
    check_shot(ui, "menu-context-edge-pressed", look, |screen| {
        screen.check_item(
            delete,
            Role::AccentPressed,
            Some(Role::OnAccent),
            Role::OnAccent,
        )
    })?;
    ui.release(MouseButton::Left)?;
    ui.wait_for("command delete-picture")?;
    ui.key("f9")
}

fn click_without_move_and_check_item(
    ui: &mut UiSession,
    look: &Look,
    delete: Rect,
) -> Result<(), String> {
    // The menu opened with this item below the pointer, so the user did not aim at the item.
    ui.click(MouseButton::Left)?;
    check_shot(ui, "menu-context-edge", look, [], |screen, []| {
        check_item(screen, delete, ItemState::Default)
    })
}

fn run_command_from_context_menu_in_screen_corner(
    ui: &mut UiSession,
    look: &Look,
) -> Result<(), String> {
    let picture = ui.widget("picture")?;
    let press = (picture.x_end() - 30, picture.y_end() - 10);
    ui.move_to(press)?;
    let first_line_index = ui.transcript().len();
    ui.click(MouseButton::Right)?;
    let [menu, delete] = wait_for_context_menu(ui)?;
    if !DEFAULT_SCREEN.contains(menu.last_pixel()) {
        return Err(format!("the menu at {menu} is not fully on the screen"));
    }
    if !delete.contains(press) {
        return Err(format!("{delete} does not cover the press at {press:?}"));
    }

    click_without_move_and_check_item(ui, look, delete)?;
    ui.check_no_line(first_line_index, "menu-demo: command")?;
    ui.press(MouseButton::Left)?;
    ui.move_to((press.0 - 1, press.1))?;
    check_shot(ui, "menu-context-edge-pressed", look, [], |screen, []| {
        check_item(screen, delete, ItemState::CurrentPressed)
    })?;
    ui.release(MouseButton::Left)?;
    wait_for_command(ui, "delete-picture")
}

fn run_command_from_menu_of_hidden_titles(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    ui.key("f6")?;
    ui.wait_for("widget menu-more")?;
    let more = ui.widget("menu-more")?;
    ui.click_widget("menu-more")?;
    let layout = MenuLayout { look, opener: more };
    let [selection, window] = [layout.row(0, 0), layout.row(1, 0)];
    ui.move_to(look.pointer_at_right_end(window))?;
    check_shot(ui, "menu-more", look, [], |screen, []| {
        check_open_title(screen, more)?;
        check_item(screen, selection, ItemState::Default)?;
        check_item(screen, window, ItemState::Current)
    })?;
    ui.click(MouseButton::Left)?;
    ui.wait_for("widget zoom-in")?;
    ui.click_widget("zoom-in")?;
    wait_for_command(ui, "zoom-in")?;
    ui.key("f6")
}

#[test]
fn menus_have_the_design_and_run_commands_from_the_mouse_and_the_keyboard() {
    UiRun::new("menu", host_env!())
        .run(|ui| {
            ui.wait_for("menu-demo: ready")?;
            let light = Look::built_in(Base::Light);
            check_note_menu_and_run_command_with_mouse(ui, "menu-open-light", &light)?;
            check_records_of_note_menu(ui)?;
            check_disabled_item(ui, "menu-disabled-item-light", &light)?;
            run_command_from_submenu(ui, "menu-submenu", &light)?;
            run_command_from_context_menu(ui, "menu-context", &light)?;
            switch_pin_off_and_on(ui, &light)?;
            run_command_with_one_press(ui, &light)?;
            run_command_with_keys(ui, &light)?;
            close_levels_with_escape(ui, &light)?;
            click_without_move_on_item_from_keys(ui, &light)?;
            check_disabled_title(ui, &light)?;
            run_command_from_menu_of_hidden_titles(ui, &light)?;

            ui.key("f9")?;
            ui.wait_for("widget picture")?;
            open_submenu_left_of_menu_at_screen_edge(ui, &light)?;
            run_command_from_context_menu_in_screen_corner(ui, &light)?;
            ui.key("f9")?;

            ui.key("f5")?;
            ui.wait_for("menu-demo: theme dark")?;
            let dark = Look::built_in(Base::Dark);
            check_note_menu_and_run_command_with_mouse(ui, "menu-open-dark", &dark)?;
            check_records_of_note_menu(ui)?;
            check_disabled_item(ui, "menu-disabled-item", &dark)?;
            run_command_from_submenu(ui, "menu-submenu-dark", &dark)?;
            run_command_from_context_menu(ui, "menu-context-dark", &dark)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
