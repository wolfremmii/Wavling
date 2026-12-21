//! Texts of the menu in English and Russian.

use crate::visuals::{Palette, Visual};

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Language {
    En,
    Ru,
}

pub struct Text {
    visuals: [&'static str; 4],
    palettes: [&'static str; 4],
    pub color: &'static str,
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
    palettes: ["Mist", "Sage", "Rose", "Sand"],
    color: "Color",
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
    palettes: ["Туман", "Шалфей", "Роза", "Песок"],
    color: "Цвет",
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
    }
}
