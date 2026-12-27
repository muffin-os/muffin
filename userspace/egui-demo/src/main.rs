//! This program shows an egui demo in a compositor window. The demo has a
//! label, a button with a click counter, a checkbox and a slider. It also has
//! a single-line text field and a scroll area with many rows.
//!
//! Each state change prints one line with the prefix `egui-demo: `, for
//! example `egui-demo: clicks=1` or `egui-demo: text=hi`. The demo also
//! prints the screen rectangle of each widget and the time of the frames.
//! As a result, a test can find a widget and check the input path.

use std::io;
use std::process::exit;

use egui::{CentralPanel, Rect, ScrollArea, Slider, Ui};
use egui_muffin::{App, WindowOptions, WindowRect};

const WIDTH: u32 = 640;
const HEIGHT: u32 = 480;
const SCROLL_ROWS: usize = 200;
/// The demo prints the times of the first frames and then of every
/// `FRAME_REPORT_PERIOD`th frame.
const FIRST_FRAME_REPORTS: u64 = 10;
const FRAME_REPORT_PERIOD: u64 = 10;

/// `Widget` names the widgets whose screen rectangle the demo prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Widget {
    Button,
    Checkbox,
    Slider,
    Text,
    Scroll,
}

impl Widget {
    const ALL: [Self; 5] = [
        Self::Button,
        Self::Checkbox,
        Self::Slider,
        Self::Text,
        Self::Scroll,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Button => "button",
            Self::Checkbox => "checkbox",
            Self::Slider => "slider",
            Self::Text => "text",
            Self::Scroll => "scroll",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct State {
    has_window_focus: bool,
    clicks: u32,
    checked: bool,
    slider: i32,
    text: String,
    text_focus: bool,
    /// This is the first row in the visible part of the scroll area.
    first_row: usize,
}

impl State {
    fn report_changes(&self, before: &State) {
        if self.has_window_focus != before.has_window_focus {
            println!("egui-demo: window_focus={}", self.has_window_focus);
        }
        if self.clicks != before.clicks {
            println!("egui-demo: clicks={}", self.clicks);
        }
        if self.checked != before.checked {
            println!("egui-demo: checked={}", self.checked);
        }
        if self.slider != before.slider {
            println!("egui-demo: slider={}", self.slider);
        }
        if self.text != before.text {
            println!("egui-demo: text={}", self.text);
        }
        if self.text_focus != before.text_focus {
            println!("egui-demo: text_focus={}", self.text_focus);
        }
        if self.first_row != before.first_row {
            println!("egui-demo: first_row={}", self.first_row);
        }
    }
}

struct Demo {
    state: State,
    /// These are the window rectangles of the widgets in the last frame, in `Widget::ALL` order.
    rects: [Rect; 5],
}

impl Demo {
    fn ui(&mut self, ui: &mut Ui) {
        self.state.has_window_focus = ui.input(|input| input.focused);
        CentralPanel::default().show(ui, |ui| {
            ui.heading("egui on Muffin OS");
            ui.label("Click the button, type into the field, scroll the list.");
            let button = ui.button(format!("Clicked {} times", self.state.clicks));
            if button.clicked() {
                self.state.clicks += 1;
            }
            let checkbox = ui.checkbox(&mut self.state.checked, "Check me");
            let slider = ui.add(Slider::new(&mut self.state.slider, 0..=100).text("value"));
            let text = ui.horizontal(|ui| {
                ui.label("Text:");
                ui.text_edit_singleline(&mut self.state.text)
            });
            self.state.text_focus = text.inner.has_focus();
            ui.separator();
            let row_height = ui.text_style_height(&egui::TextStyle::Body);
            let scroll = ScrollArea::vertical()
                .max_height(160.0)
                .auto_shrink(false)
                .show_rows(ui, row_height, SCROLL_ROWS, |ui, rows| {
                    for row in rows {
                        ui.label(format!("Row {} of {SCROLL_ROWS}", row + 1));
                    }
                });
            let spacing = ui.spacing().item_spacing.y;
            self.state.first_row =
                (scroll.state.clamped_offset().y / (row_height + spacing)) as usize;
            self.rects = [
                button.rect,
                checkbox.rect,
                slider.rect,
                text.inner.rect,
                scroll.inner_rect,
            ];
        });
    }
}

/// `report_rects` prints the screen rectangle of each widget, in whole pixels.
fn report_rects(window: WindowRect, rects: &[Rect; 5]) {
    for (widget, rect) in Widget::ALL.iter().zip(rects) {
        let min = window.to_screen(rect.min.round());
        println!(
            "egui-demo: widget {} x={} y={} w={} h={}",
            widget.name(),
            min.x,
            min.y,
            rect.width().round(),
            rect.height().round(),
        );
    }
}

fn run() -> io::Result<()> {
    let mut app = App::open_with(WindowOptions {
        title: "egui demo".to_owned(),
        app_id: "egui-demo".to_owned(),
        icon: "window".to_owned(),
        preferred_width: WIDTH,
        preferred_height: HEIGHT,
    })?;
    let mut window = app.window_rect();
    println!("egui-demo: window {window}");
    let mut demo = Demo {
        state: State {
            has_window_focus: false,
            clicks: 0,
            checked: false,
            slider: 50,
            text: String::new(),
            text_focus: false,
            first_row: 0,
        },
        rects: [Rect::NOTHING; 5],
    };
    let mut is_ready = false;
    for frame in 1.. {
        let (state, rects) = (demo.state.clone(), demo.rects);
        let times = app.next_frame(|ui| demo.ui(ui))?;
        if app.close_requested() {
            return Ok(());
        }
        if frame <= FIRST_FRAME_REPORTS || frame % FRAME_REPORT_PERIOD == 0 {
            println!("egui-demo: frame {frame} {times}");
        }
        demo.state.report_changes(&state);
        let old_window = window;
        window = app.window_rect();
        if window != old_window {
            println!("egui-demo: window {window}");
        }
        if demo.rects != rects || window != old_window {
            report_rects(window, &demo.rects);
        } else if !is_ready {
            // egui can move the widgets in the frames after the first one,
            // so the demo is ready when one frame does not move them.
            is_ready = true;
            println!("egui-demo: ready");
        }
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        println!("egui-demo: FAIL {e}");
        exit(1);
    }
}
