use std::io;

use egui::{
    CentralPanel, Context, Event, Frame, Id, Key, Pos2, Rect, RichText, Stroke, StrokeKind, Ui,
    Vec2, vec2,
};
use egui_muffin::{LayerApp, LayerOptions, Popup, PopupKind, Side, WindowRect};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::{probe, style};
use popup_size::{menu_size, tooltip_size};
use test_guest::{
    InputReport, PlaceReport, light_color, light_length, light_text_size, pressed_keys,
};

const TOGGLE_TOOLTIP_KEY: Key = Key::F1;
const MOVE_MENU_KEY: Key = Key::F2;
const HIDE_AND_SHOW_LAYER_KEY: Key = Key::F3;
const END_LAYER_CLIENT_KEY: Key = Key::F4;
const OPEN_CHILD_KEY: Key = Key::ArrowRight;

fn to_vec2((width, height): (u32, u32)) -> Vec2 {
    vec2(width as f32, height as f32)
}

fn first_row(bounds: Rect) -> Rect {
    Rect::from_min_size(
        bounds.min,
        vec2(bounds.width(), light_length(Length::SizeRow) as f32),
    )
}

pub struct Control {
    name: &'static str,
    rect: Rect,
}

impl Control {
    pub fn new(name: &'static str, top_left: Pos2) -> Self {
        Self {
            name,
            rect: Rect::from_min_size(top_left, Self::size()),
        }
    }

    pub fn size() -> Vec2 {
        let row = light_length(Length::SizeRow) as f32;
        vec2(3.0 * row, row)
    }

    fn place_on_screen(&self, surface: WindowRect) -> WindowRect {
        let min = surface.to_screen(self.rect.min);
        WindowRect {
            x: min.x as u32,
            y: min.y as u32,
            width: self.rect.width() as u32,
            height: self.rect.height() as u32,
        }
    }
}

fn show_text(ui: &mut Ui, text: &str, role: Role) {
    let color = light_color(role, style::window_focus(ui.ctx()));
    ui.label(
        RichText::new(text)
            .size(light_text_size(TextStyle::Body))
            .color(color),
    );
}

struct OpenPopup {
    name: &'static str,
    popup: Popup,
    input_report: InputReport,
    place_report: PlaceReport,
}

impl OpenPopup {
    fn new(client: &'static str, name: &'static str, popup: Popup) -> Self {
        Self {
            name,
            popup,
            input_report: InputReport::new(name),
            place_report: PlaceReport::new(client, name),
        }
    }

    fn tooltip(client: &'static str, anchor: Rect) -> Self {
        let popup = Popup {
            id: Id::unique("tooltip"),
            kind: PopupKind::Tooltip,
            anchor_px: anchor,
            side: Side::Below,
            gap_px: light_length(Length::Space4),
            size_px: to_vec2(tooltip_size()),
        };
        Self::new(client, "tooltip", popup)
    }

    fn child_menu(client: &'static str, parent_row: Rect) -> Self {
        let popup = Popup {
            id: Id::unique("child"),
            kind: PopupKind::Menu,
            anchor_px: parent_row,
            side: Side::Right,
            gap_px: 0,
            size_px: to_vec2(menu_size()),
        };
        Self::new(client, "child", popup)
    }

    fn move_right_by_own_width(&mut self) {
        let distance_px = vec2(self.popup.size_px.x, 0.0);
        self.popup.anchor_px = self.popup.anchor_px.translate(distance_px);
    }

    fn print_closed_by(&self, cause: &str) {
        println!("{}: closed by {cause}", self.name);
    }

    fn show_unless_closed(
        mut self,
        ctx: &Context,
        show_child: impl FnOnce(&mut Ui, &[Key]),
    ) -> Option<(Self, Vec<Key>)> {
        let popup = self.popup;
        let Some(output) = popup.show(ctx, |ui| {
            let keys = pressed_keys(ui);
            self.paint(ui);
            show_child(ui, &keys);
            keys
        }) else {
            self.print_closed_by("the compositor");
            return None;
        };
        self.place_report.update(output.rect);
        if output.inner.contains(&Key::Escape) {
            self.print_closed_by("Esc");
            return None;
        }
        Some((self, output.inner))
    }

    fn paint(&mut self, ui: &mut Ui) {
        self.input_report.update(ui);
        if self.place_report.last_place().is_none() {
            // Some egui widgets, for example a grid, ask for a second pass in their first frame.
            // A popup must also be correct with such a widget.
            ui.request_discard("the first frame of a popup");
        }
        let focus = style::window_focus(ui.ctx());
        let bounds = ui.max_rect();
        let (fill, text_role) = match self.popup.kind {
            PopupKind::Menu => (Role::SurfaceRaised, Role::OnAccent),
            PopupKind::Tooltip => (Role::SurfaceSunken, Role::Text),
        };
        ui.painter()
            .rect_filled(bounds, 0.0, light_color(fill, focus));
        if self.popup.kind == PopupKind::Menu {
            ui.painter()
                .rect_filled(first_row(bounds), 0.0, light_color(Role::Accent, focus));
        }
        ui.painter().rect_stroke(
            bounds,
            0.0,
            Stroke::new(
                light_length(Length::LineWidth) as f32,
                light_color(Role::BorderStrong, focus),
            ),
            StrokeKind::Inside,
        );
        ui.add_space(light_length(Length::Space4) as f32);
        ui.horizontal(|ui| {
            ui.add_space(light_length(Length::Space12) as f32);
            show_text(ui, self.input_report.text(), text_role);
        });
    }
}

