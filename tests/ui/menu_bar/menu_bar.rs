use muffin_theme::{Base, Length, Role, Scale};
use test_look::{Look, Screen, check_shot};
use test_support::screen::{DEFAULT_TOLERANCE, Rect};
use test_support::ui::{DEFAULT_SCREEN, MouseButton, POPUP_CLOSED, UiRun, UiSession};
use test_support::{check_eq, host_env};

const DISABLED_STATUS_ITEMS: [&str; 3] = ["network", "sound", "battery"];

const NOTES_FOCUSED: &str = "notes: focus=true";
const NOTES_UNFOCUSED: &str = "notes: focus=false";
const FILES_FOCUSED: &str = "files: focus=true";
const NEW_TITLE_PLACE: &str = "bar: widget window-title";
const NEW_LAYOUT_LABEL_PLACE: &str = "bar: widget keyboard-layout-text";
const TOOLTIP_SHOWN: &str = "bar: widget tooltip";

fn light() -> Look {
    Look::built_in(Base::Light)
}

fn move_pointer_away_from_the_bar(ui: &mut UiSession) -> Result<(), String> {
    ui.move_to(DEFAULT_SCREEN.center())
}

fn left_padding(look: &Look, item: Rect) -> Rect {
    // The padding ends above the line at the bottom of the active cell.
    item.columns(0..look.length(Length::Space4))
        .without_last_rows(look.length(Length::Space2))
}

fn check_icon(screen: &Screen, icon: Rect, role: Role) -> Result<(), String> {
    screen.look.check_icon_size(icon)?;
    screen.find_ink(icon, role, DEFAULT_TOLERANCE).map(drop)
}

fn check_gap_below(screen: &Screen, part_of_bar: Rect) -> Result<(), String> {
    let gap = part_of_bar.rows_below(0..screen.look.length(Length::GapWindow));
    screen
        .check_fill(gap, Role::Desktop)
        .map_err(|e| format!("a window covers the gap below the bar: {e}"))
}

fn check_zones(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let row_height = look.length(Length::SizeRow);
    let bar = ui.widget("bar")?;
    check_eq("bar", bar, DEFAULT_SCREEN.rows(0..row_height))?;

    let launcher = ui.widget("launcher")?;
    check_eq("launcher", launcher, bar.columns(0..row_height))?;
    let first_cell = ui.widget("workspace-1")?;
    check_eq(
        "left edge of the first cell",
        first_cell.x,
        launcher.x_end(),
    )?;

    let first_item = "keyboard-layout";
    let mut item_x = ui.widget(first_item)?.x;
    let items = [first_item]
        .into_iter()
        .chain(DISABLED_STATUS_ITEMS)
        .chain(["notifications", "clock"]);
    for name in items {
        let item = ui.widget(name)?;
        let expected = Rect {
            x: item_x,
            width: item.width,
            ..bar
        };
        check_eq(name, item, expected)?;
        item_x = item.x_end();
    }
    check_eq("right edge of the clock", item_x, bar.x_end())
}

fn check_workspace_cells(ui: &mut UiSession, screen: &Screen) -> Result<(), String> {
    let look = screen.look;
    let active = ui.widget("workspace-1")?;
    screen.check_fill(left_padding(look, active), Role::Accent)?;
    let active_line = active.last_rows(look.length(Length::Space2));
    screen.check_fill(active_line, Role::OnAccent)?;
    check_icon(screen, ui.widget("workspace-1-icon-0")?, Role::OnAccent)?;

    let inactive = ui.widget("workspace-2")?;
    screen.check_fill(left_padding(look, inactive), Role::SurfaceRaised)?;
    let bar_line = inactive.last_rows(look.length(Length::LineWidth));
    screen.check_fill(bar_line, Role::Border)?;
    check_icon(screen, ui.widget("workspace-2-icon-0")?, Role::Text)
}

fn icon_of_status_item(look: &Look, item: Rect) -> Rect {
    look.icon_in_row(item, look.length(Length::Space8))
}

fn check_disabled_status_item(screen: &Screen, item: Rect) -> Result<(), String> {
    let look = screen.look;
    let icon = icon_of_status_item(look, item);
    check_icon(screen, icon, Role::TextDisabled)?;
    let gap = look.length(Length::Space2);
    let dashed_line = icon.rows_below(gap..gap + look.length(Length::LineWidth));
    screen.check_dashed_line(dashed_line, Role::SurfaceRaised)
}

