use std::time::Duration;

use muffin_theme::{Base, Focus, Length, Role, TextStyle};
use test_look::{ANTIALIASED_TOLERANCE, Look, MAX_SIDE_BEARING, Screen, check_shot};
use test_support::screen::{Rect, Sides};
use test_support::ui::{MouseButton, UiRun, UiSession};
use test_support::vnc::FRAME_SETTLE;
use test_support::{check_eq, host_env};

const EXAMINED_FILL_WIDTH: u32 = 2;

#[derive(Debug, Clone, Copy)]
enum ActionButton {
    Primary,
    Danger,
    DisabledPrimary,
}

impl ActionButton {
    fn warning_icon_width(self, look: &Look) -> u32 {
        match self {
            Self::Primary | Self::DisabledPrimary => 0,
            Self::Danger => look.length(Length::SizeIcon) + look.length(Length::Space8),
        }
    }

    fn check(self, screen: &Screen, button: Rect) -> Result<(), String> {
        match self {
            Self::Primary => check_button(screen, button, Role::AccentBorder, Role::Accent),
            Self::Danger => check_button(screen, button, Role::DangerBorder, Role::Fill),
            Self::DisabledPrimary => check_disabled_button(screen, button),
        }
    }
}

struct Parts {
    content: Rect,
    dialog: Rect,
    title: Rect,
    action: Rect,
    cancel: Rect,
}

impl Parts {
    fn read(ui: &mut UiSession) -> Result<Self, String> {
        let names = ["content", "dialog", "title", "action", "cancel"];
        let [content, dialog, title, action, cancel] = ui.widgets(names)?;
        Ok(Self {
            content,
            dialog,
            title,
            action,
            cancel,
        })
    }

    fn check(&self, screen: &Screen, action: ActionButton) -> Result<(), String> {
        self.check_dialog_place(screen.look)?;
        self.check_title_place(screen.look, action)?;
        self.check_button_places(screen.look)?;
        check_dialog_frame(screen, self.dialog)?;
        check_text(screen, "title", self.title, Role::Text)?;
        check_button(screen, self.cancel, Role::BorderStrong, Role::Fill)?;
        action.check(screen, self.action)
    }

    fn check_dialog_place(&self, look: &Look) -> Result<(), String> {
        let Self {
            content, dialog, ..
        } = *self;
        let normal_width = look.length(Length::SizeDialogWidth);
        let min_side_space = look.length(Length::Space16);
        let width = if content.width < normal_width + 2 * min_side_space {
            content.width
        } else {
            normal_width
        };
        check_eq("width of the dialog", dialog.width, width)?;
        check_eq("top of the dialog", dialog.y, content.y)?;
        let left_space = dialog.x.abs_diff(content.x);
        let right_space = content.x_end().abs_diff(dialog.x_end());
        if left_space.abs_diff(right_space) > 1 {
            return Err(format!("{dialog} is not in the center of {content}"));
        }
        Ok(())
    }

    fn check_title_place(&self, look: &Look, action: ActionButton) -> Result<(), String> {
        let padding = look.length(Length::Space16);
        let title_indent = padding + action.warning_icon_width(look);
        check_eq(
            "corner of the title",
            self.title.top_left(),
            (
                self.dialog.x + title_indent as i32,
                self.dialog.y + padding as i32,
            ),
        )
    }

    fn check_button_places(&self, look: &Look) -> Result<(), String> {
        let Self {
            dialog,
            action,
            cancel,
            ..
        } = *self;
        let button_row = dialog
            .shrink(look.length(Length::Space16))
            .last_rows(look.length(Length::SizeRow));
        let expected_action = button_row.last_columns(action.width);
        check_eq("place of the action button", action, expected_action)?;
        let cancel_end = action.x - look.length(Length::Space8) as i32;
        let expected_cancel = button_row.screen_columns(cancel.x..cancel_end);
        check_eq("place of `Cancel`", cancel, expected_cancel)
    }
}

fn check_dialog_frame(screen: &Screen, dialog: Rect) -> Result<(), String> {
    let look = screen.look;
    let line_width = look.length(Length::LineWindow);
    // The dialog has no border at the top, where it touches the menu row.
    let Sides {
        left,
        right,
        bottom,
        ..
    } = dialog.sides(line_width);
    for side in [left, right, bottom] {
        screen.check_fill(side, Role::AccentBorder)?;
    }

    let inside = dialog
        .screen_columns(left.x_end()..right.x)
        .without_last_rows(line_width);
    let above_title = inside.rows(0..look.length(Length::Space8));
    screen.check_fill(above_title, Role::SurfaceRaised)?;
    let padding = look.length(Length::Space16);
    let before_ring = inside.columns(0..padding - line_width - look.focus_ring_outset());
    screen.check_fill(before_ring, Role::SurfaceRaised)
}