struct OpenMenu {
    client: &'static str,
    menu: OpenPopup,
    child: Option<OpenPopup>,
    keys_of_last_frame: Vec<Key>,
}

impl OpenMenu {
    fn below(client: &'static str, control: Rect) -> Self {
        let popup = Popup {
            id: Id::unique("menu"),
            kind: PopupKind::Menu,
            anchor_px: control,
            side: Side::Below,
            gap_px: 0,
            size_px: to_vec2(menu_size()),
        };
        Self {
            client,
            menu: OpenPopup::new(client, "menu", popup),
            child: None,
            keys_of_last_frame: Vec::new(),
        }
    }

    fn show_unless_closed(self, ctx: &Context) -> Option<Self> {
        let Self {
            client,
            menu,
            mut child,
            ..
        } = self;
        let shown = menu.show_unless_closed(ctx, |ui, keys| {
            if child.is_none() && keys.contains(&OPEN_CHILD_KEY) {
                child = Some(OpenPopup::child_menu(client, first_row(ui.max_rect())));
            }
            child = child
                .take()
                .and_then(|child| child.show_unless_closed(ui.ctx(), |_, _| {}))
                .map(|(child, _)| child);
        });
        let Some((mut menu, keys)) = shown else {
            if let Some(child) = child {
                child.print_closed_by("its parent");
            }
            return None;
        };
        if keys.contains(&MOVE_MENU_KEY) {
            menu.move_right_by_own_width();
        }
        Some(Self {
            client,
            menu,
            child,
            keys_of_last_frame: keys,
        })
    }
}

pub struct ControlSurface {
    name: &'static str,
    fill: Role,
    controls: fn(surface_size: Vec2) -> Vec<Control>,
    input_report: InputReport,
    place_report: PlaceReport,
    menu: Option<OpenMenu>,
    tooltip: Option<OpenPopup>,
}

impl ControlSurface {
    pub fn new(
        name: &'static str,
        fill: Role,
        controls: fn(surface_size: Vec2) -> Vec<Control>,
    ) -> Self {
        Self {
            name,
            fill,
            controls,
            input_report: InputReport::new(name),
            place_report: PlaceReport::new(name, name),
            menu: None,
            tooltip: None,
        }
    }

    pub fn print_places_if_new(&mut self, place: WindowRect) {
        if self.place_report.last_place() == Some(place) {
            return;
        }
        self.place_report.update(place);
        for control in (self.controls)(surface_size(place)) {
            probe::print_widget(self.name, control.name, control.place_on_screen(place));
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        self.input_report.update(ui);
        let surface_size = ui.ctx().content_rect().size();
        let controls = (self.controls)(surface_size);
        self.paint(ui, &controls);
        if let Some(control) = pressed_control(ui, &controls) {
            self.menu = Some(OpenMenu::below(self.name, control.rect));
        }
        if pressed_keys(ui).contains(&TOGGLE_TOOLTIP_KEY) {
            self.toggle_tooltip(surface_size);
        }
        self.show_popups(ui.ctx());
    }

    fn toggle_tooltip(&mut self, surface_size: Vec2) {
        if self.tooltip.take().is_none() {
            self.open_tooltip(surface_size);
        }
    }

    fn paint(&self, ui: &mut Ui, controls: &[Control]) {
        let focus = style::window_focus(ui.ctx());
        CentralPanel::default()
            .frame(Frame::NONE.fill(light_color(self.fill, focus)))
            .show(ui, |ui| {
                for control in controls {
                    ui.painter()
                        .rect_filled(control.rect, 0.0, light_color(Role::Fill, focus));
                }
                show_text(ui, self.input_report.text(), Role::Text);
            });
    }

    fn open_tooltip(&mut self, surface_size: Vec2) {
        self.tooltip = (self.controls)(surface_size)
            .first()
            .map(|control| OpenPopup::tooltip(self.name, control.rect));
    }

    fn show_popups(&mut self, ctx: &Context) {
        self.menu = self
            .menu
            .take()
            .and_then(|menu| menu.show_unless_closed(ctx));
        self.tooltip = self
            .tooltip
            .take()
            .and_then(|tooltip| tooltip.show_unless_closed(ctx, |_, _| {}))
            .map(|(tooltip, _)| tooltip);
    }

    fn was_pressed_in_menu(&self, key: Key) -> bool {
        self.menu
            .as_ref()
            .is_some_and(|menu| menu.keys_of_last_frame.contains(&key))
    }

    pub fn run_in_layer(mut self, options: LayerOptions) -> io::Result<()> {
        let mut app = LayerApp::open(options)?;
        self.open_tooltip(surface_size(app.surface_rect()));
        // The surface is hidden, so the compositor must close the tooltip.
        while self.tooltip.is_some() {
            app.next_frame(|ui| self.ui(ui))?;
        }
        app.show();
        loop {
            app.next_frame(|ui| self.ui(ui))?;
            self.print_places_if_new(app.surface_rect());
            if self.was_pressed_in_menu(HIDE_AND_SHOW_LAYER_KEY) {
                app.hide()?;
                app.show();
            }
            if self.was_pressed_in_menu(END_LAYER_CLIENT_KEY) {
                return Ok(());
            }
        }
    }
}

fn surface_size(place: WindowRect) -> Vec2 {
    vec2(place.width as f32, place.height as f32)
}

fn pressed_control<'a>(ui: &Ui, controls: &'a [Control]) -> Option<&'a Control> {
    let press = ui.input(|input| {
        input.events.iter().find_map(|event| match event {
            Event::PointerButton {
                pos, pressed: true, ..
            } => Some(*pos),
            _ => None,
        })
    })?;
    controls.iter().find(|control| control.rect.contains(press))
}
