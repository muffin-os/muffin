use std::fs;
use std::path::Path;
use std::sync::{Arc, LazyLock};

use egui::epaint::text::{FallbackRequest, FontInsert, Fonts, TextOptions};
use egui::{FontData, FontDefinitions, FontFamily, FontId};
use muffin_theme::{Theme, Typeface, Weight};

/// The directory for the typefaces that a theme names. The name of a file is
/// the name of the typeface without spaces, then `-Regular.ttf` for the weight
/// 400 or `-SemiBold.ttf` for the weight 600, for example
/// `JetBrainsMono-Regular.ttf`.
///
/// The interface typeface needs the two files. The code typeface needs only the
/// file for the weight 400. Without a file for the weight 600, that file also draws
/// the texts of the weight 600. If a necessary file is absent or damaged, an
/// [embedded](EMBEDDED_TYPEFACES) typeface replaces the typeface of the theme.
pub const FONTS_DIR: &str = "/usr/share/fonts";

pub struct EmbeddedTypeface {
    pub family: &'static str,
    /// The SIL Open Font License requires that a user can read this text in each
    /// copy of the fonts.
    pub license: &'static str,
    files: PerWeight<&'static [u8]>,
}

pub static EMBEDDED_TYPEFACES: [EmbeddedTypeface; 2] = [INTER, JETBRAINS_MONO];

pub(crate) const INTER: EmbeddedTypeface = EmbeddedTypeface {
    family: "Inter",
    license: include_str!(env!("INTER_LICENSE")),
    files: PerWeight {
        regular: include_bytes!(env!("INTER_REGULAR")),
        semibold: include_bytes!(env!("INTER_SEMIBOLD")),
    },
};

pub(crate) const JETBRAINS_MONO: EmbeddedTypeface = EmbeddedTypeface {
    family: "JetBrains Mono",
    license: include_str!(env!("JETBRAINS_MONO_LICENSE")),
    files: PerWeight {
        regular: include_bytes!(env!("JETBRAINS_MONO_REGULAR")),
        semibold: include_bytes!(env!("JETBRAINS_MONO_SEMIBOLD")),
    },
};

static UI_SEMIBOLD: LazyLock<FontFamily> = LazyLock::new(|| FontFamily::Name("ui-semibold".into()));
static CODE_SEMIBOLD: LazyLock<FontFamily> =
    LazyLock::new(|| FontFamily::Name("code-semibold".into()));

pub(crate) fn font_id(typeface: Typeface, weight: Weight, size_points: f32) -> FontId {
    FontId::new(size_points, egui_family(typeface, weight))
}

fn egui_family(typeface: Typeface, weight: Weight) -> FontFamily {
    match (typeface, weight) {
        (Typeface::Ui, Weight::Regular) => FontFamily::Proportional,
        (Typeface::Ui, Weight::SemiBold) => UI_SEMIBOLD.clone(),
        (Typeface::Code, Weight::Regular) => FontFamily::Monospace,
        (Typeface::Code, Weight::SemiBold) => CODE_SEMIBOLD.clone(),
    }
}

pub(crate) fn definitions(theme: &Theme, fonts_dir: &Path) -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    let inter = INTER.faces().add_to(&mut fonts, "inter");
    let mono = JETBRAINS_MONO.faces().add_to(&mut fonts, "jetbrains-mono");
    let theme_ui = load_replacement_faces(theme, Typeface::Ui, fonts_dir)
        .map(|faces| faces.add_to(&mut fonts, "theme-ui"));
    let theme_code = load_replacement_faces(theme, Typeface::Code, fonts_dir)
        .map(|faces| faces.add_to(&mut fonts, "theme-code"));

    // Each family ends with the other typeface, because it can have a character
    // that the first typeface does not have.
    let families = [
        (
            egui_family(Typeface::Ui, Weight::Regular),
            theme_ui.as_ref().map(|names| &names.regular),
            [&inter.regular, &mono.regular],
        ),
        (
            egui_family(Typeface::Ui, Weight::SemiBold),
            theme_ui.as_ref().map(|names| &names.semibold),
            [&inter.semibold, &mono.regular],
        ),
        (
            egui_family(Typeface::Code, Weight::Regular),
            theme_code.as_ref().map(|names| &names.regular),
            [&mono.regular, &inter.regular],
        ),
        (
            egui_family(Typeface::Code, Weight::SemiBold),
            theme_code.as_ref().map(|names| &names.semibold),
            [&mono.semibold, &inter.semibold],
        ),
    ];
    for (family, theme_face, embedded_faces) in families {
        let chain = theme_face.into_iter().chain(embedded_faces);
        fonts.families.insert(family, chain.cloned().collect());
    }
    fonts
}

