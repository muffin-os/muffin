use std::time::{Duration, Instant};

use crate::stack::Opacity;

const FRAME_TIME_AT_60_HZ: Duration = Duration::from_millis(16);

pub struct Fade {
    start: Instant,
    duration: Duration,
    opacity: Opacity,
    next_step: Instant,
}

impl Fade {
    #[must_use]
    pub fn new(start: Instant, duration: Duration) -> Self {
        Self {
            start,
            duration,
            opacity: Opacity(0),
            next_step: start + FRAME_TIME_AT_60_HZ.min(duration),
        }
    }

    #[must_use]
    pub fn elapsed(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.start)
    }

    #[must_use]
    pub fn opacity(&self) -> Opacity {
        self.opacity
    }

    #[must_use]
    pub fn next_step(&self) -> Instant {
        self.next_step
    }

    /// Returns the new opacity, or `None` before [`Fade::next_step`]. The fade is complete when
    /// the opacity is [`Opacity::OPAQUE`].
    pub fn advance(&mut self, now: Instant) -> Option<Opacity> {
        if now < self.next_step {
            return None;
        }
        let elapsed = self.elapsed(now);
        self.opacity = if elapsed >= self.duration {
            Opacity::OPAQUE
        } else {
            // The division rounds down, so the result is less than `u8::MAX`.
            Opacity((elapsed.as_nanos() * u128::from(u8::MAX) / self.duration.as_nanos()) as u8)
        };
        self.next_step = (now + FRAME_TIME_AT_60_HZ).min(self.start + self.duration);
        Some(self.opacity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fade_is_opaque_at_its_end_and_not_before() {
        let start = Instant::now();
        let duration = Duration::from_millis(80);
        let mut fade = Fade::new(start, duration);
        assert_eq!(fade.opacity(), Opacity(0));
        assert_eq!(fade.advance(start), None);

        assert_eq!(fade.advance(start + duration / 2), Some(Opacity(127)));
        let mut last = fade.opacity();
        while fade.next_step() < start + duration {
            let opacity = fade.advance(fade.next_step()).unwrap();
            assert!(opacity.0 > last.0 && !opacity.is_opaque(), "{opacity:?}");
            last = opacity;
        }
        assert_eq!(fade.next_step(), start + duration);
        assert_eq!(fade.advance(start + duration), Some(Opacity::OPAQUE));
    }

    #[test]
    fn a_late_step_completes_the_fade() {
        let start = Instant::now();
        let mut fade = Fade::new(start, Duration::from_millis(80));
        let late = start + Duration::from_secs(1);
        assert_eq!(fade.advance(late), Some(Opacity::OPAQUE));
    }
}
