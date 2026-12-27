//! This test compares the views, the live controls, and the dialogs of the gallery with
//! one theme.

use gallery_steps::{
    FocusStop, View, check_each_view, check_no_error_line, point_right_of_row_text,
};
use muffin_theme::{Base, Length, Role};
use test_look::{Look, Screen, check_shot};
use test_support::probe_line::WidgetLine;
use test_support::screen::Rect;
use test_support::ui::{MouseButton, UiRun, UiSession};
use test_support::{check_eq, host_env};

const THEME: &str = env!("GALLERY_THEME");

#[derive(Clone, Copy)]
struct PointerFills {
    default: Role,
    hover: Role,
    pressed: Role,
}

const ACCENT: PointerFills = PointerFills {
    default: Role::Accent,
    hover: Role::AccentHover,
    pressed: Role::AccentPressed,
};
const FILL: PointerFills = PointerFills {
    default: Role::Fill,
    hover: Role::FillHover,
    pressed: Role::FillPressed,
};
const SELECTED_TAB: PointerFills = PointerFills {
    default: Role::Surface,
    hover: Role::Surface,
    pressed: Role::Surface,
};

const fn transparent_on(surface: Role) -> PointerFills {
    PointerFills {
        default: surface,
        hover: Role::Fill,
        pressed: Role::FillHover,
    }
}

#[derive(Clone, Copy)]
enum PicturePoint {
    FromTopLeft { right: i32, down: i32 },
    FromTopRight { left: i32, down: i32 },
}

impl PicturePoint {
    fn in_picture(self, picture: Rect) -> (i32, i32) {
        match self {
            Self::FromTopLeft { right, down } => (picture.x + right, picture.y + down),
            Self::FromTopRight { left, down } => (picture.x_end() - left, picture.y + down),
        }
    }
}

struct StatePictures {
    view: View,
    name: &'static str,
    point_on_plain_fill: PicturePoint,
    fills: PointerFills,
    disabled_fill: Option<Role>,
}

impl StatePictures {
    fn states_with_fills(&self) -> impl Iterator<Item = (&'static str, Role)> {
        [
            ("default", self.fills.default),
            ("hover", self.fills.hover),
            // The keyboard focus adds a ring and does not change the fill.
            ("focus", self.fills.default),
            ("pressed", self.fills.pressed),
        ]
        .into_iter()
        .chain(self.disabled_fill.map(|fill| ("disabled", fill)))
    }

    fn check(&self, ui: &mut UiSession, screen: Screen) -> Result<(), String> {
        for (state, role) in self.states_with_fills() {
            let name = format!("picture-{}-{state}", self.name);
            let point = self.point_on_plain_fill.in_picture(ui.widget(&name)?);
            screen
                .check_pixel(point, role)
                .map_err(|error| format!("{name}: {error}"))?;
        }
        Ok(())
    }
}

const PICTURES: [StatePictures; 12] = [
    StatePictures {
        view: View::Checkboxes,
        name: "off",
        point_on_plain_fill: PicturePoint::FromTopLeft { right: 3, down: 9 },
        fills: transparent_on(Role::SurfaceSunken),
        disabled_fill: Some(Role::Surface),
    },
    StatePictures {
        view: View::Checkboxes,
        name: "on",
        point_on_plain_fill: PicturePoint::FromTopLeft { right: 3, down: 9 },
        fills: ACCENT,
        disabled_fill: Some(Role::Surface),
    },
    StatePictures {
        view: View::Checkboxes,
        name: "mixed",
        point_on_plain_fill: PicturePoint::FromTopLeft { right: 3, down: 9 },
        fills: ACCENT,
        disabled_fill: Some(Role::Surface),
    },
    StatePictures {
        view: View::RadioButtons,
        name: "off",
        point_on_plain_fill: PicturePoint::FromTopLeft { right: 8, down: 9 },
        fills: transparent_on(Role::SurfaceSunken),
        disabled_fill: Some(Role::Surface),
    },
    StatePictures {
        view: View::RadioButtons,
        name: "on",
        point_on_plain_fill: PicturePoint::FromTopLeft { right: 8, down: 9 },
        fills: ACCENT,
        disabled_fill: Some(Role::Surface),
    },
    // The thumb is at the left of a toggle that is off, and at the right of one that is on.
    StatePictures {
        view: View::Toggles,
        name: "off",
        point_on_plain_fill: PicturePoint::FromTopRight { left: 6, down: 10 },
        fills: transparent_on(Role::SurfaceSunken),
        disabled_fill: Some(Role::Surface),
    },
    StatePictures {
        view: View::Toggles,
        name: "on",
        point_on_plain_fill: PicturePoint::FromTopRight { left: 26, down: 10 },
        fills: ACCENT,
        disabled_fill: Some(Role::Surface),
    },
    StatePictures {
        view: View::Lists,
        name: "row",
        point_on_plain_fill: PicturePoint::FromTopRight { left: 4, down: 4 },
        fills: transparent_on(Role::Surface),
        disabled_fill: Some(Role::Surface),
    },
    // The user cannot select a disabled row.
    StatePictures {
        view: View::Lists,
        name: "selected",
        point_on_plain_fill: PicturePoint::FromTopRight { left: 4, down: 4 },
        fills: ACCENT,
        disabled_fill: None,
    },
    StatePictures {
        view: View::Tabs,
        name: "tab",
        point_on_plain_fill: PicturePoint::FromTopLeft { right: 4, down: 6 },
        fills: transparent_on(Role::SurfaceRaised),
        disabled_fill: Some(Role::SurfaceRaised),
    },
    StatePictures {
        view: View::Tabs,
        name: "selected",
        point_on_plain_fill: PicturePoint::FromTopLeft { right: 4, down: 6 },
        fills: SELECTED_TAB,
        disabled_fill: Some(Role::Surface),
    },
    StatePictures {
        view: View::Tabs,
        name: "closable",
        point_on_plain_fill: PicturePoint::FromTopLeft { right: 4, down: 6 },
        fills: transparent_on(Role::SurfaceRaised),
        disabled_fill: Some(Role::SurfaceRaised),
    },
];

