use muffin_theme::{Focus, Length, Role};
use shell_common::{
    BAR, NOTIFICATION, NOTIFICATION_COUNT_STATUS_KEY, OBSERVER, ONE, TWO, command_id,
};
use shell_steps::{
    BAR, NOTIFICATION, ONE, SCREEN, TWO, after, check_absent, color, focus_line, key, length,
    only_window, place_line, shortcut, wait_for_all, wait_for_clients,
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
    let [lost, got] = focus_moves(ONE, TWO);
    key_and_wait(
        ui,
        window_key::START_SECOND_PROGRAM,
        &[
            focus_line(TWO, true),
            format!("{TWO}: widget"),
            two_windows.clone(),
        ],
    )?;
    Ok(())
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
            on_first("1*[shell-one+] 2[shell-two]"),
            focus_line(ONE, true),
            place_line(ONE, only_window()),
            format!("{BAR}: widget cell-2"),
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
            snapshot("1[shell-one+] 2*[shell-two]", TWO, TWO, ""),
            focus_line(TWO, true),
        ],
    )?;
    ui.release(MouseButton::Left)?;
    // The cursor must not cover the cell in the screenshot.
    ui.move_to(only_window().center())?;
    check_screen(ui, "shell-state-after-command", (2, 1), Role::Accent)
}

fn focus_bar(ui: &mut UiSession) -> Result<(), String> {
    shortcut(ui, &["b"], &[focus_line(BAR, true)])?;
    Ok(())
}

fn on_first(workspaces: &str) -> String {
    snapshot(workspaces, &format!("{ONE}+"), ONE, "")
}

/// The command `GoToWorkspace` leaves the keyboard at the bar. `FocusWindow` gives it to the
/// window.
fn send_commands_from_the_bar(ui: &mut UiSession) -> Result<(), String> {
    focus_bar(ui)?;
    let line_count = key(ui, "1", &[on_first("1*[shell-one+] 2[shell-two]")])?;
    let second = snapshot("1[shell-one+] 2*[shell-two]", TWO, TWO, "");
    key(ui, "2", std::slice::from_ref(&second))?;
    check_absent(ui, line_count, ": focus=")?;

    key(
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
    focus_bar(ui)?;
    key(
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

/// A command of the bar shows the first window, which covers the full screen. The second
/// window, which had the focus before, does not get the keyboard between the two. The bar does
/// not get the keyboard again when the full screen ends.
fn show_a_full_screen_window_from_the_bar(ui: &mut UiSession) -> Result<(), String> {
    shortcut(ui, &["1"], &[focus_line(ONE, true)])?;
    key(ui, "f8", &[place_line(ONE, SCREEN)])?;
    shortcut(ui, &["2"], &[focus_line(TWO, true)])?;
    for command in ["1", "f2"] {
        focus_bar(ui)?;
        let shown = [focus_line(BAR, false), focus_line(ONE, true)];
        let line_count = key(ui, command, &shown)?;
        // The line of the shortcut must be the first one after the command.
        shortcut(ui, &["2"], &[focus_line(TWO, true)])?;
        let marker = focus_line(TWO, true);
        let lines = &ui.transcript()[line_count..];
        let focus_count = lines.iter().filter(|line| line.contains(&marker)).count();
        if focus_count != 1 {
            return Err(format!("{command}: {focus_count} lines with {marker:?}"));
        }
    }
    // `GoToWorkspace` does not end the activation of the bar, but the full screen does.
    focus_bar(ui)?;
    key(ui, "1", &[focus_line(BAR, false), focus_line(ONE, true)])?;
    key(ui, "f8", &[place_line(ONE, only_window())])?;
    key(ui, "x", &[format!("{ONE}: text=x")])?;
    shortcut(ui, &["2"], &[focus_line(TWO, true)])?;
    Ok(())
}

/// The second window never got a key or a press. The window that its command opens gets the
/// focus, because the event has the input of the user.
fn start_a_command_and_close_windows(ui: &mut UiSession) -> Result<(), String> {
    focus_bar(ui)?;
    let sent = "shell-bar: sent the commands without an effect".to_owned();
    let line_count = key(ui, "f4", &[sent])?;
    key(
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
            format!("{TWO}: command new-window"),
            focus_line(TWO_NEW, true),
            format!("{TWO_NEW}: widget"),
            snapshot(
                "1[shell-one+] 2*[shell-two,shell-two-new]",
                TWO_NEW,
                TWO,
                "",
            ),
        ],
    )?;
    for id in [command_id::DISABLED_EXPORT, command_id::UNKNOWN] {
        ui.check_no_line(line_index, &command_line_of_any_window(id))?;
    }
    ui.check_no_line(line_index, any_client::CLOSED_LINE)
}

/// The notification sets the value, and the observer and the bar read it. The value goes
/// away with the program.
fn change_a_status_value(ui: &mut UiSession) -> Result<(), String> {
    let changed = |value: &str| {
        [
            format!("shell-observer: status notifications.count={value}"),
            format!("{BAR}: count={value}"),
        ]
    };
    // The notification is hidden and gives the keyboard back, so the bar keeps it.
    focus_bar(ui)?;
    let line_count = key(ui, "f6", &changed("Some(\"1\")"))?;
    check_absent(ui, line_count, &focus_line(BAR, false))?;
    key(ui, "esc", &[focus_line(BAR, false)])?;

    // The notification is visible now. It takes the keyboard and gives it back to the bar.
    focus_bar(ui)?;
    let line_count = key(ui, "f6", &changed("Some(\"2\")"))?;
    wait_for_all(
        ui,
        line_count,
        &[focus_line(BAR, false), focus_line(BAR, true)],
    )?;
    check_absent(ui, line_count, &focus_line(TWO_NEW, true))?;
    key(ui, "f7", &changed("None"))?;
    Ok(())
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
