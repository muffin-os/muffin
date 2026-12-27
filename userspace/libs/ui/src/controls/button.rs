use std::borrow::Cow;

use egui::{AsIdSalt, Context, IdSalt, Painter, Rect, StrokeKind, Ui, Vec2, vec2};
use muffin_theme::{Length, Role};

use super::label::Label;
use super::placement::left_center_rect;
use super::{Look, availability};
use crate::audit::{self, ControlName, ControlRecord, Record};
use crate::icons::{self, Icon};
use crate::states::{Control, Element, Interaction, State};
use crate::style::{self, Appearance};
use crate::tooltip::{self, Tooltip};
use crate::writing::TextKind;
use crate::{dashed, focus_ring};

const MIN_WIDTH_WITH_LABEL_POINTS: u16 = 64;

/// The text is one or more full sentences, for example `Select a note first.`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisabledReason<'a> {
    InTooltip(&'a str),
    /// The button does not show this reason. The program shows it as a text next to
    /// the button.
    NextToButton(&'a str),
}

impl<'a> DisabledReason<'a> {
    const fn text(self) -> &'a str {
        match self {
            Self::InTooltip(reason) | Self::NextToButton(reason) => reason,
        }
    }

    const fn tooltip_text(self) -> Option<&'a str> {
        match self {
            Self::InTooltip(reason) => Some(reason),
            Self::NextToButton(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    Standard { icon: Option<Icon> },
    Primary { icon: Option<Icon> },
    Danger,
    IconOnly { icon: Icon, is_muted: bool },
}

impl Kind {
    const fn element(self) -> Element {
        match self {
            Self::Standard { .. } | Self::Danger => Element::Fill,
            Self::Primary { .. } => Element::Accent,
            Self::IconOnly { .. } => Element::NoFill,
        }
    }

    const fn enabled_outline_role(self) -> Option<Role> {
        match self {
            Self::Standard { .. } => Some(Role::BorderStrong),
            Self::Primary { .. } => Some(Role::AccentBorder),
            Self::Danger => Some(Role::DangerBorder),
            Self::IconOnly { .. } => None,
        }
    }

    const fn icon_role(self, state: State) -> Role {
        match (self, state) {
            (Self::Danger, State::Default | State::Hover | State::Pressed) => Role::DangerText,
            (Self::IconOnly { is_muted: true, .. }, State::Default) => Role::TextMuted,
            _ => self.element().text_role(state),
        }
    }
}

#[derive(Debug, Clone, Copy)]
#[must_use = "`show` adds the button to the window"]
pub struct Button<'a> {
    kind: Kind,
    name: &'a str,
    is_large: bool,
    min_width_points: u16,
    shortcut: Option<&'a str>,
    disabled_reason: Option<DisabledReason<'a>>,
    id_salt: Option<IdSalt>,
}

impl<'a> Button<'a> {
    pub const fn standard(label: &'a str) -> Self {
        Self::new(Kind::Standard { icon: None }, label)
    }

    pub const fn standard_with_icon(icon: Icon, label: &'a str) -> Self {
        Self::new(Kind::Standard { icon: Some(icon) }, label)
    }

    /// `Enter` activates this button, also when a different button has the focus. A
    /// view has a maximum of one primary button.
    pub const fn primary(label: &'a str) -> Self {
        Self::new(Kind::Primary { icon: None }, label)
    }

    pub const fn primary_with_icon(icon: Icon, label: &'a str) -> Self {
        Self::new(Kind::Primary { icon: Some(icon) }, label)
    }

    /// This is for a command that destroys data and that the user cannot undo.
    /// `Enter` does not activate the button.
    pub const fn danger(label: &'a str) -> Self {
        Self::new(Kind::Danger, label)
    }

    /// The tooltip shows `name`, because the button has no label.
    pub const fn icon_only(icon: Icon, name: &'a str) -> Self {
        Self::new(
            Kind::IconOnly {
                icon,
                is_muted: false,
            },
            name,
        )
    }

    /// This is for a button that is less important than the text near it, for example
    /// the close button of a notification.
    pub const fn muted_icon_only(icon: Icon, name: &'a str) -> Self {
        Self::new(
            Kind::IconOnly {
                icon,
                is_muted: true,
            },
            name,
        )
    }

    const fn new(kind: Kind, name: &'a str) -> Self {
        Self {
            kind,
            name,
            is_large: false,
            min_width_points: 0,
            shortcut: None,
            disabled_reason: None,
            id_salt: None,
        }
    }

    pub const fn large(mut self) -> Self {
        self.is_large = true;
        self
    }

    pub const fn min_width(mut self, points: u16) -> Self {
        self.min_width_points = points;
        self
    }

    /// The tooltip shows the shortcut, which [`crate::format::shortcut`] writes. The
    /// button does not read the keys of the shortcut.
    pub const fn shortcut(mut self, formatted_shortcut: &'a str) -> Self {
        self.shortcut = Some(formatted_shortcut);
        self
    }

    pub const fn disabled_reason(mut self, reason: Option<DisabledReason<'a>>) -> Self {
        self.disabled_reason = reason;
        self
    }

    /// Without a salt, the identity of the button depends on the number of widgets
    /// before it. The button then loses the focus and a press when a widget appears
    /// before it.
    ///
    /// Two buttons with the same salt and the same [`Ui::scope_id`] have one
    /// identity, and one click can activate both. All rows that
    /// [`Ui::horizontal`] adds to one parent have the same `scope_id`. In rows
    /// with the same button, put the key of the row into the salt, for example
    /// `("delete", note_id)`, or put each row into its own [`Ui::push_id`].
    pub fn id_salt(mut self, salt: impl AsIdSalt) -> Self {
        self.id_salt = Some(IdSalt::new(salt));
        self
    }

    pub fn show(self, ui: &mut Ui) -> Interaction {
        let appearance = style::appearance(ui.ctx());
        let max_width = width_of_next_place(ui).max(self.effective_min_width(&appearance));
        let content = self.lay_out_content(ui.ctx(), max_width);
        let (auto_id, place) = ui.allocate_space(self.size(&appearance, &content));
        let id = self
            .id_salt
            .map_or(auto_id, |salt| ui.make_persistent_id(salt));
        let rect = appearance.scale().round_rect(place);
        let mut control = Control::new(id, rect).enabled(self.disabled_reason.is_none());
        if self.is_primary() {
            control = control.primary();
        }
        let interaction = control.act_on_release(ui);

        if ui.is_rect_visible(rect) {
            self.paint(ui.painter(), rect, content, Look::from(&interaction));
        }
        if let Some(tooltip) = self.tooltip() {
            Tooltip::new(&tooltip).show(ui, &interaction.response);
        }
        self.record(ui, interaction.state);
        interaction
    }

    pub(crate) fn width_with_full_label(&self, ctx: &Context) -> f32 {
        let content = self.lay_out_content(ctx, f32::INFINITY);
        self.size(&style::appearance(ctx), &content).x
    }

    const fn is_primary(&self) -> bool {
        matches!(self.kind, Kind::Primary { .. })
    }

    fn lay_out_content(&self, ctx: &Context, max_button_width: f32) -> Content {
        let icon = match self.kind {
            Kind::IconOnly { icon, .. } => return Content::Icon(icon),
            Kind::Standard { icon } | Kind::Primary { icon } => icon,
            Kind::Danger => Some(Icon::Danger),
        };
        let appearance = style::appearance(ctx);
        let width_around_label =
            total_padding_width(&appearance) + width_before_label(icon, &appearance);
        Content::Label {
            icon,
            label: Label::lay_out(ctx, self.name, max_button_width - width_around_label),
        }
    }

    fn height(&self, appearance: &Appearance) -> f32 {
        appearance.length(if self.is_large {
            Length::SizeRowLarge
        } else {
            Length::SizeRow
        })
    }

    fn effective_min_width(&self, appearance: &Appearance) -> f32 {
        let min_width = match self.kind {
            Kind::IconOnly { .. } => self.height(appearance),
            Kind::Standard { .. } | Kind::Primary { .. } | Kind::Danger => {
                appearance.scale().round(MIN_WIDTH_WITH_LABEL_POINTS)
            }
        };
        min_width.max(appearance.scale().round(self.min_width_points))
    }

    /// The width of the icon and of the gap between the icon and the label.
    fn width_before_label(&self, appearance: &Appearance) -> f32 {
        self.kind.icon().map_or(0.0, |_| {
            appearance.length(Length::SizeIcon) + appearance.length(Length::Space8)
        })
    }

    /// The width of the icon and the label.
    fn content_width(&self, appearance: &Appearance, label: Option<&Galley>) -> f32 {
        label.map_or_else(
            || appearance.length(Length::SizeIcon),
            |label| {
                // We round up, so that the label always has its full padding.
                let factor = appearance.scale().factor();
                let label_width = (label.size().x * factor).ceil() / factor;
                self.width_before_label(appearance) + label_width
            },
        )
    }

    fn size(&self, appearance: &Appearance, label: Option<&Galley>) -> Vec2 {
        let smallest = self.smallest_width(appearance);
        let width = match self.kind {
            Kind::IconOnly { .. } => smallest,
            _ => {
                let padding = padding_width(appearance);
                (self.content_width(appearance, label) + padding).max(smallest)
            }
        };
        vec2(width, self.height(appearance))
    }

    fn paint(&self, painter: &Painter, rect: Rect, content: Content, look: Look) {
        let state = look.state();
        self.paint_fill_and_outline(painter, rect, state);

        let ctx = painter.ctx();
        let appearance = style::appearance(ctx);
        let space_beside_content = rect.width() - content.width(&appearance);
        let content_left = rect.left() + appearance.scale().round(space_beside_content / 2.0);
        let content_place = rect.with_min_x(content_left);
        let icon_size = Vec2::splat(appearance.length(Length::SizeIcon));
        let icon_square = left_center_rect(painter, content_place, icon_size);
        let icon_color = style::color(ctx, self.kind.icon_role(state));
        match content {
            Content::Icon(icon) => {
                icons::paint(painter, icon_square, icon, icon_color);
                if state == State::Disabled {
                    dashed::below_icon(painter, icon_square);
                }
            }
            Content::Label { icon, label } => {
                if let Some(icon) = icon {
                    icons::paint(painter, icon_square, icon, icon_color);
                }
                let label_left = content_left + width_before_label(icon, &appearance);
                let label_role = self.kind.element().text_role(state);
                label.paint(painter, content_place.with_min_x(label_left), label_role);
            }
        }
        if look.has_focus() {
            focus_ring::outside(painter, rect);
        }
    }

    fn paint_fill_and_outline(&self, painter: &Painter, rect: Rect, state: State) {
        let ctx = painter.ctx();
        let appearance = style::appearance(ctx);
        if let Some(fill) = self.kind.element().fill(ctx, state) {
            painter.rect_filled(rect, appearance.corner_radius(), fill);
        }
        match (self.kind.enabled_outline_role(), state) {
            (None, _) => {}
            (Some(_), State::Disabled) => dashed::outline(painter, rect),
            (Some(role), State::Default | State::Hover | State::Pressed) => {
                painter.rect_stroke(
                    rect,
                    appearance.corner_radius(),
                    (
                        appearance.length(Length::LineWidth),
                        style::color(ctx, role),
                    ),
                    StrokeKind::Inside,
                );
            }
        }
    }

    fn tooltip(&self) -> Option<Cow<'a, str>> {
        // A tooltip that only repeats the visible label does not help the user.
        let should_show_name =
            self.shortcut.is_some() || matches!(self.kind, Kind::IconOnly { .. });
        let name = should_show_name.then_some(Cow::Borrowed(self.name));
        let reason = self.disabled_reason.and_then(DisabledReason::tooltip_text);
        join_tooltip_parts(join_tooltip_parts(name, self.shortcut), reason)
    }

    fn record(&self, ui: &Ui, state: State) {
        let ctx = ui.ctx();
        if !matches!(self.kind, Kind::IconOnly { .. }) {
            audit::record(ctx, || Record::Label {
                kind: TextKind::Button,
                text: self.name.to_owned(),
            });
        }
        audit::record(ctx, || {
            Record::Control(ControlRecord {
                name: match self.kind {
                    Kind::IconOnly { icon, .. } => ControlName::ActionIcon(icon),
                    Kind::Standard { .. } | Kind::Primary { .. } | Kind::Danger => {
                        ControlName::VisibleLabel(self.name.to_owned())
                    }
                },
                availability: availability(state, self.disabled_reason.map(DisabledReason::text)),
                shortcut: self.shortcut.map(str::to_owned),
                tooltip: self.tooltip().map(Cow::into_owned),
            })
        });
        if self.is_primary() {
            audit::record(ctx, || Record::PrimaryButton {
                label: self.name.to_owned(),
                view: ui.layer_id(),
            });
        }
    }
}