fn check_text(screen: &Screen, name: &str, place: Rect, role: Role) -> Result<(), String> {
    if screen.pixel_count(place, role) == 0 {
        return Err(format!("no pixel of the {name} has the color of {role:?}"));
    }
    let letters = screen.find_ink(place, role, ANTIALIASED_TOLERANCE)?;
    if letters.x.abs_diff(place.x) > MAX_SIDE_BEARING {
        return Err(format!("the {name} starts at {letters} in {place}"));
    }
    Ok(())
}

fn check_button(screen: &Screen, button: Rect, outline: Role, fill: Role) -> Result<(), String> {
    screen.check_outline(button, outline)?;
    let inside = button.shrink(screen.look.length(Length::LineWidth));
    screen.check_border(inside, EXAMINED_FILL_WIDTH, fill)
}

fn check_disabled_button(screen: &Screen, button: Rect) -> Result<(), String> {
    screen.check_dashed_outline(button, Role::SurfaceRaised)?;
    let inside = button.shrink(screen.look.length(Length::LineWidth));
    screen.check_border(inside, EXAMINED_FILL_WIDTH, Role::SurfaceRaised)
}

fn check_fill_below_pointer(screen: &Screen, button: Rect, fill: Role) -> Result<(), String> {
    let inside = button.shrink(screen.look.length(Length::LineWidth));
    let sides = inside.sides(EXAMINED_FILL_WIDTH);
    let sides_without_pointer = [sides.top, sides.left];
    sides_without_pointer
        .into_iter()
        .try_for_each(|side| screen.check_fill(side, fill))
}

fn check_half_complete_progress_bar(screen: &Screen, track: Rect) -> Result<(), String> {
    check_eq(
        "height of the progress bar",
        track.height,
        screen.look.length(Length::SizeProgress),
    )?;
    let middle = track.width / 2;
    let before_middle = track.columns(0..middle).without_last_columns(1);
    screen.check_fill(before_middle, Role::AccentBorder)?;
    screen.check_fill(track.columns(middle + 1..track.width), Role::FillHover)
}

fn count_dialog_events(ui: &mut UiSession) -> usize {
    ["answer ", "activated ", "deleted", "exported "]
        .into_iter()
        .map(|event| ui.count_lines_with(&format!("dialog: {event}")))
        .sum()
}

fn check_no_dialog_event(
    ui: &mut UiSession,
    input_name: &str,
    input: impl FnOnce(&mut UiSession) -> Result<(), String>,
) -> Result<(), String> {
    let count_before = count_dialog_events(ui);
    input(ui)?;
    ui.sleep(FRAME_SETTLE)?;
    check_eq(input_name, count_dialog_events(ui), count_before)
}

fn open_export_dialog_with_focused_button(ui: &mut UiSession) -> Result<(), String> {
    ui.key("spc")?;
    ui.wait_for("activated open-export")?;
    ui.wait_for("focus name")
}

fn check_export_dialog(ui: &mut UiSession, name: &str, look: &Look) -> Result<(), String> {
    ui.park_pointer()?;
    let parts = Parts::read(ui)?;
    let widgets = ["name-label", "name", "format", "completed"];
    let [name_label, input, format, completed] = ui.widgets(widgets)?;

    let label_height = look.line_height(TextStyle::Caption);
    let label_gap = look.length(Length::Space4);
    let row_gap = look.length(Length::Space16);
    let format_label_top = input.y_end() + row_gap as i32;
    let format_top = format_label_top + (label_height + label_gap) as i32;
    check_eq("top of the format", format.y, format_top)?;
    let completed_top = format.y_end() + row_gap as i32;
    check_eq("top of the checkbox", completed.y, completed_top)?;
    let format_label = format.screen_rows(format_label_top..format_label_top + label_height as i32);

    check_shot(ui, name, look, [], |screen, []| {
        parts.check(screen, ActionButton::Primary)?;
        screen.check_focus_ring(input, Role::SurfaceRaised)?;
        check_text(screen, "label of the input", name_label, Role::TextMuted)?;
        check_text(screen, "label of the format", format_label, Role::TextMuted)
    })
}

fn check_window_behind_dialog_ignores_pointer(
    ui: &mut UiSession,
    look: &Look,
) -> Result<(), String> {
    let behind = ui.widget("open-export")?;
    ui.move_to(look.pointer_at_right_end(behind))?;
    check_shot(ui, "dialog-behind", look, [], |screen, []| {
        check_fill_below_pointer(screen, behind, Role::Fill)
    })?;
    check_no_dialog_event(ui, "events after a press behind the dialog", |ui| {
        ui.click(MouseButton::Left)
    })
}

