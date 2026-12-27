use egui::{Context, Painter, Rect, Response, StrokeKind, Ui, Vec2, WidgetInfo, vec2};
use muffin_theme::{Length, Role};

use super::label::Label;
use super::placement::left_center_rect;
use super::{Look, availability};
use crate::audit::{self, ControlName, ControlRecord, Record};
use crate::states::{Element, State};
use crate::style::{self, Appearance};
use crate::tooltip::Tooltip;
use crate::writing::TextKind;
use crate::{dashed, focus_ring};

#[derive(Debug, Clone, Copy)]
pub(super) struct ControlText<'a> {
    pub label: &'a str,
    disabled_reason: Option<&'a str>,
}

impl<'a> ControlText<'a> {
    pub const fn new(label: &'a str) -> Self {
        Self {
            label,
            disabled_reason: None,
        }
    }

    pub const fn disabled(mut self, reason: &'a str) -> Self {
        self.disabled_reason = Some(reason);
        self
    }

    pub const fn with_fallback_reason(mut self, reason: Option<&'a str>) -> Self {
        if self.disabled_reason.is_none() {
            self.disabled_reason = reason;
        }
        self
    }

    pub const fn is_enabled(self) -> bool {
        self.disabled_reason.is_none()
    }

    pub fn show_reason_tooltip(self, ui: &Ui, control: &Response) {
        if let Some(reason) = self.disabled_reason {
            Tooltip::new(reason).show(ui, control);
        }
    }

    pub fn widget_info(self, role: egui::Role, state: State) -> WidgetInfo {
        WidgetInfo::labeled(role, state != State::Disabled, self.label)
    }

    pub fn record(self, ctx: &Context, kind: TextKind, state: State) {
        audit::record(ctx, || Record::Label {
            kind,
            text: self.label.to_owned(),
        });
        audit::record(ctx, || {
            Record::Control(ControlRecord {
                name: ControlName::VisibleLabel(self.label.to_owned()),
                availability: availability(state, self.disabled_reason),
                shortcut: None,
                tooltip: self.disabled_reason.map(str::to_owned),
            })
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct FrameRoles {
    fill: Role,
    outline: Role,
}

impl FrameRoles {
    pub fn of_enabled(has_accent: bool, state: State) -> Option<Self> {
        if state == State::Disabled {
            return None;
        }
        let (element, outline) = if has_accent {
            (Element::Accent, Role::AccentBorder)
        } else {
            (Element::NoFill, Role::BorderStrong)
        };
        Some(Self {
            fill: element.fill_role(state).unwrap_or(Role::SurfaceSunken),
            outline,
        })
    }

    pub const fn fill(self) -> Role {
        self.fill
    }

    pub const fn outline(self) -> Role {
        self.outline
    }
}

pub(super) fn paint_frame(painter: &Painter, frame: Rect, has_accent: bool, look: Look) {
    let ctx = painter.ctx();
    let appearance = style::appearance(ctx);
    match FrameRoles::of_enabled(has_accent, look.state()) {
        Some(roles) => {
            painter.rect(
                frame,
                appearance.corner_radius(),
                style::color(ctx, roles.fill),
                (
                    appearance.length(Length::LineWidth),
                    style::color(ctx, roles.outline),
                ),
                StrokeKind::Inside,
            );
        }
        None => dashed::outline(painter, frame),
    }
    if look.has_focus() {
        focus_ring::outside(painter, frame);
    }
}

pub(super) fn frame_square(painter: &Painter, target: Rect) -> Rect {
    let side = style::appearance(painter.ctx()).length(Length::SizeCheck);
    left_center_rect(painter, target, Vec2::splat(side))
}

pub(super) struct LabelAfterFrame {
    label: Label,
    target_size: Vec2,
}

impl LabelAfterFrame {
    pub fn lay_out(ui: &Ui, text: &str) -> Self {
        let appearance = style::appearance(ui.ctx());
        let offset = Self::offset(&appearance);
        let label = Label::lay_out(ui.ctx(), text, ui.available_width() - offset);
        Self {
            target_size: vec2(
                offset + label.width_on_full_pixels(appearance.scale()),
                appearance.length(Length::SizeRow),
            ),
            label,
        }
    }

    pub const fn target_size(&self) -> Vec2 {
        self.target_size
    }

    pub fn paint(self, painter: &Painter, target: Rect, state: State) {
        let offset = Self::offset(&style::appearance(painter.ctx()));
        let place = target.with_min_x(target.left() + offset);
        self.label
            .paint(painter, place, Element::NoFill.text_role(state));
    }

    fn offset(appearance: &Appearance) -> f32 {
        appearance.length(Length::SizeCheck) + appearance.length(Length::Space8)
    }
}

#[cfg(test)]
mod tests {
    use super::super::checkbox::Checkbox;
    use super::super::testing::run;
    use super::*;
    use crate::audit::Availability;
    use crate::audit::tests::install_on_test_disk;
    use crate::style::tests::{appearance_with, context};

    #[test]
    fn given_disabled_control_when_recorded_then_tooltip_and_availability_have_the_reason() {
        const REASON: &str = "The folder has no images.";
        let ctx = context(appearance_with(""));
        install_on_test_disk(&ctx);

        run(&ctx, vec![], |ui| {
            Checkbox::new("Images")
                .disabled(REASON)
                .show(ui, &mut false);
        });

        let controls: Vec<_> = audit::take_records(&ctx)
            .into_iter()
            .filter_map(|record| match record {
                Record::Control(control) => Some(control),
                _ => None,
            })
            .collect();
        let [control] = &controls[..] else {
            panic!("{controls:?} is not the record of one control");
        };
        let reason = Some(REASON.to_owned());
        assert_eq!(control.tooltip, reason);
        assert_eq!(control.availability, Availability::Disabled { reason });
    }

    #[test]
    fn given_each_state_when_frame_roles_selected_then_roles_of_the_design() {
        let states = [
            State::Default,
            State::Hover,
            State::Pressed,
            State::Disabled,
        ];
        for (has_accent, outline, fills) in [
            (
                false,
                Role::BorderStrong,
                [Role::SurfaceSunken, Role::Fill, Role::FillHover],
            ),
            (
                true,
                Role::AccentBorder,
                [Role::Accent, Role::AccentHover, Role::AccentPressed],
            ),
        ] {
            let [default, hover, pressed] = fills.map(|fill| Some(FrameRoles { fill, outline }));

            assert_eq!(
                states.map(|state| FrameRoles::of_enabled(has_accent, state)),
                [default, hover, pressed, None],
                "has_accent={has_accent}"
            );
        }
    }
}
