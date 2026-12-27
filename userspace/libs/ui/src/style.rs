use std::mem;
use std::sync::Arc;

use egui::epaint::Shadow;
use egui::style::{
    ImeComposition, KineticScrollStyle, ScrollAnimation, ScrollFadeStyle, ScrollStyle, Selection,
    TextCursorStyle, WidgetVisuals, Widgets,
};
use egui::{
    Color32, Context, CornerRadius, Event, Margin, MouseWheelUnit, RawInput, Stroke, Style, Visuals,
};
use muffin_settings::Settings;
use muffin_theme::{Base, Focus, Length, Role, TextStyle, Theme, Times};

use crate::scale::GlobalScale;
use crate::text;

/// Some settings of the user change the values of the theme, so read a value of the theme through
/// the functions of this type.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Appearance {
    pub settings: Settings,
    pub theme: Theme,
}

impl Appearance {
    #[must_use]
    pub fn scale(&self) -> GlobalScale {
        GlobalScale::new(self.settings.scale, self.theme.scale())
    }

    #[must_use]
    pub fn times(&self) -> Times {
        if self.settings.is_motion_reduced {
            self.theme.times().with_reduced_motion()
        } else {
            self.theme.times()
        }
    }

    /// The value of the theme, rounded with [`GlobalScale::round_line`] for the width of a line and
    /// with [`GlobalScale::round`] for each other length.
    #[must_use]
    pub fn length(&self, length: Length) -> f32 {
        let points = self.theme.length(length);
        if length.is_line_width() {
            self.scale().round_line(points)
        } else {
            self.scale().round(points)
        }
    }

    /// Returns `length` at the scale of the display, rounded to the nearest full pixel.
    #[must_use]
    pub fn display_pixels(&self, length: Length) -> u32 {
        (self.length(length) * self.scale().factor()).round() as u32
    }

    /// The height of one line of text in egui points. It is a full number of
    /// display pixels.
    #[must_use]
    pub fn line_height(&self, style: TextStyle) -> f32 {
        self.scale()
            .round(self.theme.text_metrics(style).line_height)
    }

    /// Compares only the values that change the fonts, the scale, and the style of egui. After a
    /// change of a different setting, [`appearance`] returns the old setting until a call of
    /// [`apply`].
    #[must_use]
    pub fn has_same_style(&self, other: &Self) -> bool {
        self.theme == other.theme
            && self.settings.scale == other.settings.scale
            && self.settings.is_motion_reduced == other.settings.is_motion_reduced
    }

    #[must_use]
    pub fn color(&self, role: Role, focus: Focus) -> Color32 {
        let color = self.theme.color(role, focus);
        Color32::from_rgb(color.red, color.green, color.blue)
    }

    #[must_use]
    pub fn corner_radius(&self) -> CornerRadius {
        let radius = self.theme.length(Length::Radius);
        CornerRadius::same(u8::try_from(radius).unwrap_or(u8::MAX))
    }

    fn margin_side(&self, length: Length) -> i8 {
        i8::try_from(self.theme.length(length)).unwrap_or(i8::MAX)
    }

    const fn egui_theme(&self) -> egui::Theme {
        match self.theme.base() {
            Base::Light => egui::Theme::Light,
            Base::Dark => egui::Theme::Dark,
        }
    }

