use std::time::Duration;

use muffin_theme::{Base, Focus, Length, Role};
use muffin_ui::states::{Element, State};
use pictured_state::PicturedState;
use pictures::{Picture, Shape};
use test_look::{ANTIALIASED_TOLERANCE, Look, MAX_SIDE_BEARING, Screen, check_shot};
use test_support::screen::Rect;
use test_support::ui::{MouseButton, UiRun, UiSession};
use test_support::{check_eq, host_env};

// The letter `r` is so thin that none of its pixels has the full color of the text in the light
// theme. With `ANTIALIASED_TOLERANCE`, the text of the key `Super` ends before this letter.
const THIN_LETTER_TOLERANCE: u8 = 100;

/// With this tolerance, a pixel that a letter covers by one half or more has the
/// color of the text. The fill of a caption does not have it.
const LETTER_TOLERANCE: u8 = 150;

/// The pointer covers no part of the demo for each picture of all states.
const PARKED_POINTER: (i32, i32) = (
    DEFAULT_SCREEN_SIZE.0 as i32 - 1,
    DEFAULT_SCREEN_SIZE.1 as i32 - 1,
);

const MAX_EDGE_WIDTH: u32 = 3;
const FREE_WIDTH_BEFORE_LABEL: u32 = 8;

// egui does not take a press that is longer than 800 ms as a click.
const LONG_PRESS: Duration = Duration::from_millis(1000);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    Row,
    Button,
}

/// The rows of pictures in the demo.
const PICTURES: [(&str, Element, Shape); 4] = [
    ("row", Element::NoFill, Shape::Row),
    ("button", Element::Fill, Shape::Button),
    ("primary", Element::Accent, Shape::Button),
    ("selected", Element::Accent, Shape::Row),
];

/// The columns of pictures in the demo.
const COLUMNS: [(&str, State); 5] = [
    ("default", State::Default),
    ("hover", State::Hover),
    ("pressed", State::Pressed),
    ("focus", State::Default),
    ("disabled", State::Disabled),
];

/// The role of each fill in `docs/design/behaviors/states.md`. An element
/// without a fill shows the surface.
const fn fill_role(element: Element, state: State) -> Role {
    // We copy the roles from the design. A call of `Element::fill_role` gives
    // each wrong role of the toolkit also to the test, and the test then passes.
    match (element, state) {
        (_, State::Disabled) | (Element::NoFill, State::Default) => Role::Surface,
        (Element::NoFill, State::Hover) | (Element::Fill, State::Default) => Role::Fill,
        (Element::NoFill, State::Pressed) | (Element::Fill, State::Hover) => Role::FillHover,
        (Element::Fill, State::Pressed) => Role::FillPressed,
        (Element::Accent, State::Default) => Role::Accent,
        (Element::Accent, State::Hover) => Role::AccentHover,
        (Element::Accent, State::Pressed) => Role::AccentPressed,
    }
}

const fn label_role(element: Element, state: State) -> Role {
    match (element, state) {
        (_, State::Disabled) => Role::TextDisabled,
        (Element::Accent, _) => Role::OnAccent,
        (Element::NoFill | Element::Fill, _) => Role::Text,
    }
}

fn area_before_label(control: Rect) -> Rect {
    control
        .shrink(MAX_EDGE_WIDTH)
        .columns(0..FREE_WIDTH_BEFORE_LABEL)
}

fn check_ring_inside(screen: &Screen, row: Rect, element: Element) -> Result<(), String> {
    let ring_role = match element {
        Element::Accent => Role::OnAccent,
        Element::NoFill | Element::Fill => Role::AccentBorder,
    };
    screen.check_inner_focus_ring(row, ring_role)?;
    let inside_ring = row.shrink(screen.look.length(Length::LineFocus));
    let fill = role_behind_label(element, State::Default);
    screen.check_border(inside_ring, 1, fill)
}

