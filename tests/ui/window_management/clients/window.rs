use std::io;

use egui::{CentralPanel, Event, Frame, Id, Label, Rect, RichText, Ui, pos2, vec2};
use egui_muffin::{App, InputSerial, LayerRole, Popup, PopupKind, Side, WindowOptions};
use muffin_theme::{Focus, Role};
use test_guest::{FocusReport, PlaceReport, fill_surface, light_color};

use crate::{TextReport, activation_for};

const TEXT_SIZE: f32 = 32.0;

/// A window that shows its name and the text that the user typed.
pub struct TestWindow {
    pub app: App,
    content: Content,
    place: PlaceReport,
    is_full_screen: bool,
}

impl TestWindow {
    /// `cause` is the input in a different window of the program that the new window answers.
    pub fn open(name: &str, cause: Option<InputSerial>) -> io::Result<Self> {
        let options = WindowOptions {
            title: name.to_owned(),
            ..WindowOptions::default()
        };
        let app = match cause {
            Some(input) => App::open_for_input(options, input)?,
            None => App::open_with(options)?,
        };
        Ok(Self {
            app,
            content: Content::new(name),
            place: PlaceReport::new(name, name),
            is_full_screen: false,
        })
    }

    pub fn name(&self) -> &str {
        &self.content.name
    }

    /// Returns the input of the frame, or `None` when the user closes the window.
    pub fn next_frame(&mut self) -> io::Result<Option<Vec<Event>>> {
        let mut events = Vec::new();
        self.app.next_frame(|ui| {
            events.extend(ui.input(|input| input.events.clone()));
            self.content.show(ui);
        })?;
        if self.app.close_requested() {
            println!("{}: closes", self.name());
            return Ok(None);
        }
        self.place.update(self.app.window_rect());
        Ok(Some(events))
    }

    pub fn open_menu(&mut self) {
        self.content.has_menu = true;
        println!("{}: menu opens", self.name());
        self.app.context().request_repaint();
    }

    pub fn toggle_full_screen(&mut self) -> io::Result<()> {
        self.is_full_screen = !self.is_full_screen;
        self.app.set_full_screen(self.is_full_screen)
    }

    pub fn activate_role(&mut self, role: LayerRole, action: Option<&str>) -> io::Result<()> {
        self.app.activate_role(role, activation_for(action))
    }
}

struct Content {
    name: String,
    focus: FocusReport,
    text: TextReport,
    has_menu: bool,
}

impl Content {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            focus: FocusReport::new(name),
            text: TextReport::new(name),
            has_menu: false,
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        self.focus.update(ui);
        ui.input(|input| self.text.update(&input.events));
        // Neither color is the color of the desktop, so a screenshot shows the gap around the
        // window.
        let fill = if self.focus.has_focus() {
            Role::Accent
        } else {
            Role::SurfaceRaised
        };
        let text = RichText::new(format!("{} {}", self.name, self.text.typed))
            .size(TEXT_SIZE)
            .color(light_color(Role::OnAccent, Focus::Focused));
        let label = Label::new(text).selectable(false);
        CentralPanel::default()
            .frame(Frame::NONE.fill(light_color(fill, Focus::Focused)))
            .show(ui, |ui| ui.centered_and_justified(|ui| ui.add(label)));
        if self.has_menu {
            self.show_menu(ui);
        }
    }

    fn show_menu(&mut self, ui: &Ui) {
        let menu = Popup {
            id: Id::unique("menu"),
            kind: PopupKind::Menu,
            anchor_px: Rect::from_min_size(pos2(0.0, 0.0), vec2(1.0, 1.0)),
            side: Side::Below,
            gap_px: 0,
            size_px: vec2(120.0, 40.0),
        };
        let output = menu.show(ui.ctx(), |ui| {
            fill_surface(ui, light_color(Role::SurfaceSunken, Focus::Focused));
        });
        if output.is_none() {
            self.has_menu = false;
            println!("{}: menu closed by the compositor", self.name);
        }
    }
}
