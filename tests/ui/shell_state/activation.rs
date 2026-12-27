use shell_common::{BAR, LAUNCHER, NOTIFICATION, ONE, SHEET, TWO, launcher_action};
use shell_steps::{
    BAR, NOTIFICATION, ONE, SCREEN, TWO, after, check_absent, focus_line, key, only_window,
    place_line, shortcut, wait_for_all, wait_for_clients,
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
        &[
            activated_line(LAUNCHER),
            focus_line(LAUNCHER, true),
            text_line(LAUNCHER, "abc"),
        ],
    )?;
    check_absent(ui, line_count, &text_line(ONE, ""))?;
    check_absent(ui, line_count, TOO_LATE)?;
    press_esc(ui, LAUNCHER)
}

/// The notification has nothing to show and gives the keyboard back, and the launcher refuses
/// an activation. The window gets the text before the longest wait ends. When the bar had the
/// keyboard, the bar gets the text.
fn type_after_a_client_shows_nothing(ui: &mut UiSession) -> Result<(), String> {
    let line_count = after(
        ui,
        |ui| {
            ui.chord(&["meta_l", "n"])?;
            ui.type_text("d")
        },
        &[activated_line(NOTIFICATION), text_line(ONE, "d")],
    )?;
    let refused = format!("{LAUNCHER}: activated action=Some(\"refuse\")");
    after(
        ui,
        |ui| {
            ui.key("f11")?;
            ui.type_text("e")
        },
        &[refused, text_line(ONE, "de")],
    )?;

    shortcut(ui, &["b"], &[focus_line(BAR, true)])?;
    let bar_line_count = after(
        ui,
        |ui| {
            ui.chord(&["meta_l", "n"])?;
            ui.type_text("x")
        },
        &[activated_line(NOTIFICATION), text_line(BAR, "x")],
    )?;
    check_absent(ui, bar_line_count, &focus_line(BAR, false))?;
    check_absent(ui, line_count, TOO_LATE)?;
    press_esc(ui, BAR)
}

/// The launcher does not answer the activation, so the window gets the text after some time.
fn type_after_a_client_gives_no_answer(ui: &mut UiSession) -> Result<(), String> {
    let ignored = format!("{LAUNCHER}: activated action=Some(\"ignore\")");
    let line_count = key(ui, "f10", &[ignored])?;
    ui.type_text("f")?;
    wait_for_all(
        ui,
        line_count,
        &[TOO_LATE.to_owned(), text_line(ONE, "def")],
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
        &[closed.clone(), text_line(LAUNCHER, "abcf")],
    )?;
    ui.check_no_line(line_index, &any_text_line(ONE))?;
    move_focus_with_esc(ui, LAUNCHER, ONE)
}

fn the_menu_closes_for_the_bar(ui: &mut UiSession) -> Result<(), String> {
    open_menu(ui)?;
    let [lost, got] = focus_moves(ONE, BAR);
    shortcut_and_wait(
        ui,
        &["b"],
        &[activated_line(BAR), closed, focus_line(BAR, true)],
    )?;
    move_focus_with_esc(ui, BAR, ONE)
}

/// The keyboard goes from one overlay to the next one, and no window gets it in between.
fn go_through_the_overlays(ui: &mut UiSession) -> Result<(), String> {
    let line_count = shortcut(
        ui,
        &["slash"],
        &[
            activated_line(SHEET),
            focus_line(ONE, false),
            focus_line(SHEET, true),
        ],
    )?;
    shortcut(ui, &["b"], &[hidden_line(SHEET), focus_line(BAR, true)])?;
    shortcut(
        ui,
        &["spc"],
        &[focus_line(BAR, false), focus_line(LAUNCHER, true)],
    )?;
    check_absent(ui, line_count, &focus_line(ONE, true))?;
    // The bar had the keyboard before the launcher.
    let back = [focus_line(LAUNCHER, false), focus_line(BAR, true)];
    key(ui, "esc", &back)?;

    // The command `FocusWindow` gives the keyboard to the window, although the bar had it
    // before the launcher.
    shortcut(ui, &["spc"], &[focus_line(LAUNCHER, true)])?;
    let line_count = key(ui, "ret", &[hidden_line(LAUNCHER), focus_line(ONE, true)])?;
    check_absent(ui, line_count, &focus_line(BAR, true))
}

