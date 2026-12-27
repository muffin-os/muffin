use muffin_theme::{Base, Length, Role, TextStyle};
use test_look::{ANTIALIASED_TOLERANCE, Look, Screen, check_shot};
use test_support::screen::Rect;
use test_support::ui::{MouseButton, UiRun, UiSession};
use test_support::{check_eq, host_env};

const CARET_WIDTH: u32 = 2;
const CARET_HEIGHT: u32 = 18;

const CONTENT_INSET: u32 = 4;

#[derive(Debug, Clone, Copy)]
struct ExpectedInput {
    name: &'static str,
    height: Length,
    label_place: LabelPlace,
    is_enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum LabelPlace {
    Above,
    Left,
}

impl ExpectedInput {
    const fn row(name: &'static str) -> Self {
        Self {
            name,
            height: Length::SizeRow,
            label_place: LabelPlace::Above,
            is_enabled: true,
        }
    }
}

const INPUTS: [ExpectedInput; 7] = [
    ExpectedInput::row("name"),
    ExpectedInput::row("password"),
    ExpectedInput {
        is_enabled: false,
        ..ExpectedInput::row("server")
    },
    ExpectedInput::row("search"),
    ExpectedInput {
        label_place: LabelPlace::Left,
        ..ExpectedInput::row("host")
    },
    ExpectedInput {
        height: Length::SizeRowLarge,
        ..ExpectedInput::row("login")
    },
    ExpectedInput {
        height: Length::SizeRowInput,
        ..ExpectedInput::row("command")
    },
];

fn content_area(input: Rect) -> Rect {
    input.shrink(CONTENT_INSET)
}

fn padding_before_text(input: Rect, look: &Look) -> Rect {
    let line = look.length(Length::LineWidth);
    let padding = look.length(Length::Space8);
    input.rows(line..input.height - line).columns(line..padding)
}

fn check_enabled_box(screen: &Screen, input: Rect, outline: Role) -> Result<(), String> {
    screen.check_outline(input, outline)?;
    screen.check_fill(padding_before_text(input, screen.look), Role::SurfaceSunken)
}

fn check_disabled_box(screen: &Screen, input: Rect) -> Result<(), String> {
    screen.check_dashed_outline(input, Role::Surface)?;
    screen.check_fill(padding_before_text(input, screen.look), Role::Surface)
}

fn check_caret(screen: &Screen, input: Rect, caret: Rect) -> Result<(), String> {
    check_eq(
        "the size of the caret",
        (caret.width, caret.height),
        (CARET_WIDTH, CARET_HEIGHT),
    )?;
    check_eq(
        "the space above the caret",
        caret.y - input.y,
        input.y_end() - caret.y_end(),
    )?;
    screen.check_fill(caret, Role::AccentBorder)?;
    let inside = input.shrink(screen.look.length(Length::LineWidth));
    check_eq(
        "the number of pixels with the color of the caret",
        screen.pixel_count(inside, Role::AccentBorder),
        caret.area(),
    )
}

fn check_vertical_gap(look: &Look, upper: Rect, lower: Rect) -> Result<(), String> {
    let gap = look.length(Length::Space4) as i32;
    check_eq("the vertical gap", lower.y - upper.y_end(), gap)
}

fn check_all_inputs_at_rest(ui: &mut UiSession, shot: &str, look: &Look) -> Result<(), String> {
    ui.park_pointer()?;
    let mut inputs = Vec::new();
    for expected in INPUTS {
        let label = ui.widget(&format!("{}-label", expected.name))?;
        inputs.push((expected, ui.widget(expected.name)?, label));
    }
    let mut drawings = vec![(content_area(ui.widget("server")?), Role::TextDisabled)];
    for name in ["search", "command"] {
        let icon = ui.widget(&format!("{name}-icon"))?;
        let content = content_area(ui.widget(name)?);
        let placeholder = content.screen_columns(icon.x_end()..content.x_end());
        drawings.push((placeholder, Role::TextMuted));
    }
    for (name, role) in [
        ("search-icon", Role::TextMuted),
        ("login-icon", Role::TextMuted),
        ("command-icon", Role::TextMuted),
        ("password-eye", Role::Text),
        ("login-eye", Role::Text),
    ] {
        drawings.push((ui.widget(name)?, role));
    }
    for name in ["password", "server", "search"] {
        let message = ui.widget(&format!("{name}-message"))?;
        check_vertical_gap(look, ui.widget(name)?, message)?;
        drawings.push((message, Role::TextMuted));
    }

    check_shot(ui, shot, look, [], |screen, []| {
        for (expected, input, label) in inputs {
            check_input_at_rest(screen, expected, input, label)
                .map_err(|e| format!("{}: {e}", expected.name))?;
        }
        for (area, role) in drawings {
            screen.find_ink(area, role, ANTIALIASED_TOLERANCE)?;
        }
        Ok(())
    })
}

fn check_input_at_rest(
    screen: &Screen,
    expected: ExpectedInput,
    input: Rect,
    label: Rect,
) -> Result<(), String> {
    check_eq(
        "the height",
        input.height,
        screen.look.length(expected.height),
    )?;
    if expected.is_enabled {
        check_enabled_box(screen, input, Role::BorderStrong)?;
    } else {
        check_disabled_box(screen, input)?;
    }
    screen.check_no_focus_ring(input, Role::Surface)?;
    screen.find_ink(label, Role::TextMuted, ANTIALIASED_TOLERANCE)?;
    match expected.label_place {
        LabelPlace::Above => check_vertical_gap(screen.look, label, input),
        LabelPlace::Left => Ok(()),
    }
}

fn pointer_target(input: Rect, look: &Look) -> (i32, i32) {
    // The pointer covers neither the text nor the outline here.
    let distance = 2 * look.length(Length::SizeCursor) as i32;
    (input.x_end() - distance, input.center().1)
}

fn click(ui: &mut UiSession, look: &Look, name: &str) -> Result<(), String> {
    let input = ui.widget(name)?;
    ui.move_to(pointer_target(input, look))?;
    ui.click(MouseButton::Left)?;
    ui.wait_for(&format!("focus {name}"))
}

fn check_hover(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let name = ui.widget("name")?;
    ui.move_to(pointer_target(name, look))?;
    check_shot(ui, "text-input-hover", look, [], |screen, []| {
        check_enabled_box(screen, name, Role::Text)?;
        screen.check_no_focus_ring(name, Role::Surface)
    })
}

fn check_typing_and_selection(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    click(ui, look, "name")?;
    ui.type_text("Muf fin")?;
    ui.wait_for("name=\"Muf fin\"")?;
    ui.park_pointer()?;
    check_shot(
        ui,
        "text-input-focus",
        look,
        ["name", "name-caret"],
        |screen, [name, caret]| {
            check_enabled_box(screen, name, Role::BorderStrong)?;
            screen.check_focus_ring(name, Role::Surface)?;
            screen.find_ink(content_area(name), Role::Text, ANTIALIASED_TOLERANCE)?;
            check_caret(screen, name, caret)
        },
    )?;

    ui.chord(&["ctrl", "a"])?;
    check_shot(
        ui,
        "text-input-selection",
        look,
        ["name"],
        |screen, [name]| {
            let text = name.shrink(look.length(Length::Space8));
            screen.find_ink(text, Role::Text, ANTIALIASED_TOLERANCE)?;
            let line_height = look.line_height(TextStyle::Body);
            match screen.probe.bounding_box(name, look.color(Role::Selection)) {
                Some(selected) if selected.x == text.x && selected.height == line_height => Ok(()),
                selected => Err(format!("the selection is {selected:?}")),
            }
        },
    )
}

fn check_error_after_the_focus_leaves(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    ui.key("tab")?;
    ui.wait_for("focus search")?;
    check_shot(
        ui,
        "text-input-not-valid",
        look,
        ["name", "name-danger", "name-message"],
        |screen, [name, danger_icon, message]| {
            check_enabled_box(screen, name, Role::DangerBorder)?;
            screen.check_no_focus_ring(name, Role::Surface)?;
            screen.find_ink(danger_icon, Role::DangerText, ANTIALIASED_TOLERANCE)?;
            screen.find_ink(message, Role::DangerText, ANTIALIASED_TOLERANCE)?;
            check_vertical_gap(look, name, message)
        },
    )
}

fn check_enter_and_escape(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    click(ui, look, "name")?;
    ui.type_text("s")?;
    ui.key("ret")?;
    ui.wait_for("saved \"Muf fins\"")?;
    ui.type_text("x")?;
    ui.wait_for("name=\"Muf finsx\"")?;
    ui.key("esc")?;
    ui.wait_for("name=\"Muf fin\"")
}

fn password_text_height(ui: &mut UiSession, shot: &str, look: &Look) -> Result<u32, String> {
    check_shot(
        ui,
        shot,
        look,
        ["password", "password-eye"],
        |screen, [input, eye]| {
            let content = content_area(input);
            let before_eye = eye.x - look.length(Length::Space8) as i32;
            let text = content.screen_columns(content.x..before_eye);
            let ink = screen.find_ink(text, Role::Text, ANTIALIASED_TOLERANCE)?;
            Ok(ink.height)
        },
    )
}

fn check_password(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    click(ui, look, "password")?;
    ui.type_text("secret")?;
    ui.wait_for("password=\"secret\"")?;
    ui.park_pointer()?;
    let dots_height = password_text_height(ui, "text-input-password", look)?;

    let eye = ui.widget("password-eye")?;
    ui.move_to(eye.center())?;
    ui.click(MouseButton::Left)?;
    ui.park_pointer()?;
    let letters_height = password_text_height(ui, "text-input-password-shown", look)?;
    if dots_height >= letters_height {
        return Err(format!(
            "the dots are {dots_height} px high, the letters {letters_height} px"
        ));
    }

    // The input must keep the focus after the click on the eye.
    ui.type_text("s")?;
    ui.wait_for("password=\"secrets\"")
}

fn check_search(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    click(ui, look, "search")?;
    ui.type_text("mu")?;
    ui.wait_for("search=\"mu\"")
}

fn check_input_in_a_dialog(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    ui.key("f8")?;
    ui.wait_for("focus new-name")?;
    ui.type_text("s")?;
    ui.wait_for("new-name=\"Muffins\"")?;
    check_shot(
        ui,
        "text-input-dialog",
        look,
        ["new-name", "new-name-caret"],
        |screen, [input, caret]| {
            check_enabled_box(screen, input, Role::BorderStrong)?;
            check_caret(screen, input, caret)
        },
    )?;
    ui.key("esc")?;
    ui.wait_for("dialog closed with \"Muffins\"")
}

fn check_audit_records(ui: &mut UiSession) -> Result<(), String> {
    ui.request_audit_records("text-input")?;
    for parts in [
        ["Control", "VisibleLabel(\"Name\")", "availability: Enabled"],
        ["Label", "kind: Message", "\"Use no spaces.\""],
        [
            "IconWithoutLabel",
            "icon: Eye",
            "Some(\"Hide the password\")",
        ],
        [
            "Control",
            "VisibleLabel(\"Password\")",
            "availability: Enabled",
        ],
        [
            "Control",
            "VisibleLabel(\"Server\")",
            "reason: Some(\"Close the connection first.\")",
        ],
        ["Label", "kind: Message", "\"Close the connection first.\""],
    ] {
        ui.check_audit_record(&parts)?;
    }
    Ok(())
}

fn check_dark_theme(ui: &mut UiSession) -> Result<(), String> {
    ui.select_dark_theme("text-input")?;
    ui.park_pointer()?;
    check_shot(
        ui,
        "text-input-dark",
        &Look::built_in(Base::Dark),
        [
            "name",
            "name-message",
            "server",
            "host",
            "search",
            "search-caret",
            "command-icon",
            "password-eye",
        ],
        |screen,
         [
            name,
            message,
            server,
            host,
            search,
            caret,
            command_icon,
            eye,
        ]| {
            check_enabled_box(screen, name, Role::DangerBorder)?;
            screen.find_ink(message, Role::DangerText, ANTIALIASED_TOLERANCE)?;
            check_disabled_box(screen, server)?;
            check_enabled_box(screen, host, Role::BorderStrong)?;
            check_enabled_box(screen, search, Role::BorderStrong)?;
            screen.check_focus_ring(search, Role::Surface)?;
            check_caret(screen, search, caret)?;
            screen.find_ink(command_icon, Role::TextMuted, ANTIALIASED_TOLERANCE)?;
            screen.find_ink(eye, Role::Text, ANTIALIASED_TOLERANCE)?;
            Ok(())
        },
    )
}

#[test]
fn a_text_input_has_the_look_and_the_behavior_of_the_design() {
    UiRun::new("text_input", host_env!())
        .run(|ui| {
            ui.wait_for("text-input: ready")?;
            let light = Look::built_in(Base::Light);
            check_all_inputs_at_rest(ui, "text-input-light", &light)?;
            check_hover(ui, &light)?;
            check_typing_and_selection(ui, &light)?;
            check_error_after_the_focus_leaves(ui, &light)?;
            check_enter_and_escape(ui, &light)?;
            check_password(ui, &light)?;
            check_search(ui, &light)?;
            check_input_in_a_dialog(ui, &light)?;
            check_audit_records(ui)?;
            check_dark_theme(ui)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
