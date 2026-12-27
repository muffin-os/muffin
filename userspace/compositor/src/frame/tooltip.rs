use std::time::{Duration, Instant};

enum Phase {
    PointerRests { pointer: (u32, u32), since: Instant },
    Visible,
    DismissedUntilPointerLeaves,
}

struct Hover<Id> {
    window: Id,
    phase: Phase,
}

/// The tooltip of a close button appears when the pointer rests on the button. It disappears when
/// the pointer leaves the button or when [`CloseTooltip::dismiss`] hides it.
pub struct CloseTooltip<Id> {
    hover: Option<Hover<Id>>,
}

impl<Id: Copy + Eq> CloseTooltip<Id> {
    #[must_use]
    pub fn new() -> Self {
        Self { hover: None }
    }

    pub fn update(
        &mut self,
        window_with_hovered_button: Option<Id>,
        pointer: (u32, u32),
        now: Instant,
        delay: Duration,
    ) {
        let Some(window) = window_with_hovered_button else {
            self.hover = None;
            return;
        };
        let hover = match &mut self.hover {
            Some(hover) if hover.window == window => hover,
            hover => hover.insert(Hover {
                window,
                phase: Phase::PointerRests {
                    pointer,
                    since: now,
                },
            }),
        };
        if let Phase::PointerRests {
            pointer: resting_pointer,
            since,
        } = &mut hover.phase
        {
            if *resting_pointer != pointer {
                *resting_pointer = pointer;
                *since = now;
            }
            if now >= *since + delay {
                hover.phase = Phase::Visible;
            }
        }
    }

    pub fn dismiss(&mut self) {
        if let Some(hover) = &mut self.hover {
            hover.phase = Phase::DismissedUntilPointerLeaves;
        }
    }

    #[must_use]
    pub fn window_with_visible_tooltip(&self) -> Option<Id> {
        let hover = self.hover.as_ref()?;
        matches!(hover.phase, Phase::Visible).then_some(hover.window)
    }

    /// Returns `None` when no tooltip waits for the end of `delay`.
    #[must_use]
    pub fn appears_at(&self, delay: Duration) -> Option<Instant> {
        match self.hover.as_ref()?.phase {
            Phase::PointerRests { since, .. } => Some(since + delay),
            Phase::Visible | Phase::DismissedUntilPointerLeaves => None,
        }
    }
}

impl<Id: Copy + Eq> Default for CloseTooltip<Id> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DELAY: Duration = Duration::from_millis(300);
    const POSITION: (u32, u32) = (10, 20);

    struct Step {
        time_ms: u64,
        window_with_hovered_button: Option<char>,
        pointer: (u32, u32),
    }

    const fn step(
        time_ms: u64,
        window_with_hovered_button: Option<char>,
        pointer: (u32, u32),
    ) -> Step {
        Step {
            time_ms,
            window_with_hovered_button,
            pointer,
        }
    }

    fn window_with_tooltip_after_each<const N: usize>(steps: [Step; N]) -> [Option<char>; N] {
        let start = Instant::now();
        let mut tooltip = CloseTooltip::new();
        steps.map(|step| {
            let now = start + Duration::from_millis(step.time_ms);
            tooltip.update(step.window_with_hovered_button, step.pointer, now, DELAY);
            tooltip.window_with_visible_tooltip()
        })
    }

    #[test]
    fn the_tooltip_appears_after_the_pointer_rests_and_goes_when_it_leaves() {
        assert_eq!(
            window_with_tooltip_after_each([
                step(0, Some('a'), POSITION),
                step(299, Some('a'), POSITION),
                step(300, Some('a'), POSITION),
                step(302, None, (50, 20)),
                step(303, Some('b'), POSITION),
                step(602, Some('b'), POSITION),
                step(603, Some('b'), POSITION),
            ]),
            [None, None, Some('a'), None, None, None, Some('b')]
        );
    }

    #[test]
    fn a_visible_tooltip_stays_while_the_pointer_moves_on_the_button() {
        assert_eq!(
            window_with_tooltip_after_each([
                step(0, Some('a'), POSITION),
                step(300, Some('a'), POSITION),
                step(301, Some('a'), (11, 20)),
            ]),
            [None, Some('a'), Some('a')]
        );
    }

    #[test]
    fn a_movement_starts_the_time_again() {
        assert_eq!(
            window_with_tooltip_after_each([
                step(0, Some('a'), POSITION),
                step(200, Some('a'), (11, 20)),
                step(499, Some('a'), (11, 20)),
                step(500, Some('a'), (11, 20)),
            ]),
            [None, None, None, Some('a')]
        );
    }

    #[test]
    fn a_dismissed_tooltip_stays_away_until_the_pointer_leaves_the_button() {
        let start = Instant::now();
        let at = |time_ms| start + Duration::from_millis(time_ms);
        let mut tooltip = CloseTooltip::new();
        tooltip.update(Some('a'), POSITION, at(0), DELAY);
        assert_eq!(tooltip.appears_at(DELAY), Some(at(300)));
        tooltip.update(Some('a'), POSITION, at(300), DELAY);
        assert_eq!(tooltip.appears_at(DELAY), None);
        tooltip.dismiss();
        assert_eq!(tooltip.window_with_visible_tooltip(), None);
        tooltip.update(Some('a'), POSITION, at(900), DELAY);
        assert_eq!(tooltip.window_with_visible_tooltip(), None);
        assert_eq!(tooltip.appears_at(DELAY), None);

        tooltip.update(None, (50, 20), at(901), DELAY);
        tooltip.update(Some('a'), POSITION, at(902), DELAY);
        tooltip.update(Some('a'), POSITION, at(1202), DELAY);
        assert_eq!(tooltip.window_with_visible_tooltip(), Some('a'));
    }
}