const PROGRESS_SQUARE_FROM_CURSOR_TIP: (i32, i32) = (15, 13);

fn progress_square_at((x, y): (i32, i32)) -> (i32, i32) {
    let (right, down) = PROGRESS_SQUARE_FROM_CURSOR_TIP;
    (x + right, y + down)
}

fn check_role_swatches(ui: &mut UiSession, screen: Screen) -> Result<(), String> {
    for role in Role::ALL {
        let swatch = ui.widget(&format!("color-{}", role.name()))?;
        screen
            .check_fill(swatch, role)
            .map_err(|error| format!("{role:?}: {error}"))?;
    }
    Ok(())
}

fn check_views(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    check_each_view(ui, |ui, view| {
        ui.park_pointer()?;
        let image = ui.shot(&format!("gallery-{view}-{THEME}"))?;
        let screen = Screen::new(&image, look);
        let sidebar_row = ui.widget(&view.sidebar_row())?;
        screen.check_pixel(point_right_of_row_text(sidebar_row), Role::Accent)?;
        for pictures in PICTURES.iter().filter(|pictures| pictures.view == view) {
            pictures.check(ui, screen)?;
        }
        match view {
            View::Colors => check_role_swatches(ui, screen),
            View::Bin => ui.widget("empty-view").map(drop),
            _ => Ok(()),
        }
    })
}

fn check_live_control(
    ui: &mut UiSession,
    look: &Look,
    name: &str,
    fills: PointerFills,
) -> Result<(), String> {
    let control = ui.widget(name)?;
    let point_on_plain_fill = (control.x + 4, control.y + 4);
    let check = |ui: &mut UiSession, state: &str, role| {
        let shot_name = format!("{name}-{state}-{THEME}");
        check_shot(ui, &shot_name, look, [], |screen, []| {
            screen.check_pixel(point_on_plain_fill, role)
        })
    };
    ui.park_pointer()?;
    check(ui, "default", fills.default)?;
    let point_beside_plain_fill = (control.x_end() - 3, control.y_end() - 3);
    ui.move_to(point_beside_plain_fill)?;
    check(ui, "hover", fills.hover)?;
    ui.press(MouseButton::Left)?;
    check(ui, "pressed", fills.pressed)?;
    // A release above the button starts its command.
    ui.park_pointer()?;
    ui.release(MouseButton::Left)
}

fn check_buttons(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    View::Buttons.open(ui)?;
    for (name, fills) in [
        ("button-new", ACCENT),
        ("button-duplicate", FILL),
        ("button-delete-all", FILL),
        ("button-selection-menu", transparent_on(Role::Surface)),
    ] {
        check_live_control(ui, look, name, fills)?;
    }
    let image = ui.shot("disabled")?;
    let screen = Screen::new(&image, look);
    for name in ["standard", "icon", "danger", "icon-only"] {
        let button = ui.widget(&format!("disabled-{name}"))?;
        // The dashed line of a button without an outline is in the lower half.
        let inside = button.columns(3..7).rows(3..3 + button.height / 2);
        screen
            .check_fill(inside, Role::Surface)
            .map_err(|error| format!("{name}: {error}"))?;
    }
    Ok(())
}

fn check_text_input_outline(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    View::TextInputs.open(ui)?;
    let input = ui.widget("input-name")?;
    let check = |ui: &mut UiSession, state: &str, role| {
        let shot_name = format!("input-{state}-{THEME}");
        check_shot(ui, &shot_name, look, [], |screen, []| {
            screen.check_outline(input, role)
        })
    };
    ui.park_pointer()?;
    check(ui, "default", Role::BorderStrong)?;
    ui.move_to(input.center())?;
    check(ui, "hover", Role::Text)
}

