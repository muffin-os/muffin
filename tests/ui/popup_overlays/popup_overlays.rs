use muffin_theme::{Base, Length, Role};
use test_look::{ANTIALIASED_TOLERANCE, Look, Screen, check_shot};
use test_support::screen::{Rect, ScreenProbe};
use test_support::ui::{DEFAULT_SCREEN, MouseButton, UiRun, UiSession};
use test_support::vnc::Image;
use test_support::{check_eq, host_env};

const LIST_ROW_COUNT: u32 = 3;

fn check_text_box(screen: &Screen, place: Rect, fill: Role) -> Result<(), String> {
    let look = screen.look;
    let line_width = look.length(Length::LineWidth);
    let before_text = place
        .shrink(line_width)
        .columns(0..look.length(Length::Space4));
    screen.check_fill(before_text, fill)?;
    screen
        .find_ink(place, Role::Text, ANTIALIASED_TOLERANCE)
        .map(drop)
}

fn wait_for_list(ui: &mut UiSession) -> Result<Rect, String> {
    ui.wait_for("opened list")?;
    ui.wait_for("widget list")?;
    ui.widget("list")
}

fn wait_for_selection(ui: &mut UiSession, label: &str) -> Result<(), String> {
    ui.wait_for(&format!("selected {label}"))?;
    ui.wait_for_closed_popups()
}

fn move_pointer_to_size(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let size = ui.widget("Size")?;
    ui.move_to(look.pointer_at_right_end(size))
}

fn open_list_with_click(ui: &mut UiSession, look: &Look) -> Result<Rect, String> {
    move_pointer_to_size(ui, look)?;
    ui.click(MouseButton::Left)?;
    wait_for_list(ui)
}

fn press_size_and_wait_for_list(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    move_pointer_to_size(ui, look)?;
    ui.press(MouseButton::Left)?;
    wait_for_list(ui).map(drop)
}

fn select_with_one_press(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    press_size_and_wait_for_list(ui, look)?;
    let medium = ui.widget("Medium")?;
    ui.move_to(medium.center())?;
    ui.release(MouseButton::Left)?;
    wait_for_selection(ui, "Medium")
}

fn select_in_submenu_with_one_press(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    press_size_and_wait_for_list(ui, look)?;
    let more = ui.widget("More")?;
    ui.move_to(more.center())?;
    ui.wait_for("widget submenu")?;
    let [submenu, huge] = ui.widgets(["submenu", "Huge"])?;
    check_eq(
        "corner of the submenu",
        submenu.top_left(),
        (more.x_end(), more.y),
    )?;
    ui.move_to(huge.center())?;
    ui.release(MouseButton::Left)?;
    wait_for_selection(ui, "Huge")
}

fn select_with_keys(ui: &mut UiSession) -> Result<(), String> {
    ui.key("tab")?;
    ui.wait_for("focus Size=true")?;
    ui.key("spc")?;
    wait_for_list(ui)?;
    ui.wait_for("focus Size=false")?;
    ui.key("down")?;
    ui.key("down")?;
    ui.wait_for("widget submenu")?;
    ui.key("esc")?;
    ui.wait_for("closed submenu")?;
    ui.key("up")?;
    ui.key("ret")?;
    wait_for_selection(ui, "Medium")?;
    ui.wait_for("focus Size=true")
}

fn close_list_with_escape(ui: &mut UiSession) -> Result<(), String> {
    ui.key("spc")?;
    wait_for_list(ui)?;
    ui.key("esc")?;
    ui.wait_for("closed list")?;
    ui.wait_for_closed_popups()?;
    ui.wait_for("focus Size=true")
}

fn check_list_below_bar(ui: &mut UiSession, look: &Look, list: Rect) -> Result<(), String> {
    let height = LIST_ROW_COUNT * look.length(Length::SizeRow);
    let expected = ui
        .widget("Size")?
        .rows_below(0..height)
        .columns(0..list.width);
    check_eq("place of the list", list, expected)?;
    // `Small` is the current row and has the accent, so we examine the other rows.
    let widgets = ["Medium", "More"];
    check_shot(ui, "popup-list-open", look, widgets, |screen, rows| {
        screen.check_outline(list, Role::BorderStrong)?;
        rows.into_iter()
            .try_for_each(|row| check_text_box(screen, row, Role::SurfaceRaised))
    })
}

