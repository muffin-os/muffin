use muffin_theme::{Base, Focus, Length, Role, Scale, TextStyle};
use test_look::{Look, Screen};
use test_support::probe_line::WidgetLine;
use test_support::screen::Rect;
use test_support::ui::{DEFAULT_SCREEN, MouseButton, UiRun, UiSession};
use test_support::{check_eq, host_env};

const HOME: &str = "frame-home";
const NOTE: &str = "frame-note";
const SLOW: &str = "frame-slow";
const SILENT: &str = "frame-silent";
const LAUNCHER: &str = "frame-launcher";
const DROP_OUTLINE: &str = "drop-outline";
const TOOLTIP: &str = "close-tooltip";

// The width of a text has a fraction of a pixel, so the text can also color the column at the
// right of its place.
const MAX_TITLE_OVERHANG_PIXELS: i32 = 2;

fn light() -> Look {
    Look::built_in(Base::Light)
}

#[derive(Clone, Copy, PartialEq)]
enum CloseButtonState {
    AtRest,
    Hover,
    Pressed,
}

struct FrameParts {
    tile: Rect,
    title_bar: Rect,
    content: Rect,
    close_button: Rect,
    icon: Rect,
    title: Rect,
}

impl FrameParts {
    fn of(ui: &mut UiSession, window: &str) -> Result<Self, String> {
        let names = [
            "",
            "-title-bar",
            "-content",
            "-close-button",
            "-icon",
            "-title",
        ]
        .map(|part| format!("{window}-frame{part}"));
        let [tile, title_bar, content, close_button, icon, title] =
            ui.widgets(names.each_ref().map(String::as_str))?;
        Ok(Self {
            tile,
            title_bar,
            content,
            close_button,
            icon,
            title,
        })
    }

    fn check_at_rest(&self, screen: &Screen) -> Result<(), String> {
        self.check_places(screen.look)?;
        self.check_border(screen)?;
        self.check_title_bar(screen, CloseButtonState::AtRest)
    }

    fn check_places(&self, look: &Look) -> Result<(), String> {
        check_eq("title bar", self.title_bar, look.title_bar(self.tile))?;
        check_eq("content", self.content, look.window_content(self.tile))?;
        let right_square = self.title_bar.last_columns(self.title_bar.height);
        check_eq("close button", self.close_button, right_square)?;
        let icon_place = look.icon_in_row(self.title_bar, look.length(Length::Space8));
        check_eq("icon", self.icon, icon_place)?;
        check_eq(
            "left edge and height of the title",
            (self.title.x, self.title.height),
            (
                self.title_bar.x + look.length(Length::Space32) as i32,
                look.line_height(TextStyle::Body),
            ),
        )
    }

    fn check_border(&self, screen: &Screen) -> Result<(), String> {
        let width = screen.look.length(Length::LineWindow);
        screen.check_border(self.tile, width, screen.look.window_border())
    }

    fn title_end(&self) -> i32 {
        self.title.x_end() + MAX_TITLE_OVERHANG_PIXELS
    }

    fn check_title_bar(
        &self,
        screen: &Screen,
        close_button_state: CloseButtonState,
    ) -> Result<(), String> {
        let line_width = screen.look.length(Length::LineWidth);
        let bottom_line = self.title_bar.last_rows(line_width);
        screen.check_fill(bottom_line, screen.look.window_border())?;

        let rows_above_line = self.title_bar.without_last_rows(line_width);
        for columns_without_part in [
            self.title_bar.x..self.icon.x,
            self.icon.x_end()..self.title.x,
            self.title_end()..self.close_button.x,
        ] {
            screen.check_fill(
                rows_above_line.screen_columns(columns_without_part),
                screen.look.title_bar_fill(),
            )?;
        }
        let ink = screen.look.title_bar_ink();
        for (name, place) in [("icon", self.icon), ("title", self.title)] {
            if screen.pixel_count(place, ink) == 0 {
                return Err(format!("the {name} has not the color {ink:?}"));
            }
        }
        self.check_close_button(screen, close_button_state)
    }

    fn check_close_button(&self, screen: &Screen, state: CloseButtonState) -> Result<(), String> {
        let fill = match state {
            CloseButtonState::AtRest => screen.look.title_bar_fill(),
            CloseButtonState::Hover => Role::Fill,
            CloseButtonState::Pressed => Role::FillHover,
        };
        // Neither the icon of the button nor the cursor is in this corner.
        let corner_side = screen.look.length(Length::Space4);
        let corner = self
            .close_button
            .columns(0..corner_side)
            .rows(0..corner_side);
        screen.check_fill(corner, fill)?;
        let ink = screen.look.title_bar_ink();
        let is_icon_visible = screen.pixel_count(self.close_button, ink) > 0;
        if state == CloseButtonState::AtRest && !is_icon_visible {
            return Err("the close button has no icon".to_owned());
        }
        Ok(())
    }
}

