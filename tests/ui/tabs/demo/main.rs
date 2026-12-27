use egui::{Key, Ui, Vec2, vec2};
use muffin_theme::{Role, TextStyle};
use muffin_ui::controls::checkbox::Look;
use muffin_ui::controls::tabs::{Tab, TabStrip};
use muffin_ui::{probe, runtime, text};
use test_guest::{PictureGrid, WindowReport, exit_on_error, handle_test_keys, show_at};

const NAME: &str = "tabs-demo";
const WINDOW: Vec2 = vec2(640.0, 480.0);

const WIDTH_WITH_HIDDEN_TABS: f32 = 280.0;

const PICTURE_GRID: PictureGrid = PictureGrid {
    first_picture: vec2(16.0, 104.0),
    pitch: vec2(116.0, 48.0),
};

struct ClosableTab {
    value: &'static str,
    label: &'static str,
}

struct Demo {
    report: WindowReport,
    closable_tabs: Vec<ClosableTab>,
    selected: &'static str,
    is_narrow: bool,
}

fn show_pictures(ui: &mut Ui) {
    PICTURE_GRID.show_state_names(ui);
    for (row, name, is_selected) in [(0, "tab", false), (1, "selected", true)] {
        PICTURE_GRID.show_row(ui, row, name, |ui, state| {
            Tab::new((), "Recent").show_picture(ui, is_selected, state.look())
        });
    }
}

impl Demo {
    fn show(&mut self, ui: &mut Ui) {
        self.report.update(ui);
        self.show_strip(ui);
        show_pictures(ui);
        let focus = ui.ctx().memory(|memory| memory.focused());
        if let Some(control) = focus.and_then(|focus| ui.ctx().read_response(focus)) {
            probe::widget(ui.ctx(), "focus", control.rect);
        }
        handle_test_keys(NAME, ui);
        if ui.input(|input| input.key_pressed(Key::F8)) {
            self.is_narrow = !self.is_narrow;
            ui.ctx().request_repaint();
        }
    }

    fn show_strip(&mut self, ui: &mut Ui) {
        let window_width = ui.max_rect().width();
        let width = if self.is_narrow {
            WIDTH_WITH_HIDDEN_TABS
        } else {
            window_width
        };
        let mut tabs = vec![
            Tab::new("recent", "Recent"),
            Tab::new("shared", "Shared"),
            Tab::new("archive", "Archive").disabled("The archive is empty."),
        ];
        let closable_tabs = self.closable_tabs.iter();
        tabs.extend(closable_tabs.map(|tab| Tab::new(tab.value, tab.label).closable()));
        let output = show_at(ui, Vec2::ZERO, width, |ui| {
            TabStrip::new("notes", &tabs).show(ui, &mut self.selected)
        });
        if output.is_selection_changed {
            println!("{NAME}: changed to {}", self.selected);
        }
        if let Some(closed) = output.close_request {
            println!("{NAME}: closed {closed}");
            self.closable_tabs.retain(|tab| tab.value != closed);
        }
        let below = vec2(12.0, output.rect.height() + 12.0);
        let view = format!("This is the view {}.", self.selected);
        let view = text::job(ui.ctx(), &view, TextStyle::Body, Role::Text);
        show_at(ui, below, window_width - below.x, |ui| ui.label(view));
    }
}

fn main() {
    let mut demo = Demo {
        report: WindowReport::new(NAME),
        closable_tabs: vec![
            ClosableTab {
                value: "attachments",
                label: "Attachments",
            },
            ClosableTab {
                value: "garden",
                label: "Notes about the vegetable garden",
            },
        ],
        selected: "recent",
        is_narrow: false,
    };
    if let Err(error) = runtime::run(NAME, WINDOW, |ui| demo.show(ui)) {
        println!("{NAME}: FAIL {error}");
        exit(1);
    }
}
