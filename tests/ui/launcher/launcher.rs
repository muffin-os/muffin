use std::time::Duration;

use muffin_theme::{Base, Length, Role, Scale};
use test_look::{ANTIALIASED_TOLERANCE, Look, Screen, check_shot};
use test_support::probe_line::WidgetLine;
use test_support::screen::Rect;
use test_support::ui::{DEFAULT_SCREEN, MouseButton, UiRun, UiSession};
use test_support::{check_eq, host_env};

// We take this height from `docs/design/mocks/launcher.svg`, because the theme has no token for
// it.
const CARET_HEIGHT_DESIGN_PIXELS: u16 = 24;

const BAR_WIDTH: &str = "bar: width=";
const NOTES_FOCUSED: &str = "notes: focus=true";

const MUSIC: &str = "Application:Music";
const MUTE_THE_SOUND: &str = "Command:Mute_the_sound";
const MUFFIN_PICTURE: &str = "File:/home/muffin.png";
const GLOBAL_SCALE: &str = "Setting:Global_scale";

const RESULTS_FOR_MU: [(&str, ResultState); 5] = [
    (MUSIC, ResultState::Current),
    (MUTE_THE_SOUND, ResultState::Enabled),
    ("Command:Mute_the_list", ResultState::Disabled),
    ("File:/home/Muffin-recipe.txt", ResultState::Enabled),
    (MUFFIN_PICTURE, ResultState::Enabled),
];

#[derive(Clone, Copy)]
enum ResultState {
    Current,
    Enabled,
    Disabled,
}

impl ResultState {
    fn fill_role(self) -> Role {
        match self {
            Self::Current => Role::Accent,
            Self::Enabled | Self::Disabled => Role::SurfaceRaised,
        }
    }

    fn left_bar_role(self) -> Role {
        match self {
            Self::Current => Role::OnAccent,
            Self::Enabled | Self::Disabled => self.fill_role(),
        }
    }

    fn name_role(self) -> Role {
        match self {
            Self::Current => Role::OnAccent,
            Self::Enabled => Role::Text,
            Self::Disabled => Role::TextDisabled,
        }
    }

    fn kind_role(self) -> Role {
        match self {
            Self::Current => Role::OnAccent,
            Self::Enabled | Self::Disabled => Role::TextMuted,
        }
    }
}

fn result_widget(index: u32) -> String {
    format!("result-{index}")
}

fn result_part_widget(index: u32, part: &str) -> String {
    format!("result-{index}-{part}")
}

fn launcher_place(look: &Look, result_count: u32) -> Rect {
    let width = look.length(Length::SizeLauncherWidth);
    let height = 2 * look.length(Length::LineWindow)
        + look.length(Length::SizeRowInput)
        + 2 * look.length(Length::Space4)
        + result_count * look.length(Length::SizeRowLarge)
        + look.length(Length::SizeRow);
    Rect {
        x: (DEFAULT_SCREEN.width - width) as i32 / 2,
        y: DEFAULT_SCREEN.height as i32 / 5,
        width,
        height,
    }
}

fn check_launcher_place(ui: &mut UiSession, look: &Look, result_count: u32) -> Result<(), String> {
    let launcher = ui.widget("launcher")?;
    check_eq("launcher", launcher, launcher_place(look, result_count))
}

struct LauncherScreen<'a> {
    screen: Screen<'a>,
    launcher: Rect,
}

impl<'a> LauncherScreen<'a> {
    fn new(ui: &mut UiSession, screen: Screen<'a>) -> Result<Self, String> {
        Ok(Self {
            screen,
            launcher: ui.widget("launcher")?,
        })
    }

    fn length(&self, length: Length) -> u32 {
        self.screen.look.length(length)
    }

    fn content(&self) -> Rect {
        self.launcher.shrink(self.length(Length::LineWindow))
    }

    fn side_padding_of_content(&self) -> u32 {
        self.length(Length::Space16) - self.length(Length::LineWindow)
    }

    fn check_ink(&self, ui: &mut UiSession, part: &str, role: Role) -> Result<(), String> {
        self.screen
            .find_ink(ui.widget(part)?, role, ANTIALIASED_TOLERANCE)
            .map(drop)
            .map_err(|e| format!("{part}: {e}"))
    }