struct ShownPicture {
    picture: Picture,
    pictured_state: PicturedState,
    place: Rect,
    label: Rect,
}

impl ShownPicture {
    fn read(
        ui: &mut UiSession,
        picture: Picture,
        pictured_state: PicturedState,
    ) -> Result<Self, String> {
        Ok(Self {
            picture,
            pictured_state,
            place: ui.widget(&picture.widget_name(pictured_state))?,
            label: ui.widget(&picture.label_widget_name(pictured_state))?,
        })
    }

    fn name(&self) -> String {
        self.picture.widget_name(self.pictured_state)
    }

    fn check(&self, screen: &Screen) -> Result<(), String> {
        let Self {
            picture,
            pictured_state,
            place,
            label,
        } = *self;
        let element = picture.element;
        let state = pictured_state.state();
        let fill = role_behind_label(element, state);
        screen.check_fill(area_before_label(place), fill)?;
        screen.find_ink(
            place.shrink(MAX_EDGE_WIDTH),
            label_role(element, state),
            ANTIALIASED_TOLERANCE,
        )?;

        match (picture.shape, pictured_state) {
            (Shape::Button, PicturedState::Disabled) => {
                screen.check_dashed_outline(place, Role::Surface)?;
            }
            (Shape::Button, _) => {
                let outline = match element {
                    Element::Accent => Role::AccentBorder,
                    Element::NoFill | Element::Fill => Role::BorderStrong,
                };
                screen.check_outline(place, outline)?;
            }
            (Shape::Row, PicturedState::Disabled) => {
                let line_below_label = label.last_rows(screen.look.length(Length::LineWidth));
                screen.check_dashed_line(line_below_label, Role::Surface)?;
            }
            (Shape::Row, PicturedState::Focus) => check_ring_inside(screen, place, element)?,
            (Shape::Row, _) => screen.check_outline(place, fill)?,
        }
        match (picture.shape, pictured_state) {
            (Shape::Button, PicturedState::Focus) => screen.check_focus_ring(place, Role::Surface),
            _ => screen.check_no_focus_ring(place, Role::Surface),
        }
    }
}

fn check_round_ring(screen: &Screen, circle: Rect) -> Result<(), String> {
    let look = screen.look;
    let screen = Screen {
        probe: screen.probe.tolerance(ANTIALIASED_TOLERANCE),
        look,
    };
    let square = look.focus_ring_around(circle);
    let middle_row = square.height / 2;
    let row_after_circle = square
        .rows(middle_row..middle_row + 1)
        .last_columns(look.focus_ring_outset());
    let gap = row_after_circle.columns(0..look.length(Length::LineFocusGap));
    screen.check_fill(gap, Role::Surface)?;
    let ring = row_after_circle.last_columns(look.length(Length::LineFocus));
    screen.check_fill(ring, Role::AccentBorder)?;
    // A square ring would have its color in the corner.
    screen.check_pixel(square.top_left(), Role::Surface)
}

fn check_caption(screen: &Screen, caption: Rect) -> Result<(), String> {
    screen.check_outline(caption, Role::BorderStrong)?;
    let line_width = screen.look.length(Length::LineWidth);
    let padding = screen.look.length(Length::Space8);
    let inside = caption.shrink(line_width);
    screen.check_fill(inside.columns(0..padding - line_width), Role::SurfaceSunken)?;
    screen.find_ink(inside, Role::Text, ANTIALIASED_TOLERANCE)?;
    let letters = screen.find_ink(inside, Role::Text, THIN_LETTER_TOLERANCE)?;
    let space = caption.x_end().abs_diff(letters.x_end());
    if (padding..=padding + MAX_SIDE_BEARING).contains(&space) {
        Ok(())
    } else {
        Err(format!("{space} px are after the letters"))
    }
}

