mod containers;
mod controls;
pub mod dialogs;
mod screen;
mod styles;

use std::mem;

use egui::{Rect, Ui};
use muffin_ui::controls::menu::CommandId;
use muffin_ui::controls::scrollbar::ScrollViewOutput;
use muffin_ui::probe;

use crate::action::Action;
use crate::notes::Notes;
use crate::view::View;
use crate::{Gallery, page_widgets};

const ALWAYS_DISABLED: &str = "This sample is always disabled.";
pub const USE_THE_CONTROLS: &str = "Move the cursor to a control, press it, or press Tab to see its \
                                other states.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExportFormat {
    Markdown,
    PlainText,
    WebPage,
    Pdf,
    Image,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PaperSize {
    Small,
    Large,
    Endless,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ExportOptions {
    includes_pictures: bool,
    includes_links: bool,
    includes_dates: bool,
}

impl ExportOptions {
    const PICTURES_LABEL: &str = "Include the pictures";

    const fn all(is_included: bool) -> Self {
        Self {
            includes_pictures: is_included,
            includes_links: is_included,
            includes_dates: is_included,
        }
    }

    const fn values(self) -> [bool; 3] {
        [
            self.includes_pictures,
            self.includes_links,
            self.includes_dates,
        ]
    }
}

pub struct Samples {
    export_options: ExportOptions,
    export_format: ExportFormat,
    paper_size: PaperSize,
    new_note_name: String,
    new_note_word_count: u32,
    password: String,
    search_query: String,
    last_opened_note_name: Option<String>,
}

impl Default for Samples {
    fn default() -> Self {
        Self {
            export_options: ExportOptions {
                includes_pictures: true,
                includes_links: false,
                includes_dates: false,
            },
            export_format: ExportFormat::Markdown,
            paper_size: PaperSize::Small,
            new_note_name: String::new(),
            new_note_word_count: 100,
            password: String::new(),
            search_query: String::new(),
            last_opened_note_name: None,
        }
    }
}

impl Samples {
    pub fn new_note_name_error(&self) -> Option<&'static str> {
        name_error(&self.new_note_name)
    }

    pub fn add_new_note_to(&mut self, notes: &mut Notes) {
        let name = mem::take(&mut self.new_note_name);
        notes.add(&name, self.new_note_word_count);
    }
}

fn name_error(name: &str) -> Option<&'static str> {
    name.contains('/')
        .then_some("The name must not contain \"/\".")
}

impl Gallery {
    pub(crate) fn show_samples(&mut self, ui: &mut Ui) {
        match self.page.view {
            View::Buttons => self.show_buttons(ui),
            View::TextInputs => self.show_text_inputs(ui),
            View::Checkboxes => self.show_checkboxes(ui),
            View::RadioButtons => self.show_radio_buttons(ui),
            View::Toggles => self.show_toggles(ui),
            View::Sliders => self.show_sliders(ui),
            View::Selects => self.show_selects(ui),
            View::Scrollbars => controls::show_scrollbars(ui),
            View::ProgressBars => self.show_progress_bars(ui),
            View::Menus => self.show_menus(ui),
            View::Dialogs => self.show_dialog_buttons(ui),
            View::Tabs => containers::show_tabs(ui),
            View::Lists => self.show_lists(ui),
            View::Bin => self.show_bin(ui),
            View::Notifications => self.show_notifications(ui),
            View::Cursor => screen::show_cursor(ui),
            View::TextStyles => styles::show_text_styles(ui),
            View::Colors => styles::show_colors(ui),
            View::Icons => styles::show_icons(ui),
        }
    }

    fn show_selection_text(&self, ui: &mut Ui) {
        page_widgets::status_message(ui, "selection", &self.notes.selection_text());
    }

    fn start_menu_command(&mut self, command: Option<&CommandId>) {
        if let Some(action) = command.and_then(|command| Action::from_id(command.as_str())) {
            self.activated_action = Some(action);
        }
    }
}

fn probe_scrollbars<R>(ui: &Ui, output: &ScrollViewOutput<R>) {
    let probe_widget = |name: &str, place: Rect| probe::widget(ui.ctx(), name, place);
    probe_widget("scroll-view", output.response.rect);
    for (name, scrollbar) in [
        ("vertical", &output.vertical),
        ("horizontal", &output.horizontal),
    ] {
        if let Some(scrollbar) = scrollbar {
            probe_widget(&format!("{name}-track"), scrollbar.track);
            probe_widget(&format!("{name}-thumb"), scrollbar.thumb);
        }
    }
}
