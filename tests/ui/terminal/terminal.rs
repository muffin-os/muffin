//! This test uses the terminal beside a second window in two themes and at two scales.

use std::time::Duration;

use muffin_theme::{Base, Focus, Length, Role, Scale, TextStyle};
use test_look::{Look, Screen, check_shot};
use test_support::screen::{DEFAULT_TOLERANCE, Rect};
use test_support::ui::{MouseButton, POPUP_CLOSED, UiRun, UiSession};
use test_support::{check_eq, host_env};

const CARET_DESIGN_HEIGHT: u16 = 16;
const PROMPT: &str = "/> ";

const MAX_TIME_TO_DRAW_KEY: Duration = Duration::from_secs(1);
const SHORT_IDLE_TIME: Duration = Duration::from_secs(1);
const LONG_IDLE_TIME: Duration = Duration::from_secs(6);

fn run_command(ui: &mut UiSession, command: &str, expected_line: &str) -> Result<(), String> {
    ui.act_and_wait(
        |ui| {
            ui.type_text(command)?;
            ui.key("ret")
        },
        &[expected_line],
    )?;
    Ok(())
}

fn check_look(ui: &mut UiSession, shot_name: &str, look: &Look) -> Result<(), String> {
    ui.sleep(MAX_TIME_TO_DRAW_KEY)?;
    check_shot(
        ui,
        shot_name,
        look,
        ["shell-frame-content", "output-area", "caret", "prompt"],
        |screen, [window, output, caret, prompt]| {
            let menu_row_height = look.length(Length::SizeRow);
            check_eq(
                "output area",
                output,
                window.rows(menu_row_height..window.height),
            )?;
            check_eq(
                "left edge and height of the prompt",
                (prompt.x, prompt.height),
                (
                    output.x + look.length(Length::Space12) as i32,
                    look.line_height(TextStyle::Code),
                ),
            )?;
            check_eq(
                "size of the caret",
                (caret.width, caret.height),
                (
                    look.length(Length::Space2),
                    look.pixels(CARET_DESIGN_HEIGHT),
                ),
            )?;
            check_colors(screen, window, output)?;
            screen.check_fill(caret, Role::AccentBorder)?;
            // The strokes of the letters in weight 600 are wide enough for the full color.
            if screen.pixel_count(prompt, Role::Text) == 0 {
                return Err(format!("no letter at {prompt:?}"));
            }
            Ok(())
        },
    )
}

fn check_colors(screen: &Screen, window: Rect, output: Rect) -> Result<(), String> {
    let look = screen.look;
    let ring_width = look.length(Length::LineFocus);
    let inside_ring = output.shrink(ring_width);
    let left_padding = inside_ring.columns(0..look.length(Length::Space12) - ring_width);
    let last_lines = inside_ring.last_rows(2 * look.line_height(TextStyle::Code));
    let menu_row_above_titles = window.rows(0..look.length(Length::Space4));

    screen.check_inner_focus_ring(output, Role::AccentBorder)?;
    screen.check_fill(left_padding, Role::SurfaceSunken)?;
    screen.check_fill(last_lines, Role::SurfaceSunken)?;
    screen.check_fill(menu_row_above_titles, Role::SurfaceRaised)
}

fn copy_word_of_output_into_command(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let word = "copied";
    run_command(ui, "echo copied text", "shell: copied text")?;
    ui.sleep(MAX_TIME_TO_DRAW_KEY)?;
    let prompt = ui.widget("prompt")?;
    let character_width = prompt.width as f32 / PROMPT.len() as f32;
    let line_height = look.line_height(TextStyle::Code);
    let word_rect = Rect {
        x: prompt.x,
        y: prompt.y - line_height as i32,
        width: (word.len() as f32 * character_width) as u32,
        height: line_height,
    };
    select_with_mouse(ui, word_rect)?;
    check_selection(ui, look, word_rect)?;

    ui.chord(&["ctrl", "c"])?;
    run_command(ui, "echo ", "shell: />")?;
    ui.type_text("echo ")?;
    ui.chord(&["ctrl", "v"])?;
    run_command(ui, " again", "shell: copied again")
}

fn select_with_mouse(ui: &mut UiSession, text: Rect) -> Result<(), String> {
    let (_, y) = text.center();
    ui.move_to((text.x + 1, y))?;
    ui.press(MouseButton::Left)?;
    ui.move_to((text.x_end() + 1, y))?;
    ui.release(MouseButton::Left)
}

fn check_selection(ui: &mut UiSession, look: &Look, text: Rect) -> Result<(), String> {
    ui.sleep(MAX_TIME_TO_DRAW_KEY)?;
    check_shot(
        ui,
        "terminal-selection",
        look,
        ["output-area"],
        |screen, [output]| {
            let selection = screen.find_ink(output, Role::Selection, DEFAULT_TOLERANCE)?;
            check_eq(
                "left edge and rows of the selection",
                (selection.x, selection.y, selection.height),
                (text.x, text.y, text.height),
            )?;
            // The width of a character is not a full number of pixels.
            if selection.width.abs_diff(text.width) > 1 {
                return Err(format!("the selection {selection:?} is not at {text:?}"));
            }
            Ok(())
        },
    )
}

