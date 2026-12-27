use std::time::Duration;

use muffin_settings::Corner;
use muffin_theme::{Base, Length, Role};
use test_look::{ANTIALIASED_TOLERANCE, Look, Screen};
use test_support::probe_line::WidgetLine;
use test_support::screen::Rect;
use test_support::ui::{DEFAULT_SCREEN, UiSession};
use test_support::vnc::Image;

pub const NOTES_FOCUSED: &str = "notify-notes: focus=true";
pub const NOTES_UNFOCUSED: &str = "notify-notes: focus=false";

// The compositor prints these two lines for the list and for each notification.
pub const LAYER_SHOWN: &str = "compositor: layer notification shown";
pub const LAYER_HIDDEN: &str = "compositor: layer notification hidden";

pub const UNCOVERED_POINT_IN_WINDOW: (i32, i32) = (700, 500);

/// No program prints a line when it correctly does nothing. A test gives a program this time to
/// print the line of a wrong action.
pub const REACTION_TIME: Duration = Duration::from_millis(500);

pub const CALL_NEWEST: [&str; 2] = ["meta_l", "n"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Critical,
    Success,
    Message,
    Info,
    /// The program sends it some time after the key, so a test can open the list before.
    DelayedInfo,
    SuccessWithEndedConnection,
    CriticalMessage,
}

