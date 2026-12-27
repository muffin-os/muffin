use std::f32::consts::TAU;

use muffin_theme::{Base, Focus, Length, Role};
use muffin_ui::states::State;
use pictured_state::PicturedState;
use test_look::{ANTIALIASED_TOLERANCE, Look, Screen, check_shot, check_side_bearing};
use test_support::screen::{Rect, max_channel_difference};
use test_support::ui::{MouseButton, UiRun, UiSession};
use test_support::{check_eq, host_env};

const DOT_DIAMETER: u32 = 6;
const THUMB_SIDE: u32 = 10;
const THUMB_MARGIN: u32 = 3;

const CIRCLE_POINT_COUNT: usize = 64;

const PICTURE_ROWS: [(&str, Control); 7] = [
    ("checkbox-off", UNCHECKED),
    ("checkbox-on", CHECKED),
    ("checkbox-mixed", MIXED),
    ("radio-off", Control::RadioButton { is_on: false }),
    ("radio-on", Control::RadioButton { is_on: true }),
    ("toggle-off", Control::Toggle { is_on: false }),
    ("toggle-on", Control::Toggle { is_on: true }),
];
const PICTURE_COUNT: usize = PICTURE_ROWS.len() * PicturedState::ALL.len();

#[derive(Debug, Clone, Copy)]
enum Mark {
    Check,
    Minus,
}

