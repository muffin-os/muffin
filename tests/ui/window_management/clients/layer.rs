use std::io;
use std::time::Duration;

use egui::{Key, Ui};
use egui_muffin::{
    ActivateEvent, Anchor, Bounds, KeyboardMode, Layer, LayerApp, LayerOptions, LayerRole,
    Placement,
};
use muffin_theme::{Focus, Length, Role};
use test_guest::{FocusReport, fill_surface, light_color, light_length, pressed_keys};

use crate::{TextReport, activation_for};

pub struct TestLayer {
    pub app: LayerApp,
    name: &'static str,
    focus: FocusReport,
    text: TextReport,
    is_ready: bool,
}

pub struct LayerInput {
    pub activation: Option<ActivateEvent>,
    pub pressed_keys: Vec<Key>,
}

impl TestLayer {
    /// The surface is hidden until the program calls [`LayerApp::show`].
    pub fn open(name: &'static str, options: LayerOptions) -> io::Result<Self> {
        Ok(Self {
            app: LayerApp::open(options)?,
            name,
            focus: FocusReport::new(name),
            text: TextReport::new(name),
            is_ready: false,
        })
    }

    /// The frame has `content` above a fill of one color.
    pub fn next_frame(&mut self, mut content: impl FnMut(&mut Ui)) -> io::Result<LayerInput> {
        let was_visible = self.app.is_visible();
        let mut keys = Vec::new();
        self.app.next_frame(|ui| {
            self.focus.update(ui);
            ui.input(|input| self.text.update(&input.events));
            keys.extend(pressed_keys(ui));
            fill_surface(ui, light_color(Role::SurfaceRaised, Focus::Focused));
            content(ui);
        })?;
        if !self.is_ready {
            self.is_ready = true;
            println!("{}: ready", self.name);
        }
        if was_visible && !self.app.is_visible() {
            println!("{}: hidden by the compositor", self.name);
        }
        let activation = self.app.take_activation();
        if let Some(ActivateEvent { action, anchor: _ }) = &activation {
            println!("{}: activated action={action:?}", self.name);
        }
        Ok(LayerInput {
            activation,
            pressed_keys: keys,
        })
    }

    pub fn activate_role(&mut self, role: LayerRole, action: Option<&str>) -> io::Result<()> {
        self.app.activate_role(role, activation_for(action))
    }
}

/// The surface has the size of the input of a launcher, in the center of the work area.
#[must_use]
pub fn centered_row(role: LayerRole, layer: Layer, keyboard_mode: KeyboardMode) -> LayerOptions {
    LayerOptions {
        role,
        layer,
        placement: Placement {
            bounds: Bounds::WorkArea,
            horizontal: Anchor::Center {
                length: light_length(Length::SizeLauncherWidth),
            },
            vertical: Anchor::Center {
                length: light_length(Length::SizeRowInput),
            },
        },
        keyboard_mode,
        fade_time: Duration::ZERO,
    }
}