fn focus_line(window: &str, has_focus: bool) -> String {
    format!("{window}: focus={has_focus}")
}

fn tile_line(window: &str, tile: Rect) -> String {
    WidgetLine {
        program: "compositor",
        name: &format!("{window}-frame"),
        place: tile,
    }
    .to_string()
}

fn check_frames(
    ui: &mut UiSession,
    shot: &str,
    look: &Look,
    windows: &[(&str, Focus)],
) -> Result<(), String> {
    ui.park_pointer()?;
    let image = ui.shot(shot)?;
    for &(window, focus) in windows {
        let look = look.clone().with_focus(focus);
        let screen = Screen::new(&image, &look);
        FrameParts::of(ui, window)?
            .check_at_rest(&screen)
            .map_err(|e| format!("{shot}: {window}: {e}"))?;
    }
    Ok(())
}

fn check_title_bar_of_focused(
    ui: &mut UiSession,
    shot: &str,
    window: &str,
    close_button_state: CloseButtonState,
) -> Result<(), String> {
    let image = ui.shot(shot)?;
    FrameParts::of(ui, window)?
        .check_title_bar(&Screen::new(&image, &light()), close_button_state)
        .map_err(|e| format!("{shot}: {e}"))
}

fn move_to_close_button(ui: &mut UiSession, window: &str) -> Result<(), String> {
    let button = FrameParts::of(ui, window)?.close_button;
    // Here the cursor covers neither the line at the bottom of the title bar nor the left corner
    // of the button.
    ui.move_to((
        button.x + light().length(Length::Space8) as i32,
        button.y + 1,
    ))
}

fn move_to_title(ui: &mut UiSession, window: &str) -> Result<(), String> {
    let title = FrameParts::of(ui, window)?.title;
    ui.move_to(title.center())
}

fn check_looks(ui: &mut UiSession) -> Result<(), String> {
    for window in [HOME, NOTE] {
        // The first window gets a new place when the second one opens. It can print this place
        // after the lines of the second window.
        let content = FrameParts::of(ui, window)?.content;
        ui.wait_for_lines(0, &[WidgetLine::of_surface(window, content).to_string()])?;
    }
    let windows = [(HOME, Focus::Unfocused), (NOTE, Focus::Focused)];
    check_frames(ui, "window-frame-light", &light(), &windows)?;
    let light_tile = FrameParts::of(ui, HOME)?.tile;

    let changed = format!("{NOTE}: settings changed");
    ui.act_and_wait(|ui| ui.key("f5"), &[&changed])?;
    let dark = Look::built_in(Base::Dark);
    check_frames(ui, "window-frame-dark", &dark, &windows)?;

    let new_place_of_home = format!("{HOME}: widget");
    ui.act_and_wait(|ui| ui.key("f5"), &[&changed, &new_place_of_home])?;
    let large = light().with_scale(Scale::Percent150);
    check_frames(ui, "window-frame-scale", &large, &windows)?;
    let content = FrameParts::of(ui, HOME)?.content;
    check_eq("place that the client knows", ui.widget(HOME)?, content)?;

    ui.act_and_wait(
        |ui| ui.key("f5"),
        &[&changed, &tile_line(HOME, light_tile), &new_place_of_home],
    )?;
    Ok(())
}

fn check_mark_for_unsaved_changes(ui: &mut UiSession) -> Result<(), String> {
    let title_line = format!("compositor: widget {NOTE}-frame-title ");
    let marked = FrameParts::of(ui, NOTE)?.title;
    ui.act_and_wait(|ui| ui.key("f6"), &[&title_line])?;
    let unmarked = FrameParts::of(ui, NOTE)?.title;
    if unmarked.width >= marked.width {
        return Err(format!("the mark for unsaved changes stays: {unmarked:?}"));
    }
    ui.act_and_wait(|ui| ui.key("f6"), &[&title_line])?;
    let marked_again = FrameParts::of(ui, NOTE)?.title;
    check_eq("title with the mark", marked_again, marked)
}

