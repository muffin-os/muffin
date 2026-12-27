//! This program shows the states of the three kinds of elements, the focus ring,
//! the dashed lines, and the key cap. The top half has each state as a picture.
//! The bottom half has controls that the user can use.
//!
//! The program prints the position of each part and a line for each action. F5
//! selects the dark theme in the settings file. F6 starts `ui-states-strip`,
//! which can take the focus from this window.

use std::process::{Command, exit};
use std::{fs, io};

use egui::{Align2, Id, Key, Pos2, Rect, Response, Ui, UiBuilder, Vec2, pos2, vec2};
use muffin_settings::SETTINGS_PATH;
use muffin_theme::{Base, Length, Role, TextStyle};
use muffin_ui::controls::key_cap;
use muffin_ui::icons::{self, Icon};
use muffin_ui::states::{Control, Element, Interaction, State};
use muffin_ui::tooltip::Tooltip;
use muffin_ui::{dashed, focus_ring, keys, probe, runtime, style};
use pictured_state::PicturedState;
use pictures::{Picture, PictureGrid, Shape};
use test_guest::{
    WindowReport, exit_on_error, paint_outline, paint_text, report_error, select_dark_theme,
    start_focus_taker,
};

const NAME: &str = "ui-states";
const CELL_SIZE: Vec2 = vec2(104.0, 28.0);

const PICTURE_GRID: PictureGrid = PictureGrid {
    first: pos2(168.0, 36.0),
    pitch: vec2(116.0, 44.0),
    picture_size: CELL_SIZE,
};

const PARTS_TOP: f32 = 216.0;
/// The two rows of controls. The strip covers the space above them.
const CONTROLS_TOP: f32 = 312.0;
const GROUP_TOP: f32 = 376.0;

#[derive(Clone, Copy)]
struct ElementLook {
    element: Element,
    shape: Shape,
    state: State,
    has_focus: bool,
}

impl ElementLook {
    fn paint(self, ui: &Ui, rect: Rect, label: &str) -> Rect {
        let ctx = ui.ctx();
        let painter = ui.painter();
        if let Some(fill) = self.element.fill(ctx, self.state) {
            painter.rect_filled(rect, style::appearance(ctx).corner_radius(), fill);
        }
        let role = self.element.text_role(self.state);
        let label_place = paint_text(
            ui,
            rect,
            Align2::CENTER_CENTER,
            label,
            TextStyle::Body,
            role,
        );
        match (self.shape, self.state) {
            (Shape::Row, State::Disabled) => dashed::below_label(painter, label_place),
            (Shape::Row, _) => {}
            (Shape::Button, State::Disabled) => dashed::outline(painter, rect),
            (Shape::Button, _) => paint_outline(ui, rect, self.outline_role()),
        }
        if self.has_focus {
            match self.shape {
                Shape::Row => focus_ring::inside(painter, rect, self.element),
                Shape::Button => focus_ring::outside(painter, rect),
            }
        }
        label_place
    }

    const fn outline_role(self) -> Role {
        match self.element {
            Element::Accent => Role::AccentBorder,
            Element::NoFill | Element::Fill => Role::BorderStrong,
        }
    }
}

fn paint_caption(ui: &Ui, area: Rect, align: Align2, caption: &str) {
    paint_text(
        ui,
        area,
        align,
        caption,
        TextStyle::Caption,
        Role::TextMuted,
    );
}

fn show_pictures(ui: &Ui) {
    for (column, state) in (0..).zip(PicturedState::ALL) {
        let header = PICTURE_GRID.column_header(column);
        paint_caption(ui, header, Align2::CENTER_CENTER, state.name());
    }
    for (row, picture) in (0..).zip(Picture::ALL) {
        let title = Rect::from_x_y_ranges(16.0..=164.0, PICTURE_GRID.picture(row, 0).y_range());
        paint_caption(ui, title, Align2::LEFT_CENTER, picture.title);

        for (column, state) in (0..).zip(PicturedState::ALL) {
            let place = PICTURE_GRID.picture(row, column);
            let look = ElementLook {
                element: picture.element,
                shape: picture.shape,
                state: state.state(),
                has_focus: state.has_focus(),
            };
            let label_place = look.paint(ui, place, picture.label);
            probe::widget(ui.ctx(), &picture.widget_name(state), place);
            probe::widget(ui.ctx(), &picture.label_widget_name(state), label_place);
        }
    }
}

fn show_circles(ui: &Ui) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let side = style::appearance(ctx).length(Length::SizeCheck);
    let radius = side / 2.0;
    let square = |left| Rect::from_min_size(pos2(left, PARTS_TOP + 6.0), Vec2::splat(side));

    let focused = square(174.0);
    let line = style::appearance(ctx).length(Length::LineWidth);
    painter.circle_stroke(
        focused.center(),
        radius - line,
        (line, style::color(ctx, Role::BorderStrong)),
    );
    focus_ring::around_circle(painter, focused.center(), radius);
    probe::widget(ctx, "circle-focus", focused);

    let disabled = square(290.0);
    dashed::circle(painter, disabled.center(), radius);
    probe::widget(ctx, "circle-disabled", disabled);
}