    fn egui_style(&self, focus: Focus) -> Style {
        let mut style = Style {
            text_styles: text::egui_text_styles(&self.theme),
            animation_time: 0.0,
            scroll_animation: ScrollAnimation::none(),
            visuals: self.visuals(focus),
            ..Style::default()
        };
        #[cfg(debug_assertions)]
        {
            // egui marks each position that is not a multiple of 1/32 point as an error. At a scale
            // of 1.25, the edge of a display pixel is not always at such a multiple.
            style.debug.show_unaligned = false;
        }

        let spacing = &mut style.spacing;
        let gap = self.length(Length::Space8);
        let row = self.length(Length::SizeRow);
        let check = self.length(Length::SizeCheck);
        spacing.item_spacing = egui::Vec2::splat(gap);
        spacing.window_margin = Margin::same(self.margin_side(Length::Space16));
        spacing.menu_margin = Margin::symmetric(0, self.margin_side(Length::Space4));
        spacing.button_padding = egui::vec2(self.length(Length::Space12), 0.0);
        spacing.interact_size = egui::Vec2::splat(row);
        spacing.icon_width = check;
        spacing.icon_width_inner = self.length(Length::Space8);
        spacing.icon_spacing = gap;
        spacing.indent = check + gap;
        spacing.menu_spacing = 0.0;
        spacing.scroll = ScrollStyle {
            bar_width: self.length(Length::SizeScrollbar),
            bar_inner_margin: 0.0,
            bar_outer_margin: 0.0,
            fade: ScrollFadeStyle {
                strength: 0.0,
                size: 0.0,
            },
            kinetic: KineticScrollStyle {
                decay_time: 0.0,
                rubber_band: false,
                ..KineticScrollStyle::default()
            },
            ..ScrollStyle::solid()
        };

        let interaction = &mut style.interaction;
        interaction.tooltip_delay = self.times().tooltip_delay.as_secs_f32();
        // egui makes each target of the mouse larger by this radius, but the design gives the full
        // size of each target.
        interaction.interact_radius = 0.0;
        interaction.selectable_labels = false;
        style
    }

    fn visuals(&self, focus: Focus) -> Visuals {
        let color = |role| self.color(role, focus);
        let line = |role| Stroke::new(self.length(Length::LineWidth), color(role));
        let corner_radius = self.corner_radius();
        let widget = |fill, outline, text| WidgetVisuals {
            bg_fill: color(fill),
            weak_bg_fill: color(fill),
            bg_stroke: line(outline),
            corner_radius,
            fg_stroke: line(text),
            expansion: 0.0,
        };
        let caret = Stroke::new(self.length(Length::Space2), color(Role::AccentBorder));
        let half_blink_period = self
            .times()
            .caret_blink_period
            .map(|period| (period.duration() / 2).as_secs_f32());

        Visuals {
            weak_text_color: Some(color(Role::TextMuted)),
            widgets: Widgets {
                noninteractive: widget(Role::Surface, Role::Border, Role::Text),
                inactive: widget(Role::Fill, Role::BorderStrong, Role::Text),
                hovered: widget(Role::FillHover, Role::BorderStrong, Role::Text),
                active: widget(Role::FillPressed, Role::BorderStrong, Role::Text),
                open: widget(Role::Accent, Role::AccentBorder, Role::OnAccent),
            },
            selection: Selection {
                bg_fill: color(Role::Selection),
                stroke: line(Role::Text),
            },
            ime_composition: ImeComposition {
                active_underline_stroke: caret,
                inactive_underline_stroke: line(Role::BorderStrong),
                ..ImeComposition::default()
            },
            hyperlink_color: color(Role::Link),
            faint_bg_color: color(Role::SurfaceRaised),
            extreme_bg_color: color(Role::SurfaceSunken),
            code_bg_color: color(Role::SurfaceSunken),
            warn_fg_color: color(Role::WarningText),
            error_fg_color: color(Role::DangerText),
            window_corner_radius: corner_radius,
            window_shadow: Shadow::NONE,
            window_fill: color(Role::SurfaceRaised),
            window_stroke: line(Role::BorderStrong),
            menu_corner_radius: corner_radius,
            panel_fill: color(Role::Surface),
            popup_shadow: Shadow::NONE,
            text_cursor: TextCursorStyle {
                stroke: caret,
                blink: half_blink_period.is_some(),
                on_duration: half_blink_period.unwrap_or_default(),
                off_duration: half_blink_period.unwrap_or_default(),
                ..TextCursorStyle::default()
            },
            // egui makes a disabled widget transparent, but the design has separate colors for a
            // disabled control.
            disabled_alpha: 1.0,
            ..self.egui_theme().default_visuals()
        }
    }
}

/// The next pass of egui draws with `appearance`. A program calls this function before its first
/// pass, because egui gets the fonts of the toolkit only at the start of a pass.
pub fn apply(ctx: &Context, appearance: Appearance) {
    ctx.plugin_or_default::<Toolkit>().lock().next = Arc::new(appearance);
    ctx.request_repaint();
}