    fn check_result_places(&self, ui: &mut UiSession, index: u32) -> Result<(), String> {
        let row_height = self.length(Length::SizeRowLarge);
        let first_row_begin = self.length(Length::SizeRowInput) + self.length(Length::Space4);
        let row_begin = first_row_begin + index * row_height;
        let row = ui.widget(&result_widget(index))?;
        let expected_row = self.content().rows(row_begin..row_begin + row_height);
        check_eq("row", row, expected_row)?;

        let icon = ui.widget(&result_part_widget(index, "icon"))?;
        let padding = self.side_padding_of_content();
        check_eq("icon", icon, self.screen.look.icon_in_row(row, padding))?;

        let name = ui.widget(&result_part_widget(index, "name"))?;
        let gap = self.length(Length::Space8);
        check_eq("left edge of the name", name.x, icon.x_end() + gap as i32)?;
        let kind = ui.widget(&result_part_widget(index, "kind"))?;
        let kind_end = row.x_end() - padding as i32;
        if kind.x_end().abs_diff(kind_end) > 1 {
            return Err(format!("the kind at {kind} does not end at {kind_end}"));
        }
        Ok(())
    }

    fn check_result_colors(
        &self,
        ui: &mut UiSession,
        index: u32,
        state: ResultState,
    ) -> Result<(), String> {
        let row = ui.widget(&result_widget(index))?;
        let left_bar_width = self.length(Length::Space2);
        let left_bar = row.columns(0..left_bar_width);
        self.screen.check_fill(left_bar, state.left_bar_role())?;
        let between_bar_and_icon = row.columns(left_bar_width..self.side_padding_of_content());
        self.screen
            .check_fill(between_bar_and_icon, state.fill_role())?;
        self.check_ink(ui, &result_part_widget(index, "icon"), state.name_role())?;
        self.check_ink(ui, &result_part_widget(index, "name"), state.name_role())?;
        self.check_ink(ui, &result_part_widget(index, "kind"), state.kind_role())?;
        match state {
            ResultState::Disabled => {
                let name = ui.widget(&result_part_widget(index, "name"))?;
                let line = name.last_rows(self.length(Length::LineWidth));
                self.screen.check_dashed_line(line, state.fill_role())
            }
            ResultState::Current | ResultState::Enabled => Ok(()),
        }
    }

    fn check_input(&self, ui: &mut UiSession) -> Result<(), String> {
        let line_below = self
            .content()
            .rows(0..self.length(Length::SizeRowInput))
            .last_rows(self.length(Length::LineWidth));
        self.screen.check_fill(line_below, Role::Border)?;

        let caret = ui.widget("input-caret")?;
        let caret_size = (
            self.length(Length::Space2),
            self.screen.look.pixels(CARET_HEIGHT_DESIGN_PIXELS),
        );
        check_eq("size of the caret", (caret.width, caret.height), caret_size)?;
        self.screen.check_fill(caret, Role::AccentBorder)?;
        let icon = ui.widget("input-icon")?;
        let icon_x = self.content().x + self.side_padding_of_content() as i32;
        check_eq("left edge of the input icon", icon.x, icon_x)
    }

    fn check_hint_row(&self, ui: &mut UiSession) -> Result<(), String> {
        let hints = ui.widget("hints")?;
        let expected = self.content().last_rows(self.length(Length::SizeRow));
        check_eq("hint row", hints, expected)?;
        let line_above = hints.rows(0..self.length(Length::LineWidth));
        self.screen.check_fill(line_above, Role::Border)?;
        self.check_key_caps(ui, &["key-Enter", "key-Tab", "key-Esc"])
    }

    fn check_key_caps(&self, ui: &mut UiSession, key_caps: &[&str]) -> Result<(), String> {
        for &key_cap in key_caps {
            self.screen
                .check_key_cap(ui.widget(key_cap)?)
                .map_err(|e| format!("{key_cap}: {e}"))?;
        }
        Ok(())
    }

