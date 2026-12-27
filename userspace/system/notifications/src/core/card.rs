use std::time::{Duration, SystemTime};

use egui::{
    Align, Align2, AsIdSalt, Context, Key, Layout, Pos2, Rect, Response, Sense, Stroke, StrokeKind,
    Ui, UiBuilder, Vec2, pos2, vec2,
};
use muffin_notify::NotificationKind;
use muffin_settings::DateFormat;
use muffin_theme::{Focus, Length, Role, TextStyle};
use muffin_ui::audit::{self, Record};
use muffin_ui::controls::button::{Button, DisabledReason};
use muffin_ui::icons::{self, Icon};
use muffin_ui::scale::GlobalScale;
use muffin_ui::states::{Control, Element, Interaction};
use muffin_ui::style::{self, Appearance};
use muffin_ui::writing::TextKind;
use muffin_ui::{focus_ring, format, probe, text};

use crate::center::Entry;

const MIN_ACTION_WIDTH_POINTS: u16 = 72;
const SECONDS_PER_MINUTE: u64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardKind {
    Toast,
    ListRow,
}

#[derive(Debug, Clone, Copy)]
pub struct Clock {
    pub now: SystemTime,
    pub date_format: DateFormat,
}

impl Clock {
    #[must_use]
    pub fn read(appearance: &Appearance) -> Self {
        Self {
            now: SystemTime::now(),
            date_format: appearance.settings.date_format,
        }
    }

    fn relative_time(self, event: SystemTime) -> String {
        format::relative_time(event, self.now, self.date_format)
    }

    fn time_until_next_full_minute_of_age(self, event: SystemTime) -> Duration {
        let age = self.now.duration_since(event).unwrap_or_default();
        Duration::from_secs(SECONDS_PER_MINUTE - age.as_secs() % SECONDS_PER_MINUTE)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Close,
    StartAction,
    OpenSource,
}

#[derive(Debug, Clone)]
pub struct Output {
    pub choice: Option<Choice>,
    pub body: Response,
    /// This is also `true` while a button of the notification has the focus.
    pub contains_focus: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Card<'a> {
    pub entry: &'a Entry,
    pub kind: CardKind,
    pub clock: Clock,
}

impl Card<'_> {
    pub fn show(self, ui: &mut Ui, rect: Rect) -> Output {
        let mut ui = child_at(ui, rect, Layout::default(), self.entry.id.0);
        let ui = &mut ui;
        self.record_for_audit(ui.ctx());
        let layout = CardLayout::new(&style::appearance(ui.ctx()), rect);

        let body = self.show_body(ui, rect);
        let close = self.show_close_button(ui, layout.close_button);
        let action = self.show_action_button(ui, layout.action_area);
        self.paint_texts_and_icon(ui, &layout, action.as_ref());
        self.request_repaint_when_age_text_changes(ui.ctx());

        let contains_focus = body.has_focus
            || close.has_focus
            || action.as_ref().is_some_and(|action| action.has_focus);
        Output {
            choice: self.choice(ui, &body, &close, action.as_ref()),
            body: body.response,
            contains_focus,
        }
    }

    fn record_for_audit(self, ctx: &Context) {
        let notification = &self.entry.notification;
        audit::add_name(ctx, &notification.source.name);
        if notification.kind == NotificationKind::MessageFromPerson {
            // The title of a message is the name of a person, and the writing rules do not apply
            // to a name.
            audit::add_name(ctx, &notification.title);
        }
        audit::record(ctx, || Record::Label {
            kind: TextKind::NotificationTitle,
            text: notification.title.clone(),
        });
    }

    fn probe_part(self, ui: &Ui, part: &str, rect: Rect) {
        let id = self.entry.id.0;
        let name = match self.kind {
            CardKind::Toast => format!("{part}-{id}"),
            CardKind::ListRow => format!("row-{part}-{id}"),
        };
        probe::widget(ui.ctx(), &name, rect);
    }

