use muffin_theme::{Focus, Length, Role};
use shell_common::{
    BAR, NOTIFICATION, NOTIFICATION_COUNT_STATUS_KEY, OBSERVER, ONE, TWO, command_id,
};
use shell_steps::{
    WorkspaceCell, bar_key, focus_the_bar, move_focus_with_esc, only_window_content,
    open_the_second_window, wait_for_first_window_and_layers, wait_for_focus_state, window_key,
};
use test_look::check_shot;
use test_support::ui::{DEFAULT_SCREEN, MouseButton, UiRun, UiSession};
use test_support::{check_eq, host_env};
use wm_steps::{
    TEXT_FREE_EDGE, any_client, any_surface_line, any_widget_line, closed_line, focus_line,
    focus_moves, key_and_wait, light, move_above, shortcut, shortcut_and_wait, surface_line,
    text_line, window_fill,
};

const TWO_NEW: &str = "shell-two-new";

// The number of a cell is in its center, so it does not reach these rows at the bottom.
const TEXT_FREE_ROWS_OF_CELL: u32 = 2;

#[derive(Clone, Copy)]
struct Window {
    title: &'static str,
    program: &'static str,
}

const FIRST: Window = Window {
    title: ONE,
    program: ONE,
};
const FIRST_AFTER_WHEEL_TURN: Window = Window {
    title: "shell-one+",
    program: ONE,
};
const SECOND: Window = Window {
    title: TWO,
    program: TWO,
};
const SECOND_NEW: Window = Window {
    title: TWO_NEW,
    program: TWO,
};

fn snapshot_line(workspaces: &str, focused: Window) -> String {
    format!("{} end", snapshot_without_fill(workspaces, focused))
}

fn snapshot_line_with_fill(workspaces: &str, focused: Window, position: &str) -> String {
    let start = snapshot_without_fill(workspaces, focused);
    format!("{start} fill={position} end")
}

fn snapshot_without_fill(workspaces: &str, Window { title, program }: Window) -> String {
    format!(
        "{OBSERVER}: snapshot {workspaces} focused={title} app={program} icon=window \
         commands=[{},{}]",
        command_id::NEW_WINDOW,
        command_id::DISABLED_EXPORT,
    )
}

fn open_two_windows(ui: &mut UiSession) -> Result<(), String> {
    wait_for_first_window_and_layers(ui, &[BAR, NOTIFICATION])?;
    ui.wait_for_lines(0, &[snapshot_line("1*[shell-one]", FIRST)])?;
    open_the_second_window(ui)?;
    ui.wait_for_lines(0, &[snapshot_line("1*[shell-one,shell-two]", SECOND)])
}

fn a_new_title_is_in_the_snapshot(ui: &mut UiSession) -> Result<(), String> {
    move_above(ui, ONE)?;
    // The wheel does not move the focus.
    let renamed = snapshot_line("1*[shell-one+,shell-two]", SECOND);
    ui.act_and_wait(|ui| ui.wheel_down(1), &[renamed])?;
    Ok(())
}

fn the_fill_position_is_in_the_snapshot(ui: &mut UiSession) -> Result<(), String> {
    let workspaces = "1*[shell-one+,shell-two]";
    let filled = snapshot_line_with_fill(workspaces, SECOND, "2 of 2");
    shortcut_and_wait(ui, &[shortcut::FILL_WORKSPACE], &[filled])?;
    shortcut_and_wait(
        ui,
        &[shortcut::FILL_WORKSPACE],
        &[snapshot_line(workspaces, SECOND)],
    )?;
    Ok(())
}

fn a_cell_is_as_high_as_the_bar(ui: &mut UiSession) -> Result<(), String> {
    let cell = ui.widget(WorkspaceCell::First.name())?;
    check_eq(
        "height of a cell",
        cell.height,
        light().length(Length::SizeRow),
    )
}

fn check_only_window_and_cells(
    ui: &mut UiSession,
    shot: &str,
    focus_of_window: Focus,
    active_cell: WorkspaceCell,
) -> Result<(), String> {
    let cells = [active_cell.name(), active_cell.other().name()];
    check_shot(ui, shot, &light(), cells, |screen, [active, other]| {
        let window = only_window_content().last_rows(TEXT_FREE_EDGE);
        screen.check_fill(window, window_fill(focus_of_window))?;
        screen.check_fill(active.last_rows(TEXT_FREE_ROWS_OF_CELL), Role::Accent)?;
        screen.check_fill(other.last_rows(TEXT_FREE_ROWS_OF_CELL), Role::Surface)
    })
}

fn move_the_second_window_to_workspace_two(ui: &mut UiSession) -> Result<(), String> {
    let [lost, got] = focus_moves(TWO, ONE);
    shortcut_and_wait(
        ui,
        &["shift", "2"],
        &[
            snapshot_line("1*[shell-one+] 2[shell-two]", FIRST_AFTER_WHEEL_TURN),
            lost,
            got,
            surface_line(ONE, only_window_content()),
            any_widget_line(BAR, WorkspaceCell::Second.name()),
        ],
    )?;
    check_only_window_and_cells(
        ui,
        "shell-state-two-workspaces",
        Focus::Focused,
        WorkspaceCell::First,
    )
}

