//! The lines on the serial console that a UI test reads: one line with the
//! position of each widget, and one line when the program is ready.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use egui::{Context, Pos2, Rect, Ui, ViewportId};
use egui_muffin::WindowRect;

const TEST_DISK_MARKER: &str = "/etc/muffin/ui-probe";

/// Without this call, [`widget`] and [`frame_shown`] do nothing. Each line starts
/// with `program`.
pub fn install(ctx: &Context, program: &'static str) {
    ctx.add_plugin(Probe::new(program, is_test_disk()));
}

#[must_use]
pub fn is_test_disk() -> bool {
    Path::new(TEST_DISK_MARKER).exists()
}

/// `rect` is relative to the top left corner of the window or the popup that has the
/// pass now. `name` contains no white space, because a test divides the line there.
/// If two widgets have the same name, the last one gets the line.
pub fn widget(ctx: &Context, name: &str, rect: Rect) {
    ctx.with_plugin(|probe: &mut Probe| {
        let Some(widgets) = &mut probe.widgets_to_print else {
            return;
        };
        let surface = if ctx.viewport_id() == ViewportId::ROOT {
            Surface::Window
        } else {
            let Some(popup) = ctx.input(|input| input.viewport().inner_rect) else {
                return;
            };
            Surface::Popup {
                screen_origin_pixels: popup.min,
            }
        };
        let place = WidgetPlace {
            rect_points: rect,
            surface,
        };
        widgets.this_pass.insert(name.to_owned(), place);
    });
}

/// Call this function after the frame is on the screen, which is when `App::next_frame`
/// returns. After the first frame, the last line is `<program>: ready`.
///
/// A widget gets the line `<program>: widget <name> x=<n> y=<n> w=<n> h=<n>` when it
/// appears and when its position changes. The numbers are screen pixels.
pub fn frame_shown(ctx: &Context, window: WindowRect) {
    let pixels_per_point = ctx.pixels_per_point();
    let lines = ctx.with_plugin(|probe: &mut Probe| probe.take_lines(window, pixels_per_point));
    for line in lines.into_iter().flatten() {
        println!("{line}");
    }
}

/// Prints the line of a widget as [`frame_shown`] does, for a program that does not call
/// [`frame_shown`]. `place` is in screen pixels.
pub fn print_widget(program: &str, name: &str, place: WindowRect) {
    println!("{}", widget_line(program, name, ScreenRect::from(place)));
}

fn widget_line(program: &str, name: &str, rect: ScreenRect) -> String {
    format!("{program}: widget {name} {rect}")
}

struct Probe {
    program: &'static str,
    widgets_to_print: Option<Widgets>,
    has_printed_ready: bool,
}

#[derive(Default)]
struct Widgets {
    this_pass: BTreeMap<String, WidgetPlace>,
    last_shown_frame: BTreeMap<String, ScreenRect>,
}

struct WidgetPlace {
    rect_points: Rect,
    surface: Surface,
}

enum Surface {
    Window,
    Popup { screen_origin_pixels: Pos2 },
}

impl WidgetPlace {
    fn on_screen(&self, window: WindowRect, pixels_per_point: f32) -> ScreenRect {
        let origin_pixels = match self.surface {
            Surface::Window => window.to_screen(Pos2::ZERO),
            Surface::Popup {
                screen_origin_pixels,
            } => screen_origin_pixels,
        };
        // egui rounds each edge when it paints. If we rounded the size, the rectangle
        // could end one pixel beside the painted edge.
        let to_screen_pixels =
            |points: Pos2| origin_pixels + (points * pixels_per_point).round().to_vec2();
        let min = to_screen_pixels(self.rect_points.min);
        let max = to_screen_pixels(self.rect_points.max);
        ScreenRect {
            x: min.x as i32,
            y: min.y as i32,
            width: (max.x - min.x) as i32,
            height: (max.y - min.y) as i32,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ScreenRect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl From<WindowRect> for ScreenRect {
    fn from(place: WindowRect) -> Self {
        Self {
            x: place.x as i32,
            y: place.y as i32,
            width: place.width as i32,
            height: place.height as i32,
        }
    }
}

impl fmt::Display for ScreenRect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            x,
            y,
            width,
            height,
        } = self;
        write!(f, "x={x} y={y} w={width} h={height}")
    }
}

impl Probe {
    fn new(program: &'static str, prints_widgets: bool) -> Self {
        Self {
            program,
            widgets_to_print: prints_widgets.then(Widgets::default),
            has_printed_ready: false,
        }
    }

    fn take_lines(&mut self, window: WindowRect, pixels_per_point: f32) -> Vec<String> {
        let program = self.program;
        let mut lines = Vec::new();
        if let Some(widgets) = &mut self.widgets_to_print {
            let shown: BTreeMap<_, _> = std::mem::take(&mut widgets.this_pass)
                .into_iter()
                .map(|(name, place)| (name, place.on_screen(window, pixels_per_point)))
                .collect();
            for (name, rect) in &shown {
                if widgets.last_shown_frame.get(name) != Some(rect) {
                    lines.push(widget_line(program, name, *rect));
                }
            }
            widgets.last_shown_frame = shown;
        }
        if !self.has_printed_ready {
            self.has_printed_ready = true;
            lines.push(format!("{program}: ready"));
        }
        lines
    }
}

