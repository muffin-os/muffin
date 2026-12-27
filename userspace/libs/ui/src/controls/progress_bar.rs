//! [`Work`] shows a progress bar only for work that takes longer than the time
//! token `time.progress-delay`.
//!
//! ```ignore
//! if export.is_activated {
//!     work = Some(Work::start(ui.ctx()));
//! }
//! if let Some(work) = &work {
//!     work.show(ui, ProgressBar::new("Export", Progress::Known(0.4)));
//! }
//! ```

use std::time::Duration;

use egui::{Context, Rangef, Rect, Response, Sense, Ui, lerp, vec2};
use muffin_theme::{Length, Role};

use crate::audit::{self, Availability, ControlName, ControlRecord, Record};
use crate::style;

const SEGMENT_JUMP_INTERVAL: Duration = Duration::from_millis(250);
const SEGMENT_POSITION_COUNT: u8 = 4;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Progress {
    /// The completed fraction, from 0 to 1. A smaller value shows as 0, and a larger
    /// value shows as 1. The result of 0 divided by 0 shows as 0.
    Known(f32),
    Unknown,
}

#[derive(Debug, Clone, Copy)]
#[must_use = "`show` adds the progress bar to the window"]
pub struct ProgressBar<'a> {
    label: &'a str,
    progress: Progress,
    width: Option<f32>,
}

#[derive(Debug, Clone)]
pub struct ProgressBarOutput {
    pub response: Response,
    /// For [`Progress::Unknown`], this is the segment that jumps along the bar. With
    /// reduced motion, the segment stays at the start of the bar.
    pub filled_part: Rect,
}

impl<'a> ProgressBar<'a> {
    /// The progress bar does not show `label`, so the program must show that text
    /// itself.
    pub const fn new(label: &'a str, progress: Progress) -> Self {
        Self {
            label,
            progress,
            width: None,
        }
    }

    /// Without this call, the progress bar fills the available width.
    pub const fn width(mut self, points: f32) -> Self {
        self.width = Some(points);
        self
    }

    pub fn show(self, ui: &mut Ui) -> ProgressBarOutput {
        let ctx = ui.ctx().clone();
        let appearance = style::appearance(&ctx);
        let response = self.allocate(ui);
        self.record_for_audit(&ctx);

        let scale = appearance.scale();
        let track = scale.round_rect(response.rect);
        let is_visible = ui.is_rect_visible(track);
        let filled_fractions = match self.progress {
            Progress::Known(fraction) if fraction.is_nan() => Rangef::point(0.0),
            Progress::Known(fraction) => Rangef::new(0.0, fraction.clamp(0.0, 1.0)),
            Progress::Unknown if appearance.settings.is_motion_reduced => segment_fractions(0),
            Progress::Unknown => {
                if is_visible {
                    request_repaint_at_next_jump(&ctx);
                }
                segment_fractions(segment_index(&ctx))
            }
        };
        let x_at = |fraction: f32| lerp(track.x_range(), fraction);
        let filled_part = scale.round_rect(Rect::from_x_y_ranges(
            x_at(filled_fractions.min)..=x_at(filled_fractions.max),
            track.y_range(),
        ));
        if is_visible {
            let radius = appearance.corner_radius();
            let painter = ui.painter();
            painter.rect_filled(track, radius, style::color(&ctx, Role::FillHover));
            painter.rect_filled(filled_part, radius, style::color(&ctx, Role::AccentBorder));
        }
        ProgressBarOutput {
            response,
            filled_part,
        }
    }

    /// Adds only the place of the progress bar, so that the parts below it do not move when
    /// the program shows the progress bar.
    pub fn keep_place_free(&self, ui: &mut Ui) {
        self.allocate(ui);
    }

    fn allocate(&self, ui: &mut Ui) -> Response {
        let height = style::appearance(ui.ctx()).length(Length::SizeProgress);
        let width = self.width.unwrap_or_else(|| ui.available_width());
        ui.allocate_exact_size(vec2(width, height), Sense::hover())
            .1
    }

    fn record_for_audit(&self, ctx: &Context) {
        audit::record(ctx, || {
            Record::Control(ControlRecord {
                name: ControlName::VisibleLabel(self.label.to_owned()),
                availability: Availability::Enabled,
                shortcut: None,
                tooltip: None,
            })
        });
    }
}

