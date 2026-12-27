use std::io;

use egui::{Id, Key, Rect, Ui, vec2};
use egui_muffin::{LayerApp, Popup, PopupKind, Side};
use muffin_theme::{Length, Role};
use muffin_ui::theme_source::ThemeSource;
use muffin_ui::{probe, style};
use test_guest::{exit_on_error, light_length, top_bar};

const NAME: &str = "sheet-bar";

fn fill(ui: &Ui) {
    let radius = style::appearance(ui.ctx()).corner_radius();
    let color = style::color(ui.ctx(), Role::SurfaceRaised);
    ui.painter().rect_filled(ui.max_rect(), radius, color);
}

#[derive(Default)]
struct Bar {
    has_menu: bool,
}

impl Bar {
    fn show(&mut self, ui: &mut Ui) {
        let bar = ui.max_rect();
        fill(ui);
        probe::widget(ui.ctx(), "bar", bar);
        if ui.input(|input| input.pointer.any_pressed()) {
            self.has_menu = true;
        }
        if self.has_menu {
            self.show_menu(ui, bar);
        }
    }

    fn show_menu(&mut self, ui: &Ui, bar: Rect) {
        let row = bar.height();
        let menu = Popup {
            id: Id::unique("menu"),
            kind: PopupKind::Menu,
            anchor_px: Rect::from_center_size(bar.center(), vec2(row, row)),
            side: Side::Below,
            gap_px: 0,
            size_px: vec2(8.0 * row, 4.0 * row),
        };
        let is_closed = menu
            .show(ui.ctx(), |ui| {
                fill(ui);
                ui.input(|input| input.key_pressed(Key::Escape))
            })
            .is_none_or(|output| output.inner);
        self.has_menu = !is_closed;
        if is_closed {
            // The menu closes in the first frame that does not show it. Without this request,
            // that frame comes only with the next event, and the menu stays on the screen.
            ui.ctx().request_repaint();
        }
    }
}

fn run() -> io::Result<()> {
    let appearance = ThemeSource::system().load();
    let height = u32::from(appearance.theme.length(Length::SizeRow));
    let mut app = LayerApp::open(LayerOptions {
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
    })?;
    style::apply(app.context(), appearance);
    probe::install(app.context(), NAME);
    app.show();
    let mut bar = Bar::default();
    loop {
        app.next_frame(|ui| bar.show(ui))?;
        probe::frame_shown(app.context(), app.surface_rect());
    }
}

fn main() {
    exit_on_error(NAME, run());
}
