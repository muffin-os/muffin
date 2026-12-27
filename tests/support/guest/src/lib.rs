//! The parts that the guest programs of the UI tests have in common. `test_support::ui` waits for
//! the lines that this crate prints.

mod picture_grid;

use std::path::Path;
use std::process::{Command, exit};
use std::time::Duration;
use std::{env, fs, io};

use compositor_protocol::seat::{NotifyConfigChangedRequest, SeatRequest, call};
use egui::{
    Align2, CentralPanel, Color32, Context, Event, Frame, Key, LayerId, Rect, StrokeKind, Ui,
    UiBuilder, Vec2, pos2,
};
use egui_muffin::{
    Anchor, Bounds, Edge, ExclusiveZone, KeyboardMode, Layer, LayerOptions, LayerRole, Placement,
    WindowRect,
};
use muffin_settings::SETTINGS_PATH;
use muffin_theme::{Base, Focus, Length, Role, TextStyle, Theme};
use muffin_ui::audit::{self, Record};
use muffin_ui::{probe, style, text};

pub use picture_grid::PictureGrid;

/// The file name of the program. One binary can be on the disk with more than one name.
#[must_use]
pub fn program_name() -> &'static str {
    let path = env::args().next().expect("argv[0] is the path");
    let name = Path::new(&path).file_name().expect("the path has a name");
    name.to_string_lossy().into_owned().leak()
}

/// Prints `<program>: FAIL <error>` for an error. `test_support::ui::UiSession::check_no_failure`
/// finds this line.
pub fn report_error(program: &str, result: io::Result<()>) {
    if let Err(error) = result {
        print_failure(program, &error);
    }
}

pub fn exit_on_error(program: &str, result: io::Result<()>) {
    if let Err(error) = result {
        print_failure(program, &error);
        exit(1);
    }
}

fn print_failure(program: &str, error: &io::Error) {
    println!("{program}: FAIL {error}");
}

/// Replaces the settings file. Each program then loads the settings again.
pub fn change_settings(yaml: &str) -> io::Result<()> {
    fs::write(SETTINGS_PATH, yaml)?;
    let request = SeatRequest::NotifyConfigChanged(NotifyConfigChangedRequest {});
    call(&compositor_protocol::connect()?, request)?;
    Ok(())
}

pub fn select_dark_theme() -> io::Result<()> {
    change_settings("theme: dark\n")
}

/// The disk needs `//tests/support/guest:focus_taker` as `/bin/focus-taker`.
pub fn start_focus_taker() -> io::Result<()> {
    Command::new("/bin/focus-taker").spawn().map(drop)
}

/// `F5` selects the dark theme, `F6` starts the focus taker, and `F7` prints the audit records of
/// the frame. Call it after the contents of the window, because each control adds its records when
/// the program shows it.
pub fn handle_test_keys(program: &str, ui: &Ui) {
    let is_pressed = |key| ui.input(|input| input.key_pressed(key));
    if is_pressed(Key::F5) {
        report_error(program, select_dark_theme());
    }
    if is_pressed(Key::F6) {
        report_error(program, start_focus_taker());
    }
    if is_pressed(Key::F7) {
        print_audit_records(program, ui.ctx());
    }
}

/// A bar at the top edge that keeps its rows free of windows, as the menu bar does.
#[must_use]
pub fn top_bar(height: u32) -> LayerOptions {
    LayerOptions {
        role: LayerRole::Bar,
        layer: Layer::Bar,
        placement: Placement {
            bounds: Bounds::Screen {
                exclusive_zone: Some(ExclusiveZone {
                    edge: Edge::Top,
                    depth: height,
                }),
            },
            horizontal: Anchor::Fill,
            vertical: Anchor::Start {
                margin: 0,
                length: height,
            },
        },
        keyboard_mode: KeyboardMode::OnActivation,
        fade_time: Duration::ZERO,
    }
}

/// Prints `<program>: focus=<bool>` for each change. The first state is `false`.
pub struct FocusReport {
    program: String,
    has_focus: bool,
}

impl FocusReport {
    #[must_use]
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            has_focus: false,
        }
    }

    pub fn update(&mut self, ui: &Ui) {
        let has_focus = ui.input(|input| input.focused);
        if self.has_focus != has_focus {
            self.has_focus = has_focus;
            println!("{}: focus={has_focus}", self.program);
        }
    }

    #[must_use]
    pub fn has_focus(&self) -> bool {
        self.has_focus
    }
}

/// Prints the lines of [`FocusReport`], and `<program>: theme <name>` for each change of the
/// theme. The first theme is the light one.
pub struct WindowReport {
    focus: FocusReport,
    base: Base,
}

impl WindowReport {
    #[must_use]
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            focus: FocusReport::new(program),
            base: Base::Light,
        }
    }

    pub fn update(&mut self, ui: &Ui) {
        let base = style::appearance(ui.ctx()).theme.base();
        if self.base != base {
            self.base = base;
            println!("{}: theme {}", self.focus.program, base.name());
        }
        self.focus.update(ui);
    }
}

/// Prints the line of [`probe::print_widget`] for the first place and for each change.
pub struct PlaceReport {
    program: String,
    widget: String,
    last_place: Option<WindowRect>,
}

