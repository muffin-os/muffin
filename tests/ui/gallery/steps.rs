//! The steps that the tests of the gallery have in common.

use std::fmt;
use std::num::NonZeroU32;

use muffin_theme::{Length, Role};
use test_look::{Look, Screen, check_shot};
use test_support::screen::Rect;
use test_support::ui::{POPUP_CLOSED, UiSession};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Buttons,
    TextInputs,
    Checkboxes,
    RadioButtons,
    Toggles,
    Sliders,
    Selects,
    Scrollbars,
    ProgressBars,
    Menus,
    Dialogs,
    Tabs,
    Lists,
    Bin,
    Notifications,
    Cursor,
    TextStyles,
    Colors,
    Icons,
}

impl View {
    pub const ALL_IN_SIDEBAR_ORDER: [Self; 19] = [
        Self::Buttons,
        Self::TextInputs,
        Self::Checkboxes,
        Self::RadioButtons,
        Self::Toggles,
        Self::Sliders,
        Self::Selects,
        Self::Scrollbars,
        Self::ProgressBars,
        Self::Menus,
        Self::Dialogs,
        Self::Tabs,
        Self::Lists,
        Self::Bin,
        Self::Notifications,
        Self::Cursor,
        Self::TextStyles,
        Self::Colors,
        Self::Icons,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Buttons => "buttons",
            Self::TextInputs => "text-inputs",
            Self::Checkboxes => "checkboxes",
            Self::RadioButtons => "radio-buttons",
            Self::Toggles => "toggles",
            Self::Sliders => "sliders",
            Self::Selects => "selects",
            Self::Scrollbars => "scrollbars",
            Self::ProgressBars => "progress-bars",
            Self::Menus => "menus",
            Self::Dialogs => "dialogs",
            Self::Tabs => "tabs",
            Self::Lists => "lists",
            Self::Bin => "bin",
            Self::Notifications => "notifications",
            Self::Cursor => "cursor",
            Self::TextStyles => "text-styles",
            Self::Colors => "colors",
            Self::Icons => "icons",
        }
    }

    pub fn sidebar_row(self) -> String {
        format!("view-{self}")
    }

    pub fn samples_page_marker(self) -> String {
        format!("gallery: widget page-{self}-Samples ")
    }

    /// The view must not be open, because the gallery prints no new line for an open view.
    pub fn open(self, ui: &mut UiSession) -> Result<(), String> {
        ui.act_and_wait(
            |ui| ui.click_widget(&self.sidebar_row()),
            &[self.samples_page_marker()],
        )?;
        Ok(())
    }

    /// The gallery must have the focus, and the view must not be open.
    pub fn open_with_command_search(self, ui: &mut UiSession) -> Result<(), String> {
        ui.act_and_wait(
            |ui| ui.chord(&["ctrl", "slash"]),
            &["gallery: widget command-search-input "],
        )?;
        ui.type_text(self.id())?;
        ui.act_and_wait(
            |ui| ui.key("ret"),
            &[POPUP_CLOSED, &self.samples_page_marker()],
        )?;
        Ok(())
    }
}

