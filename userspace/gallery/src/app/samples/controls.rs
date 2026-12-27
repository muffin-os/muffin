use egui::{Rect, Ui, vec2};
use muffin_theme::{Role, TextStyle};
use muffin_ui::controls::button::{Button, DisabledReason};
use muffin_ui::controls::checkbox::{Checkbox, Value};
use muffin_ui::controls::dialog::form_row;
use muffin_ui::controls::progress_bar::{Progress, ProgressBar};
use muffin_ui::controls::radio_button::{RadioGroup, RadioOption};
use muffin_ui::controls::scrollbar::ScrollView;
use muffin_ui::controls::select::{Select, SelectOption};
use muffin_ui::controls::slider::Slider;
use muffin_ui::controls::text_input::TextInput;
use muffin_ui::controls::toggle::Toggle;
use muffin_ui::icons::Icon;
use muffin_ui::{probe, style, text};

use super::{
    ALWAYS_DISABLED, ExportFormat, ExportOptions, PaperSize, USE_THE_CONTROLS, probe_scrollbars,
};
use crate::action::Action;
use crate::settings::Settings;
use crate::work::SampleWork;
use crate::{Gallery, page_widgets};

const SCROLL_VIEW_HEIGHT_POINTS: f32 = 140.0;
const SCROLL_VIEW_LINE_COUNT: u32 = 20;
const MAX_SELECT_WIDTH_POINTS: f32 = 212.0;
const MAX_SLIDER_WIDTH_POINTS: f32 = 212.0;
pub(super) const FORMAT_LABEL: &str = "Format";

impl Gallery {
    pub(super) fn show_buttons(&mut self, ui: &mut Ui) {
        page_widgets::title(ui, "Kinds");
        ui.horizontal_wrapped(|ui| {
            self.show_command_button(ui, Action::Duplicate, Button::standard);
            self.show_command_button(ui, Action::CountWords, |label| {
                Button::standard_with_icon(Icon::Calculator, label)
            });
            self.show_command_button(ui, Action::DeleteAll, Button::danger);
            self.show_selection_menu_button(ui, |label| Button::icon_only(Icon::More, label));
            self.show_new_button(ui);
        });
        self.show_selection_text(ui);
        page_widgets::hint(ui, USE_THE_CONTROLS);

        page_widgets::title(ui, "Disabled");
        ui.horizontal_wrapped(|ui| {
            let disabled = [
                ("standard", Button::standard("Rename")),
                ("icon", Button::standard_with_icon(Icon::Mail, "Send")),
                ("danger", Button::danger("Delete")),
                ("icon-only", Button::icon_only(Icon::Close, "Close")),
            ];
            for (name, button) in disabled {
                let reason = DisabledReason::NextToButton(ALWAYS_DISABLED);
                let button = button.id_salt(name).disabled_reason(Some(reason)).show(ui);
                let name = format!("disabled-{name}");
                probe::widget(ui.ctx(), &name, button.response.rect);
            }
        });
        page_widgets::hint(ui, ALWAYS_DISABLED);
    }

    fn show_new_button(&mut self, ui: &mut Ui) {
        self.show_command_button(ui, Action::New, |label| {
            Button::primary_with_icon(Icon::Plus, label)
        });
    }

    pub(super) fn show_text_inputs(&mut self, ui: &mut Ui) {
        let width = page_widgets::form_width(ui);
        let error = self.samples.new_note_name_error();
        let name = TextInput::new("Name of a new note", &mut self.samples.new_note_name)
            .placeholder("Shopping list")
            .width(width)
            .error(error)
            .show(ui);
        probe::widget(ui.ctx(), "input-name", name.rect);
        self.show_new_button(ui);
        self.show_selection_text(ui);

        let password = TextInput::new("Password", &mut self.samples.password)
            .password()
            .width(width)
            .show(ui);
        probe::widget(ui.ctx(), "input-password", password.rect);
        if let Some(eye) = password.eye {
            probe::widget(ui.ctx(), "input-password-eye", eye);
        }
        let search = TextInput::new("Search the notes", &mut self.samples.search_query)
            .search()
            .width(width)
            .show(ui);
        probe::widget(ui.ctx(), "input-search", search.rect);
        let result = self.notes.search_result_text(&self.samples.search_query);
        page_widgets::status_message(ui, "search-result", &result);

        let mut text = "Garden".to_owned();
        let disabled = TextInput::new("Name of the folder", &mut text)
            .disabled_reason(Some(ALWAYS_DISABLED))
            .width(width)
            .show(ui);
        probe::widget(ui.ctx(), "input-disabled", disabled.rect);
        page_widgets::hint(ui, USE_THE_CONTROLS);
    }

