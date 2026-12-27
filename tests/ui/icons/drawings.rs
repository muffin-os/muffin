use muffin_theme::Scale;
use muffin_ui::icons::Icon;

#[must_use]
pub fn widget_name(icon: Icon, scale: Scale) -> String {
    format!("{}-{}", icon.name(), scale.name())
}