fn close_list_with_press_outside(ui: &mut UiSession) -> Result<(), String> {
    ui.click_widget("Help")?;
    ui.wait_for("closed list")?;
    ui.wait_for("focus Size=true")
}

fn check_screen_below_closed_list(
    ui: &mut UiSession,
    look: &Look,
    list: Rect,
    before: &Image,
) -> Result<(), String> {
    move_pointer_to_size(ui, look)?;
    let before = ScreenProbe::new(before);
    check_shot(ui, "popup-closed", look, ["Size"], |screen, [size]| {
        for point in [list.top_left(), list.center(), list.last_pixel()] {
            let below = before
                .color_at(point)
                .ok_or("the list is not on the screen")?;
            screen.probe.pixel(point, below)?;
        }
        screen.check_inner_focus_ring(size, Role::AccentBorder)
    })
}

fn open_list_and_close_it_with_press_outside(
    ui: &mut UiSession,
    look: &Look,
) -> Result<(), String> {
    move_pointer_to_size(ui, look)?;
    let before = ui.shot("popup-closed-before")?;
    let list = open_list_with_click(ui, look)?;
    check_list_below_bar(ui, look, list)?;
    close_list_with_press_outside(ui)?;
    check_screen_below_closed_list(ui, look, list, &before)?;
    let activation_count = ui.count_lines_with("activated Help");
    check_eq("activations by the press outside", activation_count, 0)
}

fn check_tooltip(ui: &mut UiSession, name: &str, look: &Look, tooltip: Rect) -> Result<(), String> {
    check_shot(ui, name, look, [], |screen, []| {
        screen.check_outline(tooltip, Role::BorderStrong)?;
        check_text_box(screen, tooltip, Role::SurfaceSunken)
    })
}

fn hover_help(ui: &mut UiSession, look: &Look) -> Result<[Rect; 2], String> {
    let help = ui.widget("Help")?;
    ui.move_to(look.pointer_at_right_end(help))?;
    ui.wait_for("widget tooltip")?;
    ui.widgets(["Help", "tooltip"])
}

fn check_tooltip_below_bar(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let [help, tooltip] = hover_help(ui, look)?;
    look.check_tooltip_below(help, tooltip)?;
    check_tooltip(ui, "popup-tooltip-below", look, tooltip)
}

fn move_bar_to_bottom(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(|ui| ui.click_widget("Move"), &["widget Help"])?;
    let help = ui.widget("Help")?;
    check_eq("bottom of the bar", help.y_end(), DEFAULT_SCREEN.y_end())
}

fn check_tooltip_above_bar(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let [help, tooltip] = hover_help(ui, look)?;
    let expected_bottom = help.y - look.length(Length::Space4) as i32;
    check_eq(
        "bottom left corner of the tooltip",
        (tooltip.x, tooltip.y_end()),
        (help.x, expected_bottom),
    )?;
    check_tooltip(ui, "popup-tooltip-above", look, tooltip)
}

fn check_list_above_bar(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let list = open_list_with_click(ui, look)?;
    let size = ui.widget("Size")?;
    check_eq(
        "bottom left corner of the list",
        (list.x, list.y_end()),
        size.top_left(),
    )
}

#[test]
fn lists_and_tooltips_extend_out_of_a_bar_and_stay_on_the_screen() {
    UiRun::new("popup_overlays", host_env!())
        .run(|ui| {
            ui.wait_for("popup-overlays: ready")?;
            let look = Look::built_in(Base::Light);
            select_with_one_press(ui, &look)?;
            select_in_submenu_with_one_press(ui, &look)?;
            select_with_keys(ui)?;
            close_list_with_escape(ui)?;
            open_list_and_close_it_with_press_outside(ui, &look)?;
            check_tooltip_below_bar(ui, &look)?;
            move_bar_to_bottom(ui)?;
            check_tooltip_above_bar(ui, &look)?;
            check_list_above_bar(ui, &look)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