/// The appearance of the current pass. If the program did not call [`apply`], this function applies
/// the default appearance and prints one line with `FAIL` on the serial console.
#[must_use]
pub fn appearance(ctx: &Context) -> Arc<Appearance> {
    let toolkit = ctx.plugin_opt::<Toolkit>().unwrap_or_else(|| {
        // Such a program looks correct, although it ignores the theme and the settings of the user.
        // Because of this line, each UI test that searches the console for `FAIL` finds the fault.
        println!("style: FAIL the program draws before it calls `style::apply`");
        apply(ctx, Appearance::default());
        ctx.plugin_or_default()
    });
    toolkit.lock().current()
}

#[must_use]
pub fn color(ctx: &Context, role: Role) -> Color32 {
    appearance(ctx).color(role, window_focus(ctx))
}

#[must_use]
pub fn window_focus(ctx: &Context) -> Focus {
    focus_of_window(ctx.input(|input| input.focused))
}

const fn focus_of_window(is_focused: bool) -> Focus {
    if is_focused {
        Focus::Focused
    } else {
        Focus::Unfocused
    }
}

/// The state of the toolkit in one egui context. It changes the scale
/// and the style only between two passes. Thus one pass never mixes the values of
/// two appearances.
struct Toolkit {
    // egui applies a new style at once, also in the middle of a pass. A new appearance waits here
    // for the next pass, so one pass does not mix the values of two appearances.
    next: Arc<Appearance>,
    in_egui: Option<StyleInEgui>,
}

struct StyleInEgui {
    appearance: Arc<Appearance>,
    focus: Focus,
}

impl Toolkit {
    fn current(&self) -> Arc<Appearance> {
        let current = self.in_egui.as_ref().map(|style| &style.appearance);
        Arc::clone(current.unwrap_or(&self.next))
    }
}

impl egui::Plugin for Toolkit {
    fn debug_name(&self) -> &'static str {
        "muffin_ui"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        if let Some(next) = self.next.take() {
            ctx.options_mut(|options| {
                // `Context::set_zoom_factor` computes the size of the window
                // from the last pass, and that size is wrong for the first
                // pass. Here, `convert_input` gives the correct size.
                options.zoom_factor = next.scale().factor();
                // The user sets the global scale in the settings of the
                // system. Thus a key press must not change the scale of one
                // program.
                options.zoom_with_keyboard = false;
            });
            self.current = next;
            self.style_focus = None;
        }
        if unchanged_style.is_none_or(|style| style.focus != focus) {
            let theme = self.next.egui_theme();
            ctx.set_theme(theme);
            ctx.set_style_of(theme, self.next.egui_style(focus));
            self.in_egui = Some(StyleInEgui {
                appearance: Arc::clone(&self.next),
                focus,
            });
        }

        self.next.scale().convert_input_from_pixels_to_points(input);
        let points_per_line = ctx.options(|options| options.input_options.line_scroll_speed);
        apply_wheel_steps_in_next_frame(&mut input.events, points_per_line);
    }
}

fn set_fonts_and_scale(ctx: &Context, appearance: &Appearance) {
    ctx.set_fonts(fonts::definitions(
        &appearance.theme,
        Path::new(fonts::FONTS_DIR),
    ));
    ctx.options_mut(|options| {
        // `Context::set_zoom_factor` computes the size of the window from the last pass, and that
        // size is wrong for the first pass. The input hook of the toolkit gives the correct size.
        options.zoom_factor = appearance.scale().factor();
        // The global scale is a setting for all programs, so a key press must not change the scale
        // of one program.
        options.zoom_with_keyboard = false;
    });
}