impl egui::Plugin for Probe {
    fn debug_name(&self) -> &'static str {
        "muffin_ui probe"
    }

    fn on_begin_pass(&mut self, ui: &mut Ui) {
        // egui runs the pass of a popup in the middle of the pass of the window. If the
        // popup cleared the widgets, the ones that the window added before the popup
        // would have no line.
        if ui.ctx().viewport_id() != ViewportId::ROOT {
            return;
        }
        // egui can run more than one pass for a frame, and only the last one is on the
        // screen.
        if let Some(widgets) = &mut self.widgets_to_print {
            widgets.this_pass.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::{RawInput, pos2};

    use super::*;

    const WINDOW: WindowRect = WindowRect {
        x: 80,
        y: 60,
        width: 640,
        height: 480,
    };

    fn rect(min_x: f32, min_y: f32, max_x: f32, max_y: f32) -> Rect {
        Rect::from_min_max(pos2(min_x, min_y), pos2(max_x, max_y))
    }

    fn lines_after_frame(ctx: &Context, widgets: &[(&str, Rect)]) -> Vec<String> {
        ctx.run_ui(RawInput::default(), |ui| {
            for (name, rect) in widgets {
                widget(ui.ctx(), name, *rect);
            }
        })
        .drop_without_applying_deltas();
        take_lines(ctx)
    }

    fn take_lines(ctx: &Context) -> Vec<String> {
        ctx.with_plugin(|probe: &mut Probe| probe.take_lines(WINDOW, 2.0))
            .unwrap()
    }

    fn context(prints_widgets: bool) -> Context {
        let ctx = Context::default();
        ctx.add_plugin(Probe::new("app", prints_widgets));
        ctx
    }

    #[test]
    fn given_widgets_when_first_frame_shown_then_screen_pixels_and_ready_as_last_line() {
        let ctx = context(true);

        let lines = lines_after_frame(
            &ctx,
            &[
                ("row", rect(1.0, 2.0, 4.0, 6.0)),
                ("menu", rect(-50.0, 0.3, 0.0, 0.8)),
            ],
        );

        assert_eq!(
            lines,
            [
                "app: widget menu x=-20 y=61 w=100 h=1",
                "app: widget row x=82 y=64 w=6 h=8",
                "app: ready",
            ]
        );
    }

    #[test]
    fn given_shown_widgets_when_next_frames_shown_then_lines_only_for_changes() {
        let ctx = context(true);
        let still = ("still", rect(0.0, 0.0, 1.0, 1.0));
        lines_after_frame(&ctx, &[still, ("moves", rect(0.0, 0.0, 1.0, 1.0))]);

        let moved = lines_after_frame(&ctx, &[still, ("moves", rect(1.0, 0.0, 2.0, 1.0))]);
        let gone = lines_after_frame(&ctx, &[still]);
        let back = lines_after_frame(&ctx, &[still, ("moves", rect(1.0, 0.0, 2.0, 1.0))]);

        assert_eq!(moved, ["app: widget moves x=82 y=60 w=2 h=2"]);
        assert_eq!(gone, Vec::<String>::new());
        assert_eq!(back, moved);
    }

    fn lines_after_frame_with_popup(popup_screen_rect_pixels: Option<Rect>) -> Vec<String> {
        let ctx = context(true);
        ctx.set_embed_viewports(false);
        Context::set_immediate_viewport_renderer(move |ctx, mut viewport| {
            let info = egui::ViewportInfo {
                inner_rect: popup_screen_rect_pixels,
                ..egui::ViewportInfo::default()
            };
            let id = viewport.ids.this;
            let input = RawInput {
                viewport_id: id,
                viewports: std::iter::once((id, info)).collect(),
                ..RawInput::default()
            };
            ctx.run_ui(input, |ui| (viewport.viewport_ui_cb)(ui))
                .drop_without_applying_deltas();
        });

        ctx.run_ui(RawInput::default(), |ui| {
            widget(ui.ctx(), "title", rect(1.0, 2.0, 4.0, 6.0));
            let popup = ViewportId(egui::Id::unique("popup"));
            let builder = egui::ViewportBuilder::default();
            ui.ctx().show_viewport_immediate(popup, builder, |ui, _| {
                widget(ui.ctx(), "item", rect(0.0, 5.0, 10.0, 20.0));
            });
        })
        .drop_without_applying_deltas();
        take_lines(&ctx)
    }

    #[test]
    fn given_widget_in_a_popup_when_frame_shown_then_position_from_the_popup() {
        assert_eq!(
            lines_after_frame_with_popup(Some(rect(300.0, 200.0, 400.0, 300.0))),
            [
                "app: widget item x=300 y=210 w=20 h=30",
                "app: widget title x=82 y=64 w=6 h=8",
                "app: ready",
            ]
        );
    }

    #[test]
    fn given_popup_without_a_place_on_the_screen_when_frame_shown_then_no_line_for_its_widget() {
        assert_eq!(
            lines_after_frame_with_popup(None),
            ["app: widget title x=82 y=64 w=6 h=8", "app: ready"]
        );
    }

    #[test]
    fn given_disk_of_a_user_when_frames_shown_then_only_the_ready_line() {
        let ctx = context(false);
        let widgets = [("row", rect(0.0, 0.0, 1.0, 1.0))];

        assert_eq!(lines_after_frame(&ctx, &widgets), ["app: ready"]);
        assert_eq!(lines_after_frame(&ctx, &widgets), Vec::<String>::new());
    }
}
