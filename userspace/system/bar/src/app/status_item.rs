use std::time::{Duration, SystemTime, UNIX_EPOCH};

use egui::{Context, Painter, Rect, Response, Ui, UiBuilder, vec2};
use egui_muffin::{NOTIFICATION_COUNT_KEY, ShellState};
use muffin_settings::{Action, Choice, KeyboardLayout, MenuBarItem};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::audit::{self, Availability, ControlName, ControlRecord, Record};
use muffin_ui::controls::menu::{Command, Entry, list, menu_below};
use muffin_ui::controls::slider::Slider;
use muffin_ui::icons::Icon;
use muffin_ui::overlay::{Overlay, OverlayHost, OverlayKind, OverlayPlace};
use muffin_ui::states::{Element, Interaction, State};
use muffin_ui::writing::TextKind;
use muffin_ui::{dashed, format, probe, style, text, tooltip};

use crate::paint::{self, CellLayout, PlacedIcon, PlacedText};
use crate::shortcut_text;

const VOLUME: &str = "Volume";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsupportedDevice {
    Network,
    Sound,
    Battery,
}

impl UnsupportedDevice {
    const fn menu_bar_item(self) -> MenuBarItem {
        match self {
            Self::Network => MenuBarItem::Network,
            Self::Sound => MenuBarItem::Sound,
            Self::Battery => MenuBarItem::Battery,
        }
    }

    const fn icon(self) -> Icon {
        match self {
            Self::Network => Icon::Network,
            Self::Sound => Icon::Volume,
            Self::Battery => Icon::Battery,
        }
    }

    const fn disabled_reason(self) -> &'static str {
        match self {
            Self::Network => "This version of muffin cannot use a network.",
            Self::Sound => "This version of muffin cannot play sound.",
            Self::Battery => "This version of muffin cannot read the battery level.",
        }
    }
}

pub enum StatusKind {
    KeyboardLayout {
        name: PlacedText,
    },
    UnsupportedDevice {
        device: UnsupportedDevice,
        icon: PlacedIcon,
    },
    Notifications {
        bell: PlacedIcon,
        count: Option<PlacedText>,
    },
}

pub struct StatusItem {
    pub kind: StatusKind,
    width: f32,
}

impl StatusItem {
    pub fn keyboard_layout(ctx: &Context) -> Self {
        let appearance = style::appearance(ctx);
        let mut layout = CellLayout::new(&appearance);
        let name = appearance.settings.keyboard_layout.label();
        let name = layout.text(paint::single_line(ctx, name, TextStyle::Body));
        Self {
            kind: StatusKind::KeyboardLayout { name },
            width: layout.width(),
        }
    }

    pub fn unsupported_device(ctx: &Context, device: UnsupportedDevice) -> Self {
        let appearance = style::appearance(ctx);
        let mut layout = CellLayout::new(&appearance);
        let icon = layout.icon(device.icon());
        Self {
            kind: StatusKind::UnsupportedDevice { device, icon },
            width: layout.width(),
        }
    }

    pub fn notifications(ctx: &Context, state: &ShellState) -> Self {
        let appearance = style::appearance(ctx);
        let mut layout = CellLayout::new(&appearance);
        let bell = layout.icon(Icon::Bell);
        let count = state.statuses.get(NOTIFICATION_COUNT_KEY).map(|count| {
            layout.gap(Length::Space4);
            layout.text(paint::single_line(ctx, count, TextStyle::Body))
        });
        Self {
            kind: StatusKind::Notifications { bell, count },
            width: layout.width(),
        }
    }

    pub const fn width(&self) -> f32 {
        self.width
    }

    pub const fn menu_bar_item(&self) -> MenuBarItem {
        match &self.kind {
            StatusKind::KeyboardLayout { .. } => MenuBarItem::KeyboardLayout,
            StatusKind::UnsupportedDevice { device, .. } => device.menu_bar_item(),
            StatusKind::Notifications { .. } => MenuBarItem::Notifications,
        }
    }

