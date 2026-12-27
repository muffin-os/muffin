use egui::{Align2, Id, Key, Pos2, Rect, ScrollArea, Ui, UiBuilder, Vec2, pos2, vec2};
use muffin_theme::{Role, TextStyle};
use muffin_ui::controls::list::{Cell, Column, List, ListState, Row};
use muffin_ui::icons::Icon;
use muffin_ui::{probe, runtime};
use pictured_state::PicturedState;
use pictures::{PictureGrid, RowPicture};
use test_guest::{
    WindowReport, exit_on_error, paint_text, print_audit_records, report_error, select_dark_theme,
    start_focus_taker,
};

const NAME: &str = "list";
const WINDOW: Vec2 = vec2(616.0, 560.0);

const PICTURE_GRID: PictureGrid = PictureGrid {
    first: pos2(16.0, 32.0),
    pitch: vec2(116.0, 40.0),
    picture_size: vec2(108.0, 28.0),
};

const FOLDER_AREA: Rect = Rect::from_min_max(pos2(16.0, 120.0), pos2(256.0, 260.0));
const NOTE_AREA: Rect = Rect::from_min_max(pos2(288.0, 120.0), pos2(600.0, 260.0));
const FILE_AREA: Rect = Rect::from_min_max(pos2(16.0, 300.0), pos2(600.0, 469.0));

const FILE_COLUMNS: [Column; 2] = [
    Column::text("Kind", 120.0).least_important(),
    Column::number("Size", 80.0),
];
const FOLDER_NAMES: [&str; 5] = ["Pictures", "Music", "Backup", "Projects", "Bin"];
const LONG_NAME: &str = "Quarterly report for the bakery and for the two cafes near the station, \
                         third version with all corrections of the owner.pdf";

fn folders() -> Vec<Row<'static, &'static str>> {
    let row = |name| {
        let row = Row::new(name, name).icon(Icon::Folder);
        match name {
            "Backup" => row.disabled("Connect the backup disk first."),
            _ => row,
        }
    };
    FOLDER_NAMES.into_iter().map(row).collect()
}

fn files() -> Vec<Row<'static, usize>> {
    let named = [(LONG_NAME, 700_u16), ("Bread.txt", 9), ("Cake.txt", 80)];
    let named = named.map(|(name, kilobytes)| (name.to_owned(), kilobytes));
    let numbered = (3..12).map(|number| (format!("Note {number}.txt"), 100 + number));
    named
        .into_iter()
        .chain(numbered)
        .enumerate()
        .map(|(key, (name, kilobytes))| {
            Row::new(key, name)
                .file_name()
                .icon(Icon::Document)
                .cell(Cell::text("Document"))
                .cell(Cell::value(kilobytes.into(), format!("{kilobytes} KB")))
        })
        .collect()
}

struct Demo {
    folders: Vec<Row<'static, &'static str>>,
    folder_state: ListState<&'static str>,
    note_state: ListState<()>,
    files: Vec<Row<'static, usize>>,
    file_state: ListState<usize>,
    window: WindowReport,
    has_printed_records: bool,
}

impl Demo {
    fn show(&mut self, ui: &mut Ui) {
        self.window.update(ui);
        show_pictures(ui);
        self.show_folders(ui);
        self.show_notes(ui);
        self.show_files(ui);
        if !self.has_printed_records {
            self.has_printed_records = true;
            print_audit_records(NAME, ui.ctx());
        }
        if ui.input(|input| input.key_pressed(Key::F5)) {
            report_error(NAME, select_dark_theme());
        }
        if ui.input(|input| input.key_pressed(Key::F6)) {
            report_error(NAME, start_focus_taker());
        }
    }

    fn show_folders(&mut self, ui: &mut Ui) {
        let mut ui = ui.new_child(UiBuilder::new().max_rect(FOLDER_AREA));
        let empty = "There are no folders. Press Ctrl+N to make a folder.";
        let output = List::new(Id::unique("folders"), &self.folders, empty)
            .show(&mut ui, &mut self.folder_state);
        for (name, rect) in self.folder_state.visible_rows() {
            probe::widget(ui.ctx(), &format!("folder-{name}"), *rect);
        }
        if output.is_selection_changed {
            let selected = self.folder_state.selected(&self.folders);
            let selected: Vec<_> = selected.copied().collect();
            println!("{NAME}: selected {}", selected.join("+"));
        }
        if let Some(name) = output.opened {
            println!("{NAME}: opened folder {name}");
        }
    }

    fn show_notes(&mut self, ui: &mut Ui) {
        let mut ui = ui.new_child(UiBuilder::new().max_rect(NOTE_AREA));
        let empty = "There are no notes. Press Ctrl+N to make a note.";
        let output = List::new(Id::unique("notes"), &[], empty).show(&mut ui, &mut self.note_state);
        probe::widget(ui.ctx(), "notes", output.response.rect);
    }

    fn show_files(&mut self, ui: &mut Ui) {
        let mut ui = ui.new_child(UiBuilder::new().max_rect(FILE_AREA));
        let empty = "This folder has no files.";
        let output = ScrollArea::vertical()
            .auto_shrink(false)
            .show(&mut ui, |ui| {
                List::new(Id::unique("files"), &self.files, empty)
                    .columns("Name", &FILE_COLUMNS)
                    .show(ui, &mut self.file_state)
            })
            .inner;
        for (key, rect) in self.file_state.visible_rows() {
            probe::widget(ui.ctx(), &format!("file-{key}"), *rect);
        }
        let visible_rows = output.response.interact_rect;
        probe::widget(ui.ctx(), "files", visible_rows);
        if let Some(key) = output.opened {
            println!("{NAME}: opened file {key}");
        }
    }
}

// The pictures have the sequence of `docs/design/mocks/list.svg`, so a person can compare a
// screenshot with the mock.
fn show_pictures(ui: &Ui) {
    let folder = Row::new((), "Pictures").icon(Icon::Folder);
    for (column, state) in (0..).zip(PicturedState::ALL) {
        paint_text(
            ui,
            PICTURE_GRID.column_header(column),
            Align2::CENTER_CENTER,
            state.name(),
            TextStyle::Caption,
            Role::TextMuted,
        );
        for (row, is_selected) in (0..).zip(RowPicture::SELECTIONS) {
            let place = PICTURE_GRID.picture(row, column);
            let picture = RowPicture { state, is_selected };
            folder.paint(ui.painter(), place, picture.look());
            probe::widget(ui.ctx(), &picture.widget_name(), place);
        }
    }
}

fn main() {
    let mut demo = Demo {
        folders: folders(),
        folder_state: ListState::new(),
        note_state: ListState::new(),
        files: files(),
        file_state: ListState::new(),
        window: WindowReport::new(NAME),
        has_printed_records: false,
    };
    if let Err(error) = runtime::run(NAME, WINDOW, |ui| demo.show(ui)) {
        println!("{NAME}: FAIL {error}");
        exit(1);
    }
}
