use std::mem;

use egui::epaint::RectShape;
use egui::{
    Color32, Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape, Ui,
};
use muffin_settings::Scale;

use crate::style::tests::{appearance_with, context, window_input};

pub(super) fn run_input<T>(
    ctx: &Context,
    input: RawInput,
    mut show: impl FnMut(&mut Ui) -> T,
) -> (T, Vec<Shape>) {
    let mut result = None;
    let mut output = ctx.run_ui(input, |ui| result = Some(show(ui)));
    let shapes = mem::take(&mut output.shapes);
    output.drop_without_applying_deltas();
    let shapes = shapes.into_iter().map(|shape| shape.shape).collect();
    (result.unwrap(), shapes)
}

pub(super) fn run_and_paint<T>(
    ctx: &Context,
    events: Vec<Event>,
    show: impl FnMut(&mut Ui) -> T,
) -> (T, Vec<Shape>) {
    let input = RawInput {
        events,
        ..window_input()
    };
    run_input(ctx, input, show)
}

pub(super) fn run<T>(ctx: &Context, events: Vec<Event>, show: impl FnMut(&mut Ui) -> T) -> T {
    run_and_paint(ctx, events, show).0
}

pub(super) fn painted(ctx: &Context, show: impl FnMut(&mut Ui)) -> Vec<Shape> {
    run_and_paint(ctx, vec![], show).1
}

pub(super) fn mouse(pos: Pos2, is_down: bool) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: is_down,
            modifiers: Modifiers::NONE,
        },
    ]
}

pub(super) fn key(key: Key, is_down: bool, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: is_down,
        repeat: false,
        modifiers,
    }
}

pub(super) fn key_down(key: Key) -> Vec<Event> {
    vec![self::key(key, true, Modifiers::NONE)]
}

pub(super) fn key_up(key: Key) -> Vec<Event> {
    vec![self::key(key, false, Modifiers::NONE)]
}

pub(super) struct PaintedLabel {
    pub rect: Rect,
    pub visible_text: String,
    pub override_color: Option<Color32>,
}

pub(super) fn painted_labels(shapes: &[Shape]) -> impl Iterator<Item = PaintedLabel> {
    shapes.iter().filter_map(|shape| match shape {
        Shape::Text(text) => Some(PaintedLabel {
            rect: Rect::from_min_size(text.pos, text.galley.size()),
            visible_text: text.galley.rows.iter().map(|row| row.text()).collect(),
            override_color: text.override_text_color,
        }),
        _ => None,
    })
}

pub(super) fn first_label(shapes: &[Shape]) -> PaintedLabel {
    painted_labels(shapes)
        .next()
        .expect("the control has a label")
}

pub(super) fn painted_rects(shapes: &[Shape]) -> impl Iterator<Item = &RectShape> {
    shapes.iter().filter_map(|shape| match shape {
        Shape::Rect(rect) => Some(rect),
        _ => None,
    })
}

pub(super) fn assert_near(value: f32, expected: f32, message: &str) {
    assert!(
        (value - expected).abs() < 0.01,
        "{message}: {value} and not {expected}"
    );
}

pub(super) fn context_with_scale(scale: Scale) -> Context {
    let mut appearance = appearance_with("");
    appearance.settings.scale = scale;
    context(appearance)
}