impl EmbeddedTypeface {
    const fn of(typeface: Typeface) -> &'static Self {
        match typeface {
            Typeface::Ui => &INTER,
            Typeface::Code => &JETBRAINS_MONO,
        }
    }

    fn faces(&self) -> PerWeight<FontData> {
        self.files.map(|_, file| FontData::from_static(file))
    }
}

#[derive(Clone, Copy)]
struct PerWeight<T> {
    regular: T,
    semibold: T,
}

impl<T> PerWeight<T> {
    fn map<U>(self, mut convert: impl FnMut(Weight, T) -> U) -> PerWeight<U> {
        PerWeight {
            regular: convert(Weight::Regular, self.regular),
            semibold: convert(Weight::SemiBold, self.semibold),
        }
    }
}

impl PerWeight<FontData> {
    fn load(fonts_dir: &Path, family: &str, typeface: Typeface) -> Result<Self, String> {
        let regular = load_face(fonts_dir, family, Weight::Regular)?;
        let semibold = match (load_face(fonts_dir, family, Weight::SemiBold), typeface) {
            (Err(_), Typeface::Code) => regular.clone(),
            (semibold, _) => semibold?,
        };
        Ok(Self { regular, semibold })
    }

    fn add_to(self, fonts: &mut FontDefinitions, name_prefix: &str) -> PerWeight<String> {
        self.map(|weight, face| {
            let name = format!("{name_prefix}-{}", weight_name(weight));
            fonts.font_data.insert(name.clone(), Arc::new(face));
            name
        })
    }
}

const fn weight_name(weight: Weight) -> &'static str {
    match weight {
        Weight::Regular => "Regular",
        Weight::SemiBold => "SemiBold",
    }
}

fn load_replacement_faces(
    theme: &Theme,
    typeface: Typeface,
    fonts_dir: &Path,
) -> Option<PerWeight<FontData>> {
    let family = theme.font_family(typeface);
    let embedded_family = EmbeddedTypeface::of(typeface).family;
    if family == embedded_family {
        return None;
    }
    PerWeight::load(fonts_dir, family, typeface)
        .inspect_err(|reason| println!("font: {embedded_family} replaces {family}: {reason}"))
        .ok()
}

fn load_face(fonts_dir: &Path, family: &str, weight: Weight) -> Result<FontData, String> {
    let file_name = format!("{}-{}.ttf", family.replace(' ', ""), weight_name(weight));
    let path = fonts_dir.join(file_name);
    let file = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let face = FontData::from_owned(file);
    if can_egui_draw_with(&face) {
        Ok(face)
    } else {
        Err(format!("{}: the file is not a font", path.display()))
    }
}