    fn check_results_for_mu(&self, ui: &mut UiSession) -> Result<(), String> {
        let border = self.length(Length::LineWindow);
        self.screen
            .check_border(self.launcher, border, Role::AccentBorder)?;
        self.check_input(ui)?;
        self.check_ink(ui, "input-icon", Role::Text)?;
        for (index, (name, state)) in (0..).zip(RESULTS_FOR_MU) {
            self.check_result_places(ui, index)
                .and_then(|()| self.check_result_colors(ui, index, state))
                .map_err(|e| format!("{name}: {e}"))?;
            if name == MUTE_THE_SOUND {
                self.check_ink(ui, &result_part_widget(index, "shortcut"), Role::TextMuted)?;
            }
        }
        self.check_hint_row(ui)
    }
}

fn check_launcher_for_mu(ui: &mut UiSession, shot: &str, look: &Look) -> Result<(), String> {
    ui.park_pointer()?;
    check_launcher_place(ui, look, RESULTS_FOR_MU.len() as u32)?;
    let image = ui.shot(shot)?;
    LauncherScreen::new(ui, Screen::new(&image, look))?
        .check_results_for_mu(ui)
        .map_err(|e| format!("{shot}: {e}"))
}

// `muffin_ui::probe` prints the changed parts of a frame in the sequence of their names. Thus a new
// place of `hints` comes before `input-caret` and before each result.
fn printed_launcher_parts(lines: &[String]) -> impl Iterator<Item = (&str, Rect)> {
    lines
        .iter()
        .filter_map(|line| WidgetLine::parse(line))
        .filter(|line| line.program == "launcher")
        .map(|line| (line.name, line.place))
}

fn launcher_marker(name: &str, place: Rect) -> String {
    let line = WidgetLine {
        program: "launcher",
        name,
        place,
    };
    line.to_string()
}

/// Opens the launcher and immediately types `text`. `marker` is a widget that the launcher
/// then shows.
fn search(ui: &mut UiSession, text: &str, marker: &str) -> Result<usize, String> {
    let marker = format!("launcher: widget {marker} ");
    let steps = |ui: &mut UiSession| {
        ui.chord(&["meta_l", "spc"])?;
        ui.type_text(text)
    };
    after(ui, steps, &["launcher: widget launcher ", &marker])
        .map_err(|e| format!("search {text:?}: {e}"))
}

fn close(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(|ui| ui.key("esc"), &[NOTES_FOCUSED])
        .map(drop)
}

fn open_actions(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(|ui| ui.key("tab"), &["launcher: widget actions "])
        .map(drop)
}

fn current_result_marker(ui: &mut UiSession, result: &str) -> Result<String, String> {
    Ok(launcher_marker("current", ui.widget(result)?))
}

fn move_pointer_over_result(ui: &mut UiSession, result: &str) -> Result<(), String> {
    let (x, y) = ui.widget(result)?.center();
    // The launcher selects a result only when the pointer moves over it, and the first position
    // that it gets can be the position of a pointer that does not move. Thus we move two times.
    ui.move_to((x, y))?;
    ui.move_to((x + 8, y))
}

fn check_each_width_of_the_bar(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let screen_width = DEFAULT_SCREEN.width;
    let expected = vec![
        format!("{screen_width} passes=1"),
        "600 passes=2".to_owned(),
        format!("{screen_width} passes=2"),
    ];
    ui.wait_until("each frame of the bar", |ui| {
        ui.count_lines_with(BAR_WIDTH) >= expected.len()
    })?;
    check_eq("widths of the bar", ui.values_after(0, BAR_WIDTH), expected)?;
    let bar = DEFAULT_SCREEN.rows(0..look.length(Length::SizeRow));
    // The bar waits for an input event before its next frame, so the picture shows the second
    // pass of its last frame.
    let image = ui.shot("launcher-bar")?;
    Screen::new(&image, look).check_fill(bar, Role::Surface)
}