fn check_tooltip_look(screen: &Screen, tooltip: Rect) -> Result<(), String> {
    let height = screen.look.length(Length::SizeTooltip);
    check_eq("height of the tooltip", tooltip.height, height)?;
    screen.check_outline(tooltip, Role::BorderStrong)?;
    let line_width = screen.look.length(Length::LineWidth);
    let left_padding = tooltip
        .shrink(line_width)
        .columns(0..screen.look.length(Length::Space8) - line_width);
    screen.check_fill(left_padding, Role::SurfaceSunken)?;
    if screen.pixel_count(tooltip, Role::Text) == 0 {
        return Err("the tooltip has no text".to_owned());
    }
    Ok(())
}

fn check_key_hides_tooltip(ui: &mut UiSession) -> Result<(), String> {
    let tooltip = ui.widget(TOOLTIP)?;
    ui.key("shift")?;
    let look = light();
    // The pointer stays on the button. A tooltip that comes back is on the screen after its delay.
    ui.sleep(look.theme().times().tooltip_delay * 2)?;
    let image = ui.shot("window-frame-no-tooltip")?;
    let is_tooltip_visible = Screen::new(&image, &look)
        .check_outline(tooltip, Role::BorderStrong)
        .is_ok();
    if is_tooltip_visible {
        return Err("a key does not hide the tooltip".to_owned());
    }
    Ok(())
}

fn check_hover_on_close_button(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(
        |ui| move_to_close_button(ui, HOME),
        &[format!("compositor: widget {TOOLTIP}")],
    )?;
    let shot = "window-frame-close-hover";
    let image = ui.shot(shot)?;
    let look = light().with_focus(Focus::Unfocused);
    let screen = Screen::new(&image, &look);
    let frame = FrameParts::of(ui, HOME)?;
    let tooltip = ui.widget(TOOLTIP)?;
    look.check_tooltip_below(frame.close_button, tooltip)?;
    frame
        .check_title_bar(&screen, CloseButtonState::Hover)
        .and_then(|()| check_tooltip_look(&screen, tooltip))
        .map_err(|e| format!("{shot}: {e}"))
}

fn check_presses_that_close_no_window(ui: &mut UiSession) -> Result<(), String> {
    move_to_close_button(ui, HOME)?;
    let first_line_index = ui.act_and_wait(
        |ui| ui.press(MouseButton::Left),
        &[focus_line(NOTE, false), focus_line(HOME, true)],
    )?;
    check_title_bar_of_focused(
        ui,
        "window-frame-close-pressed",
        HOME,
        CloseButtonState::Pressed,
    )?;
    ui.park_pointer()?;
    check_title_bar_of_focused(
        ui,
        "window-frame-close-left",
        HOME,
        CloseButtonState::AtRest,
    )?;
    ui.release(MouseButton::Left)?;

    move_to_title(ui, NOTE)?;
    ui.act_and_wait(
        |ui| ui.click(MouseButton::Right),
        &[focus_line(HOME, false), focus_line(NOTE, true)],
    )?;
    move_to_close_button(ui, NOTE)?;
    ui.press(MouseButton::Right)?;
    ui.park_pointer()?;
    check_title_bar_of_focused(
        ui,
        "window-frame-close-right",
        NOTE,
        CloseButtonState::AtRest,
    )?;
    ui.release(MouseButton::Right)?;
    ui.check_no_line(first_line_index, ": press")?;
    ui.check_no_line(first_line_index, ": closes")
}

fn check_frames_below_menu_and_launcher(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(|ui| ui.key("f2"), &[format!("{NOTE}: menu opens")])?;
    check_frames(
        ui,
        "window-frame-menu",
        &light(),
        &[(HOME, Focus::Unfocused), (NOTE, Focus::Focused)],
    )?;
    move_to_close_button(ui, HOME)?;
    let first_line_index = ui.act_and_wait(
        |ui| ui.click(MouseButton::Left),
        &[format!("{NOTE}: menu closed")],
    )?;

    ui.act_and_wait(
        |ui| ui.chord(&["meta_l", "spc"]),
        &[focus_line(LAUNCHER, true), focus_line(NOTE, false)],
    )?;
    ui.check_no_line(first_line_index, &format!("{HOME}: "))?;
    check_frames(
        ui,
        "window-frame-launcher",
        &light(),
        &[(HOME, Focus::Unfocused), (NOTE, Focus::Unfocused)],
    )?;
    ui.act_and_wait(
        |ui| ui.key("esc"),
        &[focus_line(LAUNCHER, false), focus_line(NOTE, true)],
    )?;
    Ok(())
}