enum Content {
    Icon(Icon),
    Label { icon: Option<Icon>, label: Label },
}

impl Content {
    fn width(&self, appearance: &Appearance) -> f32 {
        match self {
            Self::Icon(_) => appearance.length(Length::SizeIcon),
            Self::Label { icon, label } => {
                width_before_label(*icon, appearance)
                    + label.width_on_full_pixels(appearance.scale())
            }
        }
    }
}

fn width_before_label(icon: Option<Icon>, appearance: &Appearance) -> f32 {
    icon.map_or(0.0, |_| {
        appearance.length(Length::SizeIcon) + appearance.length(Length::Space8)
    })
}

fn total_padding_width(appearance: &Appearance) -> f32 {
    2.0 * appearance.length(Length::Space12)
}

fn join_tooltip_parts<'a>(
    first: Option<Cow<'a, str>>,
    second: Option<&'a str>,
) -> Option<Cow<'a, str>> {
    match (first, second) {
        (Some(first), Some(second)) => Some(Cow::Owned(tooltip::join_parts(&[&first, second]))),
        (first, second) => first.or(second.map(Cow::Borrowed)),
    }
}

fn width_of_next_place(ui: &Ui) -> f32 {
    let area = ui.max_rect();
    if ui.layout().main_wrap() {
        // A widget that does not fit in the row goes to the next row.
        area.width()
    } else {
        // In a grid, `Ui::available_width` can give the width that the column had
        // in the last frame. A label that the button cuts at this width stays cut.
        area.intersect(ui.cursor()).width()
    }
}

