//! The records that the audit of the design guidelines examines. Each control
//! gives its records in each frame.
//!
//! The collector takes records only on a test disk. On all other disks,
//! [`record`] does not call its closure.

use std::fmt::{self, Display, Formatter};
use std::mem;

use egui::{Context, LayerId, Ui};

use crate::app::WidthClass;
use crate::icons::Icon;
use crate::writing::TextKind;

/// This is the file that also enables the lines of [`crate::probe`].
const ENABLE_FILE: &str = "/etc/muffin/ui-probe";

/// The largest number of controls in the toolbar of a window.
const MAX_TOOLBAR_CONTROLS: usize = 7;

/// In a window that is narrower than this, the buttons of the toolbar show only
/// their icons.
const MIN_WIDE_WINDOW_WIDTH: f32 = 480.0;

/// All users know the action of these icons: close, search, add, more, and show
/// the password. A button with a different icon needs a label.
const ICONS_OF_KNOWN_ACTIONS: [Icon; 5] =
    [Icon::Close, Icon::Search, Icon::Plus, Icon::More, Icon::Eye];

#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    Label {
        kind: TextKind,
        text: String,
    },
    Control(ControlRecord),
    PrimaryButton {
        label: String,
        view: LayerId,
    },
    ToolbarControl {
        name: String,
    },
    Menus(Vec<MenuOutline>),
    /// An icon that has no text next to it.
    IconWithoutLabel {
        icon: Icon,
        tooltip: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ControlRecord {
    /// The label, or the name of the icon.
    pub name: String,
    pub has_visible_label: bool,
    pub availability: Availability,
    pub shortcut: Option<String>,
    pub tooltip: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlName {
    VisibleLabel(String),
    /// The control shows only this icon, and a click on it starts an action.
    ActionIcon(Icon),
    /// For example the name of a status item, which shows a state with its icon.
    HiddenLabel(String),
}

impl Display for ControlName {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::VisibleLabel(label) | Self::HiddenLabel(label) => label,
            Self::ActionIcon(icon) => icon.name(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Availability {
    Enabled,
    /// The reason is `None` when the program gives no reason, which breaks a
    /// rule.
    Disabled {
        reason: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuOutline {
    pub title: String,
    pub entries: Vec<MenuEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuEntry {
    Item {
        command_id: String,
        kind: TextKind,
        label: String,
    },
    Submenu(MenuOutline),
}

/// Starts the audit if the disk is a test disk.
pub fn install(ctx: &Context) {
    if probe::is_test_disk() {
        ctx.add_plugin(Audit::default());
    }
}

/// Does not call `record` if the audit does not run.
pub fn record(ctx: &Context, record: impl FnOnce() -> Record) {
    ctx.with_plugin(|audit: &mut Audit| audit.records.push(record()));
}

/// Takes the records of the last frame.
#[must_use]
pub fn take_records(ctx: &Context) -> Vec<Record> {
    ctx.with_plugin(|audit: &mut Audit| mem::take(&mut audit.records))
        .unwrap_or_default()
}

struct Audit {
    /// The records of the current frame. This is `None` when the collector
    /// takes no records.
    records: Option<Vec<Record>>,
}

impl Audit {
    fn new(is_enabled: bool) -> Self {
        Self {
            records: is_enabled.then(Vec::new),
        }
    }
}

impl egui::Plugin for Audit {
    fn debug_name(&self) -> &'static str {
        "muffin_ui audit"
    }

    fn on_begin_pass(&mut self, _ui: &mut Ui) {
        // egui can run more than one pass for a frame. The user sees only the
        // last pass.
        if let Some(records) = &mut self.records {
            records.clear();
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use egui::RawInput;

    use super::*;

    pub(crate) fn install_on_test_disk(ctx: &Context) {
        ctx.add_plugin(Audit::default());
    }

    fn label(text: &str) -> Record {
        Record::Label {
            kind: TextKind::Button,
            text: text.to_owned(),
        }
    }

    fn frame(ctx: &Context, texts: &[&str]) {
        ctx.run_ui(RawInput::default(), |ui| {
            for text in texts {
                record(ui.ctx(), || label(text));
            }
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn given_two_frames_when_records_taken_then_only_the_last_frame() {
        let ctx = Context::default();
        install_on_test_disk(&ctx);

        frame(&ctx, &["Export"]);
        frame(&ctx, &["Rename", "Delete"]);

        assert_eq!(take_records(&ctx), [label("Rename"), label("Delete")]);
        assert_eq!(take_records(&ctx), []);
    }

    #[test]
    fn given_normal_disk_when_control_reports_then_no_record_made() {
        let ctx = Context::default();
        install(&ctx);

        ctx.run_ui(RawInput::default(), |ui| {
            record(ui.ctx(), || panic!("the audit does not run on this disk"));
        })
        .drop_without_applying_deltas();

        assert_eq!(take_records(&ctx), []);
    }
}