impl Mark {
    fn has_size_of(self, drawing: Rect) -> bool {
        match self {
            Self::Check => (8..=10).contains(&drawing.width) && (6..=8).contains(&drawing.height),
            Self::Minus => (7..=9).contains(&drawing.width) && drawing.height <= 2,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Control {
    Checkbox(Option<Mark>),
    RadioButton { is_on: bool },
    Toggle { is_on: bool },
}

const CHECKED: Control = Control::Checkbox(Some(Mark::Check));
const MIXED: Control = Control::Checkbox(Some(Mark::Minus));
const UNCHECKED: Control = Control::Checkbox(None);

fn fill_role_when_off(state: State) -> Role {
    match state {
        State::Disabled => Role::Surface,
        State::Default => Role::SurfaceSunken,
        State::Hover => Role::Fill,
        State::Pressed => Role::FillHover,
    }
}

fn fill_role_when_on(state: State) -> Role {
    match state {
        State::Disabled => Role::Surface,
        State::Default => Role::Accent,
        State::Hover => Role::AccentHover,
        State::Pressed => Role::AccentPressed,
    }
}

fn drawing_role_when_on(state: State) -> Role {
    match state {
        State::Disabled => Role::TextDisabled,
        State::Default | State::Hover | State::Pressed => Role::OnAccent,
    }
}

impl Control {
    fn is_on(self) -> bool {
        match self {
            Self::Checkbox(mark) => mark.is_some(),
            Self::RadioButton { is_on } | Self::Toggle { is_on } => is_on,
        }
    }

    fn fill_role(self, state: State) -> Role {
        if self.is_on() {
            fill_role_when_on(state)
        } else {
            fill_role_when_off(state)
        }
    }

    fn outline_role(self) -> Role {
        if self.is_on() {
            Role::AccentBorder
        } else {
            Role::BorderStrong
        }
    }
}

fn half_covered_pixel_tolerance(look: &Look, ink: Role, fill: Role) -> u8 {
    max_channel_difference(look.color(ink), look.color(fill)) / 2
}

#[derive(Debug, Clone, Copy)]
struct ShownControl {
    control: Control,
    target: Rect,
}

impl ShownControl {
    fn new(control: Control, target: Rect) -> Self {
        Self { control, target }
    }

    fn frame(self, look: &Look) -> Rect {
        let height = look.length(Length::SizeCheck);
        let top = (self.target.height - height) / 2;
        let row = self.target.rows(top..top + height);
        match self.control {
            Control::Checkbox(_) | Control::RadioButton { .. } => row.columns(0..height),
            Control::Toggle { .. } => row.last_columns(2 * height),
        }
    }

    fn check(self, screen: &Screen, pictured: PicturedState) -> Result<(), String> {
        check_eq(
            "the height of the target",
            self.target.height,
            screen.look.length(Length::SizeRow),
        )?;
        let state = pictured.state();
        let frame = self.frame(screen.look);
        match self.control {
            Control::Checkbox(mark) => {
                self.check_straight_outline(screen, state)?;
                check_inside_of_box(screen, frame, mark, state)?;
            }
            Control::RadioButton { .. } => {
                self.check_round_outline(screen, state)?;
                self.check_inside_of_circle(screen, state)?;
            }
            Control::Toggle { .. } => {
                self.check_straight_outline(screen, state)?;
                self.check_inside_of_track(screen, state)?;
            }
        }
        match (self.control, pictured.has_focus()) {
            (Control::RadioButton { .. }, true) => check_round_focus_ring(screen, frame),
            (Control::RadioButton { .. }, false) => {
                screen.check_pixel(frame.top_left(), Role::Surface)?;
                // The antialiased edge of a dash goes a little outside the circle.
                let probe = screen.probe.tolerance(ANTIALIASED_TOLERANCE);
                Screen { probe, ..*screen }.check_no_focus_ring(frame, Role::Surface)
            }
            (Control::Checkbox(_) | Control::Toggle { .. }, true) => {
                screen.check_focus_ring(frame, Role::Surface)
            }
            (Control::Checkbox(_) | Control::Toggle { .. }, false) => {
                screen.check_no_focus_ring(frame, Role::Surface)
            }
        }
    }

    fn check_straight_outline(self, screen: &Screen, state: State) -> Result<(), String> {
        let frame = self.frame(screen.look);
        match state {
            State::Disabled => screen.check_dashed_outline(frame, Role::Surface),
            State::Default | State::Hover | State::Pressed => {
                screen.check_outline(frame, self.control.outline_role())
            }
        }
    }

    fn check_round_outline(self, screen: &Screen, state: State) -> Result<(), String> {
        let circle = self.frame(screen.look);
        if state == State::Disabled {
            // The dashes and the gaps have the same length, so about one half of
            // the points are in a gap.
            let expected = CIRCLE_POINT_COUNT * 3 / 8..=CIRCLE_POINT_COUNT * 5 / 8;
            let count = count_points_in_gaps(screen, circle, Role::BorderStrong);
            return if expected.contains(&count) {
                Ok(())
            } else {
                Err(format!("{count} points are in the gaps between dashes"))
            };
        }
        let role = self.control.outline_role();
        let outline = screen.look.color(role);
        let probe = screen.probe.tolerance(ANTIALIASED_TOLERANCE);
        let middle = circle.center().1;
        probe.pixel((circle.x, middle), outline)?;
        probe.pixel((circle.x_end() - 1, middle), outline)?;
        match count_points_in_gaps(screen, circle, role) {
            0 => Ok(()),
            count => Err(format!("{count} points are in a gap of the outline")),
        }
    }

    fn check_inside_of_circle(self, screen: &Screen, state: State) -> Result<(), String> {
        let look = screen.look;
        let circle = self.frame(look);
        let fill = self.control.fill_role(state);
        let dot = circle.shrink((circle.width - DOT_DIAMETER) / 2);
        for x in [circle.x + 2, dot.x_end() + 1] {
            let beside_dot = Rect {
                x,
                y: circle.center().1,
                width: 2,
                height: 1,
            };
            screen
                .probe
                .tolerance(ANTIALIASED_TOLERANCE)
                .fill(beside_dot, look.color(fill))?;
        }
        if !self.control.is_on() {
            return screen.check_fill(dot, fill);
        }
        let ink = drawing_role_when_on(state);
        let tolerance = half_covered_pixel_tolerance(look, ink, fill);
        let drawing = screen.find_ink(circle.shrink(3), ink, tolerance)?;
        check_eq("the place of the dot", drawing, dot)
    }

    fn check_inside_of_track(self, screen: &Screen, state: State) -> Result<(), String> {
        let track = self.frame(screen.look);
        let row = track.shrink(THUMB_MARGIN).rows(0..THUMB_SIDE);
        let left = row.columns(0..THUMB_SIDE);
        let right = row.last_columns(THUMB_SIDE);
        let (thumb, opposite_end, thumb_role) = match (self.control.is_on(), state) {
            (true, _) => (right, left, drawing_role_when_on(state)),
            (false, State::Disabled) => (left, right, Role::TextDisabled),
            (false, _) => (left, right, Role::BorderStrong),
        };
        let fill = self.control.fill_role(state);
        screen.check_fill(thumb, thumb_role)?;
        screen.check_border(thumb.expand(2), 2, fill)?;
        screen.check_fill(opposite_end, fill)
    }

    fn check_label(self, screen: &Screen, state: State) -> Result<(), String> {
        let look = screen.look;
        let gap = look.length(Length::Space8);
        let frame_width = self.frame(look).width;
        let area = self.target.columns(match self.control {
            Control::Checkbox(_) | Control::RadioButton { .. } => {
                frame_width + gap..self.target.width
            }
            Control::Toggle { .. } => 0..self.target.width - frame_width - gap,
        });
        let role = match state {
            State::Disabled => Role::TextDisabled,
            State::Default | State::Hover | State::Pressed => Role::Text,
        };
        let tolerance = half_covered_pixel_tolerance(look, role, Role::Surface);
        let letters = screen.find_ink(area, role, tolerance)?;
        check_side_bearing("left", letters.x - area.x)?;
        match state {
            State::Disabled => screen.check_no_enabled_text(area),
            State::Default | State::Hover | State::Pressed => Ok(()),
        }
    }
}

fn check_inside_of_box(
    screen: &Screen,
    frame: Rect,
    mark: Option<Mark>,
    state: State,
) -> Result<(), String> {
    const ROW_COUNT_ABOVE_MARK: u32 = 2;

    let look = screen.look;
    let inside = frame.shrink(look.length(Length::LineWidth));
    let Some(mark) = mark else {
        return screen.check_fill(inside, fill_role_when_off(state));
    };
    let fill = fill_role_when_on(state);
    screen.check_fill(inside.rows(0..ROW_COUNT_ABOVE_MARK), fill)?;
    let ink = drawing_role_when_on(state);
    let tolerance = half_covered_pixel_tolerance(look, ink, fill);
    let drawing = screen.find_ink(inside, ink, tolerance)?;
    if mark.has_size_of(drawing) {
        Ok(())
    } else {
        Err(format!("{drawing:?} does not have the size of {mark:?}"))
    }
}

fn check_round_focus_ring(screen: &Screen, circle: Rect) -> Result<(), String> {
    let look = screen.look;
    let probe = screen.probe.tolerance(ANTIALIASED_TOLERANCE);
    let ring = look.length(Length::LineFocus);
    let gap = look.length(Length::LineFocusGap);
    let right_of_circle = |x, width| Rect {
        x,
        y: circle.center().1,
        width,
        height: 1,
    };
    let surface = look.color(Role::Surface);
    probe.fill(right_of_circle(circle.x_end(), gap), surface)?;
    probe.fill(
        right_of_circle(circle.x_end() + gap as i32, ring),
        look.color(Role::AccentBorder),
    )?;
    // A square ring covers this corner.
    let ring_square = look.focus_ring_around(circle);
    probe.pixel(ring_square.top_left(), surface)
}

fn count_points_in_gaps(screen: &Screen, circle: Rect, line_role: Role) -> usize {
    let surface = screen.look.color(Role::Surface);
    let min_line_difference = max_channel_difference(screen.look.color(line_role), surface) / 3;
    let radius = circle.width as f32 / 2.0;
    let line_center_radius = radius - 0.5;
    (0..CIRCLE_POINT_COUNT)
        .map(|index| TAU * index as f32 / CIRCLE_POINT_COUNT as f32)
        .map(|angle| {
            (
                circle.x + (radius + line_center_radius * angle.cos()).floor() as i32,
                circle.y + (radius + line_center_radius * angle.sin()).floor() as i32,
            )
        })
        .filter_map(|point| screen.probe.color_at(point))
        .filter(|color| max_channel_difference(*color, surface) < min_line_difference)
        .count()
}

fn check_pictures(ui: &mut UiSession, shot: &str, look: &Look) -> Result<(), String> {
    ui.park_pointer()?;
    let pictures: [_; PICTURE_COUNT] = std::array::from_fn(|index| {
        let (row_name, control) = PICTURE_ROWS[index / PicturedState::ALL.len()];
        let state = PicturedState::ALL[index % PicturedState::ALL.len()];
        (state.probe_name(row_name), control, state)
    });
    let widgets = pictures.each_ref().map(|(name, ..)| name.as_str());
    check_shot(ui, shot, look, widgets, |screen, targets| {
        for ((name, control, state), target) in pictures.iter().zip(targets) {
            let shown = ShownControl::new(*control, target);
            shown
                .check(screen, *state)
                .and_then(|()| shown.check_label(screen, state.state()))
                .map_err(|e| format!("{name}: {e}"))?;
        }
        Ok(())
    })
}

fn option_row(group: Rect, look: &Look, index: u32) -> Rect {
    let height = look.length(Length::SizeRow);
    group.rows(index * height..(index + 1) * height)
}

fn shown_options<const N: usize>(
    group: Rect,
    look: &Look,
    selected_index: usize,
) -> [ShownControl; N] {
    std::array::from_fn(|index| {
        let option = Control::RadioButton {
            is_on: index == selected_index,
        };
        ShownControl::new(option, option_row(group, look, index as u32))
    })
}

fn point_on_label(target: Rect, look: &Look) -> (i32, i32) {
    // The pointer does not cover the box or the circle at the left of the label.
    let left = look.length(Length::SizeCheck) + look.length(Length::Space12);
    (target.x + left as i32, target.y + 4)
}

fn check_change_count(ui: &mut UiSession, expected: usize) -> Result<(), String> {
    check_eq(
        "the number of changes since the start",
        ui.count_lines_with("toggle-controls: changed"),
        expected,
    )
}

fn check_mouse(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let include = ui.widget("include")?;
    ui.move_to(point_on_label(include, look))?;
    check_shot(
        ui,
        "toggle-controls-live-hover",
        look,
        ["include"],
        |screen, [include]| {
            ShownControl::new(UNCHECKED, include).check(screen, PicturedState::Hover)
        },
    )?;
    ui.press(MouseButton::Left)?;
    ui.wait_for("changed include to true")?;
    check_shot(
        ui,
        "toggle-controls-live-pressed",
        look,
        ["include"],
        |screen, [include]| {
            ShownControl::new(CHECKED, include).check(screen, PicturedState::Pressed)
        },
    )?;
    ui.release(MouseButton::Left)?;

    let attachments = ui.widget("attachments")?;
    ui.move_to(point_on_label(attachments, look))?;
    ui.click(MouseButton::Left)?;
    ui.wait_for("changed attachments to On")?;

    let size = ui.widget("size")?;
    ui.move_to(point_on_label(option_row(size, look, 2), look))?;
    ui.click(MouseButton::Left)?;
    ui.wait_for("changed size to \"Large\"")?;

    let quiet = ui.widget("quiet")?;
    let between_label_and_track = quiet.center();
    ui.move_to(between_label_and_track)?;
    ui.press(MouseButton::Left)?;
    ui.wait_for("changed quiet to true")?;
    check_shot(
        ui,
        "toggle-controls-live",
        look,
        [
            "include",
            "attachments",
            "images",
            "documents",
            "size",
            "quiet",
        ],
        |screen, [include, attachments, images, documents, size, quiet]| {
            let checkboxes = [include, attachments, images, documents]
                .map(|target| ShownControl::new(CHECKED, target));
            let options: [_; 3] = shown_options(size, look, 2);
            for control in checkboxes.into_iter().chain(options) {
                control.check(screen, PicturedState::Default)?;
                control.check_label(screen, State::Default)?;
            }
            let quiet = ShownControl::new(Control::Toggle { is_on: true }, quiet);
            quiet.check(screen, PicturedState::Pressed)?;
            quiet.check_label(screen, State::Pressed)
        },
    )?;
    ui.release(MouseButton::Left)?;
    ui.park_pointer()?;
    check_change_count(ui, 4)
}

fn check_keyboard(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    ui.key("tab")?;
    ui.wait_for("focus include")?;
    ui.key("spc")?;
    ui.wait_for("changed include to false")?;
    ui.key("tab")?;
    ui.wait_for("focus Large")?;
    ui.key("up")?;
    ui.wait_for("changed size to \"Medium\"")?;
    ui.wait_for("focus Medium")?;
    check_shot(
        ui,
        "toggle-controls-live-arrow",
        look,
        ["include", "size"],
        |screen, [include, size]| {
            ShownControl::new(UNCHECKED, include).check(screen, PicturedState::Default)?;
            let [small, medium, large] = shown_options(size, look, 1);
            small.check(screen, PicturedState::Default)?;
            medium.check(screen, PicturedState::Focus)?;
            large.check(screen, PicturedState::Default)
        },
    )?;

    for name in ["attachments", "images", "documents"] {
        ui.key("tab")?;
        ui.wait_for(&format!("focus {name}"))?;
    }
    ui.key("spc")?;
    ui.wait_for("changed documents to false")?;
    ui.key("tab")?;
    ui.wait_for("focus quiet")?;
    ui.key("spc")?;
    ui.wait_for("changed quiet to false")?;
    check_shot(
        ui,
        "toggle-controls-live-focus",
        look,
        ["attachments", "documents", "quiet"],
        |screen, [attachments, documents, quiet]| {
            ShownControl::new(MIXED, attachments).check(screen, PicturedState::Default)?;
            ShownControl::new(UNCHECKED, documents).check(screen, PicturedState::Default)?;
            let off = Control::Toggle { is_on: false };
            ShownControl::new(off, quiet).check(screen, PicturedState::Focus)
        },
    )?;

    // The disabled controls are after `quiet`, and `Tab` does not stop there.
    ui.key("tab")?;
    ui.wait_for("focus include")?;
    check_change_count(ui, 8)
}

fn check_disabled_controls(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    for name in ["bluetooth", "paper", "archive"] {
        let target = ui.widget(name)?;
        ui.move_to(point_on_label(target, look))?;
        ui.click(MouseButton::Left)?;
        ui.wait_for("widget tooltip")?;
    }
    check_shot(
        ui,
        "toggle-controls-disabled",
        look,
        ["archive", "bluetooth", "paper"],
        |screen, [archive, bluetooth, paper]| {
            ShownControl::new(CHECKED, archive).check(screen, PicturedState::Disabled)?;
            let bluetooth = ShownControl::new(Control::Toggle { is_on: false }, bluetooth);
            let options: [_; 2] = shown_options(paper, look, 0);
            for control in options.into_iter().chain([bluetooth]) {
                control.check(screen, PicturedState::Disabled)?;
                control.check_label(screen, State::Disabled)?;
            }
            Ok(())
        },
    )?;
    let [archive, tooltip] = ui.widgets(["archive", "tooltip"])?;
    look.check_tooltip_below(archive, tooltip)?;
    ui.park_pointer()?;
    check_change_count(ui, 8)
}

fn check_audit_records(ui: &mut UiSession) -> Result<(), String> {
    ui.request_audit_records("toggle-controls")?;
    for parts in [
        ["Label", "kind: Checkbox", "\"Include the completed items\""],
        ["Label", "kind: Checkbox", "\"Attachments\""],
        ["Label", "kind: RadioButton", "\"Small\""],
        ["Label", "kind: RadioButton", "\"Large\""],
        ["Label", "kind: Toggle", "\"Quiet mode\""],
        [
            "Control",
            "\"Include the completed items\"",
            "availability: Enabled",
        ],
        ["Control", "\"Medium\"", "availability: Enabled"],
        ["Control", "\"Quiet mode\"", "availability: Enabled"],
        [
            "Control",
            "\"Include the archive\"",
            "Some(\"The archive is empty.\")",
        ],
        [
            "Control",
            "\"Bluetooth\"",
            "Some(\"The computer has no Bluetooth.\")",
        ],
        [
            "Control",
            "\"Paper A5\"",
            "Some(\"The printer has one paper size.\")",
        ],
    ] {
        ui.check_audit_record(&parts)?;
    }
    Ok(())
}

/// The demo can print its line before or after the first line of the strip, so
/// `wait_for` cannot find it in each case.
fn wait_for_window_without_focus(ui: &mut UiSession) -> Result<(), String> {
    loop {
        let last_line = ui
            .transcript()
            .iter()
            .rfind(|line| line.contains("toggle-controls: window focus="));
        if last_line.is_some_and(|line| line.contains("focus=false")) {
            return Ok(());
        }
        ui.sleep(POLL_TIME)?;
    }
}

/// The strip takes the focus. After the shot, it closes and the demo gets the
/// focus again.
fn check_without_focus(ui: &mut UiSession, name: &str, base: Base) -> Result<(), String> {
    ui.key("f6")?;
    ui.wait_for("toggle-controls-strip: ready")?;
    let strip = ui.widget("strip")?;
    ui.move_to(strip.center())?;
    ui.click(MouseButton::Left)?;
    wait_for_window_without_focus(ui)?;
    let look = Look::new(base, Focus::Unfocused);
    check_all_states(ui, name, &look)?;
    ui.key("esc")?;
    ui.wait_for("toggle-controls: window focus=true")
}

#[test]
fn the_checkbox_the_radio_button_and_the_toggle_have_the_look_and_the_behavior_of_the_design() {
    UiRun::new("toggle_controls", host_env!())
        .run(|ui| {
            ui.wait_for("toggle-controls: ready")?;
            let light = Look::built_in(Base::Light);
            check_pictures(ui, "toggle-controls-light", &light)?;
            check_mouse(ui, &light)?;
            check_keyboard(ui, &light)?;
            check_disabled_controls(ui, &light)?;
            check_audit_records(ui)?;
            check_window_without_focus(ui, "toggle-controls-no-focus", Base::Light)?;

            ui.select_dark_theme("toggle-controls")?;
            let dark = Look::built_in(Base::Dark);
            check_pictures(ui, "toggle-controls-dark", &dark)?;
            check_window_without_focus(ui, "toggle-controls-dark-no-focus", Base::Dark)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
