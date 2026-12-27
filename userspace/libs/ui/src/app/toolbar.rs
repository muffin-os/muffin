use egui::Ui;
use muffin_settings::Shortcut;
use muffin_theme::Length;

use super::areas::WidthClass;
use crate::audit::{self, Record};
use crate::controls::button::{Button, DisabledReason};
use crate::controls::text_input::{LabelPlace, TextInput, TextInputOutput};
use crate::icons::Icon;
use crate::states::Interaction;
use crate::{format, style};

// `docs/design/mocks/app-layout.svg` gives this width.
const MAX_SEARCH_WIDTH_POINTS: f32 = 200.0;

/// Adds controls to the toolbar from the left to the right.
///
/// The design permits a maximum of 7 controls. In a narrow window, the frame adds a button
/// for the sidebar, so an application with a sidebar adds a maximum of 6.
pub struct Toolbar<'a> {
    ui: &'a mut Ui,
}

/// In a narrow window, the button shows only its icon.
#[derive(Debug, Clone, Copy)]
#[must_use = "`Toolbar::button` adds the button to the toolbar"]
pub struct ToolbarButton<'a> {
    icon: Icon,
    label: &'a str,
    is_icon_only: bool,
    shortcut: Option<Shortcut>,
    disabled_reason: Option<&'a str>,
}

impl<'a> ToolbarButton<'a> {
    pub const fn new(icon: Icon, label: &'a str) -> Self {
        Self {
            icon,
            label,
            is_icon_only: false,
            shortcut: None,
            disabled_reason: None,
        }
    }

    /// Makes a button that shows only its icon in each window, and `name` in its tooltip.
    /// This is for an action that all users know, for example search.
    pub const fn icon_only(icon: Icon, name: &'a str) -> Self {
        Self {
            is_icon_only: true,
            ..Self::new(icon, name)
        }
    }

    /// Shows the shortcut of the command in the tooltip. The button does not read its keys.
    pub const fn shortcut(mut self, shortcut: Shortcut) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    /// Disables the button if there is a reason, which the tooltip shows.
    pub const fn disabled_reason(mut self, reason: Option<&'a str>) -> Self {
        self.disabled_reason = reason;
        self
    }

    fn show(self, ui: &mut Ui) -> Interaction {
        let is_window_narrow = WidthClass::of(ui.ctx()) == WidthClass::Narrow;
        let shortcut = self.shortcut.map(format::shortcut);
        let mut button = if self.is_icon_only || is_window_narrow {
            Button::icon_only(self.icon, self.label)
        } else {
            Button::standard_with_icon(self.icon, self.label)
        }
        .id_salt(self.label)
        .disabled_reason(self.disabled_reason.map(DisabledReason::InTooltip));
        if let Some(shortcut) = &shortcut {
            button = button.shortcut(shortcut);
        }
        button.show(ui)
    }
}

impl<'a> Toolbar<'a> {
    pub(super) const fn new(ui: &'a mut Ui) -> Self {
        Self { ui }
    }

    /// Adds a button. The label is the id of the button, so two buttons of a toolbar must have
    /// different labels.
    pub fn button(&mut self, button: ToolbarButton) -> Interaction {
        self.control(button.label, |ui| button.show(ui))
    }

    /// Adds a different control, for example a select. The lines of the audit have `name`.
    pub fn control<R>(&mut self, name: &str, add_control: impl FnOnce(&mut Ui) -> R) -> R {
        audit::record(self.ui.ctx(), || Record::ToolbarControl {
            name: name.to_owned(),
        });
        add_control(self.ui)
    }

    /// Adds a search input at the right end of the toolbar, so no control can come after it.
    pub fn search(mut self, label: &str, text: &mut String) -> TextInputOutput {
        let appearance = style::appearance(self.ui.ctx());
        let min_width_with_icon =
            appearance.length(Length::SizeIcon) + 3.0 * appearance.length(Length::Space8);
        let id = self.ui.make_persistent_id(label);
        self.control(label, |ui| {
            let available = ui.available_width();
            let width = available
                .min(MAX_SEARCH_WIDTH_POINTS)
                .max(min_width_with_icon);
            ui.add_space((available - width).max(0.0));
            TextInput::new(label, text)
                .id(id)
                .label_place(LabelPlace::Hidden)
                .placeholder(label)
                .search()
                .width(width)
                .show(ui)
        })
    }
}