fn can_egui_draw_with(face: &FontData) -> bool {
    // `Context::set_fonts` does not return an error for a damaged file, and the
    // next frame then panics. A font that a provider gives has no such panic,
    // so we test the font through a provider.
    let face = face.clone();
    let provider =
        move |_: &FallbackRequest<'_>| Some(FontInsert::new("candidate", face.clone(), Vec::new()));
    Fonts::new(TextOptions::default(), FontDefinitions::empty())
        .with_font_providers(vec![Arc::new(provider)])
        .has_glyph(&FontId::default(), 'a')
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::path::PathBuf;

    use super::*;
    use crate::style::tests::appearance_with;

    fn theme_with(tokens: &str) -> Theme {
        appearance_with(tokens).theme
    }

    fn fonts_dir_with(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let directory = PathBuf::from(env::var_os("TEST_TMPDIR").unwrap()).join(name);
        fs::create_dir_all(&directory).unwrap();
        for (file_name, content) in files {
            fs::write(directory.join(file_name), content).unwrap();
        }
        directory
    }

    fn file_of_first_font(fonts: &FontDefinitions, typeface: Typeface, weight: Weight) -> &[u8] {
        let family = egui_family(typeface, weight);
        fonts.font_data[&fonts.families[&family][0]].bytes()
    }

    #[test]
    fn given_built_in_theme_when_fonts_made_then_embedded_typefaces() {
        let fonts = definitions(&Theme::default(), Path::new("/nonexistent"));

        assert!(file_of_first_font(&fonts, Typeface::Ui, Weight::Regular) == INTER.files.regular);
        assert!(file_of_first_font(&fonts, Typeface::Ui, Weight::SemiBold) == INTER.files.semibold);
        assert!(
            file_of_first_font(&fonts, Typeface::Code, Weight::Regular)
                == JETBRAINS_MONO.files.regular
        );
        assert!(
            file_of_first_font(&fonts, Typeface::Code, Weight::SemiBold)
                == JETBRAINS_MONO.files.semibold
        );
    }

    #[test]
    fn given_theme_typeface_with_its_files_when_fonts_made_then_first_in_the_family() {
        let fonts_dir = fonts_dir_with(
            "complete",
            &[
                ("TestFace-Regular.ttf", JETBRAINS_MONO.files.regular),
                ("TestFace-SemiBold.ttf", INTER.files.regular),
            ],
        );

        let fonts = definitions(&theme_with("font.ui: Test Face"), &fonts_dir);

        assert!(
            file_of_first_font(&fonts, Typeface::Ui, Weight::Regular)
                == JETBRAINS_MONO.files.regular
        );
        assert!(file_of_first_font(&fonts, Typeface::Ui, Weight::SemiBold) == INTER.files.regular);
    }

    #[test]
    fn given_code_typeface_without_semibold_file_when_fonts_made_then_regular_file_for_the_two_weights()
     {
        let fonts_dir = fonts_dir_with("code", &[("TestFace-Regular.ttf", INTER.files.regular)]);

        let fonts = definitions(&theme_with("font.code: Test Face"), &fonts_dir);

        assert!(file_of_first_font(&fonts, Typeface::Code, Weight::Regular) == INTER.files.regular);
        assert!(
            file_of_first_font(&fonts, Typeface::Code, Weight::SemiBold) == INTER.files.regular
        );
    }

    #[test]
    fn given_code_typeface_with_two_files_when_fonts_made_then_one_file_for_each_weight() {
        let fonts_dir = fonts_dir_with(
            "code-two-weights",
            &[
                ("TestFace-Regular.ttf", INTER.files.regular),
                ("TestFace-SemiBold.ttf", INTER.files.semibold),
            ],
        );

        let fonts = definitions(&theme_with("font.code: Test Face"), &fonts_dir);

        assert!(file_of_first_font(&fonts, Typeface::Code, Weight::Regular) == INTER.files.regular);
        assert!(
            file_of_first_font(&fonts, Typeface::Code, Weight::SemiBold) == INTER.files.semibold
        );
    }

    #[test]
    fn given_absent_or_damaged_file_when_fonts_made_then_embedded_typeface() {
        let one_weight = fonts_dir_with(
            "one-weight",
            &[("TestFace-Regular.ttf", JETBRAINS_MONO.files.regular)],
        );
        let damaged = fonts_dir_with(
            "damaged",
            &[
                ("TestFace-Regular.ttf", b"not a font"),
                ("TestFace-SemiBold.ttf", INTER.files.semibold),
            ],
        );

        for fonts_dir in [Path::new("/nonexistent"), &one_weight, &damaged] {
            let fonts = definitions(&theme_with("font.ui: Test Face"), fonts_dir);

            assert!(
                file_of_first_font(&fonts, Typeface::Ui, Weight::Regular) == INTER.files.regular
            );
            assert!(
                file_of_first_font(&fonts, Typeface::Ui, Weight::SemiBold) == INTER.files.semibold
            );
        }
    }
}