fn check_status_items(ui: &mut UiSession, screen: &Screen) -> Result<(), String> {
    let look = screen.look;
    let layout = ui.widget("keyboard-layout")?;
    screen.check_fill(left_padding(look, layout), Role::SurfaceRaised)?;
    for name in DISABLED_STATUS_ITEMS {
        let item = ui.widget(name)?;
        screen.check_fill(left_padding(look, item), Role::SurfaceRaised)?;
        check_disabled_status_item(screen, item).map_err(|e| format!("{name}: {e}"))?;
    }

    let notifications = ui.widget("notifications")?;
    screen.check_fill(left_padding(look, notifications), Role::SurfaceRaised)?;
    let icon = icon_of_status_item(look, notifications);
    check_icon(screen, icon, Role::Text)?;
    let count = ui.widget("notifications-text")?;
    let gap = look.length(Length::Space4) as i32;
    check_eq("left edge of the count", count.x, icon.x_end() + gap)?;

    let line_below_clock = ui
        .widget("clock")?
        .last_rows(look.length(Length::LineWidth));
    screen.check_fill(line_below_clock, Role::Border)
}

fn check_bar(ui: &mut UiSession, look: &Look, shot: &str) -> Result<(), String> {
    check_zones(ui, look)?;
    let image = ui.shot(shot)?;
    let screen = Screen::new(&image, look);
    check_gap_below(&screen, ui.widget("bar")?)?;
    check_workspace_cells(ui, &screen)?;
    check_status_items(ui, &screen)
}

fn open_a_window_on_each_workspace(ui: &mut UiSession) -> Result<(), String> {
    let markers = [
        "bar: ready",
        NEW_TITLE_PLACE,
        "bar: widget notifications-text",
        NOTES_FOCUSED,
        "test-launcher: ready",
        "test-notifications: ready",
    ];
    wait_for_all(ui, 0, &markers)?;
    let two_icons = [
        "notes: focus=false",
        "files: focus=true",
        "bar: widget workspace-1-icon-1",
    ];
    ui.act_and_wait(|ui| ui.key("f5"), &markers)?;
    let markers = [
        NOTES_FOCUSED,
        "bar: widget workspace-1 x=",
        "bar: widget workspace-2 x=",
    ];
    ui.act_and_wait(|ui| ui.chord(&["meta_l", "shift", "2"]), &markers)
        .map(drop)
}

fn go_to_a_workspace_with_the_mouse(ui: &mut UiSession) -> Result<(), String> {
    let look = light();
    let cell = ui.widget("workspace-2")?;
    let icon = ui.widget("workspace-2-icon-0")?;
    ui.act_and_wait(|ui| ui.move_to(icon.center()), &[TOOLTIP_SHOWN])?;
    look.check_tooltip_below(cell, ui.widget("tooltip")?)?;
    let image = ui.shot("menu-bar-cell-hover")?;
    Screen::new(&image, &look).check_fill(left_padding(&look, cell), Role::Fill)?;

    ui.act_and_wait(
        |ui| ui.press(MouseButton::Left),
        &[FILES_FOCUSED, NEW_TITLE_PLACE],
    )?;
    let image = ui.shot("menu-bar-cell-pressed")?;
    let cell = ui.widget("workspace-2")?;
    Screen::new(&image, &look).check_fill(left_padding(&look, cell), Role::AccentPressed)?;
    ui.release(MouseButton::Left)?;
    move_pointer_away_from_the_bar(ui)?;
    go_to_workspace_1(ui)
}

/// Opens the menu `menu` with a press on `item`, and checks its place.
fn open_menu(ui: &mut UiSession, item: &str, menu: &str, last_part: &str) -> Result<(), String> {
    let place = ui.widget(item)?;
    ui.move_to(place.center())?;
    let markers = [
        format!("bar: widget {menu}"),
        format!("bar: widget {last_part} x="),
    ];
    ui.act_and_wait(|ui| ui.click_widget(item), &markers)?;
    let item = ui.widget(item)?;
    let menu = ui.widget(&menu)?;
    let below_item = (item.x, item.y_end());
    check_eq("corner of the menu", menu.top_left(), below_item)
}

fn close_menu(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(|ui| ui.key("esc"), &[POPUP_CLOSED, NOTES_FOCUSED])
        .map(drop)
}

fn press_key_s(ui: &mut UiSession, text_with_new_letter: &str) -> Result<(), String> {
    let marker = format!("notes: text={text_with_new_letter}");
    ui.act_and_wait(|ui| ui.key("s"), &[marker]).map(drop)
}

