use muffin_theme::{Base, Role};
use test_look::{Look, Screen, check_shot};
use test_support::host_env;
use test_support::ui::{UiRun, UiSession};

struct ExpectedPixel {
    right_of_pointer: i32,
    below_pointer: i32,
    role: Role,
}

impl ExpectedPixel {
    fn screen_point(&self, (x, y): (i32, i32)) -> (i32, i32) {
        (x + self.right_of_pointer, y + self.below_pointer)
    }
}

const fn pixel_at(right_of_pointer: i32, below_pointer: i32, role: Role) -> ExpectedPixel {
    ExpectedPixel {
        right_of_pointer,
        below_pointer,
        role,
    }
}

const fn outline_at(right_of_pointer: i32, below_pointer: i32) -> ExpectedPixel {
    pixel_at(right_of_pointer, below_pointer, Role::CursorOutline)
}

const fn body_at(right_of_pointer: i32, below_pointer: i32) -> ExpectedPixel {
    pixel_at(right_of_pointer, below_pointer, Role::CursorFill)
}

struct Shape {
    name: &'static str,
    pixels: &'static [ExpectedPixel],
}

// Each shape has pixels at the two sides of a horizontal edge and of a vertical edge. Thus a
// shape that is one pixel away from its correct position fails the test.
const SHAPES: [Shape; 8] = [
    Shape {
        name: "arrow",
        pixels: &[
            outline_at(0, 8),
            body_at(1, 8),
            body_at(9, 10),
            outline_at(9, 11),
        ],
    },
    Shape {
        name: "link",
        pixels: &[
            outline_at(-2, 4),
            body_at(-1, 4),
            outline_at(0, 0),
            body_at(0, 1),
        ],
    },
    Shape {
        name: "text",
        pixels: &[
            outline_at(-4, -9),
            body_at(-3, -9),
            outline_at(-3, -10),
            outline_at(-3, 9),
        ],
    },
    Shape {
        name: "resize-horizontal",
        pixels: &[
            outline_at(-5, -2),
            body_at(-6, -2),
            outline_at(0, -2),
            body_at(0, -1),
        ],
    },
    Shape {
        name: "resize-vertical",
        pixels: &[
            outline_at(-2, -5),
            body_at(-2, -6),
            outline_at(-2, 0),
            body_at(-1, 0),
        ],
    },
    Shape {
        name: "move",
        pixels: &[
            outline_at(-2, -4),
            body_at(-1, -4),
            outline_at(-4, -2),
            body_at(-4, -1),
        ],
    },
    Shape {
        name: "not-allowed",
        pixels: &[
            outline_at(-10, 0),
            body_at(-9, 0),
            outline_at(0, -10),
            body_at(0, -9),
            body_at(0, 0),
        ],
    },
    Shape {
        name: "progress",
        pixels: &[
            outline_at(0, 8),
            body_at(1, 8),
            body_at(11, 16),
            body_at(15, 12),
            pixel_at(15, 13, Role::Accent),
        ],
    },
];

impl Shape {
    fn check(&self, screen: &Screen, pointer: (i32, i32)) -> Result<(), String> {
        for pixel in self.pixels {
            screen
                .check_pixel(pixel.screen_point(pointer), pixel.role)
                .map_err(|e| format!("{:?}: {e}", pixel.role))?;
        }
        Ok(())
    }
}

fn check_shape_on_screen(
    ui: &mut UiSession,
    shape: &Shape,
    pointer: (i32, i32),
) -> Result<(), String> {
    let look = Look::built_in(Base::Light);
    let shot_name = format!("cursor-{}", shape.name);
    check_shot(ui, &shot_name, &look, [], |screen, []| {
        shape.check(screen, pointer)
    })
}

#[test]
fn each_shape_shows_its_colors_at_the_pointer() {
    UiRun::new("cursor", host_env!())
        .run(|ui| {
            ui.wait_for("cursor-shapes: ready")?;
            let pointer = ui.widget("window")?.center();
            ui.move_to(pointer)?;
            let [first, others @ ..] = &SHAPES;
            check_shape_on_screen(ui, first, pointer)?;
            for (index, shape) in (1..).zip(others) {
                ui.key("ret")?;
                ui.wait_for(&format!("cursor-shapes: shape {index}"))?;
                check_shape_on_screen(ui, shape, pointer)?;
            }
            Ok(())
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
