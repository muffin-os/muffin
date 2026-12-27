mod drawing;
mod grid;

use egui::{Color32, Painter, Rect};
use grid::Grid;

macro_rules! icons {
    ($($Icon:ident = $name:literal,)+) => {
        /// An icon has the same meaning in all applications.
        /// `docs/design/iconography.md` gives the meanings.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Icon {
            $($Icon,)+
        }

        impl Icon {
            pub const ALL: [Self; [$($name),+].len()] = [$(Self::$Icon),+];

            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$Icon => $name,)+
                }
            }

            #[must_use]
            pub fn from_name(name: &str) -> Option<Self> {
                match name {
                    $($name => Some(Self::$Icon),)+
                    _ => None,
                }
            }

            /// An application selects the icon name of its window. A name that no icon has gives
            /// [`Icon::Window`].
            #[must_use]
            pub fn of_window(icon_name: &str) -> Self {
                Self::from_name(icon_name).unwrap_or(Self::Window)
            }
        }
    };
}

icons! {
    Close = "close",
    Search = "search",
    Check = "check",
    ChevronDown = "chevron-down",
    ChevronRight = "chevron-right",
    Network = "network",
    Volume = "volume",
    Battery = "battery",
    Bell = "bell",
    Keyboard = "keyboard",
    Lock = "lock",
    User = "user",
    Power = "power",
    Terminal = "terminal",
    Folder = "folder",
    Globe = "globe",
    Note = "note",
    Settings = "settings",
    Plus = "plus",
    Minus = "minus",
    Info = "info",
    Success = "success",
    Warning = "warning",
    Danger = "danger",
    Mail = "mail",
    Image = "image",
    ArrowRight = "arrow-right",
    More = "more",
    Eye = "eye",
    Dot = "dot",
    Document = "document",
    Calculator = "calculator",
    Window = "window",
}

pub fn paint(painter: &Painter, square: Rect, icon: Icon, color: Color32) {
    let grid = Grid::new(square, painter.pixels_per_point());
    painter.extend(icon.parts().iter().map(|part| grid.shape(part, color)));
}

#[cfg(test)]
mod tests {
    use egui::epaint::{PathShape, StrokeKind};
    use egui::{Context, Pos2, Shape, Vec2, pos2};
    use muffin_settings::{Choice, Scale};
    use muffin_theme::{Focus, Length, Role};

    use super::*;
    use crate::style;
    use crate::style::tests::{appearance_with, context, painted_shapes, window_input};

    fn shapes_of_icon(ctx: &Context, icon: Icon) -> Vec<Shape> {
        painted_shapes(ctx, window_input(), |ui| {
            let side = style::appearance(ui.ctx()).length(Length::SizeIcon);
            let square_between_pixels = Rect::from_min_size(pos2(10.3, 20.6), Vec2::splat(side));
            let color = style::color(ui.ctx(), Role::Text);
            paint(ui.painter(), square_between_pixels, icon, color);
        })
    }

    fn axis_aligned_line_edges_px(path: &PathShape, scale: f32) -> Vec<[f32; 2]> {
        let next = path.points.iter().cycle().skip(1);
        let line_count = path.points.len() - usize::from(!path.closed);
        let half_width = path.stroke.width / 2.0;
        path.points
            .iter()
            .zip(next)
            .take(line_count)
            .filter_map(|(start, end)| {
                let is_same = |a: f32, b: f32| (a - b).abs() < 1e-3;
                if is_same(start.x, end.x) {
                    Some(start.x)
                } else if is_same(start.y, end.y) {
                    Some(start.y)
                } else {
                    None
                }
            })
            .map(|middle| [middle - half_width, middle + half_width].map(|edge| edge * scale))
            .collect()
    }

    fn is_full_pixel(position: f32) -> bool {
        (position - position.round()).abs() < 1e-2
    }

    #[test]
    fn given_each_scale_when_painted_then_each_straight_line_is_on_the_pixel_grid() {
        for (setting, token) in Scale::ALL.iter().zip(muffin_theme::Scale::ALL) {
            let mut appearance = appearance_with("");
            appearance.settings.scale = *setting;
            let ink = appearance.color(Role::Text, Focus::Focused);
            let ctx = context(appearance);
            let scale = token.factor();
            let line_width = token.line_to_display_pixels(1u16) as f32;

            for icon in Icon::ALL {
                let shapes = shapes_of_icon(&ctx, icon);

                assert!(!shapes.is_empty(), "{icon:?}");
                for shape in shapes {
                    match shape {
                        Shape::Path(path) => {
                            assert_eq!(path.stroke.kind, StrokeKind::Middle);
                            let width = path.stroke.width * scale;
                            assert!((width - line_width).abs() < 1e-3, "{icon:?}: {width}");
                            for edge in axis_aligned_line_edges_px(&path, scale)
                                .into_iter()
                                .flatten()
                            {
                                assert!(is_full_pixel(edge), "{icon:?} at {setting:?}: {edge}");
                            }
                        }
                        Shape::Mesh(mesh) => {
                            for vertex in &mesh.vertices {
                                let Pos2 { x, y } = vertex.pos * scale;
                                assert!(
                                    is_full_pixel(x) && is_full_pixel(y),
                                    "{icon:?} at {setting:?}: ({x},{y})"
                                );
                                assert_eq!(vertex.color, ink);
                            }
                        }
                        other => panic!("{icon:?} has the shape {other:?}"),
                    }
                }
            }
        }
    }

    const NAMES_IN_APPLICATION_FILES: [&str; 33] = [
        "close",
        "search",
        "check",
        "chevron-down",
        "chevron-right",
        "network",
        "volume",
        "battery",
        "bell",
        "keyboard",
        "lock",
        "user",
        "power",
        "terminal",
        "folder",
        "globe",
        "note",
        "settings",
        "plus",
        "minus",
        "info",
        "success",
        "warning",
        "danger",
        "mail",
        "image",
        "arrow-right",
        "more",
        "eye",
        "dot",
        "document",
        "calculator",
        "window",
    ];

    #[test]
    fn given_names_in_application_files_when_looked_up_then_each_icon() {
        assert_eq!(Icon::ALL.map(Icon::name), NAMES_IN_APPLICATION_FILES);
        assert_eq!(
            NAMES_IN_APPLICATION_FILES.map(Icon::from_name),
            Icon::ALL.map(Some)
        );
        assert_eq!(Icon::from_name("Chevron-Down"), None);
    }
}