#[cfg(test)]
mod tests {
    use egui::epaint::ColorMode;
    use egui::{
        Color32, CornerRadius, Event, Grid, Id, Key, Layout, Pos2, RawInput, Shape, UiBuilder, pos2,
    };
    use muffin_settings::{Choice, Scale};
    use muffin_theme::{Base, Focus, Theme, Typeface, Weight};

    use super::super::testing::{
        PaintedLabel, assert_near, context_with_scale, key_down, key_up, mouse, painted_labels,
        painted_rects, run, run_and_paint, run_input,
    };
    use super::*;
    use crate::fonts;
    use crate::overlay::{Overlay, OverlayHost, OverlayKind, OverlayPlace};
    use crate::style::tests::{appearance_with, context, window_input};

    const REASON: &str = "Select a note first.";

    fn shown(ctx: &Context, button: Button) -> (Rect, Vec<Shape>) {
        run_and_paint(ctx, vec![], |ui| button.show(ui).response.rect)
    }

    fn only_label(shapes: &[Shape]) -> PaintedLabel {
        let mut labels = painted_labels(shapes);
        let label = labels.next().expect("the button has a label");
        assert!(labels.next().is_none(), "there are two labels");
        label
    }

    fn painted_texts(shapes: &[Shape]) -> Vec<String> {
        painted_labels(shapes)
            .map(|label| label.visible_text)
            .collect()
    }

