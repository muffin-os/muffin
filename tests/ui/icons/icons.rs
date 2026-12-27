use icon_drawings::widget_name;
use muffin_theme::{Base, Role, Scale, Theme};
use muffin_ui::icons::Icon;
use test_look::{Look, Screen};
use test_support::host_env;
use test_support::screen::{DEFAULT_TOLERANCE, Rect, Rgb};
use test_support::ui::UiRun;
use test_support::vnc::Image;

const THEME: &str = env!("ICONS_THEME");

const SCALES: [Scale; 2] = [Scale::Percent100, Scale::Percent200];

const EMPTY_MARGIN_DESIGN_WIDTH: u16 = 1;

struct Drawing {
    icon: Icon,
    scale: Scale,
    square: Rect,
}

fn run_demo() -> Result<(Vec<Drawing>, Image), String> {
    UiRun::new(THEME, host_env!()).run(|ui| {
        ui.wait_for("icons: ready")?;
        ui.park_pointer()?;
        let image = ui.shot(&format!("icons-{THEME}"))?;
        let mut drawings = Vec::new();
        for icon in Icon::ALL {
            for scale in SCALES {
                let square = ui.widget(&widget_name(icon, scale))?;
                drawings.push(Drawing {
                    icon,
                    scale,
                    square,
                });
            }
        }
        Ok((drawings, image))
    })
}

fn is_mix_of(color: Rgb, back: Rgb, ink: Rgb) -> bool {
    let [color, back, ink] = [color, back, ink].map(|rgb| rgb.map(f32::from));
    let contrast = |channel: usize| (ink[channel] - back[channel]).abs();
    // The channel with the most contrast gives the most exact share of ink.
    let mut channel = 0;
    for other in 1..3 {
        if contrast(other) > contrast(channel) {
            channel = other;
        }
    }
    let share = (color[channel] - back[channel]) / (ink[channel] - back[channel]);
    let share = share.clamp(0.0, 1.0);
    (0..3).all(|channel| {
        let mix = back[channel] + share * (ink[channel] - back[channel]);
        (color[channel] - mix).abs() <= f32::from(DEFAULT_TOLERANCE)
    })
}

impl Drawing {
    fn check(&self, image: &Image, theme: &Theme) -> Result<(), String> {
        let square = self.square;
        let look = Look::new(theme.clone()).with_scale(self.scale);
        look.check_icon_size(square)?;

        let screen = Screen::new(image, &look);
        let margin_width = look.pixels(EMPTY_MARGIN_DESIGN_WIDTH);
        screen
            .check_border(square, margin_width, Role::Surface)
            .map_err(|e| format!("the margin is not empty: {e}"))?;
        let (back, ink) = (look.color(Role::Surface), look.color(Role::Text));
        for point in square.points_by_row() {
            let color = screen
                .probe
                .color_at(point)
                .ok_or("the icon is not fully on the screen")?;
            // The edge of a diagonal line or of a circle covers a pixel only in part.
            if !is_mix_of(color, back, ink) {
                return Err(format!("pixel {point:?} has the color {color:?}"));
            }
        }
        if screen.pixel_count(square, Role::Text) == 0 {
            return Err("no pixel has the full text color".to_owned());
        }
        Ok(())
    }
}

#[test]
fn each_icon_has_an_empty_margin_and_only_the_text_color() {
    let theme = Theme::built_in(Base::from_name(THEME).expect("the test has a base theme"));
    let (drawings, image) = run_demo().unwrap_or_else(|e| panic!("{e}"));

    let errors: Vec<_> = drawings
        .iter()
        .filter_map(|drawing| {
            let error = drawing.check(&image, &theme).err()?;
            Some(format!(
                "{:?} at {:?}: {error}",
                drawing.icon, drawing.scale
            ))
        })
        .collect();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}
