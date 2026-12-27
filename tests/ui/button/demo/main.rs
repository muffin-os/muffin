//! This program shows a button of each kind, a button of each other size, and a
//! disabled button of a form.
//!
//! The program prints the position of each button and a line for each command.
//! F5 selects the dark theme in the settings file. F6 starts `button-strip`,
//! which can take the focus from this window. F7 prints the audit records of the
//! buttons. F8 disables the buttons of the first row, or enables them again.

use std::process::{Command, exit};
use std::{fs, io};

use egui::{Align, Key, LayerId, Layout, Rect, Ui, UiBuilder, Vec2, pos2, vec2};
use muffin_settings::SETTINGS_PATH;
use muffin_theme::{Base, Length, Role, TextStyle};
use muffin_ui::audit::{self, Record};
use muffin_ui::controls::button::{Button, DisabledReason};
use muffin_ui::icons::Icon;
use muffin_ui::{probe, runtime, style, text};
use test_guest::{WindowReport, exit_on_error, handle_test_keys};

const NAME: &str = "button";
const LEFT_MARGIN: f32 = 24.0;

/// The top edges of the rows. The strip covers a part of the space between the
/// second row and the third row.
const KINDS_TOP: f32 = 24.0;
const SIZES_TOP: f32 = 100.0;
const FORM_TOP: f32 = 200.0;

type ButtonWithLabel = fn(&'static str) -> Button<'static>;

const KINDS: [(&str, ButtonWithLabel); 5] = [
    ("Close", |name| Button::icon_only(Icon::Close, name)),
    ("Add", |label| Button::standard_with_icon(Icon::Plus, label)),
    ("Delete", Button::danger),
    ("Cancel", Button::standard),
    ("Save", Button::primary),
];

struct Demo {
    report: WindowReport,
    are_kinds_disabled: bool,
}

impl Demo {
    fn show(&mut self, ui: &mut Ui) {
        self.report.update(ui);
        if ui.input(|input| input.key_pressed(Key::F8)) {
            self.are_kinds_disabled = !self.are_kinds_disabled;
            println!("{NAME}: disabled={}", self.are_kinds_disabled);
        }
        show_row(ui, KINDS_TOP, |ui| self.show_kinds(ui));
        show_row(ui, SIZES_TOP, show_sizes);
        show_row(ui, FORM_TOP, show_form);
        handle_test_keys(NAME, ui);
    }

    fn show_kinds(&self, ui: &mut Ui) {
        let reason = self
            .are_kinds_disabled
            .then_some(DisabledReason::InTooltip("Select a note first."));
        for (name, button) in KINDS {
            show_button(ui, name, |name| button(name).disabled_reason(reason));
        }
    }
}

fn show_sizes(ui: &mut Ui) {
    show_button(ui, "Unlock", |label| Button::standard(label).large());
    show_button(ui, "Undo", |label| Button::standard(label).min_width(72));
    show_button(ui, "Export", |label| {
        Button::standard(label).shortcut("Ctrl+E")
    });
    show_button(ui, "New", |name| Button::muted_icon_only(Icon::Plus, name));
}

fn show_form(ui: &mut Ui) {
    let reason = "Enter a name first.";
    show_button(ui, "Send", |label| {
        Button::standard(label).disabled_reason(Some(DisabledReason::NextToButton(reason)))
    });
    ui.label(text::job(ui.ctx(), reason, TextStyle::Body, Role::Text));
}

fn show_row(ui: &mut Ui, top: f32, contents: impl FnOnce(&mut Ui)) {
    let window = ui.max_rect();
    let height = style::appearance(ui.ctx()).length(Length::SizeRowLarge);
    let row = Rect::from_min_max(
        pos2(window.left() + LEFT_MARGIN, window.top() + top),
        pos2(window.right(), window.top() + top + height),
    );
    let layout = Layout::left_to_right(Align::Center);
    contents(&mut ui.new_child(UiBuilder::new().max_rect(row).layout(layout)));
}

fn show_button<'a>(ui: &mut Ui, name: &'a str, button: impl FnOnce(&'a str) -> Button<'a>) {
    let button = button(name).show(ui);
    probe::widget(ui.ctx(), name, button.response.rect);
    if button.is_activated {
        println!("{NAME}: activated {name}");
    }
    if button.arrival.is_some() {
        println!("{NAME}: focus {name}");
    }
}

fn main() {
    let mut demo = Demo {
        report: WindowReport::new(NAME),
        are_kinds_disabled: false,
    };
    if let Err(error) = runtime::run(NAME, WINDOW, |ui| demo.show(ui)) {
        println!("{NAME}: FAIL {error}");
        exit(1);
    }
}
