use std::io;

use egui::{CentralPanel, Frame, Key, RichText, Stroke, StrokeKind, Ui};
use egui_muffin::{
    ActivateEvent, Anchor, KeyboardMode, LayerApp, LayerOptions, LayerRole, Placement, ScreenRect,
    WindowRect,
};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::style;
use test_guest::{
    FocusReport, InputReport, PlaceReport, light_color, light_length, light_text_size, pressed_keys,
};

const FILL_HEIGHT_KEY: Key = Key::F11;
const HIDE_AND_SHOW_KEY: Key = Key::F12;

#[derive(Clone, Copy)]
enum Action {
    Show,
    Hide,
    ShowWithoutKeyboard,
}

impl Action {
    const ALL: [Self; 3] = [Self::Show, Self::Hide, Self::ShowWithoutKeyboard];

    fn name(self) -> Option<&'static str> {
        match self {
            Self::Show => None,
            Self::Hide => Some("hide"),
            Self::ShowWithoutKeyboard => Some("show-without-keyboard"),
        }
    }

    fn from_name(name: Option<&str>) -> io::Result<Self> {
        Self::ALL
            .into_iter()
            .find(|action| action.name() == name)
            .ok_or_else(|| io::Error::other(format!("unknown action {name:?}")))
    }
}

struct ActivationKey {
    key: Key,
    role: LayerRole,
    action: Action,
}

const ACTIVATION_KEYS: [ActivationKey; 6] = [
    ActivationKey {
        key: Key::F5,
        role: LayerRole::Launcher,
        action: Action::Show,
    },
    ActivationKey {
        key: Key::F6,
        role: LayerRole::ShortcutSheet,
        action: Action::Show,
    },
    ActivationKey {
        key: Key::F7,
        role: LayerRole::Bar,
        action: Action::Show,
    },
    ActivationKey {
        key: Key::F8,
        role: LayerRole::Bar,
        action: Action::Hide,
    },
    ActivationKey {
        key: Key::F9,
        role: LayerRole::Notification,
        action: Action::ShowWithoutKeyboard,
    },
    ActivationKey {
        key: Key::F10,
        role: LayerRole::Notification,
        action: Action::Show,
    },
];

pub struct Panel {
    name: &'static str,
    fill: Role,
    border: Option<Role>,
    input_report: InputReport,
    focus_report: FocusReport,
    place_report: PlaceReport,
    keys_of_last_frame: Vec<Key>,
}

impl Panel {
    pub fn new(name: &'static str, fill: Role, border: Option<Role>) -> Self {
        Self {
            name,
            fill,
            border,
            input_report: InputReport::new(name),
            focus_report: FocusReport::new(name),
            place_report: PlaceReport::new(name, name),
            keys_of_last_frame: Vec::new(),
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        self.focus_report.update(ui);
        self.keys_of_last_frame = pressed_keys(ui);
        self.input_report.update(ui);
        let focus = style::window_focus(ui.ctx());
        let frame = Frame::NONE
            .fill(light_color(self.fill, focus))
            .inner_margin(light_length(Length::Space4) as f32);
        CentralPanel::default().frame(frame).show(ui, |ui| {
            ui.label(
                RichText::new(self.input_report.text())
                    .size(light_text_size(TextStyle::Body))
                    .color(light_color(Role::Text, focus)),
            );
        });
        if let Some(border) = self.border {
            let width = light_length(Length::LineWindow) as f32;
            ui.painter().rect_stroke(
                ui.ctx().content_rect(),
                0.0,
                Stroke::new(width, light_color(border, focus)),
                StrokeKind::Inside,
            );
        }
    }

    fn was_pressed(&self, key: Key) -> bool {
        self.keys_of_last_frame.contains(&key)
    }

    pub fn print_place_if_new(&mut self, place: WindowRect) {
        self.place_report.update(place);
    }

    pub fn requested_activations(
        &self,
        surface_place: WindowRect,
    ) -> impl Iterator<Item = (LayerRole, ActivateEvent)> {
        let anchor = ScreenRect {
            x: surface_place.x,
            y: surface_place.y,
            width: surface_place.width,
            height: surface_place.height,
        };
        ACTIVATION_KEYS
            .into_iter()
            .filter(|activation| self.was_pressed(activation.key))
            .map(move |ActivationKey { role, action, .. }| {
                let activation = ActivateEvent {
                    action: action.name().map(str::to_owned),
                    anchor: Some(anchor),
                };
                (role, activation)
            })
    }
}

/// The surface is hidden until its first activation. Returns only after an error.
pub fn run_layer(panel: Panel, options: LayerOptions) -> io::Result<()> {
    let mut client = LayerClient {
        panel,
        options,
        app: LayerApp::open(options)?,
    };
    client.app.next_frame(|ui| client.panel.ui(ui))?;
    println!("{}: ready", client.panel.name);
    loop {
        client.show_frame()?;
        client.apply_activation()?;
        client.apply_keys()?;
    }
}

struct LayerClient {
    panel: Panel,
    options: LayerOptions,
    app: LayerApp,
}

impl LayerClient {
    fn show_frame(&mut self) -> io::Result<()> {
        let was_visible = self.app.is_visible();
        self.app.next_frame(|ui| self.panel.ui(ui))?;
        if self.app.is_visible() {
            self.panel.print_place_if_new(self.app.surface_rect());
        } else if was_visible {
            println!("{}: hidden by the compositor", self.panel.name);
        }
        Ok(())
    }

    fn apply_activation(&mut self) -> io::Result<()> {
        let Some(ActivateEvent { action, anchor }) = self.app.take_activation() else {
            return Ok(());
        };
        println!(
            "{}: activated action={action:?} anchor={anchor:?}",
            self.panel.name
        );
        match Action::from_name(action.as_deref())? {
            Action::Show => self.app.show(),
            Action::Hide => self.app.hide()?,
            Action::ShowWithoutKeyboard => {
                self.app.release_keyboard()?;
                self.app.show();
            }
        }
        Ok(())
    }

    fn apply_keys(&mut self) -> io::Result<()> {
        if self.panel.was_pressed(Key::Escape) {
            match self.options.keyboard_mode {
                KeyboardMode::Exclusive => self.app.hide()?,
                KeyboardMode::OnActivation | KeyboardMode::Never => self.app.release_keyboard()?,
            }
        }
        if self.panel.was_pressed(FILL_HEIGHT_KEY) {
            self.app.set_placement(Placement {
                vertical: Anchor::Fill,
                ..self.options.placement
            })?;
        }
        if self.panel.was_pressed(HIDE_AND_SHOW_KEY) {
            self.app.hide()?;
            self.app.show();
        }
        for (role, activation) in self.panel.requested_activations(self.app.surface_rect()) {
            self.app.activate_role(role, activation)?;
        }
        Ok(())
    }
}
