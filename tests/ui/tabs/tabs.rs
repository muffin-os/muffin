use muffin_theme::{Base, Focus, Length, Role, TextStyle};
use pictured_state::PicturedState;
use test_look::{ANTIALIASED_TOLERANCE, Look, Screen};
use test_support::screen::{DEFAULT_TOLERANCE, Rect};
use test_support::ui::{MouseButton, UiRun, UiSession};
use test_support::{check_eq, host_env};

const MIN_TAB_WIDTH: u32 = 64;
const MAX_TAB_WIDTH: u32 = 240;

#[derive(Debug, Clone, Copy)]
struct Tab {
    place: Rect,
    is_selected: bool,
    state: PicturedState,
}

impl Tab {
    fn new(place: Rect) -> Self {
        Self {
            place,
            is_selected: false,
            state: PicturedState::Default,
        }
    }

    fn selected(place: Rect) -> Self {
        Self {
            is_selected: true,
            ..Self::new(place)
        }
    }

    fn in_state(self, state: PicturedState) -> Self {
        Self { state, ..self }
    }

    fn fill_role(self) -> Role {
        match (self.is_selected, self.state) {
            (true, _) => Role::Surface,
            (false, PicturedState::Default | PicturedState::Focus | PicturedState::Disabled) => {
                Role::SurfaceRaised
            }
            (false, PicturedState::Hover) => Role::Fill,
            (false, PicturedState::Pressed) => Role::FillHover,
        }
    }

    fn top_line_role(self) -> Role {
        if self.is_selected {
            Role::AccentBorder
        } else {
            self.fill_role()
        }
    }

    fn bottom_line_role(self) -> Role {
        match self.fill_role() {
            Role::SurfaceRaised => Role::Border,
            fill => fill,
        }
    }

    fn check(self, screen: &Screen) -> Result<(), String> {
        self.check_size(screen.look)
            .and_then(|()| self.check_fill_and_lines(screen))
            .and_then(|()| self.check_label(screen))
            .and_then(|()| self.check_line_below_label(screen))
            .map_err(|e| format!("{self:?}: {e}"))
    }

    fn check_size(self, look: &Look) -> Result<(), String> {
        let Rect { width, height, .. } = self.place;
        check_eq("the height", height, look.length(Length::SizeRow))?;
        if (MIN_TAB_WIDTH..=MAX_TAB_WIDTH).contains(&width) {
            Ok(())
        } else {
            Err(format!("a width of {width} px is not in the design"))
        }
    }

    fn check_fill_and_lines(self, screen: &Screen) -> Result<(), String> {
        let look = screen.look;
        let height = self.place.height;
        // The pointer and the label do not cover the left padding.
        let left_padding = self.place.columns(0..look.length(Length::Space12));
        if self.state == PicturedState::Focus {
            screen.check_inner_focus_ring(self.place, Role::AccentBorder)?;
            let ring = look.length(Length::LineFocus);
            let inside = left_padding
                .rows(ring..height - ring)
                .columns(ring..left_padding.width);
            return screen.check_fill(inside, self.fill_role());
        }
        let top_line = look.length(Length::Space2);
        let bottom_line = look.length(Length::LineWidth);
        screen.check_fill(self.place.rows(0..top_line), self.top_line_role())?;
        screen.check_fill(
            left_padding.rows(top_line..height - bottom_line),
            self.fill_role(),
        )?;
        screen.check_fill(left_padding.last_rows(bottom_line), self.bottom_line_role())
    }

    fn label_line_box(self, look: &Look) -> Rect {
        let padding = look.length(Length::Space12);
        look.centered_line_box(self.place, TextStyle::Body)
            .columns(padding..self.place.width - padding)
    }

    fn check_label(self, screen: &Screen) -> Result<(), String> {
        let look = screen.look;
        let above_dashes = self
            .label_line_box(look)
            .without_last_rows(look.length(Length::LineWidth));
        let role = if self.state == PicturedState::Disabled {
            screen.check_no_enabled_text(above_dashes)?;
            Role::TextDisabled
        } else {
            Role::Text
        };
        screen
            .find_ink(above_dashes, role, ANTIALIASED_TOLERANCE)
            .map(drop)
    }

