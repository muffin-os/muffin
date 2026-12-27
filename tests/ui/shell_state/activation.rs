use shell_common::{BAR, LAUNCHER, NOTIFICATION, ONE, SHEET, TWO, launcher_action};
use shell_steps::{
    WorkspaceCell, focus_the_bar, move_focus_with_esc, only_window_content, overlay_key,
    wait_for_first_window_and_layers, wait_for_focus_state, window_key,
};
use test_support::host_env;
use test_support::ui::{DEFAULT_SCREEN, MouseButton, UiRun, UiSession};
use wm_steps::{
    activated_line, any_surface_line, any_text_line, focus_line, focus_moves, hidden_line,
    key_and_wait, menu_closed_line, menu_open_lines, move_above, press_shortcut, shortcut,
    shortcut_and_wait, surface_line, text_line,
};

const NO_SURFACE_IN_TIME: &str = "does not appear for the keys";
const NO_WINDOW_IN_TIME: &str = "compositor: no new window opens for the keys";
const NOTIFICATION_SHOWN: &str = "compositor: layer notification shown";
const LAUNCHER_HIDDEN: &str = "compositor: layer launcher hidden";

fn call_and_type_immediately(
    ui: &mut UiSession,
    shortcut_key: &str,
    text: &str,
    markers: &[String],
) -> Result<usize, String> {
    ui.act_and_wait(
        |ui| {
            press_shortcut(ui, &[shortcut_key])?;
            ui.type_text(text)
        },
        markers,
    )
}

fn check_no_lines(ui: &mut UiSession, line_index: usize, markers: &[&str]) -> Result<(), String> {
    markers
        .iter()
        .try_for_each(|marker| ui.check_no_line(line_index, marker))
}

fn the_launcher_gets_the_text_from_before_it_appears(ui: &mut UiSession) -> Result<(), String> {
    let [lost, got] = focus_moves(ONE, LAUNCHER);
    let line_index = call_and_type_immediately(
        ui,
        shortcut::OPEN_LAUNCHER,
        "abc",
        &[
            activated_line(LAUNCHER, None),
            lost,
            got,
            text_line(LAUNCHER, "abc"),
        ],
    )?;
    check_no_lines(ui, line_index, &[&any_text_line(ONE), NO_SURFACE_IN_TIME])?;
    move_focus_with_esc(ui, LAUNCHER, ONE)
}

fn the_window_gets_the_text_when_no_surface_appears(ui: &mut UiSession) -> Result<(), String> {
    let line_index = call_and_type_immediately(
        ui,
        shortcut::FOCUS_NOTIFICATION,
        "d",
        &[activated_line(NOTIFICATION, None), text_line(ONE, "d")],
    )?;
    ui.act_and_wait(
        |ui| {
            ui.key(window_key::CALL_LAUNCHER_THAT_REFUSES)?;
            ui.type_text("e")
        },
        &[
            activated_line(LAUNCHER, Some(launcher_action::REFUSE)),
            text_line(ONE, "de"),
        ],
    )?;
    ui.check_no_line(line_index, NO_SURFACE_IN_TIME)
}

fn the_bar_gets_the_text_when_it_had_the_keyboard(ui: &mut UiSession) -> Result<(), String> {
    focus_the_bar(ui, ONE)?;
    let line_index = call_and_type_immediately(
        ui,
        shortcut::FOCUS_NOTIFICATION,
        "x",
        &[activated_line(NOTIFICATION, None), text_line(BAR, "x")],
    )?;
    check_no_lines(
        ui,
        line_index,
        &[&focus_line(BAR, false), NO_SURFACE_IN_TIME],
    )?;
    move_focus_with_esc(ui, BAR, ONE)
}

fn the_window_gets_the_text_when_the_launcher_does_not_answer(
    ui: &mut UiSession,
) -> Result<(), String> {
    let ignored = activated_line(LAUNCHER, Some(launcher_action::IGNORE));
    let line_index = key_and_wait(ui, window_key::CALL_LAUNCHER_THAT_IGNORES, &[ignored])?;
    ui.type_text("f")?;
    ui.wait_for_lines(line_index, &[NO_SURFACE_IN_TIME, &text_line(ONE, "def")])
}

fn open_menu(ui: &mut UiSession) -> Result<(), String> {
    key_and_wait(ui, window_key::OPEN_MENU, &menu_open_lines(ONE)).map(drop)
}

