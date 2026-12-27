use std::time::Instant;

use egui::{Align2, Id, Key, Rect, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::controls::progress_bar::{Progress, ProgressBar, ProgressBarOutput, Work};
use muffin_ui::controls::scrollbar::{ScrollView, ScrollViewOutput, ScrollbarOutput};
use muffin_ui::controls::slider::{Slider, SliderOutput};
use muffin_ui::format::number_with_unit;
use muffin_ui::{keys, probe, runtime, style};
use test_guest::{
    WindowReport, change_settings, exit_on_error, paint_text, print_audit_records, report_error,
};

const NAME: &str = "range-controls";
const WINDOW: Vec2 = vec2(760.0, 240.0);

const VOLUME: Rect = Rect::from_min_max(pos2(16.0, 40.0), pos2(276.0, 68.0));
const BALANCE: Rect = Rect::from_min_max(pos2(16.0, 96.0), pos2(276.0, 124.0));
const PROGRESS_BARS: Rect = Rect::from_min_max(pos2(16.0, 160.0), pos2(216.0, 200.0));
const LIST: Rect = Rect::from_min_max(pos2(320.0, 40.0), pos2(520.0, 180.0));
const TABLE: Rect = Rect::from_min_max(pos2(552.0, 40.0), pos2(744.0, 180.0));

const ROW_COUNT: u8 = 20;
const TABLE_SIZE: Vec2 = vec2(480.0, 420.0);

struct Demo {
    report: WindowReport,
    volume: u8,
    reported_list_offset: f32,
    timed_work: Option<TimedWork>,
}

struct TimedWork {
    work: Work,
    start: Instant,
    has_reported_delay: bool,
}

impl Demo {
    fn show(&mut self, ui: &mut Ui) {
        self.report.update(ui);
        paint_label_above(ui, "Volume", VOLUME);
        paint_label_above(ui, "Balance", BALANCE);
        paint_label_above(ui, "Notes", LIST);
        paint_label_above(ui, "Table", TABLE);
        self.show_sliders(ui);
        self.show_progress_bars(ui);
        self.show_list(ui);
        show_table(ui);
        if ui.input(|input| input.key_pressed(Key::F5)) {
            let result = change_settings("theme: dark\nmotion.reduce: true\n");
            report_error(NAME, result);
        }
        if ui.input(|input| input.key_pressed(Key::F7)) {
            print_audit_records(NAME, ui.ctx());
        }
    }

    fn show_sliders(&mut self, ui: &mut Ui) {
        let to_text = |percent: u8| number_with_unit(percent, "%");
        let volume = Slider::new("Volume", &mut self.volume, 0..=100, 1)
            .value_text(&to_text)
            .show(&mut part_of_window(ui, VOLUME));
        report_slider("volume", &volume);
        if volume.response.changed() {
            println!("{NAME}: volume={}", self.volume);
        }
        report_focus("volume", ui, volume.response.id);

        let balance = Slider::new("Balance", &mut 40, 0..=100, 1)
            .value_text(&to_text)
            .disabled_reason(Some("No sound device."))
            .show(&mut part_of_window(ui, BALANCE));
        report_slider("balance", &balance);
    }

    fn show_progress_bars(&mut self, ui: &mut Ui) {
        let mut ui = part_of_window(ui, PROGRESS_BARS);
        let known = ProgressBar::new("Copy", Progress::Known(0.4)).show(&mut ui);
        report_progress_bar("known", &known);
        let unknown = ProgressBar::new("Search", Progress::Unknown).show(&mut ui);
        report_progress_bar("unknown", &unknown);

        if ui.input(|input| input.key_pressed(Key::F8)) {
            self.timed_work = Some(TimedWork {
                work: Work::start(ui.ctx()),
                start: Instant::now(),
                has_reported_delay: false,
            });
        }
        if ui.input(|input| input.key_pressed(Key::F9)) {
            self.timed_work = None;
            println!("{NAME}: work ended");
        }
        if let Some(timed) = &mut self.timed_work
            && let Some(bar) = timed
                .work
                .show(&mut ui, ProgressBar::new("Export", Progress::Known(0.5)))
        {
            report_progress_bar("work", &bar);
            if !timed.has_reported_delay {
                timed.has_reported_delay = true;
                let delay = timed.start.elapsed();
                println!("{NAME}: work waited ms={}", delay.as_millis());
            }
        }
    }

    fn show_list(&mut self, ui: &mut Ui) {
        paint_surface_and_outline(ui, LIST);
        let list = ScrollView::vertical("list").show(&mut part_of_window(ui, LIST), |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let row_height = style::appearance(ui.ctx()).length(Length::SizeRow);
            for row in 1..=ROW_COUNT {
                let (_, rect) = ui.allocate_space(vec2(ui.available_width(), row_height));
                paint_body_text(ui, &format!("Row {row}"), rect);
                if row == ROW_COUNT {
                    probe::widget(ui.ctx(), "last-row", rect);
                }
            }
        });
        report_view("list", &list);
        report_focus("list", ui, list.response.id);
        if self.reported_list_offset != list.offset.y {
            self.reported_list_offset = list.offset.y;
            println!("{NAME}: list offset={}", list.offset.y);
        }
    }
}