    fn check_line_below_label(self, screen: &Screen) -> Result<(), String> {
        let dashed_line = self.find_dashed_line(screen);
        match (self.state, dashed_line) {
            (PicturedState::Disabled, Ok(line)) => {
                let distance = line.center().0.abs_diff(self.place.center().0);
                if distance <= 2 {
                    Ok(())
                } else {
                    Err(format!("{line:?} is not in the center of the tab"))
                }
            }
            (PicturedState::Disabled, Err(error)) => Err(format!("no dashed line: {error}")),
            (_, Ok(line)) => Err(format!("{line:?} is a dashed line")),
            (_, Err(_)) => Ok(()),
        }
    }

    fn find_dashed_line(self, screen: &Screen) -> Result<Rect, String> {
        let look = screen.look;
        let area = self
            .label_line_box(look)
            .last_rows(look.length(Length::LineWidth));
        let line = screen
            .probe
            .bounding_box(area, look.color(Role::BorderStrong))
            .ok_or("no pixel has the color of a dash")?;
        screen.check_dashed_line(line, self.fill_role())?;
        Ok(line)
    }
}

fn check_strip_after(screen: &Screen, strip: Rect, last_tab: Rect) -> Result<(), String> {
    let look = screen.look;
    check_eq(
        "the height of the strip",
        strip.height,
        look.length(Length::SizeRow),
    )?;
    let free = strip.screen_columns(last_tab.x_end()..strip.x_end());
    let line = look.length(Length::LineWidth);
    screen.check_fill(free.without_last_rows(line), Role::SurfaceRaised)?;
    screen.check_fill(free.last_rows(line), Role::Border)
}

fn check_icon_button(screen: &Screen, target: Rect, fill: Role) -> Result<(), String> {
    let look = screen.look;
    let side = look.length(Length::SizeRow);
    check_eq(
        "the size of the icon button",
        (target.width, target.height),
        (side, side),
    )?;
    let margin = (side - look.length(Length::SizeIcon)) / 2;
    let top_line = look.length(Length::Space2);
    let bottom_line = look.length(Length::LineWidth);
    screen.check_fill(target.rows(top_line..margin), fill)?;
    screen.check_fill(target.rows(side - margin..side - bottom_line), fill)?;
    screen
        .find_ink(target.shrink(margin), Role::Text, DEFAULT_TOLERANCE)
        .map(drop)
}

fn check_last_frame<const N: usize>(
    ui: &mut UiSession,
    shot: &str,
    look: &Look,
    widgets: [&str; N],
    check: impl Fn(&Screen, [Rect; N]) -> Result<(), String>,
) -> Result<(), String> {
    ui.shot_when(shot, |ui, image| {
        let places = ui.widgets(widgets)?;
        check(&Screen::new(image, look), places)
    })
    .map(drop)
}

fn check_pictures_and_strip(
    ui: &mut UiSession,
    shot: &str,
    look: &Look,
    recent_state: PicturedState,
) -> Result<(), String> {
    let mut pictures = Vec::new();
    for (row_name, is_selected) in [("tab", false), ("selected", true)] {
        for state in PicturedState::ALL {
            pictures.push(Tab {
                place: ui.widget(&state.probe_name(row_name))?,
                is_selected,
                state,
            });
        }
    }
    check_last_frame(
        ui,
        shot,
        look,
        ["tab-0", "tab-1", "tab-2"],
        |screen, [recent, shared, archive]| {
            for picture in &pictures {
                picture.check(screen)?;
            }
            Tab::selected(recent).in_state(recent_state).check(screen)?;
            Tab::new(shared).check(screen)?;
            Tab::new(archive)
                .in_state(PicturedState::Disabled)
                .check(screen)?;
            // The selected tab and the view below it look like one area.
            screen.check_fill(recent.rows_below(0..4), Role::Surface)
        },
    )
}

fn check_strip_at_rest(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    check_last_frame(
        ui,
        "tabs-strip",
        look,
        ["tab-strip", "tab-3", "tab-4", "tab-3-close", "tab-4-close"],
        |screen, [strip, attachments, garden, attachments_close, garden_close]| {
            check_strip_after(screen, strip, garden)?;
            check_eq(
                "the width of the tab with a long label",
                garden.width,
                MAX_TAB_WIDTH,
            )?;
            for (tab, close) in [(attachments, attachments_close), (garden, garden_close)] {
                Tab::new(tab).check(screen)?;
                check_eq(
                    "the right edge of the close button",
                    close.x_end(),
                    tab.x_end(),
                )?;
                check_icon_button(screen, close, Role::SurfaceRaised)?;
            }
            Ok(())
        },
    )
}

