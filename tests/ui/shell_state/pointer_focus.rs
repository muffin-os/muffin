use shell_common::{BAR, ONE, TWO};
use shell_steps::{
    focus_the_bar, move_focus_with_esc, open_the_second_window, wait_for_first_window_and_layers,
};
use test_support::host_env;
use test_support::ui::UiRun;
use wm_steps::{any_client, focus_moves, move_above, text_line};

#[test]
fn a_motion_above_a_window_leaves_the_keyboard_at_the_bar() {
    UiRun::new("pointer-focus", host_env!())
        .run(|ui| {
            wait_for_first_window_and_layers(ui, &[BAR])?;
            open_the_second_window(ui)?;
            ui.act_and_wait(|ui| move_above(ui, ONE), &focus_moves(TWO, ONE))?;

            focus_the_bar(ui, ONE)?;
            let line_index = ui.transcript().len();
            move_above(ui, TWO)?;
            ui.type_text("x")?;
            ui.wait_for_lines(line_index, &[text_line(BAR, "x")])?;
            ui.check_no_line(line_index, any_client::FOCUS_LINE)?;

            // The motion selected the window that gets the focus after the bar.
            move_focus_with_esc(ui, BAR, TWO)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