fn check_tooltip(screen: &Screen, tooltip: Rect, control: Rect) -> Result<(), String> {
    let look = screen.look;
    look.check_tooltip_below(control, tooltip)?;
    check_eq(
        "height of the tooltip",
        tooltip.height,
        look.length(Length::SizeTooltip),
    )?;
    check_caption(screen, tooltip)
}

fn check_pictures_and_parts(ui: &mut UiSession, name: &str, look: &Look) -> Result<(), String> {
    ui.park_pointer()?;
    let mut pictures = Vec::new();
    for picture in Picture::ALL {
        for state in PicturedState::ALL {
            pictures.push(ShownPicture::read(ui, picture, state)?);
        }
    }
    let parts = [
        "circle-focus",
        "circle-disabled",
        "icon-disabled",
        "key-Super",
        "key-/",
    ];
    check_shot(ui, name, look, parts, |screen, parts| {
        for picture in pictures {
            picture
                .check(screen)
                .map_err(|e| format!("{}: {e}", picture.name()))?;
        }
        let [focused_circle, disabled_circle, icon, key_caps @ ..] = parts;
        check_round_ring(screen, focused_circle).map_err(|e| format!("the round ring: {e}"))?;
        let inside_circle = disabled_circle.shrink(MAX_EDGE_WIDTH);
        screen.check_fill(inside_circle, Role::Surface)?;
        screen.find_ink(disabled_circle, Role::BorderStrong, ANTIALIASED_TOLERANCE)?;
        check_line_below_icon(screen, icon)?;
        for cap in key_caps {
            screen.check_key_cap(cap)?;
            check_caption(screen, cap).map_err(|e| format!("the key cap: {e}"))?;
        }
        Ok(())
    })
}

fn check_line_below_icon(screen: &Screen, icon: Rect) -> Result<(), String> {
    let gap = screen.look.length(Length::Space2);
    let line = icon.rows_below(gap..gap + screen.look.length(Length::LineWidth));
    screen.check_dashed_line(line, Role::Surface)
}

fn check_press_that_ends_outside(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let [export, rename] = ui.widgets(["Export", "Rename"])?;
    let check_state = |ui: &mut UiSession, name: &str, state| {
        let fill = role_behind_label(Element::Fill, state);
        check_shot(ui, name, look, [], |screen, []| {
            screen.check_fill(area_before_label(export), fill)
        })
    };
    ui.move_to(look.pointer_at_right_end(export))?;
    check_state(ui, "ui-states-live-hover", State::Hover)?;
    ui.press(MouseButton::Left)?;
    check_state(ui, "ui-states-live-pressed", State::Pressed)?;
    ui.move_to(look.pointer_at_right_end(rename))?;
    check_state(ui, "ui-states-live-left", State::Default)?;
    ui.release(MouseButton::Left)
}

fn check_long_press_activates(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let export = ui.widget("Export")?;
    ui.move_to(look.pointer_at_right_end(export))?;
    ui.press(MouseButton::Left)?;
    ui.sleep(LONG_PRESS)?;
    ui.release(MouseButton::Left)?;
    ui.wait_for("activated Export")
}

fn check_reason_of_disabled_control(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let delete = ui.widget("Delete")?;
    ui.move_to(look.pointer_at_right_end(delete))?;
    ui.wait_for("widget tooltip")?;
    let tooltip = ui.widget("tooltip")?;
    check_shot(ui, "ui-states-tooltip", look, [], |screen, []| {
        check_tooltip(screen, tooltip, delete)?;
        screen.check_dashed_outline(delete, Role::Surface)?;
        screen.check_fill(area_before_label(delete), Role::Surface)
    })?;
    ui.park_pointer()?;
    check_shot(ui, "ui-states-tooltip-gone", look, [], |screen, []| {
        screen.check_fill(tooltip, Role::Surface)
    })
}