fn check_double_press_and_full_screen(ui: &mut UiSession) -> Result<(), String> {
    let FrameParts { tile, content, .. } = FrameParts::of(ui, HOME)?;
    let look = light();
    move_to_title(ui, HOME)?;
    for expected in [look.only_tile(DEFAULT_SCREEN), tile] {
        ui.act_and_wait(
            |ui| {
                ui.click(MouseButton::Left)?;
                ui.click(MouseButton::Left)
            },
            &[tile_line(HOME, expected), format!("{HOME}: widget")],
        )
        .map_err(|e| format!("double press: {e}"))?;
    }

    ui.act_and_wait(
        |ui| ui.key("f8"),
        &[WidgetLine::of_surface(HOME, DEFAULT_SCREEN).to_string()],
    )?;
    let image = ui.shot("window-frame-full-screen")?;
    let corner_side = look.length(Length::Space32);
    let corner = DEFAULT_SCREEN.columns(0..corner_side).rows(0..corner_side);
    Screen::new(&image, &look).check_fill(corner, Role::SurfaceSunken)?;
    ui.act_and_wait(
        |ui| ui.key("f8"),
        &[
            WidgetLine::of_surface(HOME, content).to_string(),
            tile_line(HOME, tile),
        ],
    )?;
    Ok(())
}

fn check_drag_of_title_bar(ui: &mut UiSession) -> Result<(), String> {
    let target = FrameParts::of(ui, HOME)?.tile;
    move_to_title(ui, NOTE)?;
    ui.act_and_wait(
        |ui| ui.press(MouseButton::Left),
        &[focus_line(HOME, false), focus_line(NOTE, true)],
    )?;
    let quarter = (target.width / 4) as i32;
    ui.act_and_wait(
        |ui| ui.move_to((target.x + quarter, target.y_end() - quarter)),
        &[format!("compositor: widget {DROP_OUTLINE}")],
    )?;
    let outline = ui.widget(DROP_OUTLINE)?;
    let image = ui.shot("window-frame-drag")?;
    let look = light();
    Screen::new(&image, &look)
        .check_border(outline, look.length(Length::LineWindow), Role::AccentBorder)
        .map_err(|e| format!("window-frame-drag: {e}"))?;
    if outline == FrameParts::of(ui, NOTE)?.tile {
        return Err("the drag shows the old place".to_owned());
    }
    ui.act_and_wait(
        |ui| ui.release(MouseButton::Left),
        &[tile_line(NOTE, outline), format!("{NOTE}: widget")],
    )?;
    check_frames(
        ui,
        "window-frame-dropped",
        &look,
        &[(HOME, Focus::Unfocused), (NOTE, Focus::Focused)],
    )
}

fn middle_of_gap_below(tile: Rect) -> (i32, i32) {
    let half_gap = light().length(Length::GapWindow) / 2;
    (tile.center().0, tile.y_end() + half_gap as i32)
}

fn drag_gap_below_home(
    ui: &mut UiSession,
    present_tile: Rect,
    new_tile: Rect,
) -> Result<(), String> {
    ui.move_to(middle_of_gap_below(present_tile))?;
    ui.press(MouseButton::Left)?;
    ui.act_and_wait(
        |ui| ui.move_to(middle_of_gap_below(new_tile)),
        &[tile_line(HOME, new_tile)],
    )?;
    ui.release(MouseButton::Left)
}

fn check_tile_smaller_than_title_bar(ui: &mut UiSession) -> Result<(), String> {
    let top = FrameParts::of(ui, HOME)?.tile;
    let bottom = FrameParts::of(ui, NOTE)?.tile;
    check_eq(
        "columns of the two tiles",
        (top.x, top.width),
        (bottom.x, bottom.width),
    )?;
    let look = light().with_focus(Focus::Unfocused);
    let small = top.rows(0..look.length(Length::SizeRow) / 2);
    drag_gap_below_home(ui, top, small)?;

    ui.park_pointer()?;
    let image = ui.shot("window-frame-small")?;
    let screen = Screen::new(&image, &look);
    let frame = FrameParts::of(ui, HOME)?;
    frame.check_border(&screen)?;
    let title_end = frame.title_end();
    let part_after_title = small
        .shrink(look.length(Length::LineWindow))
        .screen_columns(title_end..title_end + look.length(Length::Space48) as i32);
    screen.check_fill(part_after_title, Role::SurfaceRaised)?;
    check_eq("height of the content", frame.content.height, 0)?;

    drag_gap_below_home(ui, small, top)
}