fn check_mouse(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let shared = ui.widget("tab-1")?;
    ui.move_to(shared.center())?;
    check_last_frame(ui, "tabs-hover", look, ["tab-1"], |screen, [shared]| {
        Tab::new(shared)
            .in_state(PicturedState::Hover)
            .check(screen)
    })?;
    ui.press(MouseButton::Left)?;
    ui.wait_for("changed to shared")?;
    ui.park_pointer()?;
    check_last_frame(
        ui,
        "tabs-pressed",
        look,
        ["tab-0", "tab-1"],
        |screen, [recent, shared]| {
            Tab::new(recent).check(screen)?;
            Tab::selected(shared).check(screen)
        },
    )?;
    ui.release(MouseButton::Left)?;

    ui.click_widget("tab-2")?;
    ui.wait_for("widget tooltip")?;
    let [archive, tooltip] = ui.widgets(["tab-2", "tooltip"])?;
    look.check_tooltip_below(archive, tooltip)?;
    ui.park_pointer()?;
    check_all_changes(ui, &["shared"])
}

fn check_keyboard(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    // No control has the focus yet, and `Ctrl`+`Tab` must work also then.
    for value in ["attachments", "garden", "recent"] {
        ui.chord(&["ctrl", "tab"])?;
        ui.wait_for(&format!("changed to {value}"))?;
    }
    ui.key("tab")?;
    ui.wait_for("widget focus")?;
    check_last_frame(ui, "tabs-focus", look, ["tab-0"], |screen, [recent]| {
        Tab::selected(recent)
            .in_state(PicturedState::Focus)
            .check(screen)
    })?;
    ui.key("right")?;
    ui.wait_for("changed to shared")?;
    ui.key("right")?;
    ui.wait_for("changed to attachments")?;
    ui.wait_for("widget focus")?;
    check_last_frame(
        ui,
        "tabs-arrow",
        look,
        ["tab-1", "tab-3", "focus"],
        |screen, [shared, attachments, focus]| {
            Tab::new(shared).check(screen)?;
            Tab::selected(attachments)
                .in_state(PicturedState::Focus)
                .check(screen)?;
            check_eq("the place of the focus", focus, attachments)
        },
    )?;
    ui.key("left")?;
    ui.wait_for("changed to shared")?;
    check_all_changes(
        ui,
        &[
            "shared",
            "attachments",
            "garden",
            "recent",
            "shared",
            "attachments",
            "shared",
        ],
    )
}

fn check_menu_of_the_narrow_strip(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    ui.key("f8")?;
    ui.wait_for("widget more-tabs")?;
    ui.click_widget("more-tabs")?;
    ui.wait_for("widget hidden-tabs")?;
    ui.park_pointer()?;
    check_last_frame(
        ui,
        "tabs-overflow",
        look,
        ["tab-strip", "more-tabs", "tab-1", "hidden-tabs", "tab-3"],
        |screen, [strip, more, shared, menu, item]| {
            check_eq(
                "the right edge of the icon button",
                more.x_end(),
                strip.x_end(),
            )?;
            // While its menu is open, the icon button has the pressed look.
            check_icon_button(screen, more, Role::FillHover)?;
            // The menu has the keyboard, so the tab shows no focus ring.
            Tab::selected(shared).check(screen)?;
            check_eq("the top edge of the menu", menu.y, more.y_end())?;
            if item.y < menu.y || item.y_end() > menu.y_end() {
                return Err(format!("{item:?} is not in the menu {menu:?}"));
            }
            Ok(())
        },
    )?;

    ui.click_widget("tab-3")?;
    ui.wait_for("changed to attachments")?;
    ui.wait_for("widget tab-3 ")?;
    ui.park_pointer()?;
    check_last_frame(
        ui,
        "tabs-hidden-selected",
        look,
        ["tab-0", "tab-3", "more-tabs"],
        |screen, [recent, attachments, more]| {
            Tab::new(recent).check(screen)?;
            check_eq(
                "the left edge of the selected tab",
                attachments.x,
                recent.x_end(),
            )?;
            Tab::selected(attachments)
                .in_state(PicturedState::Focus)
                .check(screen)?;
            check_icon_button(screen, more, Role::SurfaceRaised)
        },
    )?;
    ui.key("f8")?;
    ui.wait_for("widget tab-3-close")
}