    fn show_body(self, ui: &Ui, rect: Rect) -> Interaction {
        let control = Control::new(ui.make_persistent_id("body"), rect);
        let control = match self.kind {
            CardKind::Toast => control.primary(),
            CardKind::ListRow => control.activated_by_enter(),
        };
        let body = control.act_on_release(ui);
        let mut inside_outline = rect;
        if self.kind == CardKind::Toast {
            let outline = self.toast_outline(ui.ctx());
            paint_raised_surface(ui, rect, outline);
            inside_outline = rect.shrink(outline.width);
        }
        if body.has_focus && style::window_focus(ui.ctx()) == Focus::Focused {
            focus_ring::inside(ui.painter(), inside_outline, Element::NoFill);
            self.probe_part(ui, "focus", inside_outline);
        }
        self.probe_part(ui, "notification", rect);
        body
    }

    fn toast_outline(self, ctx: &Context) -> Stroke {
        let (width, role) = if self.entry.notification.is_critical {
            (Length::LineWindow, Role::DangerBorder)
        } else {
            (Length::LineWidth, Role::BorderStrong)
        };
        Stroke::new(
            style::appearance(ctx).length(width),
            style::color(ctx, role),
        )
    }

    fn show_close_button(self, ui: &mut Ui, rect: Rect) -> Interaction {
        let button = Button::muted_icon_only(Icon::Close, "Close")
            .id_salt("close")
            .show(&mut child_at(ui, rect, Layout::default(), "close"));
        self.probe_part(ui, "close", button.response.rect);
        button
    }

    fn show_action_button(self, ui: &mut Ui, area: Rect) -> Option<Interaction> {
        let action = self.entry.action()?;
        let disabled_reason = (!action.is_available).then(|| {
            let source = &self.entry.notification.source.name;
            format!("{source} no longer accepts this action.")
        });
        let layout = Layout::right_to_left(Align::Min);
        let button = Button::standard(action.label)
            .min_width(MIN_ACTION_WIDTH_POINTS)
            .disabled_reason(disabled_reason.as_deref().map(DisabledReason::InTooltip))
            .id_salt("action")
            .show(&mut child_at(ui, area, layout, "action"));
        if !action.is_available {
            // A disabled button does not take a press. Without this area, the body below the button
            // gets the press and opens the source.
            let id = ui.make_persistent_id("disabled action");
            ui.interact(button.response.rect, id, Sense::CLICK);
        }
        self.probe_part(ui, "action", button.response.rect);
        Some(button)
    }

    fn paint_texts_and_icon(self, ui: &Ui, layout: &CardLayout, action: Option<&Interaction>) {
        let notification = &self.entry.notification;
        let title = Line {
            text: &notification.title,
            style: TextStyle::BodyStrong,
            role: Role::Text,
            left_top: layout.title_left_top,
            right: layout.title_right(),
        };
        let title_rect = title.paint(ui);
        self.probe_part(ui, "title", title_rect);

        let right_below_title = layout.right_below_title(action.map(|action| action.response.rect));
        let text = Line {
            text: &notification.text,
            style: TextStyle::Body,
            role: Role::Text,
            left_top: title_rect.left_bottom(),
            right: right_below_title,
        };
        let text_rect = text.paint(ui);
        self.probe_part(ui, "text", text_rect);
        let source = Line {
            text: &self.source_text(),
            style: TextStyle::Caption,
            role: Role::TextMuted,
            left_top: text_rect.left_bottom(),
            right: right_below_title,
        };
        self.probe_part(ui, "source", source.paint(ui));

        let (icon, role) = icon_and_role(notification.kind);
        let icon_rect = layout.icon_beside(title_rect);
        icons::paint(ui.painter(), icon_rect, icon, style::color(ui.ctx(), role));
        self.probe_part(ui, "icon", icon_rect);
    }

    fn is_age_shown(self) -> bool {
        self.kind == CardKind::ListRow || !self.entry.notification.is_critical
    }