fn check_client_with_slow_start(ui: &mut UiSession) -> Result<(), String> {
    let first_line_index =
        ui.act_and_wait(|ui| ui.key("f3"), &[format!("widget {SLOW}-frame ")])?;
    ui.park_pointer()?;
    let image = ui.shot("window-frame-empty")?;
    let look = light();
    let screen = Screen::new(&image, &look);
    let frame = FrameParts::of(ui, SLOW)?;
    frame.check_at_rest(&screen)?;
    screen.check_fill(frame.content, Role::Surface)?;

    ui.type_text("abc")?;
    ui.check_no_line(first_line_index, &format!("{SLOW}: first frame"))?;
    ui.wait_for_lines(0, &[format!("{SLOW}: text=abc")])?;
    ui.act_and_wait(
        |ui| ui.chord(&["meta_l", "q"]),
        &[format!("{SLOW}: closes"), focus_line(NOTE, true)],
    )?;
    Ok(())
}

fn focus_home_then_silent_window(ui: &mut UiSession) -> Result<(), String> {
    move_to_title(ui, HOME)?;
    ui.act_and_wait(|ui| ui.click(MouseButton::Left), &[focus_line(HOME, true)])?;
    let content = FrameParts::of(ui, SILENT)?.content;
    ui.move_to(content.center())?;
    ui.act_and_wait(|ui| ui.click(MouseButton::Left), &[focus_line(HOME, false)])?;
    Ok(())
}

fn wait_for_focused_window(
    ui: &mut UiSession,
    first_line_index: usize,
) -> Result<&'static str, String> {
    ui.wait_for_lines(first_line_index, &[": focus=true"])?;
    let transcript = ui.transcript();
    [HOME, NOTE]
        .into_iter()
        .find(|window| {
            let marker = focus_line(window, true);
            let mut lines = transcript.iter().skip(first_line_index);
            lines.any(|line| line.contains(&marker))
        })
        .ok_or_else(|| "a different program has the focus".to_owned())
}

fn check_silent_client(ui: &mut UiSession) -> Result<(), String> {
    let no_answer = "\"Silent\" gives no answer";
    let connection_ended = format!("{SILENT}: the connection ended");
    ui.act_and_wait(
        |ui| ui.key("f4"),
        &[
            focus_line(NOTE, false),
            format!("widget {SILENT}-frame-close-button "),
        ],
    )?;
    let title_before = FrameParts::of(ui, SILENT)?.title;
    focus_home_then_silent_window(ui)?;
    ui.wait_for_lines(0, &[no_answer])?;
    check_frames(
        ui,
        "window-frame-no-answer",
        &light(),
        &[(SILENT, Focus::Focused)],
    )?;
    if FrameParts::of(ui, SILENT)?.title.width <= title_before.width {
        return Err("the title does not tell that the client gives no answer".to_owned());
    }
    move_to_close_button(ui, SILENT)?;
    let first_line_index =
        ui.act_and_wait(|ui| ui.click(MouseButton::Left), &[&connection_ended])?;
    ui.check_no_line(first_line_index, ": closes")?;

    ui.park_pointer()?;
    let focused = wait_for_focused_window(ui, first_line_index)?;
    ui.act_and_wait(|ui| ui.key("f4"), &[no_answer, &focus_line(focused, false)])?;
    ui.act_and_wait(
        |ui| ui.chord(&["meta_l", "q"]),
        &[&connection_ended, &focus_line(focused, true)],
    )?;
    Ok(())
}

fn check_close_button_closes_window(ui: &mut UiSession) -> Result<(), String> {
    move_to_close_button(ui, HOME)?;
    ui.act_and_wait(|ui| ui.press(MouseButton::Left), &[focus_line(NOTE, false)])?;
    ui.act_and_wait(
        |ui| ui.release(MouseButton::Left),
        &[format!("{HOME}: closes"), focus_line(NOTE, true)],
    )?;
    check_frames(ui, "window-frame-last", &light(), &[(NOTE, Focus::Focused)])
}

#[test]
fn the_frame_of_a_window_has_the_look_and_the_functions_of_the_design() {
    UiRun::new("window_frame", host_env!())
        .run(|ui| {
            ui.wait_for_lines(
                0,
                &[
                    focus_line(NOTE, true),
                    format!("{NOTE}: widget"),
                    format!("{LAUNCHER}: ready"),
                ],
            )?;
            check_looks(ui)?;
            check_mark_for_unsaved_changes(ui)?;
            check_hover_on_close_button(ui)?;
            check_key_hides_tooltip(ui)?;
            check_presses_that_close_no_window(ui)?;
            check_frames_below_menu_and_launcher(ui)?;
            check_double_press_and_full_screen(ui)?;
            check_drag_of_title_bar(ui)?;
            check_tile_smaller_than_title_bar(ui)?;
            check_client_with_slow_start(ui)?;
            check_silent_client(ui)?;
            check_close_button_closes_window(ui)
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
