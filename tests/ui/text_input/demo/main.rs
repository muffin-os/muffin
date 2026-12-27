//! This program shows a form with text inputs of each kind and each size.
//!
//! The program prints the position of each part and a line for each change. F5
//! selects the dark theme in the settings file. F6 opens a dialog with an input.
//! F7 prints the records that the audit gets from the inputs.

use std::process::exit;
use std::{fs, io};

use egui::{Align2, Id, Key, Rect, Ui, UiBuilder, Vec2, pos2, vec2};
use muffin_settings::SETTINGS_PATH;
use muffin_theme::{Base, Length, Role, TextStyle};
use muffin_ui::audit::{self, Availability, Record};
use muffin_ui::controls::text_input::{LabelPlace, Size, TextInput, TextInputOutput};
use muffin_ui::icons::Icon;
use muffin_ui::overlay::{Overlay, OverlayHost, OverlayKind, OverlayPlace};
use muffin_ui::states::{Control, Element};
use muffin_ui::{focus_ring, probe, runtime, style, text};

const NAME: &str = "text-input";
const WINDOW: Vec2 = vec2(640.0, 360.0);
const COLUMN: Vec2 = vec2(240.0, 320.0);
const FOLDERS: [&str; 3] = ["Documents", "Music", "Pictures"];

#[derive(Default)]
struct Demo {
    name: String,
    password: String,
    server: String,
    search: String,
    host: String,
    login: String,
    command: String,
    /// The text in the dialog, while the dialog is open.
    new_name: Option<String>,
    is_dark: bool,
    /// The input that got the focus last.
    focus: Option<&'static str>,
}

impl Demo {
    fn show(&mut self, ui: &mut Ui) {
        let is_dark = style::appearance(ui.ctx()).theme.base() == Base::Dark;
        if self.is_dark != is_dark {
            self.is_dark = is_dark;
            println!("{NAME}: theme dark={is_dark}");
        }

        let mut left = column(ui, 16.0);
        self.show_left_column(&mut left);
        let mut right = column(ui, 288.0);
        self.show_right_column(&mut right);
        self.show_save_button(ui);
        self.show_dialog(ui);

        if ui.input(|input| input.key_pressed(Key::F5))
            && let Err(error) = select_dark_theme()
        {
            println!("{NAME}: FAIL {error}");
        }
        if ui.input(|input| input.key_pressed(Key::F6)) {
            self.new_name = Some("Muffin".to_owned());
        }
        if ui.input(|input| input.key_pressed(Key::F7)) {
            print_records(audit::take_records(ui.ctx()));
        }
    }

    fn show_left_column(&mut self, ui: &mut Ui) {
        let error = self.name.contains(' ').then_some("Use no spaces.");
        let input = TextInput::new("Name", &mut self.name)
            .placeholder("muffin")
            .error(error)
            .show(ui);
        report("name", &self.name, &input, &mut self.focus);

        let input = TextInput::new("Password", &mut self.password)
            .password()
            .message("The password has 6 characters or more.")
            .show(ui);
        report("password", &self.password, &input, &mut self.focus);

        let input = TextInput::new("Server", &mut self.server)
            .disabled_reason(Some("Close the connection first."))
            .show(ui);
        report("server", &self.server, &input, &mut self.focus);
    }

    fn show_right_column(&mut self, ui: &mut Ui) {
        let search = self.search.to_lowercase();
        let results: Vec<_> = FOLDERS
            .into_iter()
            .filter(|folder| folder.to_lowercase().contains(&search))
            .collect();
        let message = format!("These folders match: {}.", results.join(", "));
        let input = TextInput::new("Folder", &mut self.search)
            .search()
            .placeholder("Search the folders")
            .message(&message)
            .show(ui);
        report("search", &self.search, &input, &mut self.focus);

        let input = TextInput::new("Host", &mut self.host)
            .label_place(LabelPlace::Left { column_width: 48.0 })
            .show(ui);
        report("host", &self.host, &input, &mut self.focus);

        let input = TextInput::new("Login password", &mut self.login)
            .size(Size::RowLarge)
            .icon(Icon::Lock)
            .password()
            .show(ui);
        report("login", &self.login, &input, &mut self.focus);

        let input = TextInput::new("Command", &mut self.command)
            .size(Size::Launcher)
            .placeholder("Type a command")
            .search()
            .show(ui);
        report("command", &self.command, &input, &mut self.focus);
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
        paint_text(ui, rect, "Save", Element::Accent.text_role(save.state));
        if save.has_focus {
            focus_ring::outside(ui.painter(), rect);
        }
        probe::widget(ctx, "save", rect);
        if save.is_activated {
            println!("{NAME}: saved {:?}", self.name);
        }
    }

    fn show_dialog(&mut self, ui: &Ui) {
        let Some(new_name) = &mut self.new_name else {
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
                .rect(rect, 0.0, fill, stroke, egui::StrokeKind::Inside);
            let mut ui = ui.new_child(UiBuilder::new().max_rect(rect.shrink(16.0)));
            let input = TextInput::new("New name", new_name).show(&mut ui);
            if self.focus != Some("new-name") {
                input.response.request_focus();
            }
            report("new-name", new_name, &input, &mut self.focus);
        });
        if shown.is_none() {
            println!("{NAME}: dialog closed with {new_name:?}");
            self.new_name = None;
        }
    }
}

fn column(ui: &mut Ui, left: f32) -> Ui {
    let min = ui.max_rect().min + vec2(left, 16.0);
    let mut column = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(min, COLUMN)));
    column.spacing_mut().item_spacing.y = 16.0;
    column
}

fn paint_text(ui: &Ui, area: Rect, content: &str, role: Role) {
    let ctx = ui.ctx();
    let job = text::job(ctx, content, TextStyle::Body, role);
    let galley = ui.painter().layout_job(job);
    let place = Align2::CENTER_CENTER.align_size_within_rect(galley.size(), area);
    let min = pos2(place.min.x.round(), place.min.y.round());
    ui.painter().galley(min, galley, style::color(ctx, role));
}

/// Prints the parts and the changes of an input.
fn report(
    name: &'static str,
    text: &str,
    input: &TextInputOutput,
    focus: &mut Option<&'static str>,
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

fn print_records(records: Vec<Record>) {
    for record in records {
        match record {
            Record::Control(control) => {
                let state = match control.availability {
                    Availability::Enabled => "enabled".to_owned(),
                    Availability::Disabled { reason } => format!("disabled {reason:?}"),
                };
                println!("{NAME}: control {:?} {state}", control.name);
            }
            Record::Label { kind, text } => println!("{NAME}: text {kind:?} {text:?}"),
            Record::IconWithoutLabel { icon, tooltip } => {
                println!("{NAME}: icon {} {tooltip:?}", icon.name());
            }
            _ => {}
        }
    }
    println!("{NAME}: end of the records");
}

/// Changes the settings file and tells the compositor. The runtime of the
/// program then loads the settings again.
fn select_dark_theme() -> io::Result<()> {
    use compositor_protocol::seat::{NotifyConfigChangedRequest, SeatRequest, call};

    fs::write(SETTINGS_PATH, "theme: dark\n")?;
    let request = SeatRequest::NotifyConfigChanged(NotifyConfigChangedRequest {});
    call(&compositor_protocol::connect()?, request)?;
    Ok(())
}

fn main() {
    let mut demo = Demo {
        server: "muffin.local".to_owned(),
        ..Demo::default()
    };
    if let Err(error) = runtime::run(NAME, WINDOW, |ui| demo.show(ui)) {
        println!("{NAME}: FAIL {error}");
        exit(1);
    }
}