    fn source_text(self) -> String {
        let source = &self.entry.notification.source.name;
        if self.is_age_shown() {
            format!(
                "{source} · {}",
                self.clock.relative_time(self.entry.arrived_at)
            )
        } else {
            format!("{source} · stays until closed")
        }
    }

    fn request_repaint_when_age_text_changes(self, ctx: &Context) {
        if self.is_age_shown() {
            let arrived_at = self.entry.arrived_at;
            ctx.request_repaint_after(self.clock.time_until_next_full_minute_of_age(arrived_at));
        }
    }

    fn choice(
        self,
        ui: &Ui,
        body: &Interaction,
        close: &Interaction,
        action: Option<&Interaction>,
    ) -> Option<Choice> {
        if close.is_activated {
            return Some(Choice::Close);
        }
        if action.is_some_and(|action| action.is_activated) {
            return Some(Choice::StartAction);
        }
        if !body.is_activated {
            return None;
        }
        let is_activated_by_enter = ui.input(|input| input.key_released(Key::Enter));
        match self.entry.action() {
            Some(action) if is_activated_by_enter => {
                action.is_available.then_some(Choice::StartAction)
            }
            _ => Some(Choice::OpenSource),
        }
    }
}

struct CardLayout {
    content: Rect,
    gap: f32,
    icon_side: f32,
    scale: GlobalScale,
    title_left_top: Pos2,
    close_button: Rect,
    action_area: Rect,
}

impl CardLayout {
    fn new(appearance: &Appearance, card: Rect) -> Self {
        let content = card.shrink(appearance.length(Length::Space12));
        let gap = appearance.length(Length::Space8);
        let icon_side = appearance.length(Length::SizeIcon);
        let row_height = appearance.length(Length::SizeRow);
        let close_icon = Align2::RIGHT_TOP.align_size_within_rect(Vec2::splat(icon_side), content);
        Self {
            content,
            gap,
            icon_side,
            scale: appearance.scale(),
            title_left_top: content.left_top() + vec2(icon_side + gap, 0.0),
            close_button: Rect::from_center_size(close_icon.center(), Vec2::splat(row_height)),
            action_area: Rect::from_min_max(
                pos2(card.center().x, content.bottom() - row_height),
                content.max,
            ),
        }
    }

    fn title_right(&self) -> f32 {
        self.close_button.left() - self.gap
    }

    fn right_below_title(&self, action_button: Option<Rect>) -> f32 {
        action_button.map_or(self.content.right(), |button| button.left() - self.gap)
    }

    fn icon_beside(&self, title: Rect) -> Rect {
        let top = self
            .scale
            .round(title.top() + (title.height() - self.icon_side) / 2.0);
        Rect::from_min_size(pos2(self.content.left(), top), Vec2::splat(self.icon_side))
    }
}

struct Line<'a> {
    text: &'a str,
    style: TextStyle,
    role: Role,
    left_top: Pos2,
    right: f32,
}

impl Line<'_> {
    fn paint(&self, ui: &Ui) -> Rect {
        let ctx = ui.ctx();
        let width = self.right - self.left_top.x;
        let galley = text::cut_end(ctx, self.text, self.style, self.role, width);
        let rect = galley.rect.translate(self.left_top.to_vec2());
        ui.painter()
            .galley(self.left_top, galley, style::color(ctx, self.role));
        rect
    }
}

fn child_at(ui: &mut Ui, rect: Rect, layout: Layout, id_salt: impl AsIdSalt) -> Ui {
    ui.new_child(
        UiBuilder::new()
            .id_salt(id_salt)
            .max_rect(rect)
            .layout(layout),
    )
}

pub(crate) fn paint_raised_surface(ui: &Ui, rect: Rect, outline: Stroke) {
    let ctx = ui.ctx();
    ui.painter().rect(
        rect,
        style::appearance(ctx).corner_radius(),
        style::color(ctx, Role::SurfaceRaised),
        outline,
        StrokeKind::Inside,
    );
}