    pub(super) fn show_checkboxes(&mut self, ui: &mut Ui) {
        page_widgets::title(ui, "Parts of an export");
        let options = &mut self.samples.export_options;
        let mut group = Value::of_group(options.values());
        let all = Checkbox::new("Include all parts").show_for_group(ui, &mut group);
        probe::widget(ui.ctx(), "checkbox-all", all.rect);
        if all.changed() {
            *options = ExportOptions::all(group == Value::On);
        }
        for (name, label, is_on) in [
            (
                "pictures",
                ExportOptions::PICTURES_LABEL,
                &mut options.includes_pictures,
            ),
            ("links", "Include the links", &mut options.includes_links),
            ("dates", "Include the dates", &mut options.includes_dates),
        ] {
            let item = Checkbox::new(label).show(ui, is_on);
            probe::widget(ui.ctx(), &format!("checkbox-{name}"), item.rect);
        }
        let disabled = Checkbox::new("Include the locked notes")
            .disabled(ALWAYS_DISABLED)
            .show(ui, &mut false);
        probe::widget(ui.ctx(), "checkbox-disabled", disabled.rect);
        page_widgets::hint(ui, ALWAYS_DISABLED);
        page_widgets::state_pictures(ui, |ui, state| {
            for (name, label, value) in [
                ("off", "Off", Value::Off),
                ("on", "On", Value::On),
                ("mixed", "Mixed", Value::Mixed),
            ] {
                let place = Checkbox::new(label).show_picture(ui, value, state.look);
                state.probe_picture(ui, name, place);
            }
        });
    }

    pub(super) fn show_radio_buttons(&mut self, ui: &mut Ui) {
        page_widgets::title(ui, "Paper of an export");
        let options = [
            RadioOption::new(PaperSize::Small, "Small"),
            RadioOption::new(PaperSize::Large, "Large"),
            RadioOption::new(PaperSize::Endless, "Endless").disabled(ALWAYS_DISABLED),
        ];
        let group = RadioGroup::new(&options).show(ui, &mut self.samples.paper_size);
        probe::widget(ui.ctx(), "radio-group", group.rect);
        page_widgets::hint(ui, "The sample \"Endless\" is always disabled.");
        page_widgets::state_pictures(ui, |ui, state| {
            for (name, label, is_on) in [("off", "Off", false), ("on", "On", true)] {
                let place = RadioOption::new((), label).show_picture(ui, is_on, state.look);
                state.probe_picture(ui, name, place);
            }
        });
    }

    pub(super) fn show_toggles(&mut self, ui: &mut Ui) {
        page_widgets::title(ui, "Functions of the gallery");
        let width = page_widgets::form_width(ui);
        ui.scope(|ui| {
            ui.set_max_width(width);
            let shows_completed_part = &mut self.settings.shows_completed_part;
            for (name, label, is_on) in [
                (
                    "status-line",
                    Action::ToggleStatusLine.label(),
                    &mut self.has_status_line,
                ),
                (
                    "completed-part",
                    Settings::COMPLETED_PART_LABEL,
                    shows_completed_part,
                ),
            ] {
                let toggle = Toggle::new(label).full_width().show(ui, is_on);
                probe::widget(ui.ctx(), &format!("toggle-{name}"), toggle.rect);
                if toggle.changed() {
                    // The other areas of the window can be drawn before the change.
                    ui.ctx().request_repaint();
                }
            }
            let disabled = Toggle::new("Bluetooth")
                .full_width()
                .disabled(ALWAYS_DISABLED)
                .show(ui, &mut false);
            probe::widget(ui.ctx(), "toggle-disabled", disabled.rect);
        });
        page_widgets::hint(ui, ALWAYS_DISABLED);
        page_widgets::state_pictures(ui, |ui, state| {
            for (name, label, is_on) in [("off", "Off", false), ("on", "On", true)] {
                let place = Toggle::new(label).show_picture(ui, is_on, state.look);
                state.probe_picture(ui, name, place);
            }
        });
    }

