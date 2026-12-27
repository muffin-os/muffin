use egui::Rangef;
use muffin_ui::scale::GlobalScale;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Zone {
    Start,
    Center,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zones<T> {
    pub start: T,
    pub center: T,
    pub end: T,
}

impl<T> Zones<T> {
    pub fn map<U>(self, mut f: impl FnMut(T) -> U) -> Zones<U> {
        Zones {
            start: f(self.start),
            center: f(self.center),
            end: f(self.end),
        }
    }

    pub const fn as_ref(&self) -> Zones<&T> {
        Zones {
            start: &self.start,
            center: &self.center,
            end: &self.end,
        }
    }

    pub fn zip<U>(self, other: Zones<U>) -> Zones<(T, U)> {
        Zones {
            start: (self.start, other.start),
            center: (self.center, other.center),
            end: (self.end, other.end),
        }
    }

    pub fn into_entries(self) -> [(Zone, T); 3] {
        [
            (Zone::Start, self.start),
            (Zone::Center, self.center),
            (Zone::End, self.end),
        ]
    }
}

impl Zones<f32> {
    pub fn total_width(self) -> f32 {
        self.start + self.center + self.end
    }

    pub fn places(self, bar_width: f32, scale: GlobalScale) -> Zones<Rangef> {
        let end = Rangef::new((bar_width - self.end).max(0.0), bar_width);
        let start = Rangef::new(0.0, self.start.min(end.min));
        let center_width = self.center.min(end.min - start.max);
        let center_left = scale
            .round((bar_width - center_width) / 2.0)
            .min(end.min - center_width)
            .max(start.max);
        Zones {
            start,
            center: Rangef::new(center_left, center_left + center_width),
            end,
        }
    }
}

#[cfg(test)]
mod tests {
    use muffin_theme::Scale as Token;

    use super::*;

    fn places_in_960_points(widths: Zones<f32>) -> Zones<(f32, f32)> {
        let scale = GlobalScale::new(muffin_settings::Scale::default(), Token::Percent100);
        let places = widths.places(960.0, scale);
        places.map(|place| (place.min, place.max))
    }

    #[test]
    fn given_space_when_placed_then_center_zone_in_the_center_of_the_bar() {
        let widths = Zones {
            start: 200.0,
            center: 160.0,
            end: 300.0,
        };

        assert_eq!(
            places_in_960_points(widths),
            Zones {
                start: (0.0, 200.0),
                center: (400.0, 560.0),
                end: (660.0, 960.0),
            }
        );
    }

    #[test]
    fn given_wide_zone_beside_the_center_when_placed_then_smallest_move() {
        let center_place = |start, center| {
            let widths = Zones {
                start,
                center,
                end: 300.0,
            };
            places_in_960_points(widths).center
        };

        assert_eq!(center_place(200.0, 400.0), (260.0, 660.0));
        assert_eq!(center_place(500.0, 100.0), (500.0, 600.0));
    }

    #[test]
    fn given_too_many_items_when_placed_then_end_zone_keeps_its_width() {
        let widths = Zones {
            start: 800.0,
            center: 100.0,
            end: 300.0,
        };
        assert_eq!(
            places_in_960_points(widths),
            Zones {
                start: (0.0, 660.0),
                center: (660.0, 660.0),
                end: (660.0, 960.0),
            }
        );

        let wider_than_the_bar = Zones {
            end: 1000.0,
            ..widths
        };
        assert_eq!(places_in_960_points(wider_than_the_bar).end, (0.0, 960.0));
    }
}