impl PlaceReport {
    #[must_use]
    pub fn new(program: impl Into<String>, widget: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            widget: widget.into(),
            last_place: None,
        }
    }

    pub fn update(&mut self, place: WindowRect) {
        if self.last_place.replace(place) != Some(place) {
            probe::print_widget(&self.program, &self.widget, place);
        }
    }

    /// Returns `None` before the first call of [`Self::update`].
    #[must_use]
    pub fn last_place(&self) -> Option<WindowRect> {
        self.last_place
    }
}

/// Prints `<program>: text=<text>` for each text event, with the full text since the start.
pub struct TextReport {
    program: String,
    text: String,
}

impl TextReport {
    #[must_use]
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            text: String::new(),
        }
    }

    pub fn record(&mut self, event: &Event) {
        if let Event::Text(text) = event {
            self.text.push_str(text);
            println!("{}: text={}", self.program, self.text);
        }
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// Prints the lines of [`TextReport`], and `<program>: press` or `<program>: release` for each
/// event of a mouse button. The lines are in the sequence of the events.
pub struct InputReport {
    text: TextReport,
}

impl InputReport {
    #[must_use]
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            text: TextReport::new(program),
        }
    }

    pub fn update(&mut self, ui: &Ui) {
        ui.input(|input| {
            for event in &input.events {
                if let Event::PointerButton { pressed, .. } = event {
                    let action = if *pressed { "press" } else { "release" };
                    println!("{}: {action}", self.text.program);
                }
                self.text.record(event);
            }
        });
    }

    #[must_use]
    pub fn text(&self) -> &str {
        self.text.text()
    }
}

/// Prints the lines of [`print_records`] for the audit records of the frame.
pub fn print_audit_records(program: &str, ctx: &Context) {
    print_records(program, &audit::take_records(ctx));
}

/// Prints `<program>: record <record>` for each record, and then `<program>: end of records`.
pub fn print_records(program: &str, records: &[Record]) {
    for record in records {
        match record {
            // The debug text of a layer is its name in a debug build and its number in an
            // optimized build.
            Record::PrimaryButton { label, view } => {
                let is_in_window = *view == LayerId::background();
                println!("{program}: record primary {label} window={is_in_window}");
            }
            record => println!("{program}: record {record:?}"),
        }
    }
    println!("{program}: end of records");
}

#[must_use]
pub fn pressed_keys(ui: &Ui) -> Vec<Key> {
    let pressed_key = |event: &Event| match event {
        Event::Key {
            key, pressed: true, ..
        } => Some(*key),
        _ => None,
    };
    ui.input(|input| input.events.iter().filter_map(pressed_key).collect())
}

#[must_use]
pub fn light_color(role: Role, focus: Focus) -> Color32 {
    let color = Theme::built_in(Base::Light).color(role, focus);
    Color32::from_rgb(color.red, color.green, color.blue)
}

/// The length is in pixels at a scale of 100 %.
#[must_use]
pub fn light_length(length: Length) -> u32 {
    Theme::built_in(Base::Light).length(length).into()
}

/// The size is in points at a scale of 100 %.
#[must_use]
pub fn light_text_size(style: TextStyle) -> f32 {
    Theme::built_in(Base::Light).text_metrics(style).size.into()
}

pub fn fill_surface(ui: &mut Ui, color: Color32) {
    CentralPanel::default()
        .frame(Frame::NONE.fill(color))
        .show(ui, |_| {});
}

/// Shows a square whose side is the height of a row. `name` is its name in the probe line.
pub fn show_color_square(ui: &mut Ui, name: &str, color: Color32) {
    let appearance = style::appearance(ui.ctx());
    let side = appearance.length(Length::SizeRow);
    let (_, square) = ui.allocate_space(Vec2::splat(side));
    ui.painter()
        .rect_filled(square, appearance.corner_radius(), color);
    probe::widget(ui.ctx(), name, square);
}

pub fn show_at<T>(ui: &mut Ui, offset: Vec2, width: f32, contents: impl FnOnce(&mut Ui) -> T) -> T {
    let area = ui.max_rect();
    let top_left = area.min + offset;
    let place = Rect::from_min_max(top_left, pos2(top_left.x + width, area.bottom()));
    contents(&mut ui.new_child(UiBuilder::new().max_rect(place)))
}

pub fn show_caption(ui: &mut Ui, offset: Vec2, width: f32, content: &str) {
    let caption = text::job(ui.ctx(), content, TextStyle::Caption, Role::TextMuted);
    show_at(ui, offset, width, |ui| ui.label(caption));
}

/// The outline is inside `area`.
pub fn paint_outline(ui: &Ui, area: Rect, role: Role) {
    let ctx = ui.ctx();
    let appearance = style::appearance(ctx);
    let line_width = appearance.length(Length::LineWidth);
    ui.painter().rect_stroke(
        area,
        appearance.corner_radius(),
        (line_width, style::color(ctx, role)),
        StrokeKind::Inside,
    );
}

/// Returns the place of the text, which has full pixels of the screen.
pub fn paint_text(
    ui: &Ui,
    area: Rect,
    align: Align2,
    content: &str,
    style: TextStyle,
    role: Role,
) -> Rect {
    let ctx = ui.ctx();
    let galley = ui
        .painter()
        .layout_job(text::job(ctx, content, style, role));
    let place = align.align_size_within_rect(galley.size(), area);
    let place = style::appearance(ctx).scale().round_rect(place);
    ui.painter()
        .galley(place.min, galley, style::color(ctx, role));
    place
}