fn check_hover_in_dialog(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let cancel = ui.widget("cancel")?;
    ui.move_to(look.pointer_at_right_end(cancel))?;
    check_shot(ui, "dialog-hover", look, [], |screen, []| {
        check_fill_below_pointer(screen, cancel, Role::FillHover)
    })
}

fn move_focus_through_dialog(ui: &mut UiSession) -> Result<(), String> {
    ui.park_pointer()?;
    // The radio buttons and the checkbox are before `Cancel`, and the demo prints no line for
    // them.
    ui.key("tab")?;
    ui.key("tab")?;
    for name in ["cancel", "action", "name"] {
        ui.key("tab")?;
        ui.wait_for(&format!("focus {name}"))?;
    }
    Ok(())
}

fn clear_note_name(ui: &mut UiSession) -> Result<(), String> {
    ui.chord(&["ctrl", "a"])?;
    ui.key("backspace")?;
    ui.wait_for("widget reason")
}

fn check_dialog_without_name(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let parts = Parts::read(ui)?;
    check_shot(ui, "dialog-reason", look, ["reason"], |screen, [reason]| {
        parts.check(screen, ActionButton::DisabledPrimary)?;
        check_text(screen, "reason", reason, Role::TextMuted)
    })?;
    check_no_dialog_event(ui, "events after Enter without a name", |ui| ui.key("ret"))
}

fn start_and_cancel_export(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let before = Parts::read(ui)?;
    ui.key("ret")?;
    ui.wait_for("answer confirm")?;
    ui.wait_for("widget progress")?;
    let parts = Parts::read(ui)?;
    check_eq("dialog of the export", parts.dialog, before.dialog)?;
    check_eq("`Cancel` of the export", parts.cancel, before.cancel)?;
    let widgets = ["progress", "reason"];
    check_shot(ui, "dialog-running", look, widgets, |screen, places| {
        let [track, message] = places;
        parts.check(screen, ActionButton::DisabledPrimary)?;
        check_half_complete_progress_bar(screen, track)?;
        check_text(screen, "message", message, Role::TextMuted)
    })?;
    check_no_dialog_event(ui, "events after Enter during the export", |ui| {
        ui.key("ret")
    })?;
    ui.click_widget("cancel")?;
    ui.wait_for("answer cancel, runs=true")?;
    ui.park_pointer()?;
    ui.wait_for("focus open-export")?;
    let widgets = ["open-export"];
    check_shot(ui, "dialog-closed", look, widgets, |screen, [opener]| {
        screen.check_focus_ring(opener, Role::Surface)
    })
}

fn complete_export_and_open_dialog_again(ui: &mut UiSession) -> Result<(), String> {
    ui.key("ret")?;
    ui.wait_for("answer confirm")?;
    ui.key("f9")?;
    // The program closes the dialog in this frame, and the next key must already go to the
    // button that opened the dialog.
    ui.key("spc")?;
    ui.wait_for("exported \"Shopping list\"")?;
    ui.wait_for("activated open-export")?;
    ui.wait_for("focus name")
}

fn cancel_export_dialog_with_escape(ui: &mut UiSession) -> Result<(), String> {
    ui.key("esc")?;
    ui.wait_for("answer cancel, runs=false")?;
    ui.wait_for("focus open-export")
}

fn check_delete_dialog(ui: &mut UiSession, name: &str, look: &Look) -> Result<(), String> {
    ui.park_pointer()?;
    let parts = Parts::read(ui)?;
    let [icon, text] = ui.widgets(["warning", "text"])?;
    let left = parts.dialog.x + look.length(Length::Space16) as i32;
    check_eq("left edge of the warning icon", icon.x, left)?;
    check_eq("left edge of the text", text.x, left)?;
    look.check_icon_size(icon)?;
    check_shot(ui, name, look, [], |screen, []| {
        parts.check(screen, ActionButton::Danger)?;
        check_text(screen, "text", text, Role::Text)?;
        let drawing = screen.find_ink(icon, Role::WarningText, ANTIALIASED_TOLERANCE)?;
        if drawing.width <= icon.width / 2 || drawing.height <= icon.height / 2 {
            return Err(format!("{icon} has only a part of the warning icon"));
        }
        screen.check_focus_ring(parts.cancel, Role::SurfaceRaised)
    })
}