fn the_menu_closes_for_the_launcher(ui: &mut UiSession) -> Result<(), String> {
    open_menu(ui)?;
    let line_index = call_and_type_immediately(
        ui,
        shortcut::OPEN_LAUNCHER,
        "f",
        &[
            menu_closed_line(ONE),
            focus_line(ONE, false),
            text_line(LAUNCHER, "abcf"),
        ],
    )?;
    ui.check_no_line(line_index, &any_text_line(ONE))?;
    move_focus_with_esc(ui, LAUNCHER, ONE)
}

fn the_menu_closes_for_the_bar(ui: &mut UiSession) -> Result<(), String> {
    open_menu(ui)?;
    let [lost, got] = focus_moves(ONE, BAR);
    shortcut_and_wait(
        ui,
        &[shortcut::FOCUS_MENU_BAR],
        &[activated_line(BAR, None), menu_closed_line(ONE), lost, got],
    )?;
    move_focus_with_esc(ui, BAR, ONE)
}

fn no_window_gets_the_keyboard_between_two_overlays(ui: &mut UiSession) -> Result<(), String> {
    let [lost, got] = focus_moves(ONE, SHEET);
    let line_index = shortcut_and_wait(
        ui,
        &[shortcut::SHOW_SHORTCUT_SHEET],
        &[activated_line(SHEET, None), lost, got],
    )?;
    shortcut_and_wait(
        ui,
        &[shortcut::FOCUS_MENU_BAR],
        &[hidden_line(SHEET), focus_line(BAR, true)],
    )?;
    shortcut_and_wait(ui, &[shortcut::OPEN_LAUNCHER], &focus_moves(BAR, LAUNCHER))?;
    ui.check_no_line(line_index, &focus_line(ONE, true))?;
    move_focus_with_esc(ui, LAUNCHER, BAR)
}

fn focus_window_gives_the_keyboard_to_the_window_and_not_to_the_bar(
    ui: &mut UiSession,
) -> Result<(), String> {
    shortcut_and_wait(ui, &[shortcut::OPEN_LAUNCHER], &focus_moves(BAR, LAUNCHER))?;
    let line_index = key_and_wait(ui, "ret", &[hidden_line(LAUNCHER), focus_line(ONE, true)])?;
    ui.check_no_line(line_index, &focus_line(BAR, true))
}

fn the_sheet_hides_when_a_press_on_a_cell_shows_a_workspace(
    ui: &mut UiSession,
) -> Result<(), String> {
    shortcut_and_wait(
        ui,
        &[shortcut::SHOW_SHORTCUT_SHEET],
        &focus_moves(ONE, SHEET),
    )?;
    ui.act_and_wait(
        |ui| ui.click_widget(WorkspaceCell::First.name()),
        &[hidden_line(SHEET), focus_line(ONE, true)],
    )?;
    Ok(())
}

fn a_notification_gets_the_keyboard_only_with_its_shortcut(
    ui: &mut UiSession,
) -> Result<(), String> {
    let line_index = key_and_wait(
        ui,
        window_key::ADD_NOTIFICATION,
        &[NOTIFICATION_SHOWN.to_owned()],
    )?;
    ui.type_text("g")?;
    ui.wait_for_lines(line_index, &[text_line(ONE, "defg")])?;
    ui.check_no_line(line_index, &focus_line(NOTIFICATION, true))?;
    let [lost, got] = focus_moves(ONE, NOTIFICATION);
    shortcut_and_wait(
        ui,
        &[shortcut::FOCUS_NOTIFICATION],
        &[activated_line(NOTIFICATION, None), lost, got],
    )?;
    ui.act_and_wait(
        |ui| ui.click_widget(WorkspaceCell::First.name()),
        &focus_moves(NOTIFICATION, ONE),
    )?;
    Ok(())
}

fn the_bar_gets_the_keyboard_back_from_a_notification(ui: &mut UiSession) -> Result<(), String> {
    focus_the_bar(ui, ONE)?;
    let line_index = shortcut_and_wait(
        ui,
        &[shortcut::FOCUS_NOTIFICATION],
        &focus_moves(BAR, NOTIFICATION),
    )?;
    move_focus_with_esc(ui, NOTIFICATION, BAR)?;
    ui.check_no_line(line_index, &focus_line(ONE, true))?;
    move_focus_with_esc(ui, BAR, ONE)
}