/// A press on a workspace cell shows the workspace, so the sheet above it hides.
fn press_a_cell_while_the_sheet_is_open(ui: &mut UiSession) -> Result<(), String> {
    shortcut(ui, &["slash"], &[focus_line(SHEET, true)])?;
    let cell = ui.widget("cell-1")?;
    ui.move_to(cell.center())?;
    let shown = [hidden_line(SHEET), focus_line(ONE, true)];
    after(ui, |ui| ui.click(MouseButton::Left), &shown)?;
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
    // The focused window has the focus again when its workspace appears.
    let cell = ui.widget("cell-1")?;
    ui.move_to(cell.center())?;
    let back = [focus_line(NOTIFICATION, false), focus_line(ONE, true)];
    after(ui, |ui| ui.click(MouseButton::Left), &back)?;

    // The bar had the keyboard before the notification.
    shortcut(ui, &["b"], &[focus_line(BAR, true)])?;
    let line_count = shortcut(
        ui,
        &["n"],
        &[focus_line(BAR, false), focus_line(NOTIFICATION, true)],
    )?;
    let back = [focus_line(NOTIFICATION, false), focus_line(BAR, true)];
    key(ui, "esc", &back)?;
    check_absent(ui, line_count, &focus_line(ONE, true))?;
    press_esc(ui, BAR)?;

    // The notification is hidden now. It takes the keyboard from a menu when it appears.
    open_menu(ui)?;
    shortcut(
        ui,
        &["n"],
        &[
            format!("{ONE}: menu closed by the compositor"),
            focus_line(NOTIFICATION, true),
        ],
    )?;
    press_esc(ui, NOTIFICATION)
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

/// Opens the launcher and presses `qcode` there. The launcher then expects a new window and
/// hides.
fn expect_a_window(ui: &mut UiSession, qcode: &str) -> Result<usize, String> {
    shortcut(ui, &["spc"], &[focus_line(LAUNCHER, true)])?;
    key(ui, qcode, &["compositor: layer launcher hidden".to_owned()])
}

/// The launcher starts a program. The new window gets the text that the user types before it
/// opens. `ONE` had the focus before the launcher, and it gets no text.
fn type_before_a_new_window_opens(ui: &mut UiSession) -> Result<(), String> {
    let line_count = expect_a_window(ui, "f5")?;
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

/// The launcher expects a window, but it starts no program, so no window opens. The window with
/// the focus gets the text after some time. A shortcut and a press of the mouse do not wait,
/// and the window gets the text before them. A command of a client also ends the wait.
fn type_when_no_window_opens(ui: &mut UiSession) -> Result<(), String> {
    let line_count = expect_a_window(ui, "f6")?;
    ui.type_text("i")?;
    ui.wait_for_lines(line_index, &[NO_WINDOW_IN_TIME, &text_line(TWO, "ghi")])
}

    let line_count = expect_a_window(ui, "f6")?;
    ui.type_text("j")?;
    let launcher = [text_line(TWO, "ghij"), focus_line(LAUNCHER, true)];
    shortcut(ui, &["spc"], &launcher)?;
    key(ui, "esc", &[focus_line(TWO, true)])?;
    check_absent(ui, line_count, NO_WINDOW)?;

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
        let line_count = expect_a_window(ui, qcode)?;
        ui.type_text(text)?;
        ui.wait_for_lines(line_index, &[receiver_line])
            .and_then(|()| ui.check_no_line(line_index, NO_WINDOW_IN_TIME))
            .map_err(|e| format!("{qcode}: {e}"))?;
    }
    key(ui, "esc", &[focus_line(BAR, false), focus_line(TWO, true)])?;

    let first = ui.widget(ONE)?;
    ui.move_to(first.center())?;
    let line_count = expect_a_window(ui, "f6")?;
    ui.type_text("n")?;
    ui.act_and_wait(
        |ui| ui.click(MouseButton::Left),
        &[text_line(TWO, "ghijkln"), focus_line(ONE, true)],
    )?;
    ui.check_no_line(line_index, NO_WINDOW_IN_TIME)
}

/// The launcher appears again while the keys wait for a new window. It gets the text and does
/// not wait. With `F11`, the keys waited for the launcher before.
fn type_when_the_launcher_appears_again(ui: &mut UiSession) -> Result<(), String> {
    for qcode in ["f10", "f11"] {
        let line_count = expect_a_window(ui, qcode)?;
        ui.type_text("y")?;
        wait_for_all(ui, line_count, &[text_line(LAUNCHER, "")])?;
        for line in [NO_WINDOW, &text_line(ONE, ""), &text_line(TWO, "")] {
            check_absent(ui, line_count, line).map_err(|e| format!("{qcode}: {e}"))?;
        }
        key(ui, "esc", &[focus_line(LAUNCHER, false)])?;
    }
    Ok(())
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
            for (launch_key, text, surface) in [
                (launch_key::SHOW_AGAIN, "y", LAUNCHER),
                (launch_key::CALL_LAUNCHER, "y", LAUNCHER),
                (launch_key::SHOW_NOTIFICATION_LATE, "o", NOTIFICATION),
            ] {
                a_surface_that_appears_gets_the_text_instead_of_a_new_window(
                    ui, launch_key, text, surface,
                )
                .map_err(|e| format!("{launch_key}: {e}"))?;
            }
            the_new_window_gets_the_text_when_a_notification_appears_by_itself(ui)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