    pub(super) fn show_sliders(&mut self, ui: &mut Ui) {
        let width = page_widgets::fitted_width(ui, MAX_SLIDER_WIDTH_POINTS);
        let value_text = |word_count: u32| word_count.to_string();
        form_row(ui, "Words in a new note", |ui| {
            let slider = Slider::new("Words", &mut self.samples.new_note_word_count, 0..=1000, 10)
                .value_text(&value_text)
                .width(width)
                .show(ui);
            probe::widget(ui.ctx(), "slider", slider.response.rect);
            probe::widget(ui.ctx(), "slider-track", slider.track);
            probe::widget(ui.ctx(), "slider-thumb", slider.thumb);
        });
        let volume_label = "Volume";
        form_row(ui, volume_label, |ui| {
            let slider = Slider::new(volume_label, &mut 30_u32, 0..=100, 1)
                .disabled_reason(Some(ALWAYS_DISABLED))
                .width(width)
                .show(ui);
            probe::widget(ui.ctx(), "slider-disabled", slider.response.rect);
            page_widgets::hint(ui, ALWAYS_DISABLED);
        });
        page_widgets::hint(ui, USE_THE_CONTROLS);
    }

    pub(super) fn show_selects(&mut self, ui: &mut Ui) {
        form_row(ui, "Format of an export", |ui| {
            let place = show_format_select(ui, &mut self.samples.export_format);
            probe::widget(ui.ctx(), "select", place);
        });
        let import_label = "Format of an import";
        form_row(ui, import_label, |ui| {
            let options = [SelectOption::new((), "Markdown")];
            let select = Select::new(import_label, &options)
                .disabled_reason(Some(ALWAYS_DISABLED))
                .width(select_width(ui))
                .show(ui, &mut ());
            probe::widget(ui.ctx(), "select-disabled", select.rect);
            page_widgets::hint(ui, ALWAYS_DISABLED);
        });
        page_widgets::hint(ui, USE_THE_CONTROLS);
    }

    pub(super) fn show_progress_bars(&mut self, ui: &mut Ui) {
        page_widgets::title(ui, &format!("Work of {}", SampleWork::duration_text()));
        ui.horizontal_wrapped(|ui| {
            for action in [Action::CountWords, Action::StopCount] {
                self.show_command_button(ui, action, Button::standard);
            }
        });
        let width = page_widgets::form_width(ui);
        ui.scope(|ui| {
            ui.set_max_width(width);
            let shows_completed_part = self.settings.shows_completed_part;
            let bar = self.word_count.show_progress_bar(ui, shows_completed_part);
            if let Some(place) = bar {
                probe::widget(ui.ctx(), "progress-count", place);
            }
        });
        page_widgets::status_message(ui, "count-result", &self.word_count.status_text());

        page_widgets::title(ui, "Completed part");
        for (name, label, fraction) in [
            ("0", "Not started", 0.0),
            ("40", "In work", 0.4),
            ("100", "Complete", 1.0),
        ] {
            form_row(ui, label, |ui| {
                let bar = ProgressBar::new(label, Progress::Known(fraction))
                    .width(width)
                    .show(ui);
                let name = format!("progress-{name}");
                probe::widget(ui.ctx(), &name, bar.response.rect);
            });
        }
    }
}

fn select_width(ui: &Ui) -> f32 {
    page_widgets::fitted_width(ui, MAX_SELECT_WIDTH_POINTS)
}

pub(super) fn show_format_select(ui: &mut Ui, format: &mut ExportFormat) -> Rect {
    let options = [
        SelectOption::new(ExportFormat::Markdown, "Markdown"),
        SelectOption::new(ExportFormat::PlainText, "Plain text"),
        SelectOption::new(ExportFormat::WebPage, "Web page"),
        SelectOption::new(ExportFormat::Pdf, "PDF"),
        SelectOption::new(ExportFormat::Image, "Image").disabled(ALWAYS_DISABLED),
    ];
    let width = select_width(ui);
    let select = Select::new(FORMAT_LABEL, &options).width(width);
    select.show(ui, format).rect
}

pub(super) fn show_scrollbars(ui: &mut Ui) {
    let appearance = style::appearance(ui.ctx());
    let height = appearance.scale().round(SCROLL_VIEW_HEIGHT_POINTS);
    let size = vec2(page_widgets::form_width(ui), height);
    ui.allocate_ui(size, |ui| {
        let output = ScrollView::both("lines").show(ui, |ui| {
            for number in 1..=SCROLL_VIEW_LINE_COUNT {
                let sentence = "This line is longer than its view, so the view also has a \
                                horizontal scrollbar.";
                let line = format!("{number}. {sentence}");
                let mut job = text::job(ui.ctx(), line, TextStyle::Body, Role::Text);
                job.wrap.max_width = f32::INFINITY;
                let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
                ui.label(galley);
            }
        });
        probe_scrollbars(ui, &output);
    });
    page_widgets::hint(
        ui,
        "Press Tab until the view has the focus. Then press Page Down or End to move its \
         content. Move the cursor to a scrollbar, and drag its thumb, to see its other states.",
    );
}