fn move_focus_with_tab(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    // `Delete` is disabled, and the three tabs are one stop.
    for name in ["Rename", "Export", "Save", "Recent", "Search"] {
        ui.key("tab")?;
        ui.wait_for(&format!("focus {name}"))?;
    }
    ui.wait_for("widget tooltip")?;
    let [search, tooltip] = ui.widgets(["Search", "tooltip"])?;
    check_shot(ui, "ui-states-tooltip-focus", look, [], |screen, []| {
        screen.check_focus_ring(search, Role::Surface)?;
        check_tooltip(screen, tooltip, search)
    })
}

fn select_tab_with_arrow(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let tooltip_of_search = ui.widget("tooltip")?;
    ui.chord(&["shift", "tab"])?;
    ui.wait_for("focus Recent")?;
    ui.key("right")?;
    ui.wait_for("selected Shared")?;
    ui.wait_for("focus Shared")?;
    let widgets = ["Shared"];
    check_shot(
        ui,
        "ui-states-live-tab",
        look,
        widgets,
        |screen, [shared]| {
            check_ring_inside(screen, shared, Element::Accent)?;
            screen.check_fill(tooltip_of_search, Role::Surface)
        },
    )
}

fn activate_with_space_and_enter(ui: &mut UiSession) -> Result<(), String> {
    ui.key("tab")?;
    ui.wait_for("focus Search")?;
    for name in ["Rename", "Export"] {
        ui.key("tab")?;
        ui.wait_for(&format!("focus {name}"))?;
    }
    ui.key("spc")?;
    ui.wait_for("activated Export")?;
    ui.key("ret")?;
    ui.wait_for("activated Save")
}

fn check_press_keeps_focus(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let rename = ui.widget("Rename")?;
    ui.move_to(look.pointer_at_right_end(rename))?;
    ui.click(MouseButton::Left)?;
    ui.wait_for("activated Rename")?;
    let widgets = ["Export"];
    check_shot(
        ui,
        "ui-states-live-focus",
        look,
        widgets,
        |screen, [export]| screen.check_focus_ring(export, Role::Surface),
    )
}

/// The strip takes the focus. After the shot, it closes and the demo gets the
/// focus again.
fn check_without_focus(ui: &mut UiSession, name: &str, base: Base) -> Result<(), String> {
    ui.key("f6")?;
    ui.wait_for("ui-states-strip: ready")?;
    let strip = ui.widget("strip")?;
    ui.move_to(strip.center())?;
    ui.click(MouseButton::Left)?;
    ui.wait_for("ui-states: window focus=false")?;
    let look = Look::new(base, Focus::Unfocused);
    check_all_states(ui, name, &look)?;
    ui.key("esc")?;
    ui.wait_for("ui-states: window focus=true")
}

#[test]
fn controls_have_the_design_of_each_state_and_obey_the_mouse_and_the_keyboard() {
    let (width, height) = SCREEN_SIZE;
    UiRun::new("ui_states", host_env!())
        .run(|ui| {
            ui.wait_for("ui-states: ready")?;
            let light = Look::built_in(Base::Light);
            check_pictures_and_parts(ui, "ui-states-light", &light)?;
            check_press_that_ends_outside(ui, &light)?;
            check_long_press_activates(ui, &light)?;
            check_eq("activations", ui.count_lines_with("activated"), 1)?;
            check_reason_of_disabled_control(ui, &light)?;
            move_focus_with_tab(ui, &light)?;
            select_tab_with_arrow(ui, &light)?;
            activate_with_space_and_enter(ui)?;
            check_press_keeps_focus(ui, &light)?;
            check_eq("activations", ui.count_lines_with("activated"), 4)?;
            check_pictures_without_focus(ui, "ui-states-no-focus", Base::Light)?;

            ui.key("f5")?;
            ui.wait_for("ui-states: theme dark")?;
            let dark = Look::built_in(Base::Dark);
            check_pictures_and_parts(ui, "ui-states-dark", &dark)?;
            check_pictures_without_focus(ui, "ui-states-dark-no-focus", Base::Dark)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