fn segment_index(ctx: &Context) -> u8 {
    let jump_count = (time_secs(ctx) / SEGMENT_JUMP_INTERVAL.as_secs_f64()).floor();
    jump_count.rem_euclid(f64::from(SEGMENT_POSITION_COUNT)) as u8
}

fn segment_fractions(segment_index: u8) -> Rangef {
    let count = f32::from(SEGMENT_POSITION_COUNT);
    Rangef::new(
        f32::from(segment_index) / count,
        f32::from(segment_index + 1) / count,
    )
}

fn request_repaint_at_next_jump(ctx: &Context) {
    let interval_secs = SEGMENT_JUMP_INTERVAL.as_secs_f64();
    let secs_to_jump = interval_secs - time_secs(ctx).rem_euclid(interval_secs);
    ctx.request_repaint_after(Duration::from_secs_f64(secs_to_jump));
}

fn time_secs(ctx: &Context) -> f64 {
    ctx.input(|input| input.time)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Work {
    start_time_secs: f64,
}

impl Work {
    #[must_use]
    pub fn start(ctx: &Context) -> Self {
        Self {
            start_time_secs: time_secs(ctx),
        }
    }

    #[must_use]
    pub fn elapsed(&self, ctx: &Context) -> Duration {
        let elapsed_secs = time_secs(ctx) - self.start_time_secs;
        Duration::from_secs_f64(elapsed_secs.max(0.0))
    }

    /// Gives the cursor the shape `progress` above the window after the time
    /// `time.progress-delay`. [`Self::show`] also does this, so a program needs this function
    /// only for work whose progress bar it does not show.
    pub fn request_progress_cursor_after_delay(&self, ctx: &Context) {
        let remaining_delay = self.remaining_delay(ctx);
        if remaining_delay.is_zero() {
            egui_muffin::request_progress_cursor(ctx);
        } else {
            ctx.request_repaint_after(remaining_delay);
        }
    }

    /// Returns `None` until the time `time.progress-delay` passed after
    /// [`Self::start`]. Until then, the place of the progress bar stays free, so
    /// that the parts below it do not move when it appears.
    ///
    /// While the function shows the progress bar, the cursor has the shape `progress`.
    pub fn show(&self, ui: &mut Ui, progress_bar: ProgressBar) -> Option<ProgressBarOutput> {
        self.request_progress_cursor_after_delay(ui.ctx());
        if !self.remaining_delay(ui.ctx()).is_zero() {
            progress_bar.keep_place_free(ui);
            return None;
        }
        Some(progress_bar.show(ui))
    }

    fn remaining_delay(&self, ctx: &Context) -> Duration {
        let delay = style::appearance(ctx).times().progress_delay;
        delay.saturating_sub(self.elapsed(ctx))
    }
}

#[cfg(test)]
mod tests {
    use egui::{Pos2, RawInput, UiBuilder, ViewportId};
    use muffin_theme::Focus;

    use super::super::scrollbar::tests::fills_without_focus;
    use super::*;
    use crate::style::Appearance;
    use crate::style::tests::{appearance_with, context, window_input};

    const PLACE: Rect = Rect::from_min_max(Pos2::new(20.0, 20.0), Pos2::new(120.0, 60.0));

    struct Frame<T> {
        shown: T,
        repaint_delay: Duration,
    }

    fn run_at<T>(ctx: &Context, time_secs: f64, mut show: impl FnMut(&mut Ui) -> T) -> Frame<T> {
        let input = RawInput {
            time: Some(time_secs),
            ..window_input()
        };
        let mut shown = None;
        let output = ctx.run_ui(input, |ui| {
            let mut ui = ui.new_child(UiBuilder::new().max_rect(PLACE));
            shown = Some(show(&mut ui));
        });
        let repaint_delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
        output.drop_without_applying_deltas();
        Frame {
            shown: shown.unwrap(),
            repaint_delay,
        }
    }

    fn context_after_first_frames(appearance: Appearance) -> Context {
        let ctx = context(appearance);
        // egui itself asks for some frames at the start. Their short delay would hide
        // the delay that the progress bar asks for.
        for _ in 0..4 {
            run_at(&ctx, 0.0, |_| {});
        }
        ctx
    }

    fn show_bar(ctx: &Context, time_secs: f64, progress: Progress) -> Frame<ProgressBarOutput> {
        run_at(ctx, time_secs, |ui| {
            ProgressBar::new("Export", progress).show(ui)
        })
    }

    #[test]
    fn given_known_progress_when_shown_then_bar_has_the_completed_part() {
        let ctx = context(appearance_with(""));
        let widths = [0.0, 0.4, 1.0, -1.0, 7.0, f32::NAN].map(|fraction| {
            let bar = show_bar(&ctx, 0.0, Progress::Known(fraction)).shown;
            assert_eq!(bar.response.rect.height(), 4.0);
            assert_eq!(bar.filled_part.left_top(), PLACE.left_top());
            bar.filled_part.width()
        });

        assert_eq!(widths, [0.0, 40.0, 100.0, 0.0, 100.0, 0.0]);
    }

    #[test]
    fn given_window_without_focus_when_shown_then_gray_bar() {
        let ctx = context(appearance_with(""));

        let fills = fills_without_focus(&ctx, vec![], |ui| {
            let mut ui = ui.new_child(UiBuilder::new().max_rect(PLACE));
            ProgressBar::new("Export", Progress::Known(0.4)).show(&mut ui);
        });

        let gray = appearance_with("").color(Role::BorderStrong, Focus::Focused);
        let filled_part = Rect::from_min_size(PLACE.min, vec2(40.0, 4.0));
        assert!(fills.contains(&(filled_part, gray)), "{fills:?}");
    }

    #[test]
    fn given_unknown_progress_when_time_passes_then_segment_jumps_each_250_ms() {
        let ctx = context_after_first_frames(appearance_with(""));

        let places = [1.0, 1.24, 1.25, 1.5, 1.75, 2.0].map(|time_secs| {
            let frame = show_bar(&ctx, time_secs, Progress::Unknown);
            let segment = frame.shown.filled_part;
            assert_eq!(segment.width(), 25.0);
            let delay = frame.repaint_delay;
            assert!(delay <= SEGMENT_JUMP_INTERVAL, "{delay:?}");
            segment.left() - PLACE.left()
        });

        assert_eq!(places, [0.0, 0.0, 25.0, 50.0, 75.0, 0.0]);
    }

    #[test]
    fn given_reduced_motion_when_time_passes_then_segment_stays_and_no_frame() {
        let mut appearance = appearance_with("");
        appearance.settings.is_motion_reduced = true;
        let ctx = context_after_first_frames(appearance);

        for time_secs in [1.0, 1.25, 1.5] {
            let frame = show_bar(&ctx, time_secs, Progress::Unknown);
            let segment = frame.shown.filled_part;
            assert_eq!(segment.x_range(), Rangef::new(20.0, 45.0));
            assert_eq!(frame.repaint_delay, Duration::MAX);
        }
    }

    #[test]
    fn given_work_when_time_passes_then_progress_cursor_after_the_delay() {
        let ctx = context_after_first_frames(appearance_with(""));
        let work = run_at(&ctx, 10.0, |ui| Work::start(ui.ctx())).shown;

        let requests = [10.0, 10.149, 10.151].map(|time_secs| {
            run_at(&ctx, time_secs, |ui| {
                work.show(ui, ProgressBar::new("Export", Progress::Known(0.5)));
            });
            // `egui_muffin` has no public function that reads the request.
            let private_request_id = egui::Id::unique("egui_muffin progress cursor");
            ctx.data(|data| data.get_temp::<bool>(private_request_id))
        });

        assert_eq!(requests, [None, None, Some(true)]);
    }

    #[test]
    fn given_work_when_time_passes_then_progress_bar_after_the_delay() {
        for (tokens, delay_ms) in [("", 150), ("time.progress-delay: 40", 40)] {
            let ctx = context_after_first_frames(appearance_with(tokens));
            let work = run_at(&ctx, 10.0, |ui| Work::start(ui.ctx())).shown;
            let show_after_ms = |elapsed_ms: f64| {
                run_at(&ctx, 10.0 + elapsed_ms / 1000.0, |ui| {
                    let bar = ProgressBar::new("Export", Progress::Known(0.5));
                    let is_shown = work.show(ui, bar).is_some();
                    (is_shown, ui.min_rect().height())
                })
            };

            let first_frame = show_after_ms(0.0);
            assert_eq!(first_frame.shown, (false, 4.0));
            let repaint_delay = first_frame.repaint_delay;
            assert!(
                repaint_delay <= Duration::from_millis(delay_ms),
                "{repaint_delay:?}"
            );
            let delay_ms = delay_ms as f64;
            assert_eq!(show_after_ms(delay_ms - 1.0).shown, (false, 4.0));
            assert_eq!(show_after_ms(delay_ms + 1.0).shown, (true, 4.0));
        }
    }
}