const fn icon_and_role(kind: NotificationKind) -> (Icon, Role) {
    match kind {
        NotificationKind::Danger => (Icon::Danger, Role::DangerText),
        NotificationKind::Warning => (Icon::Warning, Role::WarningText),
        NotificationKind::Success => (Icon::Success, Role::SuccessText),
        NotificationKind::Info => (Icon::Info, Role::InfoText),
        NotificationKind::MessageFromPerson => (Icon::Mail, Role::Text),
    }
}

#[cfg(test)]
mod tests {
    use egui::epaint::RectShape;
    use egui::{Color32, Shape};
    use muffin_notify::Notification;
    use muffin_settings::Scale;
    use muffin_theme::{Base, Theme};

    use super::*;
    use crate::center::Center;
    use crate::center::tests::{CONNECTION, RULES, add, critical, notification};
    use crate::testing::{CLOCK, Surface, appearance, painted_texts};

    const SIZE: Vec2 = Vec2::new(356.0, 80.0);

    fn entry(notification: Notification) -> Entry {
        let mut center = Center::new(RULES);
        let id = add(&mut center, notification);
        center.entry(id).unwrap().clone()
    }

    fn entry_with_ended_connection(notification: Notification) -> Entry {
        let mut center = Center::new(RULES);
        let id = add(&mut center, notification);
        center.disconnect(CONNECTION);
        center.entry(id).unwrap().clone()
    }

    fn show_card(ui: &mut Ui, entry: &Entry, kind: CardKind) -> Output {
        let rect = ui.max_rect();
        let card = Card {
            entry,
            kind,
            clock: CLOCK,
        };
        card.show(ui, rect)
    }

    fn show_focused_toast(ui: &mut Ui, entry: &Entry) -> Option<Choice> {
        let output = show_card(ui, entry, CardKind::Toast);
        if !output.contains_focus {
            output.body.request_focus();
        }
        output.choice
    }

    fn light_surface() -> Surface {
        Surface::new(appearance(Base::Light, Scale::Percent100), SIZE)
    }

    fn surface_with_focused_toast(entry: &Entry) -> Surface {
        let surface = light_surface();
        surface.frame(vec![], |ui| show_focused_toast(ui, entry));
        surface
    }