    const fn disabled_reason(&self) -> Option<&'static str> {
        match &self.kind {
            StatusKind::UnsupportedDevice { device, .. } => Some(device.disabled_reason()),
            StatusKind::KeyboardLayout { .. } | StatusKind::Notifications { .. } => None,
        }
    }

    pub fn paint(&self, painter: &Painter, rect: Rect, control_state: State, is_menu_open: bool) {
        let ctx = painter.ctx();
        let state = if self.disabled_reason().is_some() {
            State::Disabled
        } else if is_menu_open {
            State::Pressed
        } else {
            control_state
        };
        let color = paint::color(ctx, Element::NoFill.text_role(state));
        paint::fill(painter, rect, Element::NoFill, state);

        let probe_name = self.menu_bar_item().id();
        let paint_text = |text: &PlacedText| {
            let place = text.paint(painter, rect, color);
            probe::widget(ctx, &format!("{probe_name}-text"), place);
        };
        match &self.kind {
            StatusKind::KeyboardLayout { name } => paint_text(name),
            StatusKind::UnsupportedDevice { icon, .. } => {
                dashed::below_icon(painter, icon.paint(painter, rect, color));
            }
            StatusKind::Notifications { bell, count } => {
                bell.paint(painter, rect, color);
                if let Some(count) = count {
                    paint_text(count);
                }
            }
        }
        probe::widget(ctx, probe_name, rect);
    }

    pub fn tooltip(&self, ctx: &Context) -> Option<String> {
        let label = self.menu_bar_item().label();
        let shortcut = self.shortcut(ctx);
        match &self.kind {
            // The name of the layout is a visible label, and the item has no shortcut. Thus a
            // tooltip has nothing to add.
            StatusKind::KeyboardLayout { .. } => None,
            StatusKind::UnsupportedDevice { device, .. } => {
                Some(tooltip::join_parts(&[label, device.disabled_reason()]))
            }
            StatusKind::Notifications { .. } => {
                shortcut.map(|shortcut| tooltip::join_parts(&[label, &shortcut]))
            }
        }
    }

    fn shortcut(&self, ctx: &Context) -> Option<String> {
        let is_notifications = matches!(self.kind, StatusKind::Notifications { .. });
        is_notifications.then(|| shortcut_text(ctx, Action::FocusNewestNotification))
    }

    pub fn record_for_audit(&self, ctx: &Context) {
        let tooltip = self.tooltip(ctx);
        let label = self.menu_bar_item().label().to_owned();
        match &self.kind {
            StatusKind::KeyboardLayout { name } => {
                audit::add_name(ctx, name.text());
                audit::record(ctx, || Record::Label {
                    kind: TextKind::MenuTitle,
                    text: name.text().to_owned(),
                });
            }
            StatusKind::UnsupportedDevice { icon, .. }
            | StatusKind::Notifications { bell: icon, .. } => {
                audit::record(ctx, || Record::IconWithoutLabel {
                    icon: icon.icon,
                    tooltip: tooltip.clone(),
                });
            }
        }
        audit::record(ctx, || {
            Record::Control(ControlRecord {
                name: match &self.kind {
                    StatusKind::KeyboardLayout { .. } => ControlName::VisibleLabel(label),
                    StatusKind::UnsupportedDevice { .. } | StatusKind::Notifications { .. } => {
                        ControlName::HiddenLabel(label)
                    }
                },
                availability: match self.disabled_reason() {
                    Some(reason) => Availability::Disabled {
                        reason: Some(reason.to_owned()),
                    },
                    None => Availability::Enabled,
                },
                shortcut: self.shortcut(ctx),
                tooltip,
            })
        });
    }
}

pub enum KeyboardLayoutMenu {
    Closed,
    Open,
    Selected(KeyboardLayout),
}

