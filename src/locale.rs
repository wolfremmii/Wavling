//! Texts of the menu in English and Russian.

use crate::settings::Motion;
use crate::visuals::{Background, Growth, Palette, Thickness, Visual};

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Language {
    En,
    Ru,
}

pub struct Text {
    visuals: [&'static str; 4],
    palettes: [&'static str; 12],
    backgrounds: [&'static str; 3],
    thicknesses: [&'static str; 3],
    growths: [&'static str; 3],
    motions: [&'static str; 3],
    pub color: &'static str,
    pub second_color: &'static str,
    pub background: &'static str,
    pub thickness: &'static str,
    pub growth: &'static str,
    pub motion: &'static str,
    pub reset_look: &'static str,
    pub locked: &'static str,
    pub click_through: &'static str,
    pub start_with_windows: &'static str,
    pub delay: &'static str,
    pub no_delay: &'static str,
    pub milliseconds: &'static str,
    pub full_screen: &'static str,
    pub always_on_top: &'static str,
    pub close: &'static str,
    pub no_graphics: &'static str,
}

static ENGLISH: Text = Text {
    visuals: ["Bars", "Wave", "Circle", "Particles"],
    palettes: [
        "Mist",
        "Sage",
        "Rose",
        "Sand",
        "Sky",
        "Lavender",
        "Coral",
        "Snow",
        "Sunset",
        "Ocean",
        "Rainbow",
        "My color…",
    ],
    backgrounds: ["Dark", "Half-transparent", "None"],
    thicknesses: ["Thin", "Normal", "Thick"],
    growths: ["Up from the bottom", "From the middle", "Down from the top"],
    motions: ["Calm", "Normal", "Sharp"],
    color: "Color",
    second_color: "Add a second color…",
    background: "Background",
    thickness: "Lines",
    growth: "Bars grow",
    motion: "Movement",
    reset_look: "Back to the usual look",
    locked: "Lock in place",
    click_through: "Let clicks through (menu: icon near the clock)",
    start_with_windows: "Start with Windows",
    delay: "Delay for wireless headphones",
    no_delay: "None",
    milliseconds: "ms",
    full_screen: "Full screen",
    always_on_top: "Always on top",
    close: "Close",
    no_graphics: "Could not start drawing. Wavling needs a graphics card with OpenGL 3.3; \
        updating its driver may help.",
};

static RUSSIAN: Text = Text {
    visuals: ["Столбики", "Волна", "Круг", "Частицы"],
    palettes: [
        "Туман",
        "Шалфей",
        "Роза",
        "Песок",
        "Небо",
        "Лаванда",
        "Коралл",
        "Снег",
        "Закат",
        "Океан",
        "Радуга",
        "Свой цвет…",
    ],
    backgrounds: ["Тёмный", "Полупрозрачный", "Без фона"],
    thicknesses: ["Тонкие", "Обычные", "Толстые"],
    growths: ["Снизу вверх", "От середины", "Сверху вниз"],
    motions: ["Плавное", "Обычное", "Резкое"],
    color: "Цвет",
    second_color: "Добавить второй цвет…",
    background: "Фон",
    thickness: "Линии",
    growth: "Столбики растут",
    motion: "Движение",
    reset_look: "Вернуть обычный вид",
    locked: "Закрепить на месте",
    click_through: "Пропускать щелчки (меню — значок у часов)",
    start_with_windows: "Запускать вместе с Windows",
    delay: "Задержка для беспроводных наушников",
    no_delay: "Нет",
    milliseconds: "мс",
    full_screen: "Во весь экран",
    always_on_top: "Поверх всех окон",
    close: "Закрыть",
    no_graphics: "Не удалось начать рисование. Для Wavling нужна видеокарта с OpenGL 3.3; \
        может помочь обновление её драйвера.",
};

impl Text {
    pub fn visual(&self, visual: Visual) -> &'static str {
        self.visuals[visual as usize]
    }

    pub fn palette(&self, palette: Palette) -> &'static str {
        self.palettes[palette as usize]
    }

    pub fn background(&self, background: Background) -> &'static str {
        self.backgrounds[background as usize]
    }

    pub fn thickness(&self, thickness: Thickness) -> &'static str {
        self.thicknesses[thickness as usize]
    }

    pub fn growth(&self, growth: Growth) -> &'static str {
        self.growths[growth as usize]
    }

    pub fn motion(&self, motion: Motion) -> &'static str {
        self.motions[motion as usize]
    }
}

/// Texts in the chosen language, or in the language of the system.
pub fn text(chosen: Option<Language>) -> &'static Text {
    match chosen {
        Some(Language::En) => &ENGLISH,
        Some(Language::Ru) => &RUSSIAN,
        None => choose(crate::windows::regional_format().as_deref()),
    }
}

/// The regional format looks like "ru-RU". Many people keep Windows itself in English, so its
/// display language says less about them.
fn choose(locale: Option<&str>) -> &'static Text {
    let language = locale.and_then(|tag| tag.split('-').next());
    match language {
        Some(language) if language.eq_ignore_ascii_case("ru") => &RUSSIAN,
        _ => &ENGLISH,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_system_language() {
        for tag in ["ru-RU", "ru", "RU-ru"] {
            assert!(std::ptr::eq(choose(Some(tag)), &RUSSIAN), "{tag}");
        }
        for tag in [Some("en-US"), Some("de-DE"), Some("run"), Some(""), None] {
            assert!(std::ptr::eq(choose(tag), &ENGLISH), "{tag:?}");
        }
    }

    #[test]
    fn names_are_in_the_right_order() {
        assert_eq!(ENGLISH.visual(Visual::Particles), "Particles");
        assert_eq!(ENGLISH.palette(Palette::Sage), "Sage");
        assert_eq!(RUSSIAN.visual(Visual::Bars), "Столбики");
        assert_eq!(RUSSIAN.palette(Palette::Custom), "Свой цвет…");
        assert_eq!(ENGLISH.palette(Palette::Rainbow), "Rainbow");
        assert_eq!(ENGLISH.background(Background::Clear), "None");
        assert_eq!(ENGLISH.thickness(Thickness::Thin), "Thin");
        assert_eq!(ENGLISH.growth(Growth::Middle), "From the middle");
        assert_eq!(ENGLISH.motion(Motion::Sharp), "Sharp");
    }
}