impl Kind {
    // `do_action` of `sender.rs` must send the same kind for the key.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Critical => "1",
            Self::Success => "2",
            Self::Message => "3",
            Self::Info => "4",
            Self::DelayedInfo => "5",
            Self::SuccessWithEndedConnection => "6",
            Self::CriticalMessage => "7",
        }
    }

    fn icon_role(self) -> Role {
        match self {
            Self::Critical => Role::DangerText,
            Self::Success | Self::SuccessWithEndedConnection => Role::SuccessText,
            Self::Message | Self::CriticalMessage => Role::Text,
            Self::Info | Self::DelayedInfo => Role::InfoText,
        }
    }

    fn is_critical(self) -> bool {
        match self {
            Self::Critical | Self::CriticalMessage => true,
            Self::Success
            | Self::Message
            | Self::Info
            | Self::DelayedInfo
            | Self::SuccessWithEndedConnection => false,
        }
    }

    fn outline_width(self) -> Length {
        if self.is_critical() {
            Length::LineWindow
        } else {
            Length::LineWidth
        }
    }

    fn outline_role(self) -> Role {
        if self.is_critical() {
            Role::DangerBorder
        } else {
            Role::BorderStrong
        }
    }

    pub fn check_outline(self, screen: &Screen, card: Rect) -> Result<(), String> {
        let width = screen.look.length(self.outline_width());
        screen.check_border(card, width, self.outline_role())
    }

    #[must_use]
    pub fn area_inside_outline(self, look: &Look, card: Rect) -> Rect {
        card.shrink(look.length(self.outline_width()))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ShownNotification {
    /// The client counts the notifications from 1, also those that it only puts into the list.
    pub id: u64,
    pub kind: Kind,
    pub index_from_corner: u32,
}

pub const FIRST_NOTIFICATIONS: [ShownNotification; 3] = [
    ShownNotification {
        id: 1,
        kind: Kind::Message,
        index_from_corner: 0,
    },
    ShownNotification {
        id: 2,
        kind: Kind::Success,
        index_from_corner: 1,
    },
    ShownNotification {
        id: 3,
        kind: Kind::Critical,
        index_from_corner: 2,
    },
];

#[derive(Debug, Clone)]
pub struct NotificationLook {
    pub look: Look,
    pub corner: Corner,
}

impl NotificationLook {
    #[must_use]
    pub fn built_in(base: Base) -> Self {
        Self {
            look: Look::built_in(base),
            corner: Corner::default(),
        }
    }

    #[must_use]
    pub fn light() -> Self {
        Self::built_in(Base::Light)
    }

    fn place(&self, index_from_corner: u32) -> Rect {
        // `notify-bar` does not follow the scale of the settings.
        let work_area = Look::built_in(Base::Light).work_area_below_bar(DEFAULT_SCREEN);
        self.look
            .notification_place(work_area, self.corner, index_from_corner)
    }
}

#[must_use]
pub fn toast_widget(part: &str, id: u64) -> String {
    format!("{part}-{id}")
}

#[must_use]
pub fn row_widget(part: &str, id: u64) -> String {
    format!("row-{part}-{id}")
}

#[must_use]
pub fn widget_marker(name: &str, place: Rect) -> String {
    let line = WidgetLine {
        program: "notifications",
        name,
        place,
    };
    line.to_string()
}

/// The bar prints nothing when two changes in one frame give the number that it had before. Thus a
/// test waits for the number after each change.
#[must_use]
pub fn count_marker(count: u32) -> String {
    format!("notify-bar: count={:?}", Some(count.to_string()))
}

#[must_use]
pub fn notes_action_marker(id: u64) -> String {
    format!("notify-notes: action {id}")
}

impl ShownNotification {
    #[must_use]
    pub const fn at_corner(id: u64, kind: Kind) -> Self {
        Self {
            id,
            kind,
            index_from_corner: 0,
        }
    }

    #[must_use]
    pub fn place(self, look: &NotificationLook) -> Rect {
        look.place(self.index_from_corner)
    }

    #[must_use]
    pub fn place_marker(self, look: &NotificationLook) -> String {
        widget_marker(&toast_widget("notification", self.id), self.place(look))
    }

    /// Returns the index of the first line after the key.
    pub fn send(self, ui: &mut UiSession, look: &NotificationLook) -> Result<usize, String> {
        let markers = [
            self.place_marker(look),
            LAYER_SHOWN.to_owned(),
            // The client prints this line after the places of all parts.
            "notifications: ready".to_owned(),
        ];
        ui.act_and_wait(|ui| ui.key(self.kind.key()), &markers)
    }

    fn check(self, ui: &mut UiSession, screen: &Screen) -> Result<(), String> {
        self.check_card(ui, screen)
            .and_then(|()| self.check_icon(ui, screen))
            .map_err(|e| format!("notification {}: {e}", self.id))
    }

    fn check_card(self, ui: &mut UiSession, screen: &Screen) -> Result<(), String> {
        let card = ui.widget(&toast_widget("notification", self.id))?;
        self.kind.check_outline(screen, card)?;
        let inside = self.kind.area_inside_outline(screen.look, card);
        let strip_above_the_title = inside.rows(0..screen.look.length(Length::Space4));
        screen.check_fill(strip_above_the_title, Role::SurfaceRaised)?;
        let left_column = inside.columns(0..1);
        screen.check_fill(left_column, Role::SurfaceRaised)?;

        for (part, role) in [
            ("title", Role::Text),
            ("text", Role::Text),
            ("source", Role::TextMuted),
        ] {
            let text = ui.widget(&toast_widget(part, self.id))?;
            screen.find_ink(text, role, ANTIALIASED_TOLERANCE)?;
        }
        Ok(())
    }

    fn check_icon(self, ui: &mut UiSession, screen: &Screen) -> Result<(), String> {
        let icon = ui.widget(&toast_widget("icon", self.id))?;
        screen.look.check_icon_size(icon)?;
        let role = self.kind.icon_role();
        let pixel_count = screen
            .probe
            .tolerance(ANTIALIASED_TOLERANCE)
            .count(icon, screen.look.color(role));
        if pixel_count < icon.width as usize {
            return Err(format!(
                "the icon has only {pixel_count} pixels of {role:?}"
            ));
        }
        Ok(())
    }
}

pub fn wait_for_clients(ui: &mut UiSession) -> Result<(), String> {
    ui.wait_for_lines(
        0,
        &[
            "notifications: listening",
            "notify-bar: ready",
            NOTES_FOCUSED,
        ],
    )
}

pub fn send_first_notifications(ui: &mut UiSession, look: &NotificationLook) -> Result<(), String> {
    for first in FIRST_NOTIFICATIONS {
        first.send(ui, look)?;
    }
    Ok(())
}

pub fn check_first_notifications(
    ui: &mut UiSession,
    look: &NotificationLook,
    shot: &str,
) -> Result<Image, String> {
    let image = ui.shot(shot)?;
    let screen = Screen::new(&image, &look.look);
    for first in FIRST_NOTIFICATIONS {
        first
            .check(ui, &screen)
            .map_err(|e| format!("{shot}: {e}"))?;
    }
    Ok(image)
}

#[must_use]
pub fn focus_marker(id: u64) -> String {
    format!("notifications: widget {} ", toast_widget("focus", id))
}

/// Waits until the notification `newest_id` has the keyboard. Returns the index of the first line
/// after the keys.
pub fn call_newest(ui: &mut UiSession, newest_id: u64) -> Result<usize, String> {
    let markers = [NOTES_UNFOCUSED, &focus_marker(newest_id)];
    ui.act_and_wait(|ui| ui.chord(&CALL_NEWEST), &markers)
}

pub fn close_with_esc(ui: &mut UiSession) -> Result<usize, String> {
    ui.act_and_wait(|ui| ui.key("esc"), &[LAYER_HIDDEN, NOTES_FOCUSED])
}

pub fn check_no_line_during(
    ui: &mut UiSession,
    duration: Duration,
    first_line_index: usize,
    marker: &str,
) -> Result<(), String> {
    ui.sleep(duration)?;
    ui.check_no_line(first_line_index, marker)
}