fn a_hidden_notification_appears_and_takes_the_keyboard_from_a_menu(
    ui: &mut UiSession,
) -> Result<(), String> {
    open_menu(ui)?;
    let [lost, got] = focus_moves(ONE, NOTIFICATION);
    shortcut_and_wait(
        ui,
        &[shortcut::FOCUS_NOTIFICATION],
        &[menu_closed_line(ONE), lost, got],
    )?;
    move_focus_with_esc(ui, NOTIFICATION, ONE)
}

fn the_shortcut_of_the_bar_ends_the_full_screen(ui: &mut UiSession) -> Result<(), String> {
    key_and_wait(
        ui,
        window_key::TOGGLE_FULL_SCREEN,
        &[surface_line(ONE, DEFAULT_SCREEN)],
    )?;
    let [lost, got] = focus_moves(ONE, BAR);
    shortcut_and_wait(
        ui,
        &[shortcut::FOCUS_MENU_BAR],
        &[
            surface_line(ONE, only_window_content()),
            activated_line(BAR, None),
            lost,
            got,
        ],
    )?;
    move_focus_with_esc(ui, BAR, ONE)
}

fn open_launcher_and_press(
    ui: &mut UiSession,
    focused_window: &str,
    qcode: &str,
) -> Result<usize, String> {
    shortcut_and_wait(
        ui,
        &[shortcut::OPEN_LAUNCHER],
        &focus_moves(focused_window, LAUNCHER),
    )?;
    key_and_wait(ui, qcode, &[LAUNCHER_HIDDEN.to_owned()])
}

fn move_focus_back_with_esc(
    ui: &mut UiSession,
    layer_client: &str,
    window: &str,
) -> Result<(), String> {
    // The window gets the keyboard for a short time between the launcher and the surface.
    wait_for_focus_state(ui, window, false)?;
    move_focus_with_esc(ui, layer_client, window)
}

fn the_new_window_gets_the_text_from_before_it_opens(ui: &mut UiSession) -> Result<(), String> {
    let line_index = open_launcher_and_press(ui, ONE, overlay_key::START_PROGRAM_LATE)?;
    ui.type_text("gh")?;
    ui.wait_for_lines(
        line_index,
        &[
            focus_line(TWO, true),
            text_line(TWO, "gh"),
            any_surface_line(ONE),
        ],
    )?;
    check_no_lines(ui, line_index, &[&any_text_line(ONE), NO_WINDOW_IN_TIME])
}

fn the_focused_window_gets_the_text_when_no_window_opens(ui: &mut UiSession) -> Result<(), String> {
    let line_index = open_launcher_and_press(ui, TWO, overlay_key::START_NOTHING)?;
    ui.type_text("i")?;
    ui.wait_for_lines(line_index, &[NO_WINDOW_IN_TIME, &text_line(TWO, "ghi")])
}

fn a_shortcut_ends_the_wait_for_a_window(ui: &mut UiSession) -> Result<(), String> {
    let line_index = open_launcher_and_press(ui, TWO, overlay_key::START_NOTHING)?;
    ui.type_text("j")?;
    shortcut_and_wait(
        ui,
        &[shortcut::OPEN_LAUNCHER],
        &[text_line(TWO, "ghij"), focus_line(LAUNCHER, true)],
    )?;
    move_focus_back_with_esc(ui, LAUNCHER, TWO)?;
    ui.check_no_line(line_index, NO_WINDOW_IN_TIME)
}

fn a_request_of_a_client_ends_the_wait_for_a_window(ui: &mut UiSession) -> Result<(), String> {
    for (qcode, text, receiver_line) in [
        (overlay_key::FOCUS_WINDOW, "k", text_line(TWO, "ghijk")),
        (
            overlay_key::GO_TO_ACTIVE_WORKSPACE,
            "l",
            text_line(TWO, "ghijkl"),
        ),
        (overlay_key::CALL_BAR, "m", any_text_line(BAR)),
    ] {
        let line_index = open_launcher_and_press(ui, TWO, qcode)?;
        ui.type_text(text)?;
        ui.wait_for_lines(line_index, &[receiver_line])
            .and_then(|()| ui.check_no_line(line_index, NO_WINDOW_IN_TIME))
            .map_err(|e| format!("{qcode}: {e}"))?;
    }
    move_focus_back_with_esc(ui, BAR, TWO)
}

