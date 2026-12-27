//! This program breaks each rule of [`muffin_ui::audit`] one time. Each row
//! shows the name of a rule and an element that breaks it.
//!
//! The source also breaks each rule of `//tools/design_lint` one time. The test
//! `design_lint` reads the comments that start with `Breaks`: each one names the
//! rule that the next line breaks.

use egui::{
    Align2, Color32, CornerRadius, Frame, Rect, Response, RichText, Sense, Shadow, Ui, vec2,
};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::audit::{
    self, Availability, ControlName, ControlRecord, MenuEntry, MenuOutline, Record,
};
use muffin_ui::icons::{self, Icon};
use muffin_ui::states::{Control, Element, State};
use muffin_ui::tooltip::Tooltip;
use muffin_ui::writing::TextKind;
use muffin_ui::{dashed, probe, runtime, style, text};
use test_guest::exit_on_error;

const NAME: &str = "audit-bad";

const RULE_COLUMN_WIDTH: f32 = 128.0;

fn show(ui: &mut Ui) {
    ui.add_space(style::appearance(ui.ctx()).length(Length::Space16));
    show_rule(ui, "label", |ui| {
        audit::record(ui.ctx(), || Record::Label {
            kind: TextKind::Button,
            text: "Yes".to_owned(),
        });
        // Breaks `egui-widget`.
        ui.button("Yes")
    });
    show_rule(ui, "disabled-reason", |ui| {
        audit::record(ui.ctx(), || {
            Record::Control(ControlRecord {
                availability: Availability::Disabled { reason: None },
                ..control_record(ControlName::VisibleLabel("Delete".to_owned()))
            })
        });
        add_control_without_record(ui, "Delete", Element::Fill, false)
    });
    show_rule(ui, "needless-tooltip", |ui| {
        let name = "Rename";
        audit::record(ui.ctx(), || {
            Record::Control(ControlRecord {
                tooltip: Some(name.to_owned()),
                ..control_record(ControlName::VisibleLabel(name.to_owned()))
            })
        });
        let rename = add_control_without_record(ui, name, Element::Fill, true);
        Tooltip::new(name).show(ui, &rename);
        rename
    });
    show_rule(ui, "icon-tooltip", |ui| {
        audit::record(ui.ctx(), || Record::IconWithoutLabel {
            icon: Icon::Volume,
            tooltip: None,
        });
        show_icon(ui, Icon::Volume)
    });
    show_rule(ui, "icon-label", |ui| {
        let icon = Icon::Power;
        let action = "Shut down";
        audit::record(ui.ctx(), || {
            Record::Control(ControlRecord {
                tooltip: Some(action.to_owned()),
                ..control_record(ControlName::ActionIcon(icon))
            })
        });
        let icon_response = show_icon(ui, icon);
        let button =
            Control::new(icon_response.id.with("control"), icon_response.rect).act_on_release(ui);
        Tooltip::new(action).show(ui, &button.response);
        icon_response
    });
    show_rule(ui, "primary-button", |ui| {
        let save = add_primary_button(ui, "Save");
        save.union(add_primary_button(ui, "Export"))
    });
    show_rule(ui, "toolbar", show_toolbar_with_too_many_controls);
    show_rule(ui, "menu-structure", show_two_menus_with_one_command);
    show_card_with_forbidden_look(ui);
}

fn show_rule(ui: &mut Ui, rule: &str, show_violation: impl FnOnce(&mut Ui) -> Response) {
    ui.horizontal(|ui| {
        ui.add_space(style::appearance(ui.ctx()).length(Length::Space16));
        let size = vec2(
            RULE_COLUMN_WIDTH,
            style::appearance(ui.ctx()).length(Length::SizeRow),
        );
        let (rule_rect, _) = ui.allocate_exact_size(size, Sense::hover());
        paint_left_aligned(ui, rule_rect, rule, Role::TextMuted);
        let violation = show_violation(ui);
        probe::widget(ui.ctx(), rule, violation.rect);
    });
}

