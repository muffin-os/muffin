use muffin_theme::{Length, Role};
use test_support::check_eq;
use test_support::screen::{Rect, ScreenProbe};
use test_support::ui::UiSession;
use test_support::vnc::Image;

use crate::{ANTIALIASED_TOLERANCE, DIAGONAL_LINE_TOLERANCE, Look};

#[derive(Clone, Copy)]
pub struct Screen<'a> {
    pub probe: ScreenProbe<'a>,
    pub look: &'a Look,
}

impl<'a> Screen<'a> {
    #[must_use]
    pub fn new(image: &'a Image, look: &'a Look) -> Self {
        Self {
            probe: ScreenProbe::new(image),
            look,
        }
    }

    #[must_use]
    pub fn pixel_count(&self, area: Rect, role: Role) -> usize {
        self.probe.count(area, self.look.color(role))
    }

    pub fn check_pixel(&self, point: (i32, i32), role: Role) -> Result<(), String> {
        self.probe.pixel(point, self.look.color(role))
    }

    pub fn check_fill(&self, area: Rect, role: Role) -> Result<(), String> {
        self.probe.fill(area, self.look.color(role))
    }

    pub fn check_desktop(&self, area: Rect, covered: &[Rect]) -> Result<(), String> {
        area.points_by_row()
            .filter(|&point| !covered.iter().any(|rect| rect.contains(point)))
            .try_for_each(|point| {
                let role = self.look.desktop_role_at(point);
                self.check_pixel(point, role)
                    .map_err(|e| format!("desktop, {role:?}: {e}"))
            })
    }

    /// The border is inside `area`.
    pub fn check_border(&self, area: Rect, border_width: u32, role: Role) -> Result<(), String> {
        self.probe.border(area, border_width, self.look.color(role))
    }

    /// The outline is inside `area`.
    pub fn check_outline(&self, area: Rect, role: Role) -> Result<(), String> {
        self.check_border(area, self.look.length(Length::LineWidth), role)
    }

    pub fn check_dashed_line(&self, line: Rect, gap_role: Role) -> Result<(), String> {
        self.probe.dashed_line(line, &self.look.dashes(gap_role))
    }

    /// The outline is inside `area`.
    pub fn check_dashed_outline(&self, area: Rect, gap_role: Role) -> Result<(), String> {
        area.sides(self.look.length(Length::LineWidth))
            .to_array()
            .into_iter()
            .try_for_each(|side| self.check_dashed_line(side, gap_role))
    }

    /// The ring is outside `control`, after a gap that shows `surface`.
    pub fn check_focus_ring(&self, control: Rect, surface: Role) -> Result<(), String> {
        self.check_ring_and_gap(control, Role::AccentBorder, surface)
    }

    pub fn check_no_focus_ring(&self, control: Rect, surface: Role) -> Result<(), String> {
        self.check_ring_and_gap(control, surface, surface)
    }

    /// The ring is inside `control`, for example in a row.
    pub fn check_inner_focus_ring(&self, control: Rect, ring_role: Role) -> Result<(), String> {
        self.check_border(control, self.look.length(Length::LineFocus), ring_role)
    }

    fn check_ring_and_gap(
        &self,
        control: Rect,
        ring_role: Role,
        gap_role: Role,
    ) -> Result<(), String> {
        let ring = self.look.focus_ring_around(control);
        self.check_border(ring, self.look.length(Length::LineFocus), ring_role)?;
        let gap_width = self.look.length(Length::LineFocusGap);
        self.check_border(control.expand(gap_width), gap_width, gap_role)
    }

    pub fn check_key_cap(&self, cap: Rect) -> Result<(), String> {
        check_eq(
            "height of the key cap",
            cap.height,
            self.look.length(Length::SizeKeyCap),
        )?;
        self.check_outline(cap, Role::BorderStrong)?;
        let line_width = self.look.length(Length::LineWidth);
        let inside = cap.shrink(line_width);
        // The first or the last letter can cover a part of the pixel next to it.
        let padding = self.look.length(Length::Space8) - line_width - 1;
        for side in [inside.columns(0..padding), inside.last_columns(padding)] {
            self.check_fill(side, Role::SurfaceSunken)?;
        }
        self.find_ink(inside, Role::Text, DIAGONAL_LINE_TOLERANCE)
            .map(drop)
    }

    /// Use it for the text of a disabled control. The dashes of the control must be outside
    /// `text_area`, because their color is near the color of `Role::TextMuted`.
    pub fn check_no_enabled_text(&self, text_area: Rect) -> Result<(), String> {
        // The antialiased edges of an enabled text also have the color of `Role::TextDisabled`, so
        // a search for that color also finds an enabled text.
        let probe = self.probe.tolerance(ANTIALIASED_TOLERANCE);
        for role in [Role::Text, Role::TextMuted] {
            if probe.count(text_area, self.look.color(role)) > 0 {
                return Err(format!(
                    "the disabled text at {text_area} has the color of {role:?}"
                ));
            }
        }
        Ok(())
    }

    /// Returns the smallest rectangle that contains each pixel of `area` near the color of `role`.
    pub fn find_ink(&self, area: Rect, role: Role, tolerance: u8) -> Result<Rect, String> {
        self.probe
            .tolerance(tolerance)
            .bounding_box(area, self.look.color(role))
            .ok_or_else(|| format!("no pixel of {area} has the color of {role:?}"))
    }
}

/// Captures the screen only one time. If the program can still draw a change, use
/// [`UiSession::shot_when`].
pub fn check_shot<T, const N: usize>(
    ui: &mut UiSession,
    name: &str,
    look: &Look,
    widgets: [&str; N],
    check: impl FnOnce(&Screen, [Rect; N]) -> Result<T, String>,
) -> Result<T, String> {
    let image = ui.shot(name)?;
    // A window can move immediately before the capture, so we read the places after it.
    let places = ui.widgets(widgets)?;
    check(&Screen::new(&image, look), places).map_err(|e| format!("{name}: {e}"))
}
