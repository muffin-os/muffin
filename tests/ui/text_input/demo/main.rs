use egui::{Align2, Id, Key, Rect, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::controls::text_input::{LabelPlace, Size, TextInput, TextInputOutput};
use muffin_ui::icons::Icon;
use muffin_ui::overlay::{Overlay, OverlayHost, OverlayKind, OverlayPlace};
use muffin_ui::states::{Control, Element};
use muffin_ui::{audit, focus_ring, probe, runtime, style};
use test_guest::{WindowReport, exit_on_error, handle_test_keys, paint_text};

const NAME: &str = "text-input";
const COLUMN_SIZE: Vec2 = vec2(240.0, 320.0);
const FOLDERS: [&str; 3] = ["Documents", "Music", "Pictures"];

struct Demo {
    report: WindowReport,
    name: String,
    password: String,
    server: String,
    search: String,
    host: String,
    login: String,
    command: String,
    new_name_in_open_dialog: Option<String>,
    last_focused_input: Option<&'static str>,
}

impl Demo {
    fn show(&mut self, ui: &mut Ui) {
        self.report.update(ui);
        // The message of the search input has the names of these folders. Without
        // this call, the audit refuses their capital letters, because they are not at
        // the start of a sentence.
        for folder in FOLDERS {
            audit::add_name(ui.ctx(), folder);
        }
        let mut left = column(ui, 16.0);
        self.show_left_column(&mut left);
        let mut right = column(ui, 288.0);
        self.show_right_column(&mut right);
        self.show_save_button(ui);
        self.show_dialog(ui);

        handle_test_keys(NAME, ui);
        if ui.input(|input| input.key_pressed(Key::F8)) {
            self.new_name_in_open_dialog = Some("Muffin".to_owned());
        }
    }

    fn show_left_column(&mut self, ui: &mut Ui) {
        let error = self.name.contains(' ').then_some("Use no spaces.");
        let input = TextInput::new("Name", &mut self.name)
            .placeholder("muffin")
            .error(error)
            .show(ui);
        report("name", &self.name, &input, &mut self.last_focused_input);

        let input = TextInput::new("Password", &mut self.password)
            .password()
            .message("The password has 6 characters or more.")
            .show(ui);
        report(
            "password",
            &self.password,
            &input,
            &mut self.last_focused_input,
        );

        let input = TextInput::new("Server", &mut self.server)
            .disabled_reason(Some("Close the connection first."))
            .show(ui);
        report("server", &self.server, &input, &mut self.last_focused_input);
    }

    fn show_right_column(&mut self, ui: &mut Ui) {
        let search = self.search.to_lowercase();
        let matches: Vec<_> = FOLDERS
            .into_iter()
            .filter(|folder| folder.to_lowercase().contains(&search))
            .collect();
        let message = format!("These folders match: {}.", matches.join(", "));
        let input = TextInput::new("Folder", &mut self.search)
            .search()
            .placeholder("Search the folders")
            .message(&message)
            .show(ui);
        report("search", &self.search, &input, &mut self.last_focused_input);

        let input = TextInput::new("Host", &mut self.host)
            .label_place(LabelPlace::Left { column_width: 48.0 })
            .show(ui);
        report("host", &self.host, &input, &mut self.last_focused_input);

        let input = TextInput::new("Login password", &mut self.login)
            .size(Size::RowLarge)
            .icon(Icon::Lock)
            .password()
            .show(ui);
        report("login", &self.login, &input, &mut self.last_focused_input);

        let input = TextInput::new("Command", &mut self.command)
            .size(Size::Launcher)
            .placeholder("Type a command")
            .search()
            .show(ui);
        report(
            "command",
            &self.command,
            &input,
            &mut self.last_focused_input,
        );
    }

    fn show_save_button(&self, ui: &Ui) {
        let ctx = ui.ctx();
        let height = style::appearance(ctx).length(Length::SizeRow);
        let min = ui.max_rect().min + vec2(16.0, 288.0);
        let rect = Rect::from_min_size(min, vec2(80.0, height));
        let save = Control::new(Id::unique("save"), rect)
            .primary()
            .act_on_release(ui);
        if let Some(fill) = Element::Accent.fill(ctx, save.state) {
            ui.painter().rect_filled(rect, 0.0, fill);
        }
        let role = Element::Accent.text_role(save.state);
        paint_text(
            ui,
            rect,
            Align2::CENTER_CENTER,
            "Save",
            TextStyle::Body,
            role,
        );
        if save.has_focus {
            focus_ring::outside(ui.painter(), rect);
        }
        probe::widget(ctx, "save", rect);
        if save.is_activated {
            println!("{NAME}: saved {:?}", self.name);
        }
    }

    fn show_dialog(&mut self, ui: &Ui) {
        let Some(new_name) = &mut self.new_name_in_open_dialog else {
            return;
        };
        let overlay = Overlay {
            id: Id::unique("dialog"),
            name: "dialog",
            kind: OverlayKind::Dialog,
            place: OverlayPlace::TopLeftAt(pos2(180.0, 100.0)),
            size: vec2(280.0, 96.0),
        };
        let shown = OverlayHost::show(ui, overlay, |ui| {
            let ctx = ui.ctx();
            let rect = ui.max_rect();
            let border = style::appearance(ctx).length(Length::LineWindow);
            let stroke = (border, style::color(ctx, Role::AccentBorder));
            let fill = style::color(ctx, Role::SurfaceRaised);
            ui.painter()
                .rect(rect, 0.0, fill, stroke, StrokeKind::Inside);
            let mut ui = ui.new_child(UiBuilder::new().max_rect(rect.shrink(16.0)));
            let input = TextInput::new("New name", new_name).show(&mut ui);
            if self.last_focused_input != Some("new-name") {
                input.response.request_focus();
            }
            report("new-name", new_name, &input, &mut self.last_focused_input);
        });
        if shown.is_none() {
            println!("{NAME}: dialog closed with {new_name:?}");
            self.new_name_in_open_dialog = None;
        }
    }
}

fn column(ui: &mut Ui, left: f32) -> Ui {
    let min = ui.max_rect().min + vec2(left, 16.0);
    let mut column = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(min, COLUMN_SIZE)));
    column.spacing_mut().item_spacing.y = 16.0;
    column
}

fn report(
    name: &'static str,
    text: &str,
    input: &TextInputOutput,
    last_focused_input: &mut Option<&'static str>,
) {
    let ctx = &input.response.ctx;
    probe::widget(ctx, name, input.rect);
    for (part, rect) in [
        ("label", input.label),
        ("message", input.message),
        ("caret", input.caret),
        ("icon", input.icon),
        ("danger", input.danger_icon),
        ("eye", input.eye),
    ] {
        if let Some(rect) = rect {
            probe::widget(ctx, &format!("{name}-{part}"), rect);
        }
    }
    if input.response.changed() {
        println!("{NAME}: {name}={text:?}");
    }
    if input.has_focus() && *last_focused_input != Some(name) {
        *last_focused_input = Some(name);
        println!("{NAME}: focus {name}");
    }
}

fn main() {
    let mut demo = Demo {
        report: WindowReport::new(NAME),
        name: String::new(),
        password: String::new(),
        server: "muffin.local".to_owned(),
        search: String::new(),
        host: String::new(),
        login: String::new(),
        command: String::new(),
        new_name_in_open_dialog: None,
        last_focused_input: None,
    };
    exit_on_error(NAME, runtime::run(NAME, |ui| demo.show(ui)));
}