fn check_each_frame_has_space_for_its_results(ui: &mut UiSession) -> Result<(), String> {
    let mut hints = None;
    let mut result_count = 0;
    for (name, place) in printed_launcher_parts(ui.transcript()) {
        if name == "hints" {
            hints = Some(place);
        }
        let is_result = name
            .strip_prefix("result-")
            .is_some_and(|index| index.parse::<u32>().is_ok());
        if is_result {
            result_count += 1;
            let hints = hints.ok_or("a result appears before the hint row")?;
            if place.y_end() > hints.y {
                return Err(format!("{name} at {place} covers the hint row at {hints}"));
            }
        }
    }
    if result_count == 0 {
        return Err("the launcher showed no result".to_owned());
    }
    Ok(())
}

/// The frame that shows a typed character also shows all commands for it, when the launcher
/// must get larger for them.
fn get_larger_with_the_letter(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let line_count = search(ui, "", "Setting:Global_scale")?;
    wait_for_all(ui, line_count, &["launcher: widget input-caret "])?;
    let launcher = ui.widget("launcher")?;
    check_place("empty launcher", launcher, look.launcher(1))?;
    let caret = ui.widget("input-caret")?;
    let mut hints = ui.widget("hints")?;

    let first_line_index =
        ui.act_and_wait(|ui| ui.type_text(">"), &["launcher: widget result-1 "])?;
    let parts: Vec<_> = printed_launcher_parts(&ui.transcript()[first_line_index..]).collect();
    let letter_index = parts
        .iter()
        .position(|(name, place)| *name == "input-caret" && place.x > old_caret.x)
        .ok_or("the caret did not move with the letter")?;
    let hints = parts[..letter_index]
        .iter()
        .rfind(|(name, _)| *name == "hints")
        .map_or(old_hints, |(_, place)| *place);
    let content = launcher_place(look, 2).shrink(look.length(Length::LineWindow));
    check_eq(
        "end of the hints with the letter",
        hints.y_end(),
        content.y_end(),
    )?;
    check_launcher_place(ui, look, 2)?;
    close(ui)
}

/// The user types without a wait, so the launcher gets the text that comes before it is on
/// the screen.
fn show_the_results(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let line_count = search(ui, "mu", "File:/home/muffin.png")?;
    let names = [
        "Application:Music",
        "Command:Mute_the_sound",
        "Command:Mute_the_list",
        "File:/home/Muffin-recipe.txt",
        "File:/home/muffin.png",
    ];
    for (index, name) in names.into_iter().enumerate() {
        let row = ui.widget(&format!("result-{index}"))?;
        check_eq(name, ui.widget(name)?, row)?;
    }
    ui.check_no_line(first_line_index, "notes: text=")?;
    check_launcher_for_mu(ui, "launcher-results-light", look)
}

fn open_a_result_with_the_mouse(ui: &mut UiSession) -> Result<(), String> {
    let current = current_result_marker(ui, MUTE_THE_SOUND)?;
    let first_line_index = ui.act_and_wait(
        |ui| move_pointer_over_result(ui, MUTE_THE_SOUND),
        &[current],
    )?;
    ui.press(MouseButton::Left)?;
    ui.shot("launcher-pressed")?;
    ui.check_no_line(first_line_index, "notes: command")?;
    ui.act_and_wait(
        |ui| ui.release(MouseButton::Left),
        &[NOTES_FOCUSED, "notes: command mute-sound"],
    )?;
    ui.park_pointer()
}

fn show_the_recent_items(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    search(ui, "notes", "", "Setting:Global_scale")?;
    let first = ui.widget(&result_widget(0))?;
    check_eq("newest item", ui.widget(MUTE_THE_SOUND)?, first)?;
    check_launcher_place(ui, look, 2)?;
    let image = ui.shot("launcher-empty")?;
    let launcher = LauncherScreen::new(ui, Screen::new(&image, look))?;
    launcher.check_input(ui)?;
    launcher.check_hint_row(ui)?;
    launcher.check_key_caps(ui, &["key->", "key-/", "key-="])
}

fn close_with_a_press_outside(ui: &mut UiSession) -> Result<(), String> {
    let window = ui.widget("notes")?;
    ui.move_to((window.x + 20, window.y_end() - 20))?;
    let first_line_index = ui.act_and_wait(|ui| ui.click(MouseButton::Left), &[NOTES_FOCUSED])?;
    ui.act_and_wait(|ui| ui.click(MouseButton::Left), &["notes: press"])?;
    let press_count = ui.values_after(first_line_index, "notes: press").len();
    check_eq("presses in the window", press_count, 1)?;
    ui.park_pointer()
}

