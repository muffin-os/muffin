use std::time::Duration;
use std::{io, mem};

use egui::{Align2, Event, Id, Key, PointerButton, Rect, Ui, Vec2, pos2, vec2};
use egui_muffin::{
    Anchor, Bounds, KeyboardMode, Layer, LayerApp, LayerOptions, LayerRole, Placement,
};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::overlay::{Overlay, OverlayHost, OverlayKind, OverlayPlace};
use muffin_ui::states::{Control, Element, Interaction};
use muffin_ui::theme_source::ThemeSource;
use muffin_ui::tooltip::Tooltip;
use muffin_ui::{focus_ring, probe, runtime, style};
use test_guest::{exit_on_error, fill_surface, light_length, paint_outline, paint_text};

const NAME: &str = "popup-overlays";
const ROW_WIDTH: f32 = 160.0;
const LIST: &str = "list";
const SUBMENU: &str = "submenu";
const SUBMENU_LABEL: &str = "More";

struct Menu {
    name: &'static str,
    labels: &'static [&'static str],
    current_index: usize,
}

struct MenuInput {
    is_current_changed: bool,
    selected: Option<&'static str>,
}

fn row_size(ui: &Ui) -> Vec2 {
    let height = style::appearance(ui.ctx()).length(Length::SizeRow);
    vec2(ROW_WIDTH, height)
}

impl Menu {
    fn current_label(&self) -> &'static str {
        self.labels[self.current_index]
    }

    fn overlay(&self, ui: &Ui, place: OverlayPlace) -> Overlay {
        Overlay {
            id: Id::unique(self.name),
            name: self.name,
            kind: OverlayKind::Menu,
            place,
            size: row_size(ui) * vec2(1.0, self.labels.len() as f32),
        }
    }

    fn row_places(&self, ui: &Ui) -> Vec<Rect> {
        let size = row_size(ui);
        let first = Rect::from_min_size(ui.max_rect().min, size);
        (0..self.labels.len())
            .map(|index| first.translate(vec2(0.0, size.y * index as f32)))
            .collect()
    }

    fn apply_events(&mut self, ui: &Ui) -> MenuInput {
        let rows = self.row_places(ui);
        let index_at = |position| rows.iter().position(|row| row.contains(position));
        let index_before = self.current_index;
        let mut selected = None;
        for event in ui.input(|input| input.events.clone()) {
            match event {
                Event::PointerMoved(position) => {
                    self.current_index = index_at(position).unwrap_or(self.current_index);
                }
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    ..
                } => selected = index_at(pos).map(|index| self.labels[index]),
                Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    ..
                } => match key {
                    Key::ArrowDown => {
                        self.current_index = (self.current_index + 1).min(rows.len() - 1);
                    }
                    Key::ArrowUp => self.current_index = self.current_index.saturating_sub(1),
                    Key::Enter => selected = Some(self.current_label()),
                    _ => {}
                },
                _ => {}
            }
        }
        MenuInput {
            is_current_changed: self.current_index != index_before,
            selected,
        }
    }

    fn paint(&self, ui: &Ui) {
        let ctx = ui.ctx();
        let list = ui.max_rect();
        ui.painter()
            .rect_filled(list, 0.0, style::color(ctx, Role::SurfaceRaised));
        for (index, (row, label)) in self.row_places(ui).into_iter().zip(self.labels).enumerate() {
            if index == self.current_index {
                ui.painter()
                    .rect_filled(row, 0.0, style::color(ctx, Role::Accent));
                paint_label(ui, row, label, Role::OnAccent);
            } else {
                paint_label(ui, row, label, Role::Text);
            }
            probe::widget(ctx, label, row);
        }
        paint_outline(ui, list, Role::BorderStrong);
    }
}