fn a_press_on_a_cell_shows_its_workspace_before_the_release(
    ui: &mut UiSession,
) -> Result<(), String> {
    move_above(ui, WorkspaceCell::Second.name())?;
    let [lost, got] = focus_moves(ONE, TWO);
    ui.act_and_wait(
        |ui| ui.press(MouseButton::Left),
        &[
            snapshot_line("1[shell-one+] 2*[shell-two]", SECOND),
            lost,
            got,
        ],
    )?;
    ui.release(MouseButton::Left)?;
    // The cursor must not cover the cell in the screenshot.
    ui.move_to(only_window_content().center())?;
    check_only_window_and_cells(
        ui,
        "shell-state-after-command",
        Focus::Focused,
        WorkspaceCell::Second,
    )
}

fn go_to_workspace_leaves_the_keyboard_at_the_bar(ui: &mut UiSession) -> Result<(), String> {
    focus_the_bar(ui, TWO)?;
    let first_shown = snapshot_line("1*[shell-one+] 2[shell-two]", FIRST_AFTER_WHEEL_TURN);
    let line_index = key_and_wait(ui, bar_key::GO_TO_FIRST_WORKSPACE, &[first_shown])?;
    let second_shown = snapshot_line("1[shell-one+] 2*[shell-two]", SECOND);
    key_and_wait(ui, bar_key::GO_TO_SECOND_WORKSPACE, &[second_shown])?;
    ui.check_no_line(line_index, any_client::FOCUS_LINE)
}

fn focus_window_gives_the_keyboard_to_the_window(ui: &mut UiSession) -> Result<(), String> {
    let [lost, got] = focus_moves(BAR, ONE);
    key_and_wait(
        ui,
        bar_key::FOCUS_WINDOW_ON_HIDDEN_WORKSPACE,
        &[
            snapshot_line("1*[shell-one+] 2[shell-two]", FIRST_AFTER_WHEEL_TURN),
            lost,
            got,
        ],
    )?;
    focus_the_bar(ui, ONE)?;
    let [lost, got] = focus_moves(BAR, TWO);
    key_and_wait(
        ui,
        bar_key::FOCUS_WINDOW_ON_HIDDEN_WORKSPACE,
        &[
            snapshot_line("1[shell-one+] 2*[shell-two]", SECOND),
            lost,
            got,
        ],
    )?;
    Ok(())
}

fn no_other_window_gets_the_keyboard_on_the_way_to_a_full_screen(
    ui: &mut UiSession,
) -> Result<(), String> {
    shortcut_and_wait(ui, &["1"], &focus_moves(TWO, ONE))?;
    key_and_wait(
        ui,
        window_key::TOGGLE_FULL_SCREEN,
        &[surface_line(ONE, DEFAULT_SCREEN)],
    )?;
    shortcut_and_wait(ui, &["2"], &focus_moves(ONE, TWO))?;
    for key in [
        bar_key::GO_TO_FIRST_WORKSPACE,
        bar_key::FOCUS_WINDOW_ON_HIDDEN_WORKSPACE,
    ] {
        focus_the_bar(ui, TWO)?;
        let line_index = key_and_wait(ui, key, &focus_moves(BAR, ONE))?;
        // If the second window got the focus before this shortcut, it has two focus lines.
        shortcut_and_wait(ui, &["2"], &focus_moves(ONE, TWO))?;
        let got_focus = ui.values_after(line_index, &focus_line(TWO, true));
        check_eq(
            &format!("{key}: count of the times that {TWO} got the focus"),
            got_focus.len(),
            1,
        )?;
    }
    Ok(())
}

fn the_full_screen_ends_the_activation_of_the_bar(ui: &mut UiSession) -> Result<(), String> {
    focus_the_bar(ui, TWO)?;
    key_and_wait(ui, bar_key::GO_TO_FIRST_WORKSPACE, &focus_moves(BAR, ONE))?;
    key_and_wait(
        ui,
        window_key::TOGGLE_FULL_SCREEN,
        &[surface_line(ONE, only_window_content())],
    )?;
    key_and_wait(ui, "x", &[text_line(ONE, "x")])?;
    shortcut_and_wait(ui, &["2"], &focus_moves(ONE, TWO))?;
    Ok(())
}

fn command_line_of_any_window(id: &str) -> String {
    format!(": command {id}")
}

fn command_line(window: &str, id: &str) -> String {
    format!("{window}{}", command_line_of_any_window(id))
}