fn check_dialog(
    ui: &mut UiSession,
    look: &Look,
    opening_button: &str,
    first_stop: FocusStop,
    closing_key: &str,
) -> Result<(), String> {
    ui.act_and_wait(
        |ui| ui.click_widget(opening_button),
        &["gallery: widget dialog-action "],
    )?;
    ui.park_pointer()?;
    first_stop.wait_for_ring(ui, look)?;
    let shot_name = format!("gallery-dialog-{opening_button}-{THEME}");
    check_shot(ui, &shot_name, look, ["dialog"], |screen, [dialog]| {
        let bottom_border = dialog.last_rows(look.length(Length::LineWindow));
        screen.check_fill(bottom_border, Role::AccentBorder)
    })?;
    // The gallery prints a probe line again when the rectangle of a part changes. The
    // new answer has a different width, so its line shows that the gallery used the key.
    ui.act_and_wait(|ui| ui.key(closing_key), &["gallery: widget last-answer "])?;
    Ok(())
}

fn check_running_count(ui: &mut UiSession, look: &Look, pointer: (i32, i32)) -> Result<(), String> {
    let shot_name = format!("gallery-progress-{THEME}");
    check_shot(ui, &shot_name, look, ["progress-count"], |screen, [bar]| {
        let height = look.length(Length::SizeProgress);
        check_eq("height of the progress bar", bar.height, height)?;
        screen.check_pixel((bar.x + 1, bar.y + 1), Role::AccentBorder)?;
        screen.check_pixel((bar.x_end() - 1, bar.y + 1), Role::FillHover)?;
        screen
            .check_pixel(progress_square_at(pointer), Role::Accent)
            .map_err(|error| format!("cursor: {error}"))
    })
}

fn check_progress_of_word_count(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    View::ProgressBars.open(ui)?;
    let content = ui.widget("content")?;
    let empty_place = (content.x_end() - 100, content.y_end() - 100);
    ui.act_and_wait(
        |ui| {
            ui.click_widget("button-count-words")?;
            ui.move_to(empty_place)
        },
        &["gallery: widget progress-count "],
    )?;
    // The text of the result gets a new width at the end of the count, so the gallery
    // prints its probe line again.
    ui.act_and_wait(
        |ui| check_running_count(ui, look, empty_place),
        &["gallery: widget count-result "],
    )?;
    let shot_name = format!("gallery-progress-end-{THEME}");
    check_shot(ui, &shot_name, look, [], |screen, []| {
        screen.check_pixel(progress_square_at(empty_place), Role::Surface)
    })
}

fn check_progress_cursor_above_other_view(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    ui.click_widget("button-count-words")?;
    View::Icons.open(ui)?;
    let pointer = ui.widget(&View::Icons.sidebar_row())?.center();
    ui.shot_when("progress-cursor-above-other-view", |_, image| {
        // The row below the cursor has the fill `accent-hover`, so only the cursor gives
        // this pixel the color `accent`.
        Screen::new(image, look).check_pixel(progress_square_at(pointer), Role::Accent)
    })
    .map(drop)
}

fn undo_action_name(ui: &mut UiSession) -> Result<String, String> {
    ui.transcript()
        .iter()
        .rev()
        .filter_map(|line| WidgetLine::parse(line))
        .find(|widget| widget.program == "notifications" && widget.name.starts_with("action-"))
        .map(|widget| widget.name.to_owned())
        .ok_or_else(|| "the notification has no action".to_owned())
}

fn undo_deletion_from_notification(ui: &mut UiSession) -> Result<(), String> {
    View::Notifications.open(ui)?;
    ui.act_and_wait(
        |ui| ui.click_widget("button-delete"),
        &["notifications: widget action-"],
    )?;
    ui.act_and_wait(
        |ui| ui.click_widget(&View::Bin.sidebar_row()),
        &[
            "gallery: widget button-restore ",
            &View::Bin.samples_page_marker(),
        ],
    )?;
    ui.shot(&format!("gallery-notification-{THEME}"))?;
    let undo = undo_action_name(ui)?;
    ui.act_and_wait(
        |ui| ui.click_widget(&undo),
        &["gallery: widget empty-view "],
    )?;
    Ok(())
}

#[test]
fn each_view_has_the_colors_of_the_theme() {
    UiRun::new(concat!("gallery_", env!("GALLERY_THEME")), host_env!())
        .run(|ui| {
            let look = Look::built_in(Base::from_name(THEME).expect("the test has a base theme"));
            ui.wait_for_lines(0, &["gallery: ready", "notifications: listening"])?;
            check_views(ui, &look)?;
            check_buttons(ui, &look)?;
            View::Sliders.open(ui)?;
            check_live_control(ui, &look, "slider-thumb", ACCENT)?;
            check_text_input_outline(ui, &look)?;
            View::Dialogs.open(ui)?;
            check_dialog(
                ui,
                &look,
                "button-delete-all",
                FocusStop::control("dialog-cancel"),
                "esc",
            )?;
            check_dialog(
                ui,
                &look,
                "button-export",
                FocusStop::control("export-name"),
                "ret",
            )?;
            check_progress_of_word_count(ui, &look)?;
            check_progress_cursor_above_other_view(ui, &look)?;
            undo_deletion_from_notification(ui)?;
            check_no_error_line(ui)
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