fn select_a_layout_with_the_mouse(ui: &mut UiSession) -> Result<(), String> {
    open_menu(ui, "keyboard-layout", "Dvorak")?;
    let look = light();
    let image = ui.shot("menu-bar-status-menu")?;
    let item = ui.widget("keyboard-layout")?;
    Screen::new(&image, &look).check_fill(left_padding(&look, item), Role::FillHover)?;
    close_menu(ui)?;
    press_key_s(ui, "s")?;

    open_menu(ui, "keyboard-layout", "Dvorak")?;
    ui.act_and_wait(
        |ui| ui.click_widget("Dvorak"),
        &[POPUP_CLOSED, NOTES_FOCUSED, NEW_LAYOUT_LABEL_PLACE],
    )?;
    press_key_s(ui, "so")?;
    move_pointer_away_from_the_bar(ui)
}

fn select_a_layout_with_the_keyboard(ui: &mut UiSession) -> Result<(), String> {
    // `Super`+`B` goes to the bar. With `Dvorak`, the key `n` of a US keyboard types `b`.
    let go_to_bar = ["meta_l", "n"];
    ui.act_and_wait(|ui| ui.chord(&go_to_bar), &[NOTES_UNFOCUSED, TOOLTIP_SHOWN])?;
    ui.act_and_wait(|ui| ui.key("right"), &[TOOLTIP_SHOWN])?;
    ui.act_and_wait(|ui| ui.key("right"), &[TOOLTIP_SHOWN])?;
    ui.key("right")?;
    ui.act_and_wait(|ui| ui.key("spc"), &["bar: widget US x="])?;
    ui.act_and_wait(|ui| ui.key("ret"), &[POPUP_CLOSED, NEW_LAYOUT_LABEL_PLACE])?;
    leave_the_bar(ui, NOTES_FOCUSED)?;
    press_key_s(ui, "sos")
}

fn call_the_system_clients(ui: &mut UiSession) -> Result<(), String> {
    for (item, client, action) in [
        ("launcher", "test-launcher", "none"),
        ("notifications", "test-notifications", "list"),
    ] {
        let place = ui.widget(item)?;
        let activation = format!(
            "{client}: activated action={action} x={} y={} w={} h={} end",
            place.x, place.y, place.width, place.height
        );
        let keyboard = format!("{client}: has the keyboard");
        ui.move_to(place.center())?;
        after(
            ui,
            |ui| ui.click(MouseButton::Left),
            &[&activation, &keyboard],
        )?;
        let hidden = format!("{client}: hidden");
        key(ui, "esc", &[&hidden, "files: focus=true"])?;
    }
    let accent_pixel_count = probe.count(slider, look.color(Role::AccentBorder));
    check_eq("accent pixels of the slider", accent_pixel_count, 0)?;
    close_menu(ui)?;
    move_pointer_away_from_the_bar(ui)
}

fn check_ring_inside(ui: &mut UiSession, item: &str, ring: Role, shot: &str) -> Result<(), String> {
    check_shot(ui, shot, &light(), [item], |screen, [place]| {
        screen.check_inner_focus_ring(place, ring)
    })
}

fn go_to_a_workspace_with_the_keyboard(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(
        |ui| ui.chord(&["meta_l", "b"]),
        &[NOTES_UNFOCUSED, TOOLTIP_SHOWN],
    )?;
    check_ring_inside(ui, "launcher", Role::AccentBorder, "menu-bar-first-focus")?;
    ui.act_and_wait(|ui| ui.key("right"), &[TOOLTIP_SHOWN])?;
    check_ring_inside(
        ui,
        "workspace-1",
        Role::OnAccent,
        "menu-bar-active-cell-focus",
    )?;
    ui.act_and_wait(|ui| ui.key("right"), &[TOOLTIP_SHOWN])?;
    check_ring_inside(
        ui,
        "workspace-2",
        Role::AccentBorder,
        "menu-bar-keyboard-focus",
    )?;

    ui.act_and_wait(|ui| ui.key("spc"), &[NEW_TITLE_PLACE])?;
    leave_the_bar(ui, FILES_FOCUSED)?;
    let look = light();
    let image = ui.shot("menu-bar-after-escape")?;
    let cell = ui.widget("workspace-2")?;
    Screen::new(&image, &look).check_fill(left_padding(&look, cell), Role::Accent)
}

fn activate_a_system_client(
    ui: &mut UiSession,
    item: &str,
    client: &str,
    action: Option<&str>,
) -> Result<(), String> {
    let place = ui.widget(item)?;
    let markers = [
        format!("{client}: activated at {place} action={action:?}"),
        format!("{client}: focus=true"),
        "files: focus=false".to_owned(),
    ];
    ui.act_and_wait(|ui| ui.click_widget(item), &markers)?;
    let hidden = format!("{client}: hidden");
    ui.act_and_wait(|ui| ui.key("esc"), &[&*hidden, FILES_FOCUSED])
        .map(drop)
}