impl fmt::Display for View {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

const TOGGLE_TRACK_DESIGN_WIDTH: u16 = 32;

// The gallery can draw the ring some frames after the key.
const MAX_RING_ATTEMPTS: NonZeroU32 = NonZeroU32::new(10).unwrap();

#[derive(Debug, Clone, Copy)]
enum RingPlace {
    AroundWidget,
    AroundCheckBox,
    AroundToggleTrack,
    AroundRadioCircle { option_index: u32 },
    InsideEdge,
    InsideTitleAboveFirstRow,
    InsideSelectedRow,
}

impl RingPlace {
    fn check(self, screen: &Screen, widget: Rect) -> Result<(), String> {
        let look = screen.look;
        let line_width = look.length(Length::LineFocus);
        let check_ring_around = |control: Rect| {
            let ring = look.focus_ring_around(control);
            screen.check_border(ring, line_width, Role::AccentBorder)
        };
        match self {
            Self::AroundWidget => check_ring_around(widget),
            Self::AroundCheckBox => check_ring_around(left_indicator_of(widget, look)),
            Self::AroundToggleTrack => {
                let track_width = look.pixels(TOGGLE_TRACK_DESIGN_WIDTH);
                check_ring_around(indicator_rows_of(widget, look).last_columns(track_width))
            }
            Self::AroundRadioCircle { option_index } => {
                let row_height = look.length(Length::SizeRow);
                let option_top = option_index * row_height;
                let option = widget.rows(option_top..option_top + row_height);
                let ring = look.focus_ring_around(left_indicator_of(option, look));
                let color = look.color(Role::AccentBorder);
                // The edge of a circle covers its outermost pixels only in part, so they
                // can have a different color.
                match screen.probe.bounding_box(ring.expand(line_width), color) {
                    Some(found) if found == ring || found.expand(1) == ring => Ok(()),
                    found => Err(format!("the ring is at {found:?} and not at {ring:?}")),
                }
            }
            Self::InsideEdge => screen.check_inner_focus_ring(widget, Role::AccentBorder),
            Self::InsideTitleAboveFirstRow => {
                // The width of the title depends on the table, so we know only the left
                // side of the ring.
                let height = look.length(Length::SizeRow);
                let separator = look.length(Length::LineWidth);
                let left_side = Rect {
                    y: widget.y - (height + separator) as i32,
                    width: line_width,
                    height,
                    ..widget
                };
                screen.check_fill(left_side, Role::AccentBorder)
            }
            Self::InsideSelectedRow => screen.check_inner_focus_ring(widget, Role::OnAccent),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FocusStop<'a> {
    widget: &'a str,
    ring: RingPlace,
}

impl<'a> FocusStop<'a> {
    pub fn control(widget: &'a str) -> Self {
        Self {
            widget,
            ring: RingPlace::AroundWidget,
        }
    }

    pub fn checkbox(widget: &'a str) -> Self {
        Self {
            widget,
            ring: RingPlace::AroundCheckBox,
        }
    }

    pub fn toggle(widget: &'a str) -> Self {
        Self {
            widget,
            ring: RingPlace::AroundToggleTrack,
        }
    }

    pub fn radio_option(group: &'a str, option_index: u32) -> Self {
        Self {
            widget: group,
            ring: RingPlace::AroundRadioCircle { option_index },
        }
    }

    pub fn area(widget: &'a str) -> Self {
        Self {
            widget,
            ring: RingPlace::InsideEdge,
        }
    }

    /// The first column title of a table has no probe line, so the caller names the
    /// first row, which is below it.
    pub fn table_title_above(first_row: &'a str) -> Self {
        Self {
            widget: first_row,
            ring: RingPlace::InsideTitleAboveFirstRow,
        }
    }

    pub fn selected_row(widget: &'a str) -> Self {
        Self {
            widget,
            ring: RingPlace::InsideSelectedRow,
        }
    }

    fn check_ring(self, ui: &mut UiSession, look: &Look) -> Result<(), String> {
        check_shot(ui, "focus", look, [self.widget], |screen, [widget]| {
            self.ring.check(screen, widget)
        })
        .map_err(|error| format!("{self:?}: {error}"))
    }

    pub fn wait_for_ring(self, ui: &mut UiSession, look: &Look) -> Result<(), String> {
        ui.retry(MAX_RING_ATTEMPTS, |ui| self.check_ring(ui, look))
    }
}

fn left_indicator_of(control: Rect, look: &Look) -> Rect {
    indicator_rows_of(control, look).columns(0..look.length(Length::SizeCheck))
}

fn indicator_rows_of(control: Rect, look: &Look) -> Rect {
    let height = look.length(Length::SizeCheck);
    let above = control.height.saturating_sub(height) / 2;
    control.rows(above..above + height)
}

pub fn point_right_of_row_text(row: Rect) -> (i32, i32) {
    (row.x_end() - 4, row.center().1)
}

/// Opens each view in the order of the sidebar and calls `check` with it. The gallery must show
/// its first view.
pub fn check_each_view(
    ui: &mut UiSession,
    mut check: impl FnMut(&mut UiSession, View) -> Result<(), String>,
) -> Result<(), String> {
    let [first, others @ ..] = View::ALL_IN_SIDEBAR_ORDER;
    ui.click_widget(&first.sidebar_row())?;
    check(ui, first).map_err(|error| format!("{first}: {error}"))?;
    for view in others {
        view.open(ui)?;
        check(ui, view).map_err(|error| format!("{view}: {error}"))?;
    }
    Ok(())
}

pub fn check_no_error_line(ui: &mut UiSession) -> Result<(), String> {
    ui.check_no_failure()?;
    ui.check_no_line(0, "menu error")
}