fn open_and_close_context_menu(ui: &mut UiSession) -> Result<(), String> {
    let output = ui.widget("output-area")?;
    ui.act_and_wait(
        |ui| {
            ui.move_to(output.center())?;
            ui.click(MouseButton::Right)
        },
        &["shell: widget context-menu"],
    )?;
    ui.act_and_wait(|ui| ui.key("esc"), &[POPUP_CLOSED])?;
    Ok(())
}

fn clear_output_with_command_search(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(
        |ui| ui.chord(&["ctrl", "slash"]),
        &["shell: widget command-search-input"],
    )?;
    ui.type_text("clear")?;
    ui.act_and_wait(|ui| ui.key("ret"), &[POPUP_CLOSED])?;
    ui.sleep(MAX_TIME_TO_DRAW_KEY)?;
    let [output, caret] = ui.widgets(["output-area", "caret"])?;
    // The command line is below the last line of the output.
    let top_quarter = output.rows(0..output.height / 4);
    if !top_quarter.contains(caret.top_left()) {
        return Err(format!("the output is not empty: {caret:?}"));
    }
    Ok(())
}

fn frame_number_at_enter(ui: &mut UiSession) -> Result<u64, String> {
    let prefix = "shell: frame ";
    let first_line_index = ui.act_and_wait(|ui| ui.key("ret"), &[prefix])?;
    let numbers = ui.values_after(first_line_index, prefix);
    let [number] = numbers.as_slice() else {
        return Err(format!("one `Enter` printed the frame numbers {numbers:?}"));
    };
    number
        .parse()
        .map_err(|e| format!("frame number {number:?}: {e}"))
}

fn check_idle_terminal_draws_no_frame(ui: &mut UiSession) -> Result<(), String> {
    ui.sleep(MAX_TIME_TO_DRAW_KEY)?;
    let first = frame_number_at_enter(ui)?;
    ui.sleep(SHORT_IDLE_TIME)?;
    let after_short_wait = frame_number_at_enter(ui)?;
    ui.sleep(LONG_IDLE_TIME)?;
    let after_long_wait = frame_number_at_enter(ui)?;
    // Each `Enter` causes the same number of frames.
    check_eq(
        "frames during a long wait",
        after_long_wait - after_short_wait,
        after_short_wait - first,
    )
}

fn park_pointer_in_neighbor(ui: &mut UiSession) -> Result<(), String> {
    // The neighbor is alone on the screen until the terminal opens. It can print its new
    // place later than the terminal prints its first lines.
    ui.wait_until("the neighbor is beside the terminal", |ui| {
        ui.widgets(["neighbor-area", "shell-frame"])
            .is_ok_and(|[neighbor, terminal]| neighbor.x_end() <= terminal.x)
    })?;
    let neighbor = ui.widget("neighbor-area")?;
    ui.move_to(neighbor.center())
}

fn move_focus_to_terminal(ui: &mut UiSession) -> Result<(), String> {
    ui.chord(&["meta_l", "right"])
}

fn use_terminal(ui: &mut UiSession) -> Result<(), String> {
    ui.wait_for("shell: ready")?;
    ui.wait_for("compositor: window \"/\" app=shell icon=terminal")?;
    park_pointer_in_neighbor(ui)?;

    let light = Look::built_in(Base::Light);
    run_command(ui, "ls", "shell: lost+found/")?;
    run_command(ui, "cd /bin", "compositor: window \"/bin\" app=shell")?;
    run_command(ui, "ls", "shell: terminal-neighbor")?;
    check_look(ui, "terminal-light", &light)?;
    run_command(ui, "cd /", "shell: /bin> cd /")?;
    copy_word_of_output_into_command(ui, &light)?;
    check_idle_terminal_draws_no_frame(ui)?;
    open_and_close_context_menu(ui)?;
    clear_output_with_command_search(ui)?;

    park_pointer_in_neighbor(ui)?;
    ui.click(MouseButton::Left)?;
    let without_focus = light.with_focus(Focus::Unfocused);
    check_look(ui, "terminal-without-focus", &without_focus)?;

    ui.act_and_wait(|ui| ui.key("f5"), &["neighbor: theme=dark scale=1"])?;
    move_focus_to_terminal(ui)?;
    let dark = Look::built_in(Base::Dark);
    run_command(ui, "ls", "shell: lost+found/")?;
    check_look(ui, "terminal-dark", &dark)?;

    ui.click(MouseButton::Left)?;
    ui.act_and_wait(|ui| ui.key("f6"), &["neighbor: theme=dark scale=1.5"])?;
    move_focus_to_terminal(ui)?;
    let large = dark.with_scale(Scale::Percent150);
    check_look(ui, "terminal-scale-150", &large)
}

#[test]
fn the_terminal_has_the_look_of_the_design_and_copies_text() {
    UiRun::new("terminal", host_env!())
        .run(|ui| {
            use_terminal(ui)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