fn show_table(ui: &mut Ui) {
    paint_surface_and_outline(ui, TABLE);
    let table = ScrollView::both("table").show(&mut part_of_window(ui, TABLE), |ui| {
        let (_, rect) = ui.allocate_space(TABLE_SIZE);
        paint_body_text(ui, "This text is wider than the view that shows it.", rect);
    });
    report_view("table", &table);
    report_focus("table", ui, table.response.id);
}

fn part_of_window(ui: &mut Ui, rect: Rect) -> Ui {
    ui.new_child(UiBuilder::new().max_rect(rect))
}

fn paint_label_above(ui: &Ui, label: &str, part: Rect) {
    let place = Rect::from_min_size(part.min - vec2(8.0, 28.0), vec2(part.width(), 28.0));
    paint_body_text(ui, label, place);
}

fn paint_body_text(ui: &Ui, content: &str, place: Rect) {
    let inside = place.shrink2(vec2(8.0, 4.0));
    let align = Align2::LEFT_TOP;
    paint_text(ui, inside, align, content, TextStyle::Body, Role::Text);
}

fn paint_surface_and_outline(ui: &Ui, view: Rect) {
    let ctx = ui.ctx();
    let line = style::appearance(ctx).length(Length::LineWidth);
    ui.painter().rect(
        view.expand(line),
        0.0,
        style::color(ctx, Role::SurfaceSunken),
        Stroke::new(line, style::color(ctx, Role::Border)),
        StrokeKind::Inside,
    );
}

fn report_slider(name: &str, slider: &SliderOutput) {
    let ctx = &slider.response.ctx;
    probe::widget(ctx, name, slider.response.rect);
    probe::widget(ctx, &format!("{name}-track"), slider.track);
    probe::widget(ctx, &format!("{name}-thumb"), slider.thumb);
    if let Some(text) = slider.value_text {
        probe::widget(ctx, &format!("{name}-text"), text);
    }
}

fn report_progress_bar(name: &str, output: &ProgressBarOutput) {
    let ctx = &output.response.ctx;
    probe::widget(ctx, &format!("progress-{name}"), output.response.rect);
    probe::widget(
        ctx,
        &format!("progress-{name}-filled-part"),
        output.filled_part,
    );
}

fn report_view(name: &str, view: &ScrollViewOutput<()>) {
    let ctx = &view.response.ctx;
    probe::widget(ctx, name, view.response.rect);
    let report = |axis: &str, scrollbar: Option<ScrollbarOutput>| {
        if let Some(scrollbar) = scrollbar {
            probe::widget(ctx, &format!("{name}-{axis}-track"), scrollbar.track);
            probe::widget(ctx, &format!("{name}-{axis}-thumb"), scrollbar.thumb);
        }
    };
    report("vertical", view.vertical);
    report("horizontal", view.horizontal);
}

fn report_focus(name: &str, ui: &Ui, control: Id) {
    if keys::arrival(ui.ctx(), control).is_some() {
        println!("{NAME}: focus {name}");
    }
}

fn main() {
    let mut demo = Demo {
        report: WindowReport::new(NAME),
        volume: 40,
        reported_list_offset: 0.0,
        timed_work: None,
    };
    if let Err(error) = runtime::run(NAME, WINDOW, |ui| demo.show(ui)) {
        println!("{NAME}: FAIL {error}");
        exit(1);
    }
}
