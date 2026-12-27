//! This program shows a small view with controls of the toolkit that obey the
//! design. F5 starts `audit-bad`.

use std::process;

use egui::{Id, Key, Rect, Ui, UiBuilder, Vec2};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::audit::{self, Record};
use muffin_ui::controls::button::{Button, DisabledReason};
use muffin_ui::controls::checkbox::Checkbox;
use muffin_ui::controls::dialog::{self, Dialog};
use muffin_ui::controls::list::{List, ListState, Row};
use muffin_ui::controls::menu::{Command, Menu, MenuRow, Submenu};
use muffin_ui::controls::radio_button::{RadioGroup, RadioOption};
use muffin_ui::controls::slider::Slider;
use muffin_ui::controls::text_input::TextInput;
use muffin_ui::controls::toggle::Toggle;
use muffin_ui::format::number_with_unit;
use muffin_ui::icons::Icon;
use muffin_ui::writing::TextKind;
use muffin_ui::{probe, runtime, style, text};
use test_guest::{exit_on_error, report_error};

const NAME: &str = "audit-good";

const LAYERS: [&str; 2] = ["Sky", "Beach"];

struct Demo {
    image_name: String,
    brightness_percent: u8,
    is_grid_visible: bool,
    layers: ListState<&'static str>,
    open_dialog: Option<SendForm>,
}

struct SendForm {
    image_size: &'static str,
    includes_hidden_layers: bool,
}

impl Default for SendForm {
    fn default() -> Self {
        Self {
            image_size: "Large",
            includes_hidden_layers: false,
        }
    }
}

impl Demo {
    fn show(&mut self, ui: &mut Ui) {
        if ui.input(|input| input.key_pressed(Key::F5)) {
            let bad_demo = process::Command::new("/bin/audit-bad").spawn();
            report_error(NAME, bad_demo.map(drop));
        }

        let menu_row = self.show_menu_row(ui);
        let content_area = ui.max_rect().with_min_y(menu_row.bottom());
        let appearance = style::appearance(ui.ctx());
        let padded_area = content_area.shrink(appearance.length(Length::Space16));
        let mut content = ui.new_child(UiBuilder::new().max_rect(padded_area));
        content.spacing_mut().item_spacing = Vec2::splat(appearance.length(Length::Space8));
        show_toolbar(&mut content);
        self.show_image_settings(&mut content);
        self.show_layers(&mut content);
        Button::primary("Save").show(&mut content);
        self.show_open_dialog(ui, content_area);
    }

    fn show_menu_row(&mut self, ui: &mut Ui) -> Rect {
        let mut row_ui = ui.new_child(UiBuilder::new().max_rect(ui.max_rect()));
        let row = MenuRow::new(&menus(self.is_grid_visible)).show(&mut row_ui);
        if let Some(command) = row.selected_command {
            match command.as_str() {
                "send" => self.open_dialog = Some(SendForm::default()),
                "grid" => self.is_grid_visible = !self.is_grid_visible,
                _ => {}
            }
        }
        row.rect
    }

    fn show_image_settings(&mut self, ui: &mut Ui) {
        TextInput::new("Name", &mut self.image_name).show(ui);
        dialog::form_row(ui, "Brightness", |ui| {
            Slider::new("Brightness", &mut self.brightness_percent, 0..=100, 1)
                .value_text(&|percent| number_with_unit(percent, "%"))
                .show(ui)
        });
        Toggle::new("Grid").show(ui, &mut self.is_grid_visible);
    }

    fn show_layers(&mut self, ui: &mut Ui) {
        let rows = LAYERS.map(|layer| {
            let row = Row::new(layer, layer);
            match layer {
                "Sky" => row.disabled("Unlock this layer first."),
                _ => row,
            }
        });
        let text_of_empty_list = "There are no layers. Add a layer.";
        List::new(Id::unique("layers"), &rows, text_of_empty_list).show(ui, &mut self.layers);

        let has_selection = LAYERS.iter().any(|layer| self.layers.is_selected(layer));
        let reason = (!has_selection).then_some("Select a layer first.");
        ui.horizontal(|ui| {
            Button::danger("Delete the layer")
                .disabled_reason(reason.map(DisabledReason::NextToButton))
                .show(ui);
            if let Some(reason) = reason {
                let ctx = ui.ctx().clone();
                audit::record(&ctx, || Record::Label {
                    kind: TextKind::Message,
                    text: reason.to_owned(),
                });
                ui.label(text::job(&ctx, reason, TextStyle::Body, Role::Text));
            }
        });
    }