fn activate_each_system_client(ui: &mut UiSession) -> Result<(), String> {
    activate_a_system_client(ui, "launcher", "test-launcher", None)?;
    activate_a_system_client(ui, "notifications", "test-notifications", Some("list"))?;
    move_pointer_away_from_the_bar(ui)
}

fn fill_the_workspace(ui: &mut UiSession) -> Result<(), String> {
    let toggle_fill = ["meta_l", "f"];
    let markers = [
        "bar: widget fill-position",
        "bar: widget window-application",
    ];
    ui.act_and_wait(|ui| ui.chord(&toggle_fill), &markers)?;
    let position = ui.widget("fill-position")?;
    let application = ui.widget("window-application")?;
    let expected_x = application.x_end() + light().length(Length::Space12) as i32;
    if position.x.abs_diff(expected_x) > 1 {
        return Err(format!(
            "the position is at {position}, after {application}"
        ));
    }
    ui.act_and_wait(|ui| ui.chord(&toggle_fill), &[NEW_TITLE_PLACE])
        .map(drop)
}

fn show_attention(ui: &mut UiSession) -> Result<(), String> {
    let look = light();
    ui.act_and_wait(|ui| ui.key("f6"), &["bar: widget workspace-2-dot"])?;
    let dot = ui.widget("workspace-2-dot")?;
    let image = ui.shot("menu-bar-attention-active")?;
    check_icon(&Screen::new(&image, &look), dot, Role::OnAccent)?;
    go_to_workspace_1(ui)?;
    let image = ui.shot("menu-bar-attention")?;
    check_icon(&Screen::new(&image, &look), dot, Role::InfoText)
}

fn select_the_dark_theme(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(|ui| ui.key("f7"), &[NEW_LAYOUT_LABEL_PLACE])?;
    check_bar(ui, &Look::built_in(Base::Dark), "menu-bar-dark")
}

fn select_a_large_bar_with_moved_items(ui: &mut UiSession) -> Result<(), String> {
    let look = light().with_scale(Scale::Percent200);
    let row_height = look.length(Length::SizeRow);
    let bar = DEFAULT_SCREEN.rows(0..row_height);
    let launcher = bar.last_columns(row_height);
    let markers = [
        format!("bar: widget bar {bar}"),
        format!("bar: widget launcher {launcher}"),
        "bar: widget clock x=0".to_owned(),
    ];
    ui.act_and_wait(|ui| ui.key("f8"), &markers)?;
    let image = ui.shot("menu-bar-changed")?;
    let screen = Screen::new(&image, &look);
    let clock = ui.widget("clock")?;
    let line = bottom(clock, 2 * length(Length::LineWidth));
    probe.fill(line, color(Base::Light, Role::Border))?;
    let below = Rect {
        y: row as i32,
        height: 2 * length(Length::GapWindow),
        ..clock
    };
    if probe.count(below, color(Base::Light, Role::SurfaceRaised)) != 0 {
        return Err("the bar is higher than its row".to_owned());
    }
    if probe.count(below, color(Base::Light, Role::Surface)) != 0 {
        return Err("a window is below the bar without a gap".to_owned());
    }
    Ok(())
}

fn check_no_failure(ui: &mut UiSession) -> Result<(), String> {
    match ui.transcript().iter().find(|line| line.contains("FAIL")) {
        Some(line) => Err(format!("unexpected line {line:?}")),
        None => Ok(()),
    }
}

#[test]
fn a_user_uses_the_menu_bar_with_the_mouse_and_the_keyboard() {
    UiRun::new("menu-bar", host_env!())
        .run(|ui| {
            open_a_window_on_each_workspace(ui)?;
            move_pointer_away_from_the_bar(ui)?;
            check_bar(ui, &light(), "menu-bar-light")?;
            go_to_a_workspace_with_the_mouse(ui)?;
            select_a_layout_with_the_mouse(ui)?;
            select_a_layout_with_the_keyboard(ui)?;
            look_at_the_disabled_volume(ui)?;
            go_to_a_workspace_with_the_keyboard(ui)?;
            activate_each_system_client(ui)?;
            fill_the_workspace(ui)?;
            show_attention(ui)?;
            select_the_dark_theme(ui)?;
            select_a_large_bar_with_moved_items(ui)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