fn keep_the_current_result_below_a_menu(ui: &mut UiSession) -> Result<(), String> {
    search(ui, "notes", "mu", MUFFIN_PICTURE)?;
    let first_result = result_widget(0);
    move_pointer_over_result(ui, &first_result)?;
    open_actions(ui)?;
    let menu = ui.widget("actions")?;
    let second_result = ui.widget(&result_widget(1))?;
    ui.move_to((menu.center().0, second_result.center().1))?;
    ui.key("esc")?;
    // The compositor sends the position of the pointer when a menu closes. No program prints a
    // line for this, so we give the launcher some time to get it.
    ui.sleep(Duration::from_millis(200))?;
    // The menu opens below the current result, so its place tells which result is the current
    // one.
    open_actions(ui)?;
    check_eq("actions", ui.widget("actions")?, menu)?;
    ui.park_pointer()?;
    ui.key("esc")?;
    close(ui)
}

fn leave_with_a_workspace_shortcut(ui: &mut UiSession) -> Result<(), String> {
    search(ui, "notes", "mu", "Application:Music")?;
    ui.chord(&["meta_l", "2"])?;
    let steps = |ui: &mut UiSession| ui.chord(&["meta_l", "1"]);
    after(ui, steps, &["notes: focus=true"])?;
    search(ui, "", "key-=")?;
    key(ui, "esc", &["notes: focus=true"])?;
    Ok(())
}

fn start_an_application(ui: &mut UiSession) -> Result<(), String> {
    search(ui, "notes", "tune", "Application:Music")?;
    let first_line_index =
        ui.act_and_wait(|ui| ui.key("ret"), &["compositor: layer launcher hidden"])?;
    // `songs` opens its window later. The window must get this text.
    ui.type_text("hi")?;
    let opened = ["songs: arguments=[]", "songs: focus=true", "songs: text=hi"];
    wait_for_all(ui, line_count, &opened)?;
    check_absent(ui, line_count, "notes: text=")?;
    search(ui, "songs", "scale", "Setting:Global_scale")?;
    key(
        ui,
        "ret",
        &[
            "settings: arguments=[\"--setting\", \"scale\"]",
            "settings: focus=true",
        ],
    )?;
    search(ui, "settings", "shop", "Window:Shopping_list")?;
    ui.act_and_wait(|ui| ui.key("ret"), &[NOTES_FOCUSED])
        .map(drop)
}

fn run_a_command_above_the_bar(ui: &mut UiSession) -> Result<(), String> {
    after(
        ui,
        |ui| ui.chord(&["meta_l", "b"]),
        &["notes: focus=false", "bar: focus=true"],
    )?;
    search(ui, "bar", ">sound", "Command:Mute_the_sound")?;
    let first_line_index = ui.act_and_wait(
        |ui| ui.key("ret"),
        &[NOTES_FOCUSED, "notes: command mute-sound"],
    )?;
    ui.check_no_line(first_line_index, "bar: focus=true")
}

fn copy_a_calculation(ui: &mut UiSession) -> Result<(), String> {
    search(ui, "notes", "=(2+3)*4", "Calculation:20")?;
    ui.shot("launcher-calculation")?;
    ui.act_and_wait(|ui| ui.key("ret"), &[NOTES_FOCUSED])?;
    ui.act_and_wait(|ui| ui.chord(&["ctrl", "v"]), &["notes: paste=20"])
        .map(drop)
}

/// A file result has no action, so the launcher stays open and takes the next text.
fn use_a_file(ui: &mut UiSession) -> Result<(), String> {
    search(ui, "/muffin.p", "File:/home/muffin.png")?;
    ui.key("ret")?;
    ui.key("tab")?;
    let only_result = result_widget(0);
    ui.click_widget(&only_result)?;
    ui.park_pointer()?;
    let first_line_index =
        ui.act_and_wait(|ui| ui.type_text("x"), &["launcher: widget message "])?;
    ui.check_no_line(first_line_index, "launcher: widget actions ")?;
    close(ui)
}