fn paint_label(ui: &Ui, control: Rect, label: &str, role: Role) {
    let padding = style::appearance(ui.ctx()).length(Length::Space12);
    let area = control.shrink2(vec2(padding, 0.0));
    paint_text(ui, area, Align2::LEFT_CENTER, label, TextStyle::Body, role);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OpenMenus {
    None,
    List,
    ListAndSubmenu,
}

struct Demo {
    list: Menu,
    submenu: Menu,
    open_menus: OpenMenus,
    is_size_focused: bool,
    is_move_requested: bool,
}

impl Demo {
    fn show(&mut self, ui: &mut Ui) {
        let color = style::color(ui.ctx(), Role::SurfaceRaised);
        fill_surface(ui, color);

        let size = show_control(ui, "Size", 16.0, Control::act_on_press);
        if size.has_focus != self.is_size_focused {
            self.is_size_focused = size.has_focus;
            println!("{NAME}: focus Size={}", self.is_size_focused);
        }
        if size.is_activated {
            println!("{NAME}: opened {LIST}");
            self.open_menus = OpenMenus::List;
            self.list.current_index = 0;
        }
        if self.open_menus != OpenMenus::None {
            self.show_list(ui, size.response.rect);
        }

        let help = show_control(ui, "Help", 300.0, Control::act_on_release);
        Tooltip::new("Help  F1").show(ui, &help.response);
        if help.is_activated {
            println!("{NAME}: activated Help");
        }
        let move_button = show_control(ui, "Move", 440.0, Control::act_on_release);
        self.is_move_requested |= move_button.is_activated;
    }

    fn show_list(&mut self, ui: &Ui, opener: Rect) {
        let place = OverlayPlace::Below {
            control: opener,
            gap: 0.0,
        };
        let overlay = self.list.overlay(ui, place);
        let selected = OverlayHost::show(ui, overlay, |ui| {
            let input = self.list.apply_events(ui);
            self.list.paint(ui);
            if input.is_current_changed {
                self.open_menus = if self.list.current_label() == SUBMENU_LABEL {
                    OpenMenus::ListAndSubmenu
                } else {
                    OpenMenus::List
                };
            }
            let selected_in_submenu = self.show_submenu(ui);
            selected_in_submenu.or(input.selected.filter(|&label| label != SUBMENU_LABEL))
        });
        match selected {
            None => {
                println!("{NAME}: closed {LIST}");
                self.open_menus = OpenMenus::None;
            }
            Some(Some(label)) => {
                println!("{NAME}: selected {label}");
                self.open_menus = OpenMenus::None;
                OverlayHost::close(ui.ctx(), overlay.id);
            }
            Some(None) => {}
        }
    }

    fn show_submenu(&mut self, ui: &Ui) -> Option<&'static str> {
        if self.open_menus != OpenMenus::ListAndSubmenu {
            return None;
        }
        let place = OverlayPlace::Beside {
            item: self.list.row_places(ui)[self.list.current_index],
            gap: 0.0,
        };
        let overlay = self.submenu.overlay(ui, place);
        let input = OverlayHost::show(ui, overlay, |ui| {
            let input = self.submenu.apply_events(ui);
            self.submenu.paint(ui);
            input
        });
        if input.is_none() {
            println!("{NAME}: closed {SUBMENU}");
            self.open_menus = OpenMenus::List;
        }
        input?.selected
    }
}

fn show_control(
    ui: &Ui,
    name: &'static str,
    left: f32,
    act: impl FnOnce(Control, &Ui) -> Interaction,
) -> Interaction {
    let ctx = ui.ctx();
    let size = vec2(100.0, ui.max_rect().height());
    let rect = Rect::from_min_size(pos2(left, 0.0), size);
    let control = act(Control::new(Id::unique(name), rect), ui);
    if let Some(fill) = Element::Fill.fill(ctx, control.state) {
        ui.painter().rect_filled(rect, 0.0, fill);
    }
    paint_label(ui, rect, name, Element::Fill.text_role(control.state));
    if control.has_focus {
        focus_ring::inside(ui.painter(), rect, Element::Fill);
    }
    probe::widget(ctx, name, rect);
    control
}

fn placement_in_full_width(vertical: Anchor) -> Placement {
    Placement {
        bounds: Bounds::Screen {
            exclusive_zone: None,
        },
        horizontal: Anchor::Fill,
        vertical,
    }
}

fn run() -> io::Result<()> {
    let bar_height = light_length(Length::SizeRow);
    let mut app = LayerApp::open(LayerOptions {
        role: LayerRole::Bar,
        layer: Layer::Bar,
        placement: placement_in_full_width(Anchor::Start {
            margin: 0,
            length: bar_height,
        }),
        // `Size` shows its focus only while the bar has the keyboard. Thus the test sees when
        // a menu takes the keyboard and when it gives the keyboard back.
        keyboard_mode: KeyboardMode::Exclusive,
        fade_time: Duration::ZERO,
    })?;
    style::apply(app.context(), ThemeSource::system().load());
    runtime::prepare_input(app.context());
    probe::install(app.context(), NAME);
    let mut demo = Demo {
        list: Menu {
            name: LIST,
            labels: &["Small", "Medium", SUBMENU_LABEL],
            current_index: 0,
        },
        submenu: Menu {
            name: SUBMENU,
            labels: &["Large", "Huge"],
            current_index: 0,
        },
        open_menus: OpenMenus::None,
        is_size_focused: false,
        is_move_requested: false,
    };
    app.next_frame(|ui| demo.show(ui))?;
    app.show();
    loop {
        app.next_frame(|ui| demo.show(ui))?;
        probe::frame_shown(app.context(), app.surface_rect());
        if mem::take(&mut demo.is_move_requested) {
            app.set_placement(placement_in_full_width(Anchor::End {
                margin: 0,
                length: bar_height,
            }))?;
        }
    }
}

fn main() {
    exit_on_error(NAME, run());
}
