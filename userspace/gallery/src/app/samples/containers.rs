use egui::{PointerState, Response, Ui, vec2};
use muffin_theme::Length;
use muffin_ui::app::empty_view;
use muffin_ui::controls::button::Button;
use muffin_ui::controls::list::{Column, EnabledState, List, Row, RowLook};
use muffin_ui::controls::menu::{context_menu, menu_below};
use muffin_ui::controls::tabs::Tab;
use muffin_ui::icons::Icon;
use muffin_ui::states::State;
use muffin_ui::{probe, style};

use super::ALWAYS_DISABLED;
use crate::action::Action;
use crate::notes::{self, Note};
use crate::page_widgets::SampleState;
use crate::{Gallery, PageTab, page_widgets, press_position};

const FOLDER_COLUMN_WIDTH_POINTS: f32 = 72.0;
const WORDS_COLUMN_WIDTH_POINTS: f32 = 56.0;
const ROW_PICTURE_WIDTH_POINTS: f32 = 112.0;

impl Gallery {
    pub(super) fn show_selection_menu_button(
        &mut self,
        ui: &mut Ui,
        button_with_label: impl FnOnce(&'static str) -> Button<'static>,
    ) {
        let control = button_with_label("Change the selection").show(ui);
        probe::widget(ui.ctx(), "button-selection-menu", control.response.rect);
        let menu = menu_below(ui, &control, "selection-menu", || self.selection_entries());
        self.start_menu_command(menu.selected_command());
    }

    pub(super) fn show_menus(&mut self, ui: &mut Ui) {
        page_widgets::title(ui, "Menu below a button");
        self.show_selection_menu_button(ui, |label| {
            Button::standard_with_icon(Icon::ChevronDown, label)
        });
        self.show_selection_text(ui);

        page_widgets::title(ui, "Context menu");
        let area = page_widgets::labeled_area(
            ui,
            "context-area",
            Length::SizeRowInput,
            "The selected notes",
        );
        let command = context_menu(ui, &area, || self.selection_entries());
        self.start_menu_command(command.as_ref());
        page_widgets::hint(
            ui,
            "Press the secondary mouse button on the area. The menu \"Selection\" of the menu \
             row has the same commands.",
        );
    }

    pub(super) fn show_lists(&mut self, ui: &mut Ui) {
        page_widgets::title(ui, "Table");
        self.show_note_table(ui);
        let opened = match &self.samples.last_opened_note_name {
            Some(name) => format!("You opened the note \"{name}\"."),
            None => "Press a row two times to open a note.".to_owned(),
        };
        page_widgets::status_message(ui, "opened", &opened);
        if let Some(note) = self.notes.all().iter().find(|note| note.is_locked) {
            let name = &note.name;
            let hint = format!("The note \"{name}\" is locked, so you cannot select it.");
            page_widgets::hint(ui, &hint);
        }
        page_widgets::state_pictures(ui, |ui, state| {
            ui.horizontal_wrapped(|ui| show_row_pictures(ui, state));
        });
    }

    fn show_note_table(&mut self, ui: &mut Ui) {
        let (notes, table) = self.notes.notes_and_table();
        let rows: Vec<_> = notes.iter().map(Note::row).collect();
        let scale = style::appearance(ui.ctx()).scale();
        let columns = [
            Column::text("Folder", scale.round(FOLDER_COLUMN_WIDTH_POINTS)).least_important(),
            Column::number("Words", scale.round(WORDS_COLUMN_WIDTH_POINTS)),
        ];
        let new = Action::New.label();
        let empty_message = format!("There is no note. Press \"{new}\" to add a note.");
        let output = List::new(notes::table_id(), &rows, &empty_message)
            .columns("Name", &columns)
            .show(ui, table);
        for (index, (_, place)) in self.notes.table.visible_rows().iter().enumerate() {
            probe::widget(ui.ctx(), &format!("note-{index}"), *place);
        }
        if let Some(note) = output.opened.and_then(|id| self.notes.find(id)) {
            self.samples.last_opened_note_name = Some(note.name.clone());
        }
        self.show_table_context_menu(ui, &output.response);
    }

    fn show_table_context_menu(&mut self, ui: &Ui, table: &Response) {
        let pressed_note = press_position(ui, PointerState::secondary_pressed)
            .filter(|_| table.contains_pointer())
            .and_then(|position| self.notes.note_at(ui.ctx(), position));
        // The commands of the menu act on the selection, so the press also selects its row. The
        // user cannot select a locked note, so that note has no context menu.
        if let Some(note) = pressed_note {
            if note.is_locked {
                return;
            }
            let id = note.id;
            if !self.notes.table.is_selected(&id) {
                self.notes.table.select(id);
            }
        }
        if !is_locked_note_pressed {
            let command = context_menu(ui, &output.response, || self.selection_entries());
            self.start_from_menu(command.as_ref().map(|command| command.as_str()));
        }

        let opened = match &self.samples.opened {
            Some(name) => format!("You opened the note \"{name}\"."),
            None => "Press a row two times to open a note.".to_owned(),
        };
        parts::result(ui, "opened", &opened);
        if let Some(note) = self.notes.all().iter().find(|note| note.is_locked) {
            let name = &note.name;
            let hint = format!("The note \"{name}\" is locked, so you cannot select it.");
            parts::hint(ui, &hint);
        }

        parts::states(ui, |ui, look, state| {
            // In a narrow page, the second picture goes below the first one.
            ui.horizontal_wrapped(|ui| {
                for (name, is_selected) in [("row", false), ("selected", true)] {
                    // The user cannot select a disabled row.
                    if is_selected && look.state() == State::Disabled {
                        continue;
                    }
                    let size = vec2(
                        scale.round(PICTURE_WIDTH),
                        style::appearance(ui.ctx()).length(Length::SizeRow),
                    );
                    let place = scale.round_rect(ui.allocate_space(size).1);
                    let label = if is_selected { "Selected" } else { "Row" };
                    let row = Row::new((), label).icon(Icon::Note);
                    let look = RowLook {
                        state: look.state(),
                        is_selected,
                        has_focus: look.has_focus(),
                    };
                    paint_row(ui.painter(), place, &row, look);
                    probe::widget(ui.ctx(), &format!("picture-{name}-{state}"), place);
                }
                let size = vec2(
                    scale.round(PICTURE_WIDTH),
                    style::appearance(ui.ctx()).length(Length::SizeRow),
                );
                let place = scale.round_rect(ui.allocate_space(size).1);
                let label = if is_selected { "Selected" } else { "Row" };
                let row = Row::new((), label).icon(Icon::Note);
                let look = RowLook {
                    state: look.state,
                    is_selected,
                    has_focus: look.has_focus,
                };
                paint_row(ui.painter(), place, &row, look);
                probe::widget(ui.ctx(), &format!("picture-{name}-{state}"), place);
            }
        });
    }

    /// The note of the row at `position`, which is the center of a display pixel.
    fn note_at(&self, position: egui::Pos2) -> Option<&Note> {
        let mut rows = self.notes.selection.visible_rows().iter();
        let (id, _) = rows.find(|(_, place)| place.contains(position))?;
        self.notes.all().iter().find(|note| note.id == *id)
    }

    pub(super) fn show_bin(&mut self, ui: &mut Ui) {
        if self.notes.is_bin_empty() {
            let text = format!("{} Delete a note to see it here.", notes::BIN_IS_EMPTY);
            let place = empty_view(ui, &text).rect;
            probe::widget(ui.ctx(), "empty-view", place);
            return;
        }
        let rows: Vec<_> = self.notes.deleted().map(Note::bin_row).collect();
        self.show_command_button(ui, Action::Restore, Button::standard);
        List::new(notes::bin_list_id(), &rows, notes::BIN_IS_EMPTY)
            .single_selection()
            .show(ui, &mut self.notes.bin_list);
    }
}

fn show_row_pictures(ui: &mut Ui, state: &SampleState) {
    show_row_picture(ui, state, "row", "Row", false);
    // The user cannot select a disabled row.
    if !state.is_disabled() {
        show_row_picture(ui, state, "selected", "Selected", true);
    }
}

fn show_row_picture(
    ui: &mut Ui,
    state: &SampleState,
    probe_name: &str,
    label: &str,
    is_selected: bool,
) {
    let appearance = style::appearance(ui.ctx());
    let scale = appearance.scale();
    let size = vec2(
        scale.round(ROW_PICTURE_WIDTH_POINTS),
        appearance.length(Length::SizeRow),
    );
    let place = scale.round_rect(ui.allocate_space(size).1);
    let row = Row::new((), label).icon(Icon::Note);
    let enabled = |enabled_state| RowLook::Enabled {
        state: enabled_state,
        is_selected,
        has_focus: state.look.has_focus(),
    };
    let look = match state.look.state() {
        State::Default => enabled(EnabledState::Default),
        State::Hover => enabled(EnabledState::Hover),
        State::Pressed => enabled(EnabledState::Pressed),
        State::Disabled => RowLook::Disabled { is_selected },
    };
    row.paint(ui.painter(), place, look);
    state.probe_picture(ui, probe_name, place);
}

pub(super) fn show_tabs(ui: &mut Ui) {
    // A window has only one tab strip, so this page has only pictures of tabs.
    let hint = format!(
        "The tabs \"{}\" and \"{}\" of this window are live. Press Tab until the strip has the \
         focus, and then press an arrow key.",
        PageTab::Samples.label(),
        PageTab::Rules.label(),
    );
    page_widgets::hint(ui, &hint);
    page_widgets::state_pictures(ui, |ui, state| {
        for (name, tab, is_selected) in [
            ("tab", Tab::new((), "Recent"), false),
            ("selected", Tab::new((), "Recent"), true),
            ("closable", Tab::new((), "Shared").closable(), false),
        ] {
            let tab = if state.is_disabled() {
                tab.disabled(ALWAYS_DISABLED)
            } else {
                tab
            };
            let place = tab.show_picture(ui, is_selected, state.look);
            state.probe_picture(ui, name, place);
        }
    });
}