fn show_disabled_icon(ui: &Ui) {
    let ctx = ui.ctx();
    let side = style::appearance(ctx).length(Length::SizeIcon);
    let icon = Rect::from_min_size(pos2(406.0, PARTS_TOP + 6.0), Vec2::splat(side));
    let color = style::color(ctx, Role::TextDisabled);
    icons::paint(ui.painter(), icon, Icon::Search, color);
    dashed::below_icon(ui.painter(), icon);
    probe::widget(ctx, "icon-disabled", icon);
}

fn show_key_caps(ui: &mut Ui) {
    let area = Rect::from_min_size(pos2(516.0, PARTS_TOP), vec2(228.0, CELL_SIZE.y));
    let mut ui = ui.new_child(UiBuilder::new().max_rect(area));
    ui.horizontal_centered(|ui| {
        let keys = ["Super", "/"];
        for (key, cap) in keys.into_iter().zip(key_cap::show_keys(ui, &keys)) {
            probe::widget(ui.ctx(), &format!("key-{key}"), cap);
        }
    });
}

struct Demo {
    selected_tab: &'static str,
    window: WindowReport,
}

impl Demo {
    fn show(&mut self, ui: &mut Ui) {
        self.window.update(ui);
        show_pictures(ui);
        show_circles(ui);
        show_disabled_icon(ui);
        show_key_caps(ui);
        // We add the controls against their order on the screen. If `Tab` used the order of
        // the calls, the test of the keyboard would fail.
        show_search(ui);
        self.show_tabs(ui);
        show_buttons(ui);
        if ui.input(|input| input.key_pressed(Key::F5)) {
            report_error(NAME, select_dark_theme());
        }
        if ui.input(|input| input.key_pressed(Key::F6)) {
            report_error(NAME, start_focus_taker());
        }
    }

    fn show_tabs(&mut self, ui: &Ui) {
        for (column, name) in [(2u8, "Archive"), (1, "Shared"), (0, "Recent")] {
            let left = 16.0 + f32::from(column) * CELL_SIZE.x;
            let rect = Rect::from_min_size(pos2(left, TABS_TOP), CELL_SIZE);
            let tab = Control::new(Id::unique(name), rect)
                .in_group(Id::unique("tabs"), self.selected_tab == name)
                .act_on_press(ui);
            let is_reached_by_arrow = tab.arrival == Some(keys::Arrival::Arrow);
            if (tab.is_activated || is_reached_by_arrow) && self.selected_tab != name {
                self.selected_tab = name;
                println!("{NAME}: selected {name}");
            }
            let element = if self.selected_tab == name {
                Element::Accent
            } else {
                Element::NoFill
            };
            show_control(ui, name, element, Shape::Row, &tab);
        }
    }
}

fn show_search(ui: &Ui) {
    let name = "Search";
    let rect = Rect::from_min_size(pos2(388.0, TABS_TOP), Vec2::splat(CELL_SIZE.y));
    let button = Control::new(Id::unique(name), rect).act_on_release(ui);
    let ctx = ui.ctx();
    if let Some(fill) = Element::NoFill.fill(ctx, button.state) {
        ui.painter().rect_filled(rect, 0.0, fill);
    }
    let side = style::appearance(ctx).length(Length::SizeIcon);
    let icon = Rect::from_center_size(rect.center(), Vec2::splat(side));
    let color = style::color(ctx, Role::Text);
    icons::paint(ui.painter(), icon, Icon::Search, color);
    if button.has_focus {
        focus_ring::outside(ui.painter(), rect);
    }
    Tooltip::new("Search  Ctrl+F").show(ui, &button.response);
    print_interaction(name, &button);
}

fn show_buttons(ui: &Ui) {
    let control = |name: &str, column: u8| {
        let left = 16.0 + f32::from(column) * 124.0;
        let rect = Rect::from_min_size(pos2(left, BUTTONS_TOP), CELL_SIZE);
        Control::new(Id::unique(name), rect)
    };

    let delete = control("Delete", 3).enabled(false).act_on_release(ui);
    show_control(ui, "Delete", Element::Fill, Shape::Button, &delete);
    Tooltip::new("Select a note first.").show(ui, &delete.response);

    let save = control("Save", 2).primary().act_on_release(ui);
    show_control(ui, "Save", Element::Accent, Shape::Button, &save);
    let export = control("Export", 1).act_on_release(ui);
    show_control(ui, "Export", Element::Fill, Shape::Button, &export);
    let rename = control("Rename", 0).act_on_release(ui);
    show_control(ui, "Rename", Element::NoFill, Shape::Row, &rename);
}

fn show_control(ui: &Ui, name: &str, element: Element, shape: Shape, control: &Interaction) {
    let look = ElementLook {
        element,
        shape,
        state: control.state,
        has_focus: control.has_focus,
    };
    look.paint(ui, control.response.rect, name);
    print_interaction(name, control);
}

fn print_interaction(name: &str, control: &Interaction) {
    probe::widget(&control.response.ctx, name, control.response.rect);
    if control.is_activated {
        println!("{NAME}: activated {name}");
    }
    if control.arrival.is_some() {
        println!("{NAME}: focus {name}");
    }
}

fn main() {
    let mut demo = Demo {
        selected_tab: "Recent",
        window: WindowReport::new(NAME),
    };
    if let Err(error) = runtime::run(NAME, WINDOW, |ui| demo.show(ui)) {
        println!("{NAME}: FAIL {error}");
        exit(1);
    }
}