    fn rects(shapes: &[Shape]) -> Vec<RectShape> {
        shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Rect(rect) => Some(rect.clone()),
                _ => None,
            })
            .collect()
    }

    fn color(theme: Base, role: Role) -> Color32 {
        appearance(theme, Scale::Percent100).color(role, Focus::Focused)
    }

    #[test]
    fn given_notification_when_shown_then_texts_at_the_places_of_the_design() {
        let entry = entry(notification("The note is in the bin"));
        let surface = surface_with_focused_toast(&entry);

        let (_, shapes) = surface.frame(vec![], |ui| show_focused_toast(ui, &entry));

        let texts = painted_texts(&shapes);
        for (text, left_top, line_height) in [
            ("The note is in the bin", pos2(36.0, 12.0), 20.0),
            ("Shopping list", pos2(36.0, 32.0), 20.0),
            ("Notes · now", pos2(36.0, 52.0), 16.0),
        ] {
            let painted = texts.iter().find(|painted| painted.text == text).unwrap();
            assert_eq!(painted.rect.left_top(), left_top, "{text}");
            assert_eq!(painted.rect.height(), line_height, "{text}");
        }
        let right_bottom = SIZE.to_pos2() - Vec2::splat(12.0);
        let action_button = Rect::from_min_max(right_bottom - vec2(72.0, 28.0), right_bottom);
        let rects = rects(&shapes);
        let has_button = rects.iter().any(|shape| shape.rect == action_button);
        assert!(has_button, "{rects:?}");
    }

    #[test]
    fn given_each_line_when_shown_then_text_style_and_role_of_the_design() {
        for base in Base::ALL {
            let theme = Theme::built_in(base);
            let entry = entry(notification("Title"));
            let surface = Surface::new(appearance(base, Scale::Percent100), SIZE);
            let (_, shapes) = surface.frame(vec![], |ui| show_focused_toast(ui, &entry));

            for (line, text_style, role) in [
                ("Title", TextStyle::BodyStrong, Role::Text),
                ("Shopping list", TextStyle::Body, Role::Text),
                ("Notes · now", TextStyle::Caption, Role::TextMuted),
            ] {
                let format = shapes
                    .iter()
                    .find_map(|shape| match shape {
                        Shape::Text(text) if text.galley.text() == line => {
                            Some(text.galley.job.sections[0].format.clone())
                        }
                        _ => None,
                    })
                    .unwrap();
                let expected = text::format(&surface.ctx, text_style, role);
                assert_eq!(format.font_id, expected.font_id, "{line}");
                assert_eq!(format.color, color(base, role), "{line}");
                let size = f32::from(theme.text_metrics(text_style).size);
                assert_eq!(format.font_id.size, size, "{line}");
            }
        }
    }

    #[test]
    fn given_scale_when_shown_then_outline_of_full_display_pixels_and_role() {
        for (scale, normal_width_pixels, critical_width_pixels) in [
            (Scale::Percent100, 1.0, 2.0),
            (Scale::Percent125, 1.0, 3.0),
            (Scale::Percent150, 2.0, 3.0),
            (Scale::Percent200, 2.0, 4.0),
        ] {
            for (notification, expected_width_pixels, role) in [
                (notification("x"), normal_width_pixels, Role::BorderStrong),
                (critical("x"), critical_width_pixels, Role::DangerBorder),
            ] {
                let entry = entry(notification);
                let surface = Surface::new(appearance(Base::Dark, scale), SIZE);
                let (_, shapes) = surface.frame(vec![], |ui| show_focused_toast(ui, &entry));

                let outline = &rects(&shapes)[0];
                assert_eq!(outline.fill, color(Base::Dark, Role::SurfaceRaised));
                assert_eq!(outline.stroke.color, color(Base::Dark, role));
                let width_pixels = outline.stroke.width * scale.factor();
                let difference = (width_pixels - expected_width_pixels).abs();
                assert!(difference < 0.01, "{scale:?}: {width_pixels}");
            }
        }
    }

    #[test]
    fn given_surface_when_it_has_the_keyboard_then_ring_inside_the_outline() {
        for (notification, outline_width) in [(notification("x"), 1.0), (critical("x"), 2.0)] {
            let entry = entry(notification);
            let mut surface = surface_with_focused_toast(&entry);
            let ring = Rect::from_min_size(Pos2::ZERO, SIZE).shrink(outline_width);
            for has_keyboard in [true, false] {
                surface.has_keyboard = has_keyboard;
                let (_, shapes) = surface.frame(vec![], |ui| show_focused_toast(ui, &entry));

                let shown = rects(&shapes).into_iter().find(|shape| shape.rect == ring);
                let color = shown.map(|shape| shape.stroke.color);
                let expected = has_keyboard.then(|| self::color(Base::Light, Role::AccentBorder));
                assert_eq!(color, expected);
            }
        }
    }

    #[test]
    fn given_critical_notification_when_shown_then_only_the_toast_tells_that_it_stays() {
        let entry = entry(critical("x"));
        for (kind, expected) in [
            (CardKind::Toast, "Notes · stays until closed"),
            (CardKind::ListRow, "Notes · now"),
        ] {
            let surface = light_surface();
            let (_, shapes) = surface.frame(vec![], |ui| show_card(ui, &entry, kind).choice);

            let texts = painted_texts(&shapes);
            let has_text = texts.iter().any(|painted| painted.text == expected);
            assert!(has_text, "{texts:?}");
        }
    }

    #[test]
    fn given_age_when_next_full_minute_calculated_then_seconds_until_it() {
        let arrived_at = SystemTime::UNIX_EPOCH;
        for (age_seconds, expected_seconds) in [(0, 60), (59, 1), (60, 60), (125, 55)] {
            let clock = Clock {
                now: arrived_at + Duration::from_secs(age_seconds),
                ..CLOCK
            };
            let time = clock.time_until_next_full_minute_of_age(arrived_at);
            assert_eq!(time, Duration::from_secs(expected_seconds), "{age_seconds}");
        }
    }

    #[test]
    fn given_arrival_after_now_when_next_full_minute_calculated_then_60_seconds() {
        let arrived_at = CLOCK.now + Duration::from_secs(9);

        let time = CLOCK.time_until_next_full_minute_of_age(arrived_at);

        assert_eq!(time, Duration::from_secs(60));
    }

    #[test]
    fn given_long_texts_when_shown_then_cut_before_the_buttons() {
        let long = "word ".repeat(50);
        let entry = entry(Notification {
            title: long.clone(),
            text: long.clone(),
            action_label: Some(long),
            ..notification("")
        });
        let surface = surface_with_focused_toast(&entry);

        let (_, shapes) = surface.frame(vec![], |ui| show_focused_toast(ui, &entry));

        let cut_texts: Vec<_> = painted_texts(&shapes)
            .into_iter()
            .filter(|painted| painted.text.ends_with('…'))
            .collect();
        let [_action_label, title, text] = cut_texts.as_slice() else {
            panic!("{cut_texts:?}");
        };
        let (gap, close_button_left, action_button_left) = (8.0, 322.0, SIZE.x / 2.0);
        assert!(title.rect.right() <= close_button_left - gap);
        assert!(text.rect.right() <= action_button_left - gap);
    }

    #[test]
    fn given_mouse_when_released_then_choice_of_the_part_below_the_cursor() {
        let entry = entry(notification("x"));
        let (body, action) = (pos2(100.0, 40.0), pos2(300.0, 60.0));
        let (close, corner_of_close) = (pos2(336.0, 20.0), pos2(323.0, 7.0));
        let outside = pos2(-10.0, -10.0);
        for (press, release, expected) in [
            (body, body, Some(Choice::OpenSource)),
            (corner_of_close, corner_of_close, Some(Choice::Close)),
            (close, close, Some(Choice::Close)),
            (action, action, Some(Choice::StartAction)),
            (body, outside, None),
            (action, body, None),
        ] {
            let surface = surface_with_focused_toast(&entry);
            let choice = surface.drag(press, release, |ui| show_focused_toast(ui, &entry));
            assert_eq!(choice, expected, "{press:?} {release:?}");
        }
    }

    #[test]
    fn given_no_action_when_its_place_released_then_open_source() {
        let entry = entry(Notification {
            action_label: None,
            ..notification("x")
        });
        let surface = surface_with_focused_toast(&entry);
        let action = pos2(300.0, 60.0);

        let choice = surface.drag(action, action, |ui| show_focused_toast(ui, &entry));

        assert_eq!(choice, Some(Choice::OpenSource));
    }

    #[test]
    fn given_focus_when_key_pressed_then_enter_starts_the_action_and_space_opens() {
        let without_action = Notification {
            action_label: None,
            ..notification("x")
        };
        for (entry, key, expected) in [
            (
                entry(notification("x")),
                Key::Enter,
                Some(Choice::StartAction),
            ),
            (
                entry(notification("x")),
                Key::Space,
                Some(Choice::OpenSource),
            ),
            (entry(without_action), Key::Enter, Some(Choice::OpenSource)),
            (
                entry_with_ended_connection(notification("x")),
                Key::Enter,
                None,
            ),
        ] {
            let surface = surface_with_focused_toast(&entry);
            let choice = surface.press_key(key, |ui| show_focused_toast(ui, &entry));
            assert_eq!(choice, expected, "{key:?}");
        }
    }

    #[test]
    fn given_tab_when_pressed_then_close_button_and_action_button_get_the_focus() {
        let entry = entry(notification("x"));
        let surface = surface_with_focused_toast(&entry);
        let mut show = |ui: &mut Ui| show_focused_toast(ui, &entry);

        surface.press_key(Key::Tab, &mut show);
        assert_eq!(
            surface.press_key(Key::Space, &mut show),
            Some(Choice::Close)
        );
        surface.press_key(Key::Tab, &mut show);
        assert_eq!(
            surface.press_key(Key::Space, &mut show),
            Some(Choice::StartAction)
        );
    }

    #[test]
    fn given_focus_on_the_close_button_when_enter_pressed_then_action_starts() {
        let entry = entry(notification("x"));
        let surface = surface_with_focused_toast(&entry);
        let mut show = |ui: &mut Ui| show_focused_toast(ui, &entry);
        surface.press_key(Key::Tab, &mut show);

        let choice = surface.press_key(Key::Enter, &mut show);

        assert_eq!(choice, Some(Choice::StartAction));
    }

    #[test]
    fn given_ended_connection_when_action_pressed_then_nothing() {
        let entry = entry_with_ended_connection(notification("x"));
        let (body, action) = (pos2(100.0, 40.0), pos2(300.0, 60.0));
        for kind in [CardKind::Toast, CardKind::ListRow] {
            for (press, release) in [(action, action), (action, body), (body, action)] {
                let surface = light_surface();
                let choice = surface.drag(press, release, |ui| show_card(ui, &entry, kind).choice);
                assert_eq!(choice, None, "{kind:?} {press:?} {release:?}");
            }
        }
    }

    #[test]
    fn given_ended_connection_when_tab_pressed_then_no_stop_at_the_action_button() {
        let entry = entry_with_ended_connection(notification("x"));
        let surface = surface_with_focused_toast(&entry);
        let mut show = |ui: &mut Ui| show_focused_toast(ui, &entry);

        surface.press_key(Key::Tab, &mut show);
        assert_eq!(
            surface.press_key(Key::Space, &mut show),
            Some(Choice::Close)
        );
        surface.press_key(Key::Tab, &mut show);
        assert_eq!(
            surface.press_key(Key::Space, &mut show),
            Some(Choice::OpenSource)
        );
    }

    fn assert_icon_at(
        left_top: Pos2,
        icon: Icon,
        role: Role,
        surface: &Surface,
        painted: &[Shape],
    ) {
        let place = Rect::from_min_size(left_top, Vec2::splat(16.0));
        let (_, icon_shapes) = surface.frame(vec![], |ui| {
            icons::paint(ui.painter(), place, icon, style::color(ui.ctx(), role));
            None::<()>
        });
        assert!(!icon_shapes.is_empty());
        let has_icon = painted
            .windows(icon_shapes.len())
            .any(|shapes| shapes == icon_shapes);
        assert!(has_icon, "{icon:?} {role:?}");
    }

    #[test]
    fn given_each_kind_when_shown_then_its_icon_and_the_close_icon_of_the_design() {
        for (kind, icon, role) in [
            (NotificationKind::Danger, Icon::Danger, Role::DangerText),
            (NotificationKind::Warning, Icon::Warning, Role::WarningText),
            (NotificationKind::Success, Icon::Success, Role::SuccessText),
            (NotificationKind::Info, Icon::Info, Role::InfoText),
            (NotificationKind::MessageFromPerson, Icon::Mail, Role::Text),
        ] {
            let entry = entry(Notification {
                kind,
                ..notification("x")
            });
            let surface = surface_with_focused_toast(&entry);

            let (_, shapes) = surface.frame(vec![], |ui| show_focused_toast(ui, &entry));

            let (status_place, close_place) = (pos2(12.0, 14.0), pos2(328.0, 12.0));
            assert_icon_at(status_place, icon, role, &surface, &shapes);
            assert_icon_at(close_place, Icon::Close, Role::TextMuted, &surface, &shapes);
        }
    }
}