fn apply_wheel_steps_in_next_frame(events: &mut Vec<Event>, points_per_line: f32) {
    // egui spreads a wheel event of 8 points or more over some frames, and it has no option to stop
    // this. Thus we divide each step into smaller parts.
    const MAX_PART_POINTS: f32 = 7.0;
    for event in mem::take(events) {
        match event {
            Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta,
                phase,
                source,
                modifiers,
            } => {
                let delta = delta * points_per_line;
                let part_count = (delta.length() / MAX_PART_POINTS).ceil();
                let part = Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta: delta / part_count,
                    phase,
                    source,
                    modifiers,
                };
                events.extend(std::iter::repeat_n(part, part_count as usize));
            }
            event => events.push(event),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use egui::{Key, Modifiers, Pos2, Rect, ScrollArea, Shape, Vec2, vec2};
    use muffin_settings::Scale;

    use super::*;

    pub(crate) const WINDOW: Vec2 = Vec2::new(640.0, 400.0);

    pub(crate) fn appearance_with(tokens: &str) -> Appearance {
        let yaml = format!("name: x\nbase: light\ntokens: {{ {tokens} }}\n");
        Appearance {
            settings: Settings::default(),
            theme: Theme::from_yaml(&yaml).unwrap(),
        }
    }

    pub(crate) fn context(appearance: Appearance) -> Context {
        let ctx = Context::default();
        apply(&ctx, appearance);
        ctx
    }

    pub(crate) fn key_event(key: Key, pressed: bool, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        }
    }

    pub(crate) fn window_input_with(events: Vec<Event>) -> RawInput {
        RawInput {
            events,
            ..window_input()
        }
    }

    pub(crate) fn window_input() -> RawInput {
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WINDOW)),
            focused: true,
            ..RawInput::default()
        }
    }

    pub(crate) fn frame<T>(
        ctx: &Context,
        input: RawInput,
        mut run_ui: impl FnMut(&mut egui::Ui) -> T,
    ) -> T {
        let mut result_of_last_pass = None;
        ctx.run_ui(input, |ui| result_of_last_pass = Some(run_ui(ui)))
            .drop_without_applying_deltas();
        result_of_last_pass.unwrap()
    }

    pub(crate) fn painted_shapes(
        ctx: &Context,
        input: RawInput,
        run_ui: impl FnMut(&mut egui::Ui),
    ) -> Vec<Shape> {
        let mut output = ctx.run_ui(input, run_ui);
        let shapes = mem::take(&mut output.shapes);
        output.drop_without_applying_deltas();
        shapes.into_iter().map(|clipped| clipped.shape).collect()
    }

    #[test]
    fn given_no_applied_appearance_when_drawn_then_default_appearance_in_each_pass() {
        let ctx = Context::default();
        let default = Appearance::default();
        let surface = default.color(Role::Surface, Focus::Focused);

        assert_eq!(*appearance(&ctx), default);
        let panel_fill = frame(&ctx, window_input(), |ui| {
            assert_eq!(color(ui.ctx(), Role::Surface), surface);
            ui.visuals().panel_fill
        });
        assert_eq!(panel_fill, surface);
        assert_eq!(*appearance(&ctx), default);
    }

    #[test]
    fn given_two_appearances_before_the_first_frame_when_applied_then_the_second_one() {
        let ctx = context(appearance_with(""));
        let mut dark = appearance_with("");
        dark.theme = Theme::built_in(Base::Dark);

        apply(&ctx, dark.clone());

        assert_eq!(*appearance(&ctx), dark);
        let in_first_frame = frame(&ctx, window_input(), |ui| appearance(ui.ctx()));
        assert_eq!(*in_first_frame, dark);
    }

    #[test]
    fn given_scale_when_first_frame_runs_then_window_has_its_size_in_points() {
        let mut appearance = appearance_with("scale: 1.25");
        appearance.settings.scale = Scale::Percent200;
        let ctx = context(appearance);

        let size = frame(&ctx, window_input(), |ui| ui.ctx().content_rect().size());

        assert_eq!(ctx.pixels_per_point(), 2.5);
        assert_eq!(size, WINDOW / 2.5);
    }

    #[test]
    fn given_scale_when_pointer_moves_then_position_is_in_points() {
        let mut appearance = appearance_with("");
        appearance.settings.scale = Scale::Percent200;
        let ctx = context(appearance);
        let mut input = window_input();
        input
            .events
            .push(Event::PointerMoved(Pos2::new(100.0, 50.0)));

        let position = frame(&ctx, input, |ui| {
            ui.input(|input| input.pointer.hover_pos())
        });

        assert_eq!(position, Some(Pos2::new(50.0, 25.0)));
    }

    #[test]
    fn given_theme_when_style_made_then_no_shadow_no_animation_and_radius_of_the_token() {
        for (tokens, radius) in [("", 0), ("radius: 6", 6)] {
            let style = appearance_with(tokens).egui_style(Focus::Focused);

            let visuals = &style.visuals;
            assert_eq!(visuals.window_shadow, Shadow::NONE);
            assert_eq!(visuals.popup_shadow, Shadow::NONE);
            assert_eq!(style.animation_time, 0.0);
            assert_eq!(style.scroll_animation, ScrollAnimation::none());
            let widgets = &visuals.widgets;
            for corner_radius in [
                visuals.window_corner_radius,
                visuals.menu_corner_radius,
                widgets.noninteractive.corner_radius,
                widgets.inactive.corner_radius,
                widgets.hovered.corner_radius,
                widgets.active.corner_radius,
                widgets.open.corner_radius,
            ] {
                assert_eq!(corner_radius, CornerRadius::same(radius));
            }
        }
    }

    #[test]
    fn given_window_without_focus_when_drawn_then_accent_is_gray_in_color_and_style() {
        let appearance = appearance_with("");
        let gray = appearance.color(Role::BorderStrong, Focus::Focused);
        let accent = appearance.color(Role::AccentBorder, Focus::Focused);
        let ctx = context(appearance);

        for (focused, expected) in [(true, accent), (false, gray), (true, accent)] {
            let input = RawInput {
                focused,
                ..window_input()
            };
            let (color, caret) = frame(&ctx, input, |ui| {
                (
                    color(ui.ctx(), Role::AccentBorder),
                    ui.visuals().text_cursor.stroke.color,
                )
            });

            assert_eq!((color, caret), (expected, expected));
        }
    }

    #[test]
    fn given_new_appearance_in_a_frame_when_applied_then_only_the_next_frame_has_it() {
        let ctx = context(appearance_with(""));
        let mut dark = appearance_with("");
        dark.theme = Theme::built_in(Base::Dark);
        dark.settings.scale = Scale::Percent150;
        let look = |ui: &egui::Ui| {
            let ctx = ui.ctx();
            (
                color(ctx, Role::Surface),
                ui.visuals().panel_fill,
                appearance(ctx).scale().factor(),
                ctx.pixels_per_point(),
            )
        };

        let first = frame(&ctx, window_input(), |ui| {
            apply(ui.ctx(), dark.clone());
            look(ui)
        });
        let second = frame(&ctx, window_input(), |ui| look(ui));

        let surface = |base| {
            let appearance = Appearance {
                settings: Settings::default(),
                theme: Theme::built_in(base),
            };
            appearance.color(Role::Surface, Focus::Focused)
        };
        let light = surface(Base::Light);
        assert_eq!(first, (light, light, 1.0, 1.0));
        let dark = surface(Base::Dark);
        assert_eq!(second, (dark, dark, 1.5, 1.5));
    }

    #[test]
    fn given_reduce_motion_when_times_read_then_only_the_delays_stay() {
        let mut appearance = appearance_with("time.caret-blink: 600");
        let blinks = |appearance: &Appearance| {
            let style = appearance.egui_style(Focus::Focused);
            style.visuals.text_cursor.blink
        };

        assert_eq!(appearance.times(), appearance.theme.times());
        assert!(blinks(&appearance));

        appearance.settings.is_motion_reduced = true;

        assert_eq!(
            appearance.times(),
            appearance.theme.times().with_reduced_motion()
        );
        assert!(!blinks(&appearance));
    }

    #[test]
    fn given_wheel_step_when_view_scrolls_then_full_distance_in_the_next_frame() {
        let ctx = context(appearance_with(""));
        let scroll = |input| {
            frame(&ctx, input, |ui| {
                let area = ScrollArea::vertical().show(ui, |ui| {
                    ui.allocate_space(vec2(100.0, 5000.0));
                });
                area.state.clamped_offset().y
            })
        };
        let with_events = |time, events| RawInput {
            time: Some(time),
            events,
            ..window_input()
        };
        let pointer = Event::PointerMoved(Pos2::new(50.0, 50.0));
        assert_eq!(scroll(with_events(1.0, vec![pointer])), 0.0);

        let wheel = Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: vec2(0.0, -3.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        };
        scroll(with_events(1.1, vec![wheel]));
        let offset = scroll(with_events(1.11, vec![]));
        let later = scroll(with_events(1.2, vec![]));

        let step = 3.0 * ctx.options(|options| options.input_options.line_scroll_speed);
        assert!((offset - step).abs() < 0.1, "{offset}, not {step}");
        assert_eq!(later, offset);
    }
}