impl KeyboardLayoutMenu {
    pub fn show(ui: &Ui, item: &Interaction) -> Self {
        let ctx = ui.ctx();
        let entries = || {
            let current = style::appearance(ctx).settings.keyboard_layout;
            let layouts = KeyboardLayout::ALL.iter().map(|&layout| {
                audit::add_name(ctx, layout.label());
                Entry::from(Command::new(layout.id(), layout.label()).switch(layout == current))
            });
            layouts.collect::<Vec<_>>()
        };
        let menu = menu_below(ui, item, "keyboard-layout-menu", entries);
        let selected = menu
            .selected_command()
            .and_then(|command| KeyboardLayout::from_id(command.as_str()));
        match selected {
            Some(layout) => Self::Selected(layout),
            None if menu.is_open() => Self::Open,
            None => Self::Closed,
        }
    }
}

pub struct SoundMenu {
    pub is_open: bool,
}

impl SoundMenu {
    pub fn show(ui: &Ui, item: &Response) -> Self {
        let appearance = style::appearance(ui.ctx());
        let row_height = appearance.length(Length::SizeRow);
        let padding = vec2(
            appearance.length(Length::Space12),
            appearance.length(Length::Space4),
        );
        let width = appearance.scale().round(list::MIN_MENU_WIDTH);
        let overlay = Overlay {
            id: item.id.with("menu"),
            name: "sound-menu",
            kind: OverlayKind::Menu,
            place: OverlayPlace::Below {
                control: item.rect,
                gap: 0.0,
            },
            size: vec2(width, 2.0 * (row_height + padding.y)),
        };
        let shown_contents = OverlayHost::show(ui, overlay, |ui| {
            let ctx = ui.ctx().clone();
            list::paint_surface(ui.painter(), ui.max_rect());
            let area = ui.max_rect().shrink2(padding);
            let label_row = area.with_max_y(area.top() + row_height);
            let label = text::job(&ctx, VOLUME, TextStyle::Body, Role::TextDisabled);
            let label = ctx.fonts_mut(|fonts| fonts.layout_job(label));
            let label_place =
                paint::vertically_centered(&appearance, label_row, label_row.left(), label.size());
            text::paint(ui.painter(), label_place.min, label);
            probe::widget(&ctx, "volume-label", label_place);

            let slider_row = area.with_min_y(label_row.bottom());
            let mut ui = ui.new_child(UiBuilder::new().max_rect(slider_row));
            let mut volume = 0_u8;
            let slider = Slider::new(VOLUME, &mut volume, 0..=100, 1)
                .value_text(&|percent| format::number_with_unit(percent, "%"))
                .disabled_reason(Some(UnsupportedDevice::Sound.disabled_reason()))
                .show(&mut ui);
            probe::widget(&ctx, "volume", slider.response.rect);
        });
        Self {
            is_open: shown_contents.is_some(),
        }
    }
}

pub struct Clock {
    date: PlacedText,
    time: PlacedText,
    width: f32,
}

impl Clock {
    pub fn new(ctx: &Context, now: SystemTime) -> Self {
        let appearance = style::appearance(ctx);
        let date = format::short_date(now, appearance.settings.date_format);
        let time = format::time(now, appearance.settings.time_format);
        let mut layout = CellLayout::new(&appearance);
        let date = layout.text(paint::single_line(ctx, &date, TextStyle::Body));
        layout.gap(Length::Space12);
        let time = layout.text(paint::single_line(ctx, &time, TextStyle::Body));
        Self {
            date,
            time,
            width: layout.width(),
        }
    }

    pub const fn width(&self) -> f32 {
        self.width
    }

    pub fn paint(&self, painter: &Painter, rect: Rect) {
        let ctx = painter.ctx();
        let color = paint::color(ctx, Role::Text);
        probe::widget(ctx, "clock-date", self.date.paint(painter, rect, color));
        probe::widget(ctx, "clock-time", self.time.paint(painter, rect, color));
        probe::widget(ctx, "clock", rect);
    }
}

pub fn time_to_next_minute(now: SystemTime) -> Duration {
    const SECONDS_PER_MINUTE: u64 = 60;
    let since_epoch = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    let since_last_minute = Duration::new(
        since_epoch.as_secs() % SECONDS_PER_MINUTE,
        since_epoch.subsec_nanos(),
    );
    Duration::from_secs(SECONDS_PER_MINUTE) - since_last_minute
}
