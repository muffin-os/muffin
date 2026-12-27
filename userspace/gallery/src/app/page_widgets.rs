use egui::{Context, Rect, Response, Sense, Ui, pos2, vec2};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::app::paragraph;
use muffin_ui::audit::{self, Record};
use muffin_ui::controls::Look;
use muffin_ui::icons::{self, Icon};
use muffin_ui::states::State;
use muffin_ui::writing::TextKind;
use muffin_ui::{probe, style, text};

const MAX_FORM_WIDTH_POINTS: f32 = 320.0;
const STATE_LABEL_WIDTH_POINTS: f32 = 72.0;

pub struct SampleState {
    label: &'static str,
    pub look: Look,
}

impl SampleState {
    const ALL: [Self; 5] = [
        Self::new("Default", State::Default),
        Self::new("Hover", State::Hover),
        Self {
            label: "Focus",
            look: Look::new(State::Default, true),
        },
        Self::new("Pressed", State::Pressed),
        Self::new("Disabled", State::Disabled),
    ];

    const fn new(label: &'static str, state: State) -> Self {
        Self {
            label,
            look: Look::new(state, false),
        }
    }

    pub fn is_disabled(&self) -> bool {
        self.look.state() == State::Disabled
    }

    pub fn probe_picture(&self, ui: &Ui, name: &str, place: Rect) {
        let state = self.label.to_lowercase();
        probe::widget(ui.ctx(), &format!("picture-{name}-{state}"), place);
    }
}

pub fn title(ui: &mut Ui, title: &str) {
    let job = text::job(ui.ctx(), title, TextStyle::Title, Role::Text);
    ui.label(job);
}

pub fn hint(ui: &mut Ui, sentence: &str) {
    let ctx = ui.ctx().clone();
    record_message(&ctx, sentence);
    ui.label(text::job(
        &ctx,
        sentence,
        TextStyle::Caption,
        Role::TextMuted,
    ));
}

pub fn status_message(ui: &mut Ui, probe_name: &str, sentence: &str) {
    record_message(ui.ctx(), sentence);
    let place = paragraph(ui, sentence).rect;
    probe::widget(ui.ctx(), probe_name, place);
}

pub fn error_message(ui: &mut Ui, probe_name: &str, sentence: &str) {
    let ctx = ui.ctx().clone();
    record_message(&ctx, sentence);
    let appearance = style::appearance(&ctx);
    let icon_size = appearance.length(Length::SizeIcon);
    let text_left = icon_size + appearance.length(Length::Space8);
    let mut job = text::job(&ctx, sentence, TextStyle::Caption, Role::DangerText);
    job.wrap.max_width = ui.available_width() - text_left;
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let size = vec2(ui.available_width(), galley.size().y.max(icon_size));
    let (_, place) = ui.allocate_space(size);
    let color = style::color(&ctx, Role::DangerText);
    let icon = Rect::from_min_size(place.min, vec2(icon_size, icon_size));
    icons::paint(ui.painter(), icon, Icon::Danger, color);
    let text_place = place.min + vec2(text_left, 0.0);
    ui.painter().galley(text_place, galley, color);
    probe::widget(&ctx, probe_name, place);
}

fn record_message(ctx: &Context, sentence: &str) {
    audit::record(ctx, || Record::Label {
        kind: TextKind::Message,
        text: sentence.to_owned(),
    });
}

pub fn form_width(ui: &Ui) -> f32 {
    fitted_width(ui, MAX_FORM_WIDTH_POINTS)
}

pub fn fitted_width(ui: &Ui, max_width_points: f32) -> f32 {
    let scale = style::appearance(ui.ctx()).scale();
    scale.round(max_width_points).min(ui.available_width())
}

pub fn state_pictures(ui: &mut Ui, mut add_pictures: impl FnMut(&mut Ui, &SampleState)) {
    title(ui, "States");
    let appearance = style::appearance(ui.ctx());
    let label_size = vec2(
        appearance.scale().round(STATE_LABEL_WIDTH_POINTS),
        appearance.length(Length::SizeRow),
    );
    for state in &SampleState::ALL {
        ui.horizontal(|ui| {
            let (_, place) = ui.allocate_space(label_size);
            paint_label(ui, place, state.label, TextStyle::Caption, Role::TextMuted);
            add_pictures(ui, state);
        });
    }
}

pub fn paint_label(ui: &Ui, place: Rect, label: &str, style: TextStyle, role: Role) {
    let galley = text::cut_end(ui.ctx(), label, style, role, place.width());
    let min = pos2(place.left(), place.center().y - galley.size().y / 2.0);
    ui.painter()
        .galley(min, galley, style::color(ui.ctx(), role));
}

pub fn labeled_area(ui: &mut Ui, probe_name: &str, height: Length, label: &str) -> Response {
    let appearance = style::appearance(ui.ctx());
    let size = vec2(form_width(ui), appearance.length(height));
    let (place, response) = ui.allocate_exact_size(size, Sense::hover());
    let area = appearance.scale().round_rect(place);
    let color = style::color(ui.ctx(), Role::SurfaceSunken);
    ui.painter()
        .rect_filled(area, appearance.corner_radius(), color);
    let label_place = area.shrink2(vec2(appearance.length(Length::Space8), 0.0));
    paint_label(ui, label_place, label, TextStyle::Body, Role::Text);
    probe::widget(ui.ctx(), probe_name, response.rect);
    response
}