fn a_command_opens_a_window_with_the_focus_and_a_wrong_command_does_nothing(
    ui: &mut UiSession,
) -> Result<(), String> {
    focus_the_bar(ui, TWO)?;
    let sent = format!("{BAR}: sent the commands without an effect");
    let line_index = key_and_wait(ui, bar_key::SEND_COMMANDS_WITHOUT_EFFECT, &[sent])?;
    // The second window never got a key or a press, so only the command can be the input of the
    // user that gives the focus to the new window.
    let [lost, got] = focus_moves(BAR, TWO_NEW);
    key_and_wait(
        ui,
        bar_key::RUN_NEW_WINDOW_COMMAND,
        &[
            command_line(TWO, command_id::NEW_WINDOW),
            lost,
            got,
            any_surface_line(TWO_NEW),
            snapshot_line("1[shell-one+] 2*[shell-two,shell-two-new]", SECOND_NEW),
        ],
    )?;
    for id in [command_id::DISABLED_EXPORT, command_id::UNKNOWN] {
        ui.check_no_line(line_index, &command_line_of_any_window(id))?;
    }
    ui.check_no_line(line_index, any_client::CLOSED_LINE)
}

fn a_window_draws_its_new_size_without_an_input(ui: &mut UiSession) -> Result<(), String> {
    focus_the_bar(ui, TWO_NEW)?;
    let line_index = key_and_wait(
        ui,
        bar_key::CLOSE_VISIBLE_WINDOW_WITHOUT_FOCUS,
        &[
            closed_line(TWO),
            snapshot_line("1[shell-one+] 2*[shell-two-new]", SECOND_NEW),
            surface_line(TWO_NEW, only_window_content()),
        ],
    )?;
    check_only_window_and_cells(
        ui,
        "shell-state-new-size",
        Focus::Unfocused,
        WorkspaceCell::Second,
    )?;
    ui.check_no_line(line_index, any_client::FOCUS_LINE)?;
    move_focus_with_esc(ui, BAR, TWO_NEW)
}

fn close_window_reaches_a_hidden_workspace(ui: &mut UiSession) -> Result<(), String> {
    focus_the_bar(ui, TWO_NEW)?;
    key_and_wait(
        ui,
        bar_key::CLOSE_WINDOW_ON_HIDDEN_WORKSPACE,
        &[
            closed_line(ONE),
            snapshot_line("2*[shell-two-new]", SECOND_NEW),
        ],
    )?;
    move_focus_with_esc(ui, BAR, TWO_NEW)
}

fn notification_count_lines(count: Option<&str>) -> [String; 2] {
    [
        format!("{OBSERVER}: status {NOTIFICATION_COUNT_STATUS_KEY}={count:?}"),
        format!("{BAR}: count={count:?}"),
    ]
}

fn a_hidden_notification_leaves_the_keyboard_at_the_bar(ui: &mut UiSession) -> Result<(), String> {
    focus_the_bar(ui, TWO_NEW)?;
    let line_index = key_and_wait(
        ui,
        bar_key::ADD_NOTIFICATION,
        &notification_count_lines(Some("1")),
    )?;
    ui.check_no_line(line_index, &focus_line(BAR, false))?;
    move_focus_with_esc(ui, BAR, TWO_NEW)
}

fn a_visible_notification_gives_the_keyboard_back_to_the_bar(
    ui: &mut UiSession,
) -> Result<(), String> {
    focus_the_bar(ui, TWO_NEW)?;
    let line_index = key_and_wait(
        ui,
        bar_key::ADD_NOTIFICATION,
        &notification_count_lines(Some("2")),
    )?;
    let got_and_lost = [
        focus_line(NOTIFICATION, true),
        focus_line(NOTIFICATION, false),
    ];
    ui.wait_for_lines(line_index, &got_and_lost)?;
    wait_for_focus_state(ui, BAR, true)?;
    ui.check_no_line(line_index, &focus_line(TWO_NEW, true))
}

fn the_status_value_goes_away_with_its_program(ui: &mut UiSession) -> Result<(), String> {
    key_and_wait(
        ui,
        bar_key::QUIT_NOTIFICATION,
        &notification_count_lines(None),
    )
    .map(drop)
}

#[test]
fn a_system_client_reads_and_changes_the_windows() {
    UiRun::new("shell-state", host_env!())
        .run(|ui| {
            open_two_windows(ui)?;
            a_new_title_is_in_the_snapshot(ui)?;
            the_fill_position_is_in_the_snapshot(ui)?;
            a_cell_is_as_high_as_the_bar(ui)?;
            move_the_second_window_to_workspace_two(ui)?;
            a_press_on_a_cell_shows_its_workspace_before_the_release(ui)?;
            go_to_workspace_leaves_the_keyboard_at_the_bar(ui)?;
            focus_window_gives_the_keyboard_to_the_window(ui)?;
            no_other_window_gets_the_keyboard_on_the_way_to_a_full_screen(ui)?;
            the_full_screen_ends_the_activation_of_the_bar(ui)?;
            a_command_opens_a_window_with_the_focus_and_a_wrong_command_does_nothing(ui)?;
            a_window_draws_its_new_size_without_an_input(ui)?;
            close_window_reaches_a_hidden_workspace(ui)?;
            a_hidden_notification_leaves_the_keyboard_at_the_bar(ui)?;
            a_visible_notification_gives_the_keyboard_back_to_the_bar(ui)?;
            the_status_value_goes_away_with_its_program(ui)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