fn check_delete_dialog_without_focus(
    ui: &mut UiSession,
    name: &str,
    base: Base,
) -> Result<(), String> {
    let look = Look::built_in(base).with_focus(Focus::Unfocused);
    ui.without_focus("dialog", |ui| check_delete_dialog(ui, name, &look))
}

/// The strip takes the focus. After the shot, it closes and the demo gets the
/// focus again.
fn check_without_focus(ui: &mut UiSession, base: Base, name: &str) -> Result<(), String> {
    ui.key("f6")?;
    ui.wait_for("dialog-strip: ready")?;
    let strip = ui.widget("strip")?;
    ui.move_to(strip.center())?;
    ui.click(MouseButton::Left)?;
    wait_for_window_focus(ui, false)?;
    check_question(ui, name, &Look::new(base, Focus::Unfocused))?;
    ui.key("esc")?;
    wait_for_window_focus(ui, true)
}

fn run_export_through_dialog(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    ui.key("tab")?;
    ui.wait_for("focus open-export")?;
    open_export_dialog_with_focused_button(ui)?;
    check_export_dialog(ui, "dialog-form-light", look)?;
    check_records(
        ui,
        [
            "Label { kind: DialogTitle, text: \"Export the note\" }",
            "primary Export",
            "Label { kind: Button, text: \"Cancel\" }",
        ],
    )?;
    check_window_behind_dialog_ignores_pointer(ui, look)?;
    check_hover_in_dialog(ui, look)?;
    move_focus_through_dialog(ui)?;
    clear_note_name(ui)?;
    check_dialog_without_name(ui, look)?;
    ui.type_text("muffins")?;
    start_and_cancel_export(ui, look)?;
    open_export_dialog_with_focused_button(ui)?;
    complete_export_and_open_dialog_again(ui)?;
    cancel_export_dialog_with_escape(ui)
}

fn open_delete_dialog(ui: &mut UiSession) -> Result<(), String> {
    ui.key("tab")?;
    ui.wait_for("focus open-delete")?;
    ui.key("spc")?;
    ui.wait_for("activated open-delete")?;
    ui.wait_for("focus cancel")
}

fn check_records_of_delete_dialog(ui: &mut UiSession) -> Result<(), String> {
    check_records(
        ui,
        [
            "Label { kind: DialogTitle, text: \"Delete 3 notes permanently?\" }",
            "Label { kind: Message, text: \"You cannot undo this action.\" }",
            "Label { kind: Button, text: \"Delete 3 notes\" }",
        ],
    )
}

fn delete_only_with_focused_action_button(ui: &mut UiSession) -> Result<(), String> {
    check_no_dialog_event(ui, "events after Enter before a deletion", |ui| {
        ui.key("ret")
    })?;
    ui.key("tab")?;
    ui.wait_for("focus action")?;
    ui.key("spc")?;
    ui.wait_for("dialog: deleted")?;
    ui.wait_for("focus open-delete")
}

fn check_export_dialog_in_narrow_window(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    ui.key("f8")?;
    ui.wait_for("narrow=true")?;
    ui.sleep(FRAME_SETTLE)?;
    check_export_dialog(ui, "dialog-narrow", look)?;
    let [content, dialog] = ui.widgets(["content", "dialog"])?;
    check_eq(
        "columns of the dialog",
        dialog.x..dialog.x_end(),
        content.x..content.x_end(),
    )
}

#[test]
fn dialogs_have_the_design_and_keep_the_focus_until_the_user_answers() {
    UiRun::new("dialog", host_env!())
        .time_limit(Duration::from_secs(240))
        .run(|ui| {
            ui.wait_for("dialog: ready")?;
            let light = Look::built_in(Base::Light);
            run_export_through_dialog(ui, &light)?;
            open_delete_dialog(ui)?;
            check_records_of_delete_dialog(ui)?;
            check_delete_dialog(ui, "dialog-danger-light", &light)?;
            check_delete_dialog_without_focus(ui, "dialog-no-focus", Base::Light)?;

            ui.key("f5")?;
            ui.wait_for("dialog: theme dark")?;
            let dark = Look::built_in(Base::Dark);
            check_delete_dialog(ui, "dialog-danger-dark", &dark)?;
            check_delete_dialog_without_focus(ui, "dialog-dark-no-focus", Base::Dark)?;
            delete_only_with_focused_action_button(ui)?;

            ui.chord(&["shift", "tab"])?;
            ui.wait_for("focus open-export")?;
            open_export_dialog_with_focused_button(ui)?;
            check_export_dialog(ui, "dialog-form-dark", &dark)?;
            check_export_dialog_in_narrow_window(ui, &dark)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
