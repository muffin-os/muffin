use std::time::SystemTime;

use egui::{Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape, Ui, Vec2};
use muffin_settings::{DateFormat, Scale, Settings};
use muffin_theme::{Base, Theme};
use muffin_ui::runtime;
use muffin_ui::style::{self, Appearance};

use crate::card::Clock;

pub(crate) const CLOCK: Clock = Clock {
    now: SystemTime::UNIX_EPOCH,
    date_format: DateFormat::WeekdayDayMonth,
};

pub(crate) fn appearance(base: Base, scale: Scale) -> Appearance {
    Appearance {
        settings: Settings {
            scale,
            ..Settings::default()
        },
        theme: Theme::built_in(base),
    }
}

pub(crate) struct Surface {
    pub ctx: Context,
    size_points: Vec2,
    pub has_keyboard: bool,
}

impl Surface {
    pub(crate) fn new(appearance: Appearance, size_points: Vec2) -> Self {
        let ctx = Context::default();
        style::apply(&ctx, appearance);
        runtime::prepare_input(&ctx);
        Self {
            ctx,
            size_points,
            has_keyboard: true,
        }
    }

    pub(crate) fn frame<T>(
        &self,
        events: Vec<Event>,
        mut show: impl FnMut(&mut Ui) -> Option<T>,
    ) -> (Option<T>, Vec<Shape>) {
        let size_pixels = self.points_to_pixels(self.size_points);
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size_pixels)),
            focused: self.has_keyboard,
            events,
            ..RawInput::default()
        };
        let mut first_result = None;
        let mut output = self
            .ctx
            .run_ui(input, |ui| first_result = first_result.take().or(show(ui)));
        let shapes = std::mem::take(&mut output.shapes);
        output.drop_without_applying_deltas();
        let shapes = shapes.into_iter().map(|shape| shape.shape).collect();
        (first_result, shapes)
    }

    fn points_to_pixels(&self, points: Vec2) -> Vec2 {
        points * style::appearance(&self.ctx).scale().factor()
    }

    pub(crate) fn press_key<T>(
        &self,
        key: Key,
        mut show: impl FnMut(&mut Ui) -> Option<T>,
    ) -> Option<T> {
        let pressed = self.frame(vec![key_event(key, true)], &mut show).0;
        pressed.or(self.frame(vec![key_event(key, false)], show).0)
    }

    pub(crate) fn drag<T>(
        &self,
        press: Pos2,
        release: Pos2,
        mut show: impl FnMut(&mut Ui) -> Option<T>,
    ) -> Option<T> {
        let [press, release] =
            [press, release].map(|pos| self.points_to_pixels(pos.to_vec2()).to_pos2());
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        [
            Event::PointerMoved(press),
            button(press, true),
            Event::PointerMoved(release),
            button(release, false),
        ]
        .into_iter()
        .filter_map(|event| self.frame(vec![event], &mut show).0)
        .next()
    }
}

pub(crate) fn key_event(key: Key, is_pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: is_pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

#[derive(Debug)]
pub(crate) struct PaintedText {
    pub text: String,
    pub rect: Rect,
}

pub(crate) fn painted_texts(shapes: &[Shape]) -> Vec<PaintedText> {
    shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text(text) => Some(PaintedText {
                // `Galley::text` also has the characters that the galley does not show.
                text: text.galley.rows.iter().map(|row| row.text()).collect(),
                rect: text.galley.rect.translate(text.pos.to_vec2()),
            }),
            _ => None,
        })
        .collect()
}
