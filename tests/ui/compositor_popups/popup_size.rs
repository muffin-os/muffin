use muffin_theme::{Base, Length, Theme};

const MENU_ROW_COUNT: u32 = 4;

fn light_length(length: Length) -> u32 {
    Theme::built_in(Base::Light).length(length).into()
}

fn menu_width() -> u32 {
    light_length(Length::SizeDialogWidth) / 2
}

pub fn menu_size() -> (u32, u32) {
    (menu_width(), MENU_ROW_COUNT * light_length(Length::SizeRow))
}

pub fn tooltip_size() -> (u32, u32) {
    (menu_width(), light_length(Length::SizeTooltip))
}
