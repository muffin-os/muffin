use std::time::Duration;

use muffin_theme::{Base, Focus, Length, Role};
use muffin_ui::audit::{Availability, ControlName, ControlRecord, Record};
use muffin_ui::icons::Icon;
use muffin_ui::states::State;
use muffin_ui::writing::TextKind;
use test_look::{
    ANTIALIASED_TOLERANCE, DIAGONAL_LINE_TOLERANCE, Look, Screen, check_shot, check_side_bearing,
};
use test_support::screen::{Rect, Sides};
use test_support::ui::{MouseButton, UiRun, UiSession};
use test_support::vnc::FRAME_SETTLE;
use test_support::{check_eq, host_env};

const MIN_WIDTH: u32 = 64;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Labeled { style: LabeledStyle, width: Width },
    IconOnly(IconOnlyStyle),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum LabeledStyle {
    Standard,
    StandardWithIcon,
    Primary,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Width {
    FitsContent,
    Exactly(u32),
}

impl Width {
    fn check(self, width: u32) -> Result<(), String> {
        match self {
            Self::FitsContent if width < MIN_WIDTH => Err(format!("the width is {width} px")),
            Self::FitsContent => Ok(()),
            Self::Exactly(expected) => check_eq("the width", width, expected),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum IconOnlyStyle {
    Close,
    MutedPlus,
}

impl LabeledStyle {
    fn fill_role(self, state: State) -> Role {
        match (self, state) {
            (_, State::Disabled) => Role::Surface,
            (Self::Primary, State::Default) => Role::Accent,
            (Self::Primary, State::Hover) => Role::AccentHover,
            (Self::Primary, State::Pressed) => Role::AccentPressed,
            (_, State::Default) => Role::Fill,
            (_, State::Hover) => Role::FillHover,
            (_, State::Pressed) => Role::FillPressed,
        }
    }

    fn outline_role(self) -> Role {
        match self {
            Self::Standard | Self::StandardWithIcon => Role::BorderStrong,
            Self::Primary => Role::AccentBorder,
            Self::Danger => Role::DangerBorder,
        }
    }

    fn has_icon(self) -> bool {
        matches!(self, Self::StandardWithIcon | Self::Danger)
    }

    fn icon_role(self, state: State) -> Option<Role> {
        self.has_icon().then_some(match (self, state) {
            (_, State::Disabled) => Role::TextDisabled,
            (Self::Danger, _) => Role::DangerText,
            _ => Role::Text,
        })
    }

    fn label_role(self, state: State) -> Role {
        match (self, state) {
            (_, State::Disabled) => Role::TextDisabled,
            (Self::Primary, _) => Role::OnAccent,
            _ => Role::Text,
        }
    }
}

impl IconOnlyStyle {
    fn fill_role(state: State) -> Role {
        match state {
            State::Default | State::Disabled => Role::Surface,
            State::Hover => Role::Fill,
            State::Pressed => Role::FillHover,
        }
    }

    fn icon_role(self, state: State) -> Role {
        match (self, state) {
            (_, State::Disabled) => Role::TextDisabled,
            (Self::MutedPlus, State::Default) => Role::TextMuted,
            _ => Role::Text,
        }
    }
}

impl Kind {
    fn fill_role(self, state: State) -> Role {
        match self {
            Self::Labeled { style, .. } => style.fill_role(state),
            Self::IconOnly(_) => IconOnlyStyle::fill_role(state),
        }
    }

    fn outline(self, state: State) -> Outline {
        match (self, state) {
            (Self::Labeled { .. }, State::Disabled) => Outline::Dashed,
            (Self::Labeled { style, .. }, _) => Outline::Solid(style.outline_role()),
            (Self::IconOnly(_), _) => Outline::Solid(IconOnlyStyle::fill_role(state)),
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Outline {
    Solid(Role),
    Dashed,
}

#[derive(Debug, Clone, Copy)]
struct Button {
    name: &'static str,
    kind: Kind,
    height: Length,
}

impl Button {
    const fn labeled(name: &'static str, style: LabeledStyle, width: Width) -> Self {
        Self {
            name,
            kind: Kind::Labeled { style, width },
            height: Length::SizeRow,
        }
    }

    const fn icon_only(name: &'static str, style: IconOnlyStyle) -> Self {
        Self {
            name,
            kind: Kind::IconOnly(style),
            height: Length::SizeRow,
        }
    }

    const fn large(self) -> Self {
        Self {
            height: Length::SizeRowLarge,
            ..self
        }
    }
}

const CLOSE: Button = Button::icon_only("Close", IconOnlyStyle::Close);
const ADD: Button = Button::labeled("Add", LabeledStyle::StandardWithIcon, Width::FitsContent);
const DELETE: Button = Button::labeled("Delete", LabeledStyle::Danger, Width::FitsContent);
const CANCEL: Button = Button::labeled("Cancel", LabeledStyle::Standard, Width::FitsContent);
const SAVE: Button = Button::labeled("Save", LabeledStyle::Primary, Width::Exactly(MIN_WIDTH));
const KINDS_ROW: [Button; 5] = [CLOSE, ADD, DELETE, CANCEL, SAVE];

const UNLOCK: Button =
    Button::labeled("Unlock", LabeledStyle::Standard, Width::FitsContent).large();
const UNDO: Button = Button::labeled("Undo", LabeledStyle::Standard, Width::Exactly(72));
const EXPORT: Button = Button::labeled("Export", LabeledStyle::Standard, Width::FitsContent);
const NEW: Button = Button::icon_only("New", IconOnlyStyle::MutedPlus);
const SIZES_ROW: [Button; 4] = [UNLOCK, UNDO, EXPORT, NEW];

const SEND: Button = Button::labeled("Send", LabeledStyle::Standard, Width::Exactly(MIN_WIDTH));

#[derive(Debug, Clone, Copy)]
enum ExpectedState {
    AtRest { has_focus: bool },
    Hover { has_focus: bool },
    Pressed { has_focus: bool },
    Disabled { is_below_pointer: bool },
}

impl ExpectedState {
    fn state(self) -> State {
        match self {
            Self::AtRest { .. } => State::Default,
            Self::Hover { .. } => State::Hover,
            Self::Pressed { .. } => State::Pressed,
            Self::Disabled { .. } => State::Disabled,
        }
    }

    fn has_focus(self) -> bool {
        match self {
            Self::AtRest { has_focus }
            | Self::Hover { has_focus }
            | Self::Pressed { has_focus } => has_focus,
            Self::Disabled { .. } => false,
        }
    }

    fn visible_sides(self, rect: Rect, line_width: u32) -> Vec<Rect> {
        let Sides {
            top,
            left,
            bottom,
            right,
        } = rect.sides(line_width);
        match self {
            // The pointer at `ShownButton::pointer_target` covers a part of the
            // bottom side and of the right side.
            Self::Hover { .. }
            | Self::Pressed { .. }
            | Self::Disabled {
                is_below_pointer: true,
            } => vec![top, left],
            Self::AtRest { .. }
            | Self::Disabled {
                is_below_pointer: false,
            } => vec![top, left, bottom, right],
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ShownButton {
    button: Button,
    rect: Rect,
}

impl ShownButton {
    fn find(ui: &mut UiSession, button: Button) -> Result<Self, String> {
        Ok(Self {
            button,
            rect: ui.widget(button.name)?,
        })
    }

    fn pointer_target(self) -> (i32, i32) {
        // The pointer covers no letter and no icon here.
        (self.rect.x_end() - 5, self.rect.y_end() - 5)
    }

    fn check(self, screen: &Screen, expected: ExpectedState) -> Result<(), String> {
        let state = expected.state();
        let rect = self.rect;
        check_eq(
            "the height",
            rect.height,
            screen.look.length(self.button.height),
        )
        .and_then(|()| self.check_outline_and_fill(screen, expected))
        .and_then(|()| match self.button.kind {
            Kind::IconOnly(style) => ShownIconOnlyButton { rect, style }.check(screen, state),
            Kind::Labeled { style, width } => {
                ShownLabeledButton { rect, style, width }.check(screen, state)
            }
        })
        .and_then(|()| self.check_focus_ring(screen, expected))
        .map_err(|e| format!("{}: {e}", self.button.name))
    }

    fn check_outline_and_fill(
        self,
        screen: &Screen,
        expected: ExpectedState,
    ) -> Result<(), String> {
        // In a disabled icon-only button, only 2 rows are free between the dashed line
        // below the icon and the bottom outline.
        const FREE_PADDING: u32 = 2;

        let state = expected.state();
        let line = screen.look.length(Length::LineWidth);
        let outline = self.button.kind.outline(state);
        for side in expected.visible_sides(self.rect, line) {
            match outline {
                Outline::Solid(role) => screen.check_fill(side, role)?,
                Outline::Dashed => screen.check_dashed_line(side, Role::Surface)?,
            }
        }
        let fill = self.button.kind.fill_role(state);
        expected
            .visible_sides(self.rect.shrink(line), FREE_PADDING)
            .into_iter()
            .try_for_each(|side| screen.check_fill(side, fill))
    }

    fn check_focus_ring(self, screen: &Screen, expected: ExpectedState) -> Result<(), String> {
        let look = screen.look;
        let ring_role = if expected.has_focus() {
            Role::AccentBorder
        } else {
            Role::Surface
        };
        let ring = look.focus_ring_around(self.rect);
        for side in expected.visible_sides(ring, look.length(Length::LineFocus)) {
            screen.check_fill(side, ring_role)?;
        }
        let gap = look.length(Length::LineFocusGap);
        expected
            .visible_sides(self.rect.expand(gap), gap)
            .into_iter()
            .try_for_each(|side| screen.check_fill(side, Role::Surface))
    }

    fn check_no_tooltip_below(self, screen: &Screen) -> Result<(), String> {
        let gap = screen.look.length(Length::Space8);
        screen.check_fill(self.rect.rows_below(2 * gap..3 * gap), Role::Surface)
    }
}

#[derive(Debug, Clone, Copy)]
struct ShownIconOnlyButton {
    rect: Rect,
    style: IconOnlyStyle,
}

impl ShownIconOnlyButton {
    fn icon_area(self, look: &Look) -> Rect {
        let left = (self.rect.width - look.length(Length::SizeIcon)) / 2;
        look.icon_in_row(self.rect, left)
    }

    fn check(self, screen: &Screen, state: State) -> Result<(), String> {
        let look = screen.look;
        check_eq("the width", self.rect.width, self.rect.height)?;
        let tolerance = match self.style {
            IconOnlyStyle::Close => DIAGONAL_LINE_TOLERANCE,
            IconOnlyStyle::MutedPlus => ANTIALIASED_TOLERANCE,
        };
        let area = self.icon_area(look);
        screen.find_ink(area, self.style.icon_role(state), tolerance)?;
        if state != State::Disabled {
            return Ok(());
        }
        let gap = look.length(Length::Space2);
        let below_icon = area.rows_below(gap..gap + look.length(Length::LineWidth));
        screen.check_dashed_line(below_icon, Role::Surface)
    }
}

#[derive(Debug, Clone, Copy)]
struct ShownLabeledButton {
    rect: Rect,
    style: LabeledStyle,
    width: Width,
}

impl ShownLabeledButton {
    fn icon_area(self, look: &Look) -> Rect {
        look.icon_in_row(self.rect, look.length(Length::Space12))
    }

    fn check(self, screen: &Screen, state: State) -> Result<(), String> {
        let style = self.style;
        self.width.check(self.rect.width)?;
        if let Some(role) = style.icon_role(state) {
            let area = self.icon_area(screen.look);
            let icon = screen.find_ink(area, role, ANTIALIASED_TOLERANCE)?;
            // The octagon of the icon `danger` has a margin of 1 px in its area.
            if style == LabeledStyle::Danger {
                check_eq("the place of the icon", icon, area.shrink(1))?;
            }
        }

        let label_area = self.label_area(screen.look);
        screen.find_ink(label_area, style.label_role(state), ANTIALIASED_TOLERANCE)?;
        match (state, self.width) {
            (State::Disabled, _) => screen.check_no_enabled_text(label_area),
            (State::Default, Width::FitsContent) => self.check_padding_at_rest(screen),
            _ => Ok(()),
        }
    }

    fn label_left(self, look: &Look) -> u32 {
        let padding = look.length(Length::Space12);
        if self.style.has_icon() {
            padding + look.length(Length::SizeIcon) + look.length(Length::Space8)
        } else {
            padding
        }
    }

    fn label_area(self, look: &Look) -> Rect {
        let line = look.length(Length::LineWidth);
        let gap = look.length(Length::Space8);
        let left = self.label_left(look) - gap;
        // The pointer can cover the right end of the right padding.
        let right = self.rect.width - gap;
        self.rect
            .rows(line..self.rect.height - line)
            .columns(left..right)
    }

    fn check_padding_at_rest(self, screen: &Screen) -> Result<(), String> {
        // At rest, the label and the fill of an enabled button differ by 175 or more in one
        // channel in both themes, so a pixel without a part of a letter is outside this
        // tolerance.
        const LETTER_EDGE_TOLERANCE: u8 = 150;

        let look = screen.look;
        let letters = screen.find_ink(
            self.label_area(look),
            self.style.label_role(State::Default),
            LETTER_EDGE_TOLERANCE,
        )?;
        let label_left = self.label_left(look) as i32;
        let right_padding = look.length(Length::Space12) as i32;
        check_side_bearing("left", letters.x - (self.rect.x + label_left))?;
        check_side_bearing("right", self.rect.x_end() - right_padding - letters.x_end())
    }
}

fn shot_prefix(look: &Look) -> &'static str {
    match look.theme().base() {
        Base::Light => "button",
        Base::Dark => "button-dark",
    }
}

fn check_rows(
    ui: &mut UiSession,
    shot: &str,
    look: &Look,
    rows: &[&[Button]],
    expected_state_of: impl Fn(Button) -> ExpectedState,
) -> Result<(), String> {
    let mut shown = Vec::new();
    for row in rows {
        let row = row
            .iter()
            .map(|&button| ShownButton::find(ui, button))
            .collect::<Result<Vec<_>, _>>()?;
        check_gaps(&row, look)?;
        shown.extend(row);
    }
    check_shot(ui, shot, look, [], |screen, []| {
        shown
            .into_iter()
            .try_for_each(|shown| shown.check(screen, expected_state_of(shown.button)))
    })
}

fn check_gaps(row: &[ShownButton], look: &Look) -> Result<(), String> {
    for (left, right) in row.iter().zip(row.iter().skip(1)) {
        check_eq(
            &format!("the gap at the left of {}", right.button.name),
            right.rect.x - left.rect.x_end(),
            look.length(Length::Space8) as i32,
        )?;
    }
    Ok(())
}

fn check_all_at_rest(
    ui: &mut UiSession,
    shot: &str,
    look: &Look,
    focused: Option<&str>,
) -> Result<(), String> {
    ui.park_pointer()?;
    check_rows(ui, shot, look, &[&KINDS_ROW, &SIZES_ROW], |button| {
        ExpectedState::AtRest {
            has_focus: focused == Some(button.name),
        }
    })
}

fn activated_buttons(ui: &mut UiSession) -> Vec<String> {
    ui.values_after(0, "button: activated ")
}

fn check_no_activation_since(
    ui: &mut UiSession,
    activated_before: Vec<String>,
) -> Result<(), String> {
    ui.sleep(FRAME_SETTLE)?;
    check_eq(
        "the activated buttons",
        activated_buttons(ui),
        activated_before,
    )
}

fn check_hover_press_and_release(
    ui: &mut UiSession,
    look: &Look,
    focused: Option<&str>,
) -> Result<(), String> {
    let prefix = shot_prefix(look);
    for button in KINDS_ROW.into_iter().chain([NEW]) {
        let name = button.name;
        let shown = ShownButton::find(ui, button)?;
        let has_focus = focused == Some(name);
        ui.move_to(shown.pointer_target())?;
        let has_tooltip = matches!(button.kind, Kind::IconOnly(_));
        if has_tooltip {
            ui.wait_for("widget tooltip")?;
            look.check_tooltip_below(shown.rect, ui.widget("tooltip")?)?;
        }
        check_shot(
            ui,
            &format!("{prefix}-hover-{name}"),
            look,
            [],
            |screen, []| {
                shown.check(screen, ExpectedState::Hover { has_focus })?;
                if has_tooltip {
                    Ok(())
                } else {
                    shown.check_no_tooltip_below(screen)
                }
            },
        )?;

        let activated = activated_buttons(ui);
        ui.press(MouseButton::Left)?;
        check_shot(
            ui,
            &format!("{prefix}-pressed-{name}"),
            look,
            [],
            |screen, []| shown.check(screen, ExpectedState::Pressed { has_focus }),
        )?;
        check_no_activation_since(ui, activated)?;
        ui.release(MouseButton::Left)?;
        ui.wait_for(&format!("activated {name}"))?;
    }
    Ok(())
}

fn check_release_outside_the_button(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let activated = activated_buttons(ui);
    let cancel = ShownButton::find(ui, CANCEL)?;
    ui.move_to(cancel.pointer_target())?;
    ui.press(MouseButton::Left)?;
    ui.park_pointer()?;
    let shot = format!("{}-left", shot_prefix(look));
    check_rows(ui, &shot, look, &[&KINDS_ROW], |_| ExpectedState::AtRest {
        has_focus: false,
    })?;
    ui.release(MouseButton::Left)?;
    check_no_activation_since(ui, activated)
}

fn check_tab_space_and_enter(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    ui.park_pointer()?;
    for Button { name, .. } in KINDS_ROW {
        ui.key("tab")?;
        ui.wait_for(&format!("focus {name}"))?;
        let shot = format!("{}-focus-{name}", shot_prefix(look));
        check_rows(ui, &shot, look, &[&KINDS_ROW], |button| {
            ExpectedState::AtRest {
                has_focus: button.name == name,
            }
        })?;
        ui.key("spc")?;
        ui.wait_for(&format!("activated {name}"))?;
        ui.key("ret")?;
        ui.wait_for("activated ")?;
        if activated_buttons(ui).last().map(String::as_str) != Some(SAVE.name) {
            return Err(format!(
                "Enter on {name} did not activate the primary button"
            ));
        }
    }
    Ok(())
}

fn toggle_kinds_disabled(ui: &mut UiSession, are_disabled_after: bool) -> Result<(), String> {
    ui.key("f8")?;
    ui.wait_for(&format!("disabled={are_disabled_after}"))
}

fn check_disabled_buttons(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let prefix = shot_prefix(look);
    ui.park_pointer()?;
    let enabled = KINDS_ROW
        .into_iter()
        .map(|button| ShownButton::find(ui, button))
        .collect::<Result<Vec<_>, _>>()?;
    toggle_kinds_disabled(ui, true)?;
    check_rows(
        ui,
        &format!("{prefix}-disabled"),
        look,
        &[&KINDS_ROW],
        |_| ExpectedState::Disabled {
            is_below_pointer: false,
        },
    )?;

    let activated = activated_buttons(ui);
    for enabled in enabled {
        let disabled = ShownButton::find(ui, enabled.button)?;
        if disabled.rect != enabled.rect {
            return Err(format!(
                "{} moved when it became disabled",
                enabled.button.name
            ));
        }
        ui.move_to(disabled.pointer_target())?;
        ui.wait_for("widget tooltip")?;
        look.check_tooltip_below(disabled.rect, ui.widget("tooltip")?)?;
        ui.click(MouseButton::Left)?;
    }
    ui.key("ret")?;
    check_no_activation_since(ui, activated)?;

    let delete = ShownButton::find(ui, DELETE)?;
    ui.move_to(delete.pointer_target())?;
    ui.wait_for("widget tooltip")?;
    check_shot(
        ui,
        &format!("{prefix}-disabled-reason"),
        look,
        [],
        |screen, []| {
            delete.check(
                screen,
                ExpectedState::Disabled {
                    is_below_pointer: true,
                },
            )
        },
    )?;
    check_disabled_button_of_a_form(ui, look)?;
    toggle_kinds_disabled(ui, false)
}

fn check_disabled_button_of_a_form(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let send = ShownButton::find(ui, SEND)?;
    ui.move_to(send.pointer_target())?;
    ui.sleep(look.theme().times().tooltip_delay)?;
    let shot = format!("{}-disabled-form", shot_prefix(look));
    check_shot(ui, &shot, look, [], |screen, []| {
        send.check(
            screen,
            ExpectedState::Disabled {
                is_below_pointer: true,
            },
        )?;
        send.check_no_tooltip_below(screen)
    })
}

/// The strip takes the focus. After the shots, it closes and the demo gets the
/// focus again. `focused` is the button that shows the gray ring.
fn check_without_focus(ui: &mut UiSession, base: Base, focused: &str) -> Result<(), String> {
    ui.key("f6")?;
    ui.wait_for("button-strip: ready")?;
    let strip = ui.widget("strip")?;
    ui.move_to(strip.center())?;
    ui.click(MouseButton::Left)?;
    wait_for_window_focus(ui, false)?;
    let look = Look::new(base, Focus::Unfocused);
    let shot = format!("{}-no-focus", look.shot_prefix());
    check_at_rest(ui, &shot, &look, Some(focused))?;

        let save = ShownButton::find(ui, SAVE)?;
        ui.move_to(save.pointer_target())?;
        let shot = format!("{prefix}-no-focus-hover");
        check_shot(ui, &shot, &look, [], |screen, []| {
            let has_focus = focused == SAVE.name;
            save.check(screen, ExpectedState::Hover { has_focus })
        })?;
        ui.park_pointer()
    })
}

fn availability(disabled_reason: Option<&str>) -> Availability {
    match disabled_reason {
        Some(reason) => Availability::Disabled {
            reason: Some(reason.to_owned()),
        },
        None => Availability::Enabled,
    }
}

fn icon_only_record(icon: Icon, tooltip: &str, disabled_reason: Option<&str>) -> Record {
    Record::Control(ControlRecord {
        name: ControlName::ActionIcon(icon),
        availability: availability(disabled_reason),
        shortcut: None,
        tooltip: Some(tooltip.to_owned()),
    })
}

fn label_record(label: &str) -> Record {
    Record::Label {
        kind: TextKind::Button,
        text: label.to_owned(),
    }
}

fn labeled_records(
    label: &str,
    tooltip: Option<&str>,
    disabled_reason: Option<&str>,
) -> [Record; 2] {
    [
        label_record(label),
        Record::Control(ControlRecord {
            name: ControlName::VisibleLabel(label.to_owned()),
            availability: availability(disabled_reason),
            shortcut: None,
            tooltip: tooltip.map(str::to_owned),
        }),
    ]
}

fn expected_record_lines(kinds_disabled_reason: Option<&str>) -> Vec<String> {
    let line = |record: Record| format!("{record:?}");
    let reason = kinds_disabled_reason;

    let close_tooltip = reason.map_or("Close".to_owned(), |reason| format!("Close  {reason}"));
    let mut lines = vec![line(icon_only_record(Icon::Close, &close_tooltip, reason))];
    for Button { name, .. } in [ADD, DELETE, CANCEL, SAVE] {
        lines.extend(labeled_records(name, reason, reason).map(line));
    }
    lines.push("primary Save window=true".to_owned());
    for Button { name, .. } in [UNLOCK, UNDO] {
        lines.extend(labeled_records(name, None, None).map(line));
    }
    let export = Record::Control(ControlRecord {
        name: ControlName::VisibleLabel(EXPORT.name.to_owned()),
        availability: Availability::Enabled,
        shortcut: Some("Ctrl+E".to_owned()),
        tooltip: Some("Export  Ctrl+E".to_owned()),
    });
    lines.extend([label_record(EXPORT.name), export].map(line));
    lines.push(line(icon_only_record(Icon::Plus, NEW.name, None)));
    lines.extend(labeled_records(SEND.name, None, Some("Enter a name first.")).map(line));
    lines
}

fn check_records(ui: &mut UiSession, kinds_disabled_reason: Option<&str>) -> Result<(), String> {
    let first_line = ui.request_audit_records("button")?;
    check_eq(
        "the audit records",
        ui.values_after(first_line, "button: record "),
        expected_record_lines(kinds_disabled_reason),
    )
}

#[test]
fn the_buttons_have_the_look_and_the_behavior_of_the_design() {
    UiRun::new("button", host_env!())
        .time_limit(Duration::from_secs(240))
        .run(|ui| {
            ui.wait_for("button: ready")?;
            let light = Look::built_in(Base::Light);
            check_all_at_rest(ui, "button-light", &light, None)?;
            check_records(ui, None)?;
            check_disabled_buttons(ui, &light)?;
            check_release_outside_the_button(ui, &light)?;
            check_hover_press_and_release(ui, &light, None)?;
            check_tab_space_and_enter(ui, &light)?;
            check_window_without_focus(ui, Base::Light, SAVE.name)?;

            ui.select_dark_theme("button")?;
            let dark = Look::built_in(Base::Dark);
            check_all_at_rest(ui, "button-dark", &dark, Some(SAVE.name))?;
            check_hover_press_and_release(ui, &dark, Some(SAVE.name))?;
            ui.park_pointer()?;
            ui.chord(&["shift", "tab"])?;
            ui.wait_for("focus Cancel")?;
            check_all_at_rest(ui, "button-dark-focus", &dark, Some(CANCEL.name))?;
            check_window_without_focus(ui, Base::Dark, CANCEL.name)?;
            check_disabled_buttons(ui, &dark)?;

            toggle_kinds_disabled(ui, true)?;
            check_records(ui, Some("Select a note first."))?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