fn check_close_button(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let close = ui.widget("tab-3-close")?;
    ui.move_to(close.center())?;
    ui.press(MouseButton::Left)?;
    ui.park_pointer()?;
    ui.release(MouseButton::Left)?;
    ui.click_widget("tab-3-close")?;
    ui.wait_for("closed attachments")?;
    ui.wait_for("changed to garden")?;
    ui.park_pointer()?;
    ui.chord(&["ctrl", "tab"])?;
    ui.wait_for("changed to recent")?;
    check_eq(
        "the closed tabs after a release outside the button and a click",
        ui.values_after(0, "tabs-demo: closed "),
        vec!["attachments".to_owned()],
    )?;
    check_last_frame(
        ui,
        "tabs-closed",
        look,
        ["tab-2", "tab-3"],
        |screen, [archive, garden]| {
            Tab::new(garden).check(screen)?;
            check_eq(
                "the left edge of the tab after the closed one",
                garden.x,
                archive.x_end(),
            )
        },
    )
}

fn check_all_changes(ui: &mut UiSession, expected: &[&str]) -> Result<(), String> {
    check_eq(
        "the values of the strip since the start",
        ui.values_after(0, "tabs-demo: changed to "),
        expected.iter().map(|value| (*value).to_owned()).collect(),
    )
}

fn check_audit_records(ui: &mut UiSession) -> Result<(), String> {
    ui.request_audit_records("tabs-demo")?;
    for parts in [
        ["Label", "kind: Tab", "\"Recent\""],
        ["Label", "kind: Tab", "\"Archive\""],
        ["Control", "\"Shared\"", "availability: Enabled"],
        [
            "Control",
            "\"Archive\"",
            "reason: Some(\"The archive is empty.\")",
        ],
        [
            "Control",
            "name: ActionIcon(Close)",
            "tooltip: Some(\"Close\")",
        ],
    ] {
        ui.check_audit_record(&parts)?;
    }
    Ok(())
}

/// The demo can print its line before or after the first line of the neighbor,
/// so `wait_for` cannot find it in each case.
fn wait_for_window_without_focus(ui: &mut UiSession) -> Result<(), String> {
    loop {
        let last_line = ui
            .transcript()
            .iter()
            .rfind(|line| line.contains("tabs-demo: window focus="));
        if last_line.is_some_and(|line| line.contains("focus=false")) {
            return Ok(());
        }
        ui.sleep(POLL_TIME)?;
    }
}

/// The neighbor takes the focus. After the shot, it closes and the demo gets the
/// focus again.
fn check_without_focus(ui: &mut UiSession, name: &str, base: Base) -> Result<(), String> {
    ui.key("f6")?;
    ui.wait_for("tabs-neighbor: ready")?;
    let neighbor = ui.widget("neighbor")?;
    ui.move_to(neighbor.center())?;
    ui.click(MouseButton::Left)?;
    wait_for_window_without_focus(ui)?;
    let look = Look::new(base, Focus::Unfocused);
    check_all_states(ui, name, &look, true)?;
    ui.key("esc")?;
    ui.wait_for("tabs-demo: window focus=true")?;
    ui.move_to(PARKED_POINTER)
}

#[test]
fn a_tab_strip_has_the_look_and_the_behavior_of_the_design() {
    UiRun::new("tabs", host_env!())
        .run(|ui| {
            ui.wait_for("tabs-demo: ready")?;
            ui.park_pointer()?;

            let light = Look::built_in(Base::Light);
            check_pictures_and_strip(ui, "tabs-light", &light, PicturedState::Default)?;
            check_strip_at_rest(ui, &light)?;
            check_mouse(ui, &light)?;
            check_keyboard(ui, &light)?;
            check_menu_of_the_narrow_strip(ui, &light)?;
            check_close_button(ui, &light)?;
            check_audit_records(ui)?;
            check_window_without_focus(ui, "tabs-no-focus", Base::Light)?;

            ui.select_dark_theme("tabs-demo")?;
            let dark = Look::built_in(Base::Dark);
            check_pictures_and_strip(ui, "tabs-dark", &dark, PicturedState::Focus)?;
            check_window_without_focus(ui, "tabs-dark-no-focus", Base::Dark)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
