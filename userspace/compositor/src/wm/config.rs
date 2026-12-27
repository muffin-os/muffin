use std::time::Duration;

use compositor_cursor::sprite::CursorColors;
use muffin_settings::{Choice, Settings, ShortcutTable};
use muffin_theme::{Focus, Length, Role, Theme};
use muffin_ui::style::Appearance;
use muffin_ui::theme_source::ThemeSource;
use muffin_wm::controller::WindowSettings;
use muffin_wm::layout::Spacing;

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    appearance: Appearance,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            appearance: Appearance {
                settings: Settings::default(),
                theme: Theme::default(),
            },
        }
    }
}

impl Config {
    /// See [`ThemeSource::load`].
    #[must_use]
    pub fn load() -> Self {
        Self {
            appearance: ThemeSource::system().load(),
        }
    }

    #[must_use]
    pub fn appearance(&self) -> &Appearance {
        &self.appearance
    }

    #[must_use]
    pub fn shortcuts(&self) -> &ShortcutTable {
        &self.appearance.settings.shortcuts
    }

    #[must_use]
    pub fn keyboard_layout_name(&self) -> &'static str {
        self.appearance.settings.keyboard_layout.id()
    }

    #[must_use]
    pub fn window_settings(&self) -> WindowSettings {
        WindowSettings {
            tiling: self.appearance.settings.tiling_layout,
            focus_mode: self.appearance.settings.focus_mode,
            spacing: Spacing {
                gap: self.appearance.display_pixels(Length::GapWindow),
                border: self.window_border_px(),
            },
            scale: self.scale(),
        }
    }

    #[must_use]
    pub fn window_border_px(&self) -> u32 {
        self.appearance.display_pixels(Length::LineWindow)
    }

    #[must_use]
    pub fn window_fade_time(&self) -> Duration {
        self.appearance.times().fade
    }

    /// Returns the color of the outline that shows the place for a dragged window, as an
    /// opaque `0xAARRGGBB` pixel.
    #[must_use]
    pub fn drop_outline_color(&self) -> u32 {
        self.color(Role::AccentBorder)
    }

    #[must_use]
    pub fn desktop_argb(&self) -> u32 {
        self.argb(Role::Desktop)
    }

    #[must_use]
    pub fn cursor_colors(&self) -> CursorColors {
        CursorColors {
            fill_argb: self.argb(Role::CursorFill),
            outline_argb: self.argb(Role::CursorOutline),
            accent_argb: self.argb(Role::Accent),
        }
    }

    /// Returns the factor from the size of the cursor in the design to its size on the screen.
    #[must_use]
    pub fn cursor_scale(&self) -> f32 {
        let side = |theme: &Theme| f32::from(theme.length(Length::SizeCursor));
        self.scale() * side(&self.appearance.theme) / side(&Theme::default())
    }

    pub(crate) fn scale(&self) -> f32 {
        self.appearance.scale().factor()
    }

    fn argb(&self, role: Role) -> u32 {
        self.appearance
            .theme
            .color(role, Focus::Focused)
            .to_opaque_argb()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;
    use std::{env, fs};

    use compositor_frame::FrameSizes;
    use gfx::api::Rect;
    use libinput::Keyboard;
    use muffin_settings::{FocusMode, KeyboardLayout, Scale, TilingLayout};
    use muffin_theme::Base;

    use super::*;

    pub(crate) fn load(test_name: &str, settings_yaml: &str, mine_yaml: &str) -> Config {
        let directory = PathBuf::from(env::var_os("TEST_TMPDIR").unwrap()).join(test_name);
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join("settings.yaml"), settings_yaml).unwrap();
        fs::write(directory.join("mine.yaml"), mine_yaml).unwrap();
        Config {
            appearance: ThemeSource::new(directory.join("settings.yaml"), directory).load(),
        }
    }

    #[test]
    fn a_system_without_files_has_the_values_of_the_design() {
        let config = Config {
            appearance: ThemeSource::new("/nonexistent/s", "/nonexistent").load(),
        };
        assert_eq!(config, Config::default());
        assert_eq!(
            config.window_settings(),
            WindowSettings {
                tiling: TilingLayout::Dwindle,
                focus_mode: FocusMode::Press,
                spacing: Spacing { gap: 4, border: 2 },
                scale: 1.0,
            }
        );
        assert_eq!(config.window_fade_time(), Duration::from_millis(80));
        assert_eq!(config.cursor_scale(), 1.0);
    }

    #[test]
    fn the_scales_of_the_user_and_of_the_theme_multiply_all_sizes() {
        let config = load(
            "scale",
            "theme: mine\nscale: 150\nwindow.layout: column\nwindow.focus: pointer\n",
            "name: Mine\nbase: dark\ntokens: { scale: 2, gap.window: 6, size.cursor: 30 }\n",
        );
        assert_eq!(
            config.window_settings(),
            WindowSettings {
                tiling: TilingLayout::Column,
                focus_mode: FocusMode::Pointer,
                spacing: Spacing { gap: 18, border: 6 },
                scale: 3.0,
            }
        );
        assert_eq!(config.cursor_scale(), 4.5);
        let desktop = Theme::built_in(Base::Dark).color(Role::Desktop, Focus::Focused);
        assert_eq!(config.desktop_argb(), desktop.to_opaque_argb());
    }

    #[test]
    fn the_layout_and_the_drawn_frame_have_the_same_border() {
        let tile = Rect {
            x: 0,
            y: 0,
            width: 400,
            height: 400,
        };
        for &setting in Scale::ALL {
            for token in muffin_theme::Scale::ALL {
                for line in 0..=4 {
                    let theme = format!(
                        "name: Mine\nbase: light\ntokens: {{ scale: {}, line.window: {line} }}\n",
                        token.name()
                    );
                    let config = Config {
                        appearance: Appearance {
                            settings: Settings {
                                scale: setting,
                                ..Settings::default()
                            },
                            theme: Theme::from_yaml(&theme).unwrap(),
                        },
                    };
                    let sizes = FrameSizes::new(config.appearance());
                    assert_eq!(
                        sizes.content(tile).x,
                        config.window_border_px(),
                        "{line} px at {setting:?} and {token:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn reduced_motion_removes_the_fade() {
        let config = load("motion", "motion.reduce: true\n", "");
        assert_eq!(config.window_fade_time(), Duration::ZERO);
    }

    #[test]
    fn a_refused_theme_gives_its_base_and_an_unreadable_theme_gives_the_light_theme() {
        let theme = |name, theme| load(name, "theme: mine\n", theme).appearance.theme;
        let refused = "name: x\nbase: dark\ntokens: { time.fade: 200 }\n";
        assert_eq!(theme("refused", refused), Theme::built_in(Base::Dark));
        assert_eq!(
            theme("malformed", "name: [\n"),
            Theme::built_in(Base::Light)
        );
        let absent = load("absent", "theme: other\n", "").appearance.theme;
        assert_eq!(absent, Theme::built_in(Base::Light));
    }

    #[test]
    fn the_keyboard_has_each_layout_of_the_settings() {
        for layout in KeyboardLayout::ALL {
            assert_eq!(Keyboard::new().set_layout(layout.id()), Ok(()));
        }
    }
}