    fn icon_bounds(shapes: &[Shape]) -> Option<Rect> {
        shapes
            .iter()
            .filter(|shape| matches!(shape, Shape::Path(_) | Shape::Mesh(_)))
            .map(Shape::visual_bounding_rect)
            .reduce(Rect::union)
    }

    #[test]
    fn given_each_kind_and_scale_when_shown_then_size_of_the_design() {
        #[derive(Clone, Copy)]
        enum Width {
            Min(f32),
            LabelPlus(f32),
        }

        const PADDING: f32 = 2.0 * 12.0;
        const ICON_AND_GAP: f32 = 16.0 + 8.0;
        const LONG: &str = "Delete all notes";
        let cases = [
            (Button::standard("Add"), Width::Min(64.0), 28.0),
            (Button::standard("Add").large(), Width::Min(64.0), 36.0),
            (
                Button::standard("Undo").min_width(72),
                Width::Min(72.0),
                28.0,
            ),
            (
                Button::standard("Undo").min_width(20),
                Width::Min(64.0),
                28.0,
            ),
            (Button::standard(LONG), Width::LabelPlus(PADDING), 28.0),
            (Button::primary(LONG), Width::LabelPlus(PADDING), 28.0),
            (
                Button::danger(LONG),
                Width::LabelPlus(PADDING + ICON_AND_GAP),
                28.0,
            ),
            (
                Button::standard_with_icon(Icon::Plus, LONG),
                Width::LabelPlus(PADDING + ICON_AND_GAP),
                28.0,
            ),
            (
                Button::primary_with_icon(Icon::Plus, LONG),
                Width::LabelPlus(PADDING + ICON_AND_GAP),
                28.0,
            ),
            (
                Button::icon_only(Icon::Close, "Close"),
                Width::Min(28.0),
                28.0,
            ),
            (
                Button::muted_icon_only(Icon::Close, "Close").large(),
                Width::Min(36.0),
                36.0,
            ),
        ];
        for &scale in Scale::ALL {
            let ctx = context_with_scale(scale);
            let factor = scale.factor();
            for (button, width, height) in cases {
                let (rect, shapes) = shown(&ctx, button);
                let message = format!("{button:?} at {scale:?}");

                let width = match width {
                    Width::Min(width) => width * factor,
                    Width::LabelPlus(space) => {
                        let label = only_label(&shapes);
                        assert_eq!(label.visible_text, LONG);
                        (label.rect.width() * factor).ceil() + space * factor
                    }
                };
                assert_near(rect.width() * factor, width.round(), &message);
                assert_near(rect.height() * factor, (height * factor).round(), &message);
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    struct ButtonParts<T> {
        fill: Option<T>,
        outline: Option<T>,
        icon: Option<T>,
        label: Option<T>,
    }

    impl ButtonParts<Role> {
        const NOTHING: Self = Self {
            fill: None,
            outline: None,
            icon: None,
            label: None,
        };

        fn colors(self, appearance: &Appearance, focus: Focus) -> ButtonParts<Color32> {
            let color = |role: Option<Role>| role.map(|role| appearance.color(role, focus));
            ButtonParts {
                fill: color(self.fill),
                outline: color(self.outline),
                icon: color(self.icon),
                label: color(self.label),
            }
        }
    }

    impl ButtonParts<Color32> {
        fn painted(shapes: &[Shape]) -> Self {
            Self {
                fill: painted_rects(shapes)
                    .find(|rect| rect.fill != Color32::TRANSPARENT)
                    .map(|rect| rect.fill),
                outline: painted_rects(shapes)
                    .find(|rect| !rect.stroke.is_empty())
                    .map(|rect| rect.stroke.color),
                icon: shapes.iter().find_map(|shape| match shape {
                    Shape::Path(path) => match path.stroke.color {
                        ColorMode::Solid(color) => Some(color),
                        ColorMode::UV(_) => None,
                    },
                    _ => None,
                }),
                label: painted_labels(shapes).find_map(|label| label.override_color),
            }
        }
    }

    #[derive(Debug, PartialEq)]
    struct EachState<T> {
        default: T,
        hover: T,
        pressed: T,
        disabled: T,
    }

    #[test]
    fn given_each_kind_and_state_when_shown_then_colors_of_the_design() {
        type Roles = ButtonParts<Role>;

        let standard = Roles {
            fill: Some(Role::Fill),
            outline: Some(Role::BorderStrong),
            icon: None,
            label: Some(Role::Text),
        };
        let standard_with_icon = Roles {
            icon: Some(Role::Text),
            ..standard
        };
        let primary = Roles {
            fill: Some(Role::Accent),
            outline: Some(Role::AccentBorder),
            icon: Some(Role::OnAccent),
            label: Some(Role::OnAccent),
        };
        let danger = Roles {
            outline: Some(Role::DangerBorder),
            icon: Some(Role::DangerText),
            ..standard
        };
        let icon_only = Roles {
            icon: Some(Role::Text),
            ..Roles::NOTHING
        };
        let muted_icon_only = Roles {
            icon: Some(Role::TextMuted),
            ..Roles::NOTHING
        };
        // The dashed outline of a disabled button is not a rectangle.
        let disabled_label = Roles {
            label: Some(Role::TextDisabled),
            ..Roles::NOTHING
        };
        let disabled_icon = Roles {
            icon: Some(Role::TextDisabled),
            ..Roles::NOTHING
        };
        let disabled_icon_and_label = Roles {
            icon: Some(Role::TextDisabled),
            ..disabled_label
        };
        let with_fill = |roles: Roles, fill: Role| Roles {
            fill: Some(fill),
            ..roles
        };
        let cases = [
            (
                Button::standard("Export"),
                EachState {
                    default: standard,
                    hover: with_fill(standard, Role::FillHover),
                    pressed: with_fill(standard, Role::FillPressed),
                    disabled: disabled_label,
                },
            ),
            (
                Button::standard_with_icon(Icon::Danger, "Export"),
                EachState {
                    default: standard_with_icon,
                    hover: with_fill(standard_with_icon, Role::FillHover),
                    pressed: with_fill(standard_with_icon, Role::FillPressed),
                    disabled: disabled_icon_and_label,
                },
            ),
            (
                Button::primary_with_icon(Icon::Danger, "Export"),
                EachState {
                    default: primary,
                    hover: with_fill(primary, Role::AccentHover),
                    pressed: with_fill(primary, Role::AccentPressed),
                    disabled: disabled_icon_and_label,
                },
            ),
            (
                Button::danger("Delete"),
                EachState {
                    default: danger,
                    hover: with_fill(danger, Role::FillHover),
                    pressed: with_fill(danger, Role::FillPressed),
                    disabled: disabled_icon_and_label,
                },
            ),
            (
                Button::icon_only(Icon::Close, "Close"),
                EachState {
                    default: icon_only,
                    hover: with_fill(icon_only, Role::Fill),
                    pressed: with_fill(icon_only, Role::FillHover),
                    disabled: disabled_icon,
                },
            ),
            (
                Button::muted_icon_only(Icon::Close, "Close"),
                EachState {
                    default: muted_icon_only,
                    hover: with_fill(icon_only, Role::Fill),
                    pressed: with_fill(icon_only, Role::FillHover),
                    disabled: disabled_icon,
                },
            ),
        ];
        for base in [Base::Light, Base::Dark] {
            for focus in [Focus::Focused, Focus::Unfocused] {
                let appearance = Appearance {
                    theme: Theme::built_in(base),
                    ..appearance_with("")
                };
                for (button, roles) in &cases {
                    let expected = EachState {
                        default: roles.default.colors(&appearance, focus),
                        hover: roles.hover.colors(&appearance, focus),
                        pressed: roles.pressed.colors(&appearance, focus),
                        disabled: roles.disabled.colors(&appearance, focus),
                    };
                    assert_eq!(
                        painted_in_each_state(&appearance, focus, *button),
                        expected,
                        "{button:?} {base:?} {focus:?}"
                    );
                }
            }
        }
    }

    fn painted_in_each_state(
        appearance: &Appearance,
        focus: Focus,
        button: Button,
    ) -> EachState<ButtonParts<Color32>> {
        let ctx = context(appearance.clone());
        let run_frame = |events, button: Button| {
            let input = RawInput {
                events,
                focused: focus == Focus::Focused,
                ..window_input()
            };
            let (center, shapes) =
                run_input(&ctx, input, |ui| button.show(ui).response.rect.center());
            (center, ButtonParts::painted(&shapes))
        };
        let (center, default) = run_frame(vec![], button);
        run_frame(vec![Event::PointerMoved(center)], button);
        let (_, hover) = run_frame(vec![], button);
        let (_, pressed) = run_frame(mouse(center, true), button);
        let reason = Some(DisabledReason::InTooltip(REASON));
        let (_, disabled) = run_frame(vec![], button.disabled_reason(reason));
        EachState {
            default,
            hover,
            pressed,
            disabled,
        }
    }

    #[test]
    fn given_disabled_view_when_shown_then_look_of_a_disabled_button() {
        for button in [Button::primary("Export"), Button::danger("Delete")] {
            let ctx = context_with_scale(Scale::Percent100);
            let reason = Some(DisabledReason::InTooltip(REASON));

            let (_, disabled) = shown(&ctx, button.disabled_reason(reason));
            let (_, in_disabled_view) = run_and_paint(&ctx, vec![], |ui| {
                ui.disable();
                button.show(ui);
            });

            assert_eq!(
                ButtonParts::painted(&in_disabled_view),
                ButtonParts::painted(&disabled)
            );
        }
    }

    #[test]
    fn given_resting_cursor_when_button_is_disabled_for_a_time_then_reason_only_in_this_time() {
        let ctx = context_with_scale(Scale::Percent100);
        let run_and_find_reason = |time: f64, is_busy: bool, events| {
            let input = RawInput {
                time: Some(time),
                events,
                ..window_input()
            };
            let reason = is_busy.then_some(DisabledReason::InTooltip(REASON));
            let (_, shapes) = run_input(&ctx, input, |ui| {
                Button::standard("Export").disabled_reason(reason).show(ui);
            });
            painted_texts(&shapes).iter().any(|text| text == REASON)
        };
        let position = pos2(20.0, 10.0);
        run_and_find_reason(0.0, false, vec![]);
        run_and_find_reason(1.0, false, vec![Event::PointerMoved(position)]);
        assert!(!run_and_find_reason(2.0, false, vec![]));

        assert!(!run_and_find_reason(3.0, true, vec![]));
        run_and_find_reason(3.1, true, vec![]);
        assert!(run_and_find_reason(4.0, true, vec![]));
        assert!(!run_and_find_reason(5.0, false, vec![]));
    }

    #[test]
    fn given_theme_with_other_row_when_shown_then_height_of_the_token() {
        let ctx = context(appearance_with("size.row: 24"));

        let standard = shown(&ctx, Button::standard("Add")).0;
        let icon_only = shown(&ctx, Button::icon_only(Icon::Close, "Close")).0;

        assert_eq!(standard.size(), vec2(64.0, 24.0));
        assert_eq!(icon_only.size(), vec2(24.0, 24.0));
    }

    #[test]
    fn given_each_kind_with_label_when_shown_then_text_of_14_with_line_height_20_and_weight_400() {
        let ctx = context_with_scale(Scale::Percent100);
        for button in [
            Button::standard("Export"),
            Button::standard_with_icon(Icon::Plus, "Add"),
            Button::primary("Save"),
            Button::danger("Delete"),
            Button::standard("Unlock").large(),
        ] {
            let (_, shapes) = shown(&ctx, button);

            let formats: Vec<_> = shapes
                .iter()
                .filter_map(|shape| match shape {
                    Shape::Text(text) => Some(&text.galley.job.sections[0].format),
                    _ => None,
                })
                .map(|format| (format.font_id.clone(), format.line_height))
                .collect();
            let font = fonts::font_id(Typeface::Ui, Weight::Regular, 14.0);
            assert_eq!(formats, [(font, Some(20.0))], "{button:?}");
        }
    }

    #[test]
    fn given_theme_with_radius_when_shown_then_fill_and_outline_have_it() {
        let ctx = context(appearance_with("radius: 6"));

        let (_, shapes) = shown(&ctx, Button::standard("Export"));

        let radii: Vec<_> = painted_rects(&shapes)
            .map(|rect| rect.corner_radius)
            .collect();
        assert_eq!(radii, [CornerRadius::same(6); 2]);
    }

    #[test]
    fn given_scale_when_shown_then_outline_of_full_display_pixels() {
        for (scale, pixels) in [
            (Scale::Percent100, 1.0),
            (Scale::Percent125, 1.0),
            (Scale::Percent200, 2.0),
        ] {
            let (_, shapes) = shown(&context_with_scale(scale), Button::standard("Export"));

            let outline = painted_rects(&shapes)
                .find(|rect| !rect.stroke.is_empty())
                .unwrap();
            assert_near(outline.stroke.width * scale.factor(), pixels, "the outline");
        }
    }

    #[test]
    fn given_icon_and_label_when_shown_then_in_the_center_with_a_gap_of_8() {
        const DANGER_ICON_MARGIN: f32 = 1.0;

        for scale in [Scale::Percent100, Scale::Percent200] {
            for (button, padding) in [
                (Button::danger("Delete all notes"), Some(12.0)),
                (Button::danger("Delete").min_width(200), None),
                (Button::danger("Delete all notes").large(), Some(12.0)),
            ] {
                let (rect, shapes) = shown(&context_with_scale(scale), button);
                let label = only_label(&shapes).rect;
                let icon = icon_bounds(&shapes).unwrap().expand(DANGER_ICON_MARGIN);

                assert_near(icon.width(), 16.0, "the icon");
                assert_near(label.left() - icon.right(), 8.0, "the gap");
                assert_near(icon.center().y, rect.center().y, "the icon");
                assert_near(label.center().y, rect.center().y, "the label");
                let left = icon.left() - rect.left();
                let right = rect.right() - label.right();
                // The button rounds the width of the label up, so the free space at the
                // right of the label can be larger than the padding.
                assert!((left - right).abs() < 2.0, "{left} and {right}");
                if let Some(padding) = padding {
                    assert_near(left, padding, "the padding");
                    assert!(right >= padding, "{right}");
                }
            }
        }
    }

    #[test]
    fn given_icon_only_when_shown_then_icon_in_the_center_and_no_label() {
        let ctx = context_with_scale(Scale::Percent100);

        let (rect, shapes) = shown(&ctx, Button::icon_only(Icon::Danger, "Stop"));

        assert_eq!(painted_labels(&shapes).count(), 0);
        assert_eq!(icon_bounds(&shapes).unwrap(), rect.shrink(7.0));
    }

    #[test]
    fn given_place_between_pixels_when_shown_then_edges_on_full_pixels() {
        let ctx = context_with_scale(Scale::Percent125);

        let rect = run(&ctx, vec![], |ui| {
            ui.add_space(3.3);
            Button::standard("Add").show(ui).response.rect
        });

        for edge in [rect.left(), rect.right(), rect.top(), rect.bottom()] {
            let pixels = edge * 1.25;
            assert_near(pixels, pixels.round(), "the edge");
        }
    }

    #[test]
    fn given_long_label_when_place_is_small_then_cut_at_the_end_but_not_below_the_min_width() {
        let ctx = context_with_scale(Scale::Percent100);
        let in_width = |width: f32| {
            let (rect, shapes) = run_and_paint(&ctx, vec![], |ui| {
                let place = Rect::from_min_size(pos2(8.0, 8.0), vec2(width, 100.0));
                let mut ui = ui.new_child(UiBuilder::new().max_rect(place));
                Button::standard("Export all notes")
                    .show(&mut ui)
                    .response
                    .rect
            });
            (rect.width(), only_label(&shapes).visible_text)
        };

        let (width, text) = in_width(100.0);
        assert!(width <= 100.0, "{width}");
        assert!(
            text.starts_with("Export") && text.ends_with('…'),
            "{text:?}"
        );

        let (width, text) = in_width(10.0);
        assert_eq!(width, 64.0);
        assert!(text.ends_with('…'), "{text:?}");
    }

    #[test]
    fn given_right_to_left_row_when_second_label_is_long_then_cut_in_the_free_width() {
        let ctx = context_with_scale(Scale::Percent100);
        let place = Rect::from_min_size(pos2(8.0, 8.0), vec2(240.0, 100.0));

        let ((first, second), shapes) = run_and_paint(&ctx, vec![], |ui| {
            let layout = Layout::right_to_left(egui::Align::Min);
            let mut ui = ui.new_child(UiBuilder::new().max_rect(place).layout(layout));
            let ui = &mut ui;
            [(); 2]
                .map(|()| Button::standard("Export all notes").show(ui).response.rect)
                .into()
        });

        assert_eq!(first.right(), place.right());
        assert_eq!(first.left() - second.right(), 8.0);
        assert!(second.left() >= place.left(), "{second:?}");
        let texts = painted_texts(&shapes);
        assert_eq!(texts[0], "Export all notes");
        assert!(texts[1].ends_with('…'), "{texts:?}");
    }

    #[test]
    fn given_layout_that_wraps_when_row_is_full_then_next_row_and_full_label() {
        let ctx = context_with_scale(Scale::Percent100);
        let place = Rect::from_min_size(Pos2::ZERO, vec2(200.0, 200.0));

        let ((first, second), shapes) = run_and_paint(&ctx, vec![], |ui| {
            let layout = Layout::left_to_right(egui::Align::Center).with_main_wrap(true);
            let mut ui = ui.new_child(UiBuilder::new().max_rect(place).layout(layout));
            let ui = &mut ui;
            [(); 2]
                .map(|()| Button::standard("Export all notes").show(ui).response.rect)
                .into()
        });

        assert_eq!(first.left(), second.left());
        assert!(second.top() >= first.bottom());
        assert_eq!(painted_texts(&shapes), ["Export all notes"; 2]);
    }

    #[test]
    fn given_grid_when_shown_in_more_frames_then_full_label() {
        let ctx = context_with_scale(Scale::Percent100);
        for frame in 0..4 {
            let (_, shapes) = run_and_paint(&ctx, vec![], |ui| {
                Grid::new("grid").num_columns(2).show(ui, |ui| {
                    for _ in 0..2 {
                        Button::standard("Export all notes").show(ui);
                        Button::standard("Rename all notes").show(ui);
                        ui.end_row();
                    }
                });
            });
            let labels = painted_texts(&shapes);

            let is_full = |label: &String| label.ends_with("all notes");
            assert!(labels.iter().all(is_full), "{labels:?} in frame {frame}");
            assert_eq!(labels.len(), 4, "in frame {frame}");
        }
    }

    #[test]
    fn given_justified_layout_when_shown_then_full_width() {
        let ctx = context_with_scale(Scale::Percent100);
        let place = Rect::from_min_size(Pos2::ZERO, vec2(320.0, 200.0));

        let rect = run(&ctx, vec![], |ui| {
            let layout = Layout::top_down_justified(egui::Align::Min);
            let mut ui = ui.new_child(UiBuilder::new().max_rect(place).layout(layout));
            Button::primary("Unlock")
                .large()
                .show(&mut ui)
                .response
                .rect
        });

        assert_eq!(rect.size(), vec2(320.0, 36.0));
    }

    #[test]
    fn given_name_shortcut_and_reason_when_tooltip_made_then_only_the_useful_parts() {
        let in_tooltip = Some(DisabledReason::InTooltip(REASON));
        let in_form = Some(DisabledReason::NextToButton(REASON));
        let export = Button::standard("Export");
        let close = Button::icon_only(Icon::Close, "Close");
        for (button, expected) in [
            (export, None),
            (export.disabled_reason(None), None),
            (export.shortcut("Ctrl+E"), Some("Export  Ctrl+E")),
            (export.disabled_reason(in_tooltip), Some(REASON)),
            (export.disabled_reason(in_form), None),
            (
                export.shortcut("Ctrl+E").disabled_reason(in_tooltip),
                Some("Export  Ctrl+E  Select a note first."),
            ),
            (close, Some("Close")),
            (close.shortcut("Ctrl+W"), Some("Close  Ctrl+W")),
            (
                close.disabled_reason(in_tooltip),
                Some("Close  Select a note first."),
            ),
            (close.disabled_reason(in_form), Some("Close")),
        ] {
            assert_eq!(button.tooltip().as_deref(), expected, "{button:?}");
        }
    }

    #[derive(Debug, PartialEq)]
    struct InputOutcome {
        last_state: State,
        had_focus: bool,
        activation_count: usize,
    }

    fn click_and_tap_tab_space_enter(show: impl Fn(&mut Ui) -> Interaction) -> InputOutcome {
        let ctx = context_with_scale(Scale::Percent100);
        let center = run(&ctx, vec![], |ui| show(ui).response.rect.center());
        let mut outcome = InputOutcome {
            last_state: State::Default,
            had_focus: false,
            activation_count: 0,
        };
        for events in [
            mouse(center, true),
            mouse(center, false),
            key_down(Key::Tab),
            key_up(Key::Tab),
            key_down(Key::Space),
            key_up(Key::Space),
            key_down(Key::Enter),
            key_up(Key::Enter),
        ] {
            let button = run(&ctx, events, &show);
            outcome.had_focus |= button.has_focus;
            outcome.activation_count += usize::from(button.is_activated);
            outcome.last_state = button.state;
        }
        outcome
    }

    #[test]
    fn given_each_kind_when_used_then_only_enabled_buttons_act_and_enter_only_on_primary() {
        let expected_disabled = InputOutcome {
            last_state: State::Disabled,
            had_focus: false,
            activation_count: 0,
        };
        for (button, activation_count) in [
            (Button::standard("Export"), 2),
            (Button::primary("Export"), 3),
            (Button::primary_with_icon(Icon::Plus, "Export"), 3),
            (Button::danger("Export"), 2),
            (Button::icon_only(Icon::Close, "Export"), 2),
        ] {
            let enabled = click_and_tap_tab_space_enter(|ui| button.show(ui));
            let reason = Some(DisabledReason::InTooltip(REASON));
            let disabled =
                click_and_tap_tab_space_enter(|ui| button.disabled_reason(reason).show(ui));
            let in_disabled_view = click_and_tap_tab_space_enter(|ui| {
                ui.disable();
                button.show(ui)
            });

            let expected_enabled = InputOutcome {
                last_state: State::Hover,
                had_focus: true,
                activation_count,
            };
            assert_eq!(enabled, expected_enabled, "{button:?}");
            assert_eq!(disabled, expected_disabled, "{button:?}");
            assert_eq!(in_disabled_view, expected_disabled, "{button:?}");
        }
    }

    #[test]
    fn given_id_salt_when_widget_appears_before_the_button_then_focus_and_press_stay() {
        let ctx = context_with_scale(Scale::Percent100);
        let show = |has_message: bool| {
            move |ui: &mut Ui| {
                if has_message {
                    ui.allocate_space(vec2(100.0, 8.0));
                }
                Button::standard("Cancel").id_salt("cancel").show(ui)
            }
        };
        run(&ctx, vec![], show(false));
        run(&ctx, key_down(Key::Tab), show(false));
        run(&ctx, key_down(Key::Space), show(false));

        let cancel = run(&ctx, vec![], show(true));
        assert!(cancel.has_focus);
        assert_eq!(cancel.state, State::Pressed);
        let cancel = run(&ctx, key_up(Key::Space), show(true));
        assert!(cancel.is_activated);
    }

    #[test]
    fn given_dialog_with_one_button_when_its_command_ends_then_tab_reaches_it_again() {
        let ctx = context_with_scale(Scale::Percent100);
        let overlay = Overlay {
            id: Id::unique("dialog"),
            name: "dialog",
            kind: OverlayKind::Dialog,
            place: OverlayPlace::TopLeftAt(pos2(100.0, 50.0)),
            size: vec2(200.0, 100.0),
        };
        let run_dialog = |is_busy: bool, events: Vec<Event>| {
            let reason = is_busy.then_some(DisabledReason::NextToButton("The export runs."));
            run(&ctx, events, |ui| {
                Button::standard("Rename").show(ui);
                let export = Button::primary("Export").disabled_reason(reason);
                OverlayHost::show(ui, overlay, |ui| export.show(ui)).unwrap()
            })
        };
        run_dialog(false, vec![]);
        run_dialog(false, vec![]);
        assert!(run_dialog(false, key_down(Key::Tab)).has_focus);
        run_dialog(false, key_down(Key::Enter));
        assert!(run_dialog(false, key_up(Key::Enter)).is_activated);

        for _ in 0..2 {
            let busy = run_dialog(true, vec![]);
            assert_eq!((busy.state, busy.has_focus), (State::Disabled, false));
        }
        run_dialog(false, vec![]);

        assert!(run_dialog(false, key_down(Key::Tab)).has_focus);
        run_dialog(false, key_down(Key::Space));
        assert!(run_dialog(false, key_up(Key::Space)).is_activated);
    }
}
