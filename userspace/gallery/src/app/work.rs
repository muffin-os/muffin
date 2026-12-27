use std::time::Duration;

use egui::{Context, Rect, Ui};
use muffin_ui::controls::dialog::RunningCommand;
use muffin_ui::controls::progress_bar::{Progress, ProgressBar, Work};
use muffin_ui::format;

const SAMPLE_WORK_DURATION: Duration = Duration::from_secs(2);
const PROGRESS_STEP: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, Copy)]
pub struct SampleWork {
    work: Work,
}

impl SampleWork {
    pub fn start(ctx: &Context) -> Self {
        Self {
            work: Work::start(ctx),
        }
    }

    pub fn duration_text() -> String {
        format::number_with_unit(SAMPLE_WORK_DURATION.as_secs_f32(), "s")
    }

    fn time_left(&self, ctx: &Context) -> Duration {
        SAMPLE_WORK_DURATION.saturating_sub(self.work.elapsed(ctx))
    }

    pub fn is_complete(&self, ctx: &Context) -> bool {
        self.time_left(ctx).is_zero()
    }

    pub fn request_next_step(&self, ctx: &Context) {
        ctx.request_repaint_after(self.time_left(ctx).min(PROGRESS_STEP));
    }

    fn progress(&self, ctx: &Context, shows_completed_part: bool) -> Progress {
        if shows_completed_part {
            let elapsed = self.work.elapsed(ctx);
            Progress::Known(elapsed.div_duration_f32(SAMPLE_WORK_DURATION))
        } else {
            Progress::Unknown
        }
    }

    pub fn dialog_command<'a>(
        &self,
        ctx: &Context,
        shows_completed_part: bool,
        message: &'a str,
    ) -> RunningCommand<'a> {
        RunningCommand {
            work: self.work,
            progress: self.progress(ctx, shows_completed_part),
            message,
        }
    }
}

#[derive(Default)]
pub struct WordCount {
    running: Option<SampleWork>,
    last_word_count: Option<u32>,
}

impl WordCount {
    pub const fn is_running(&self) -> bool {
        self.running.is_some()
    }

    pub fn start(&mut self, ctx: &Context) {
        self.running = Some(SampleWork::start(ctx));
    }

    pub const fn stop(&mut self) {
        self.running = None;
    }

    pub fn update(&mut self, ctx: &Context, total_word_count: u32) {
        let Some(running) = self.running else {
            return;
        };
        if running.is_complete(ctx) {
            self.running = None;
            self.last_word_count = Some(total_word_count);
            return;
        }
        running.request_next_step(ctx);
        // The progress bar requests this cursor only while the page shows the bar, but the count
        // continues when the user opens a different view.
        running.work.request_progress_cursor_after_delay(ctx);
    }

    /// Returns `None` while no progress bar is visible. Its place then stays free, so that the
    /// contents below it do not move.
    pub fn show_progress_bar(&self, ui: &mut Ui, shows_completed_part: bool) -> Option<Rect> {
        let progress = self.running.map_or(Progress::Unknown, |running| {
            running.progress(ui.ctx(), shows_completed_part)
        });
        let bar = ProgressBar::new("Count", progress);
        let Some(running) = self.running else {
            bar.keep_place_free(ui);
            return None;
        };
        let output = running.work.show(ui, bar)?;
        Some(output.response.rect)
    }

    pub fn status_text(&self) -> String {
        match (self.running, self.last_word_count) {
            (Some(_), _) => "The gallery counts the words.".to_owned(),
            (None, Some(word_count)) => format!("The last count found {word_count} words."),
            (None, None) => "The gallery did not count the words.".to_owned(),
        }
    }
}