    fn show_open_dialog(&mut self, ui: &Ui, content_area: Rect) {
        let Some(form) = &mut self.open_dialog else {
            return;
        };
        audit::add_name(ui.ctx(), "Alex");
        let output = Dialog::primary("Send the image to Alex?", "Send")
            .text("Alex can change the image.")
            .show(ui, content_area, |ui| {
                let sizes = ["Small", "Large"].map(|size| RadioOption::new(size, size));
                dialog::form_row(ui, "Size", |ui| {
                    RadioGroup::new(&sizes).show(ui, &mut form.image_size)
                });
                Checkbox::new("Include the hidden layers")
                    .show(ui, &mut form.includes_hidden_layers);
            });
        if let Some(shown) = output.shown() {
            probe::widget(
                ui.ctx(),
                "dialog-action",
                shown.buttons.action.response.rect,
            );
        }
        if output.answer().is_some() {
            dialog::close(ui.ctx());
            self.open_dialog = None;
        }
    }
}

fn menus(is_grid_visible: bool) -> [Menu; 5] {
    let sort_by = Submenu::new(
        "Sort by",
        [
            Command::new("sort-by-name", "Name").into(),
            Command::new("sort-by-date", "Date").into(),
        ],
    );
    [
        Menu::new(
            "Photo Viewer",
            [
                Command::new("settings", "Settings").view().into(),
                Command::new("shortcuts", "Keyboard shortcuts")
                    .view()
                    .into(),
                Command::new("about", "About Photo Viewer").view().into(),
                Command::new("quit", "Quit").into(),
            ],
        ),
        Menu::new(
            "Image",
            [
                Command::new("new", "New").into(),
                Command::new("rotate", "Rotate").into(),
                Command::new("crop", "Crop").into(),
                Command::new("send", "Send…").into(),
                Command::new("export", "Export…").into(),
                Command::new("print", "Print…").into(),
                Command::new("delete-image", "Delete").into(),
            ],
        ),
        Menu::new(
            "Selection",
            [
                Command::new("copy", "Copy")
                    .disabled("Select a part of the image first.")
                    .into(),
                Command::new("select-all", "Select all").into(),
                Command::new("search", "Search").into(),
            ],
        ),
        Menu::new(
            "Window",
            [
                Command::new("zoom-in", "Zoom in").into(),
                Command::new("grid", "Grid").switch(is_grid_visible).into(),
                sort_by.into(),
            ],
        ),
        // `Image` also has a command with the label `Delete`. The audit must accept
        // it, because the two commands delete different things.
        Menu::new("Layer", [Command::new("delete-layer", "Delete").into()]),
    ]
}

fn show_toolbar(ui: &mut Ui) {
    let show_control = |ui: &mut Ui, name: &str, button: Button<'_>| {
        audit::record(ui.ctx(), || Record::ToolbarControl {
            name: name.to_owned(),
        });
        let button = button.show(ui);
        probe::widget(ui.ctx(), &format!("toolbar-{name}"), button.response.rect);
    };
    ui.horizontal(|ui| {
        show_control(ui, "New", Button::icon_only(Icon::Plus, "New"));
        let search = Button::icon_only(Icon::Search, "Search").shortcut("Ctrl+F");
        show_control(ui, "Search", search);
        show_control(ui, "More", Button::icon_only(Icon::More, "More"));
        for name in ["Rotate", "Crop", "Export…", "Print…"] {
            show_control(ui, name, Button::standard(name));
        }
    });
}

fn main() {
    let mut demo = Demo {
        image_name: "Beach".to_owned(),
        brightness_percent: 60,
        is_grid_visible: false,
        layers: ListState::new(),
        open_dialog: None,
    };
    exit_on_error(NAME, runtime::run(NAME, |ui| demo.show(ui)));
}
