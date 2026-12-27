use std::num::{NonZeroU32, NonZeroU64};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FirstShare {
    EqualParts { count_after_first: NonZeroU32 },
    Ratio(Ratio),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Ratio {
    first: u32,
    total: NonZeroU32,
}

impl FirstShare {
    pub(super) const HALF: FirstShare = FirstShare::EqualParts {
        count_after_first: NonZeroU32::MIN,
    };

    pub(super) const DEFAULT_LARGE_WINDOW: FirstShare = FirstShare::Ratio(Ratio {
        first: 3,
        total: NonZeroU32::new(5).unwrap(),
    });

    pub(super) fn length(self, extent: u32, gap: u32) -> u32 {
        match self {
            FirstShare::EqualParts { count_after_first } => {
                let gaps = gap.saturating_mul(count_after_first.get());
                extent.saturating_sub(gaps) / count_after_first.saturating_add(1)
            }
            FirstShare::Ratio(Ratio { first, total }) => {
                let space = u64::from(extent.saturating_sub(gap));
                (space * u64::from(first) / NonZeroU64::from(total)) as u32
            }
        }
    }

    pub(super) fn move_end(&mut self, extent: u32, gap: u32, delta: i32) -> i32 {
        let Some(space) = NonZeroU32::new(extent.saturating_sub(gap)) else {
            return 0;
        };
        let first = self.length(extent, gap);
        let second = space.get() - first;
        let saturating_i32 = |length| i32::try_from(length).unwrap_or(i32::MAX);
        let moved = delta.clamp(-saturating_i32(first), saturating_i32(second));
        // The lengths are rounded. For example, two equal parts of one pixel have
        // the lengths 0 and 1. If we make a ratio from these lengths when the gap
        // does not move, the first part stays empty in each larger work area.
        if moved != 0 {
            *self = FirstShare::Ratio(Ratio {
                first: first.saturating_add_signed(moved),
                total: space,
            });
        }
        moved
    }
}