fn a_press_of_the_mouse_ends_the_wait_for_a_window(ui: &mut UiSession) -> Result<(), String> {
    move_above(ui, ONE)?;
    let line_index = open_launcher_and_press(ui, TWO, overlay_key::START_NOTHING)?;
    ui.type_text("n")?;
    ui.act_and_wait(
        |ui| ui.click(MouseButton::Left),
        &[text_line(TWO, "ghijkln"), focus_line(ONE, true)],
    )?;
    ui.check_no_line(line_index, NO_WINDOW_IN_TIME)
}

fn a_surface_that_appears_gets_the_text_instead_of_a_new_window(
    ui: &mut UiSession,
    qcode: &str,
    text: &str,
    layer_client: &str,
) -> Result<(), String> {
    let line_index = open_launcher_and_press(ui, ONE, qcode)?;
    ui.type_text(text)?;
    ui.wait_for_lines(line_index, &[any_text_line(layer_client)])?;
    check_no_lines(
        ui,
        line_index,
        &[NO_WINDOW_IN_TIME, &any_text_line(ONE), &any_text_line(TWO)],
    )?;
    move_focus_back_with_esc(ui, layer_client, ONE)
}

fn the_new_window_gets_the_text_when_a_notification_appears_by_itself(
    ui: &mut UiSession,
) -> Result<(), String> {
    let line_index =
        open_launcher_and_press(ui, ONE, overlay_key::SHOW_NOTIFICATION_BEFORE_NEW_WINDOW)?;
    ui.type_text("z")?;
    ui.wait_for_lines(
        line_index,
        &[
            NOTIFICATION_SHOWN,
            &focus_line(TWO, true),
            &text_line(TWO, "z"),
        ],
    )?;
    check_no_lines(
        ui,
        line_index,
        &[
            NO_WINDOW_IN_TIME,
            &any_text_line(ONE),
            &focus_line(NOTIFICATION, true),
        ],
    )
}

#[test]
fn the_typed_text_goes_to_the_surface_or_the_window_that_the_user_calls() {
    UiRun::new("activation", host_env!())
        .run(|ui| {
            wait_for_first_window_and_layers(ui, &[BAR, LAUNCHER, NOTIFICATION, SHEET])?;
            the_launcher_gets_the_text_from_before_it_appears(ui)?;
            the_window_gets_the_text_when_no_surface_appears(ui)?;
            the_bar_gets_the_text_when_it_had_the_keyboard(ui)?;
            the_window_gets_the_text_when_the_launcher_does_not_answer(ui)?;
            the_menu_closes_for_the_launcher(ui)?;
            the_menu_closes_for_the_bar(ui)?;
            no_window_gets_the_keyboard_between_two_overlays(ui)?;
            focus_window_gives_the_keyboard_to_the_window_and_not_to_the_bar(ui)?;
            the_sheet_hides_when_a_press_on_a_cell_shows_a_workspace(ui)?;
            a_notification_gets_the_keyboard_only_with_its_shortcut(ui)?;
            the_bar_gets_the_keyboard_back_from_a_notification(ui)?;
            a_hidden_notification_appears_and_takes_the_keyboard_from_a_menu(ui)?;
            the_shortcut_of_the_bar_ends_the_full_screen(ui)?;
            the_new_window_gets_the_text_from_before_it_opens(ui)?;
            the_focused_window_gets_the_text_when_no_window_opens(ui)?;
            a_shortcut_ends_the_wait_for_a_window(ui)?;
            a_request_of_a_client_ends_the_wait_for_a_window(ui)?;
            a_press_of_the_mouse_ends_the_wait_for_a_window(ui)?;
            for (qcode, text, layer_client) in [
                (overlay_key::SHOW_AGAIN, "y", LAUNCHER),
                (overlay_key::CALL_LAUNCHER, "y", LAUNCHER),
                (overlay_key::SHOW_NOTIFICATION_LATE, "o", NOTIFICATION),
            ] {
                a_surface_that_appears_gets_the_text_instead_of_a_new_window(
                    ui,
                    qcode,
                    text,
                    layer_client,
                )
                .map_err(|e| format!("{qcode}: {e}"))?;
            }
            the_new_window_gets_the_text_when_a_notification_appears_by_itself(ui)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