fn show_toolbar_with_too_many_controls(ui: &mut Ui) -> Response {
    [
        "New", "Open", "Rename", "Copy", "Move", "Print", "Export", "Delete",
    ]
    .map(|name| {
        audit::record(ui.ctx(), || Record::ToolbarControl {
            name: name.to_owned(),
        });
        add_control_without_record(ui, name, Element::NoFill, true)
    })
    .into_iter()
    .reduce(|row, control| row.union(control))
    .expect("the toolbar has controls")
}

fn show_two_menus_with_one_command(ui: &mut Ui) -> Response {
    let menu = |title: &str| MenuOutline {
        title: title.to_owned(),
        entries: vec![MenuEntry::Item {
            command_id: "rename".to_owned(),
            kind: TextKind::MenuCommand,
            label: "Rename".to_owned(),
        }],
    };
    audit::record(ui.ctx(), || {
        Record::Menus(vec![menu("Notes"), menu("Note")])
    });
    let notes = add_control_without_record(ui, "Notes", Element::NoFill, true);
    notes.union(add_control_without_record(
        ui,
        "Note",
        Element::NoFill,
        true,
    ))
}

fn show_card_with_forbidden_look(ui: &mut Ui) {
    let margin = style::appearance(ui.ctx()).length(Length::Space16) as i8;
    // Breaks `hex-color`.
    let fill = Color32::from_hex("#f0c8a0").expect("the text is a color");
    // Breaks `color-from-numbers`.
    let shadow_color = Color32::from_rgb(90, 90, 110);
    let card = Frame::new()
        .fill(fill)
        .inner_margin(margin)
        .outer_margin(margin)
        // Breaks `corner-radius`.
        .corner_radius(CornerRadius::same(8))
        // Breaks `shadow`.
        .shadow(Shadow {
            offset: [2, 4],
            blur: 8,
            spread: 0,
            color: shadow_color,
        })
        .show(ui, |ui| {
            // Breaks `italic-text`.
            ui.label(RichText::new("A card with a shadow").italics());
        });
    probe::widget(ui.ctx(), "card", card.response.rect);
}

fn add_primary_button(ui: &mut Ui, label: &str) -> Response {
    let view = ui.layer_id();
    audit::record(ui.ctx(), || Record::PrimaryButton {
        label: label.to_owned(),
        view,
    });
    add_control_without_record(ui, label, Element::Accent, true)
}

fn add_control_without_record(
    ui: &mut Ui,
    label: &str,
    element: Element,
    is_enabled: bool,
) -> Response {
    let ctx = ui.ctx().clone();
    let appearance = style::appearance(&ctx);
    let label_width = ui
        .painter()
        .layout_job(text::job(&ctx, label, TextStyle::Body, Role::Text))
        .size()
        .x;
    let width = label_width + 2.0 * appearance.length(Length::Space12);
    let (id, rect) = ui.allocate_space(vec2(width.ceil(), appearance.length(Length::SizeRow)));
    let control = Control::new(id, rect)
        .enabled(is_enabled)
        .act_on_release(ui);
    if let Some(fill) = element.fill(&ctx, control.state) {
        ui.painter()
            .rect_filled(rect, appearance.corner_radius(), fill);
    }
    if control.state == State::Disabled {
        dashed::outline(ui.painter(), rect);
    }
    let label_rect = rect.shrink2(vec2(appearance.length(Length::Space12), 0.0));
    paint_left_aligned(ui, label_rect, label, element.text_role(control.state));
    control.response
}

fn control_record(name: ControlName) -> ControlRecord {
    ControlRecord {
        name,
        availability: Availability::Enabled,
        shortcut: None,
        tooltip: None,
    }
}

fn show_icon(ui: &mut Ui, icon: Icon) -> Response {
    let ctx = ui.ctx().clone();
    let side = style::appearance(&ctx).length(Length::SizeIcon);
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    icons::paint(ui.painter(), rect, icon, style::color(&ctx, Role::Text));
    response
}

fn paint_left_aligned(ui: &Ui, area: Rect, content: &str, role: Role) {
    let ctx = ui.ctx();
    let line = ui
        .painter()
        .layout_job(text::job(ctx, content, TextStyle::Body, role));
    let line_rect = Align2::LEFT_CENTER.align_size_within_rect(line.size(), area);
    ui.painter()
        .galley(line_rect.min, line, style::color(ctx, role));
}

fn main() {
    exit_on_error(NAME, runtime::run(NAME, show));
}