fn find_no_device_file(ui: &mut UiSession) -> Result<(), String> {
    // The kernel serves `/dev/input/event0`, so a search that reads `/dev` finds it.
    search(ui, "notes", "/event", "message")?;
    close(ui)
}

fn close_a_window_with_the_actions(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    search(ui, "notes", "mus", "Window:Music")?;
    let second_result = result_widget(1);
    let current = current_result_marker(ui, &second_result)?;
    ui.act_and_wait(|ui| ui.key("down"), &[current])?;
    open_actions(ui)?;
    check_shot(
        ui,
        "launcher-more-actions",
        look,
        ["launcher"],
        |screen, [launcher]| {
            let top_border = launcher.rows(0..look.length(Length::LineWindow));
            screen.check_fill(top_border, Role::AccentBorder)
        },
    )?;
    ui.key("esc")?;
    open_actions(ui)?;
    ui.key("down")?;
    key(ui, "ret", &["songs: closes", "notes: focus=true"])?;
    Ok(())
}

/// The launcher finds an application whose file is new.
fn find_a_new_application(ui: &mut UiSession) -> Result<(), String> {
    key(ui, "f8", &["notes: new application"])?;
    search(ui, "calendar", "Application:Calendar")?;
    key(ui, "esc", &["notes: focus=true"])?;
    Ok(())
}

fn check_the_stored_items(ui: &mut UiSession) -> Result<(), String> {
    let items = [
        "notes: recent command notes mute-sound",
        "notes: recent setting scale",
        "notes: recent application songs",
        "notes: end of the recent items",
    ];
    ui.act_and_wait(|ui| ui.key("f7"), &items).map(drop)
}

fn find_a_new_application(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(|ui| ui.key("f8"), &["notes: new application"])?;
    search(ui, "notes", "calendar", "Application:Calendar")?;
    close(ui)
}

fn change_the_look(ui: &mut UiSession) -> Result<(), String> {
    let dark = Look::built_in(Base::Dark);
    let large = Look::built_in(Base::Dark).with_scale(Scale::Percent150);
    for (function_key, shot, look) in [
        ("f5", "launcher-results-dark", dark),
        ("f6", "launcher-results-large", large),
    ] {
        ui.key(function_key)?;
        let line_count = search(ui, "mu", "File:/home/muffin.png")?;
        let Rect {
            x,
            y,
            width,
            height,
        } = look.launcher(5);
        let place = format!("launcher: widget launcher x={x} y={y} w={width} h={height}");
        wait_for_all(ui, line_count, &[&place])?;
        check_results(ui, shot, &look)?;
        key(ui, "esc", &["notes: focus=true"])?;
    }
    Ok(())
}

#[test]
fn a_user_finds_and_opens_each_kind_of_result() {
    UiRun::new("launcher", host_env!())
        .run(|ui| {
            let light = Look::built_in(Base::Light);
            ui.wait_for_lines(0, &["launcher: ready", "bar: ready", NOTES_FOCUSED])?;
            check_each_width_of_the_bar(ui, &light)?;
            get_larger_in_the_frame_of_the_letter(ui, &light)?;
            show_the_results_for_mu(ui, &light)?;
            open_a_result_with_the_mouse(ui)?;
            show_the_recent_items(ui, &light)?;
            close_with_a_press_outside(ui)?;
            keep_the_current_result_below_a_menu(ui)?;
            leave_with_a_workspace_shortcut(ui)?;
            start_an_application(ui)?;
            open_a_setting(ui)?;
            go_to_a_window(ui)?;
            run_a_command_above_the_bar(ui)?;
            copy_a_calculation(ui)?;
            use_a_file_without_an_action(ui)?;
            find_no_device_file(ui)?;
            close_a_window_with_the_actions(ui, &light)?;
            check_the_stored_items(ui)?;
            find_a_new_application(ui)?;
            change_the_look(ui)?;
            check_each_frame_has_space_for_its_results(ui)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
