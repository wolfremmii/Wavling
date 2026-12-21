//! Texts of the menu and the settings in English and Russian.

use crate::settings::Title;
use crate::visuals::{Background, Growth, Palette, Visual};

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Language {
    En,
    Ru,
}

pub struct Text {
    visuals: [&'static str; 7],
    palettes: [&'static str; 12],
    backgrounds: [&'static str; 3],
    growths: [&'static str; 3],
    titles: [&'static str; 3],
    pub settings: &'static str,
    pub picture: &'static str,
    pub color: &'static str,
    pub second_color: &'static str,
    pub cover_colors: &'static str,
    pub looks: &'static str,
    /// The first word of a name such as "Look 1".
    pub new_look: &'static str,
    pub save_look: &'static str,
    pub looks_help: [&'static str; 2],
    pub look: &'static str,
    pub background: &'static str,
    pub thickness: &'static str,
    pub sensitivity: &'static str,
    pub motion: &'static str,
    pub delay: &'static str,
    pub milliseconds: &'static str,
    pub growth: &'static str,
    pub title: &'static str,
    pub reset_look: &'static str,
    pub behavior: &'static str,
    pub locked: &'static str,
    pub click_through: &'static str,
    pub click_through_help: &'static str,
    pub start_with_windows: &'static str,
    pub full_screen: &'static str,
    pub always_on_top: &'static str,
    pub close: &'static str,
    pub no_graphics: &'static str,
}

static ENGLISH: Text = Text {
    visuals: [
        "Bars",
        "Wave",
        "Circle",
        "Particles",
        "Ring",
        "Stars",
        "Liquid",
    ],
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
    growths: ["Bottom", "Middle", "Top"],
    titles: ["Off", "Top", "Bottom"],
    settings: "Wavling settings",
    picture: "Picture",
    color: "Color",
    second_color: "Add a second color…",
    cover_colors: "Colors from the song cover",
    looks: "Saved looks",
    new_look: "Look",
    save_look: "+ Save look",
    looks_help: [
        "Key N switches to the next one.",
        "Click the current one to change its name.",
    ],
    look: "Look",
    background: "Background",
    thickness: "Line thickness",
    sensitivity: "Sensitivity",
    motion: "Speed",
    delay: "Headphone delay",
    milliseconds: "ms",
    growth: "Bars grow from",
    title: "Song title",
    reset_look: "Back to the usual look",
    behavior: "Behavior",
    locked: "Lock in place",
    click_through: "Let clicks through",
    click_through_help: "Let clicks through (menu: icon near the clock)",
    start_with_windows: "Start with Windows",
    full_screen: "Full screen",
    always_on_top: "Always on top",
    close: "Close",
    no_graphics: "Could not start drawing. Wavling needs a graphics card with OpenGL 3.3; \
        updating its driver may help.",
};

static RUSSIAN: Text = Text {
    visuals: [
        "Столбики",
        "Волна",
        "Круг",
        "Частицы",
        "Кольцо",
        "Звёзды",
        "Жидкость",
    ],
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
    growths: ["Снизу", "Центр", "Сверху"],
    titles: ["Нет", "Сверху", "Снизу"],
    settings: "Настройки Wavling",
    picture: "Рисунок",
    color: "Цвет",
    second_color: "Добавить второй цвет…",
    cover_colors: "Цвета с обложки песни",
    looks: "Наборы",
    new_look: "Набор",
    save_look: "+ Сохранить вид",
    looks_help: [
        "Клавиша N включает следующий набор.",
        "Щёлкните включённый набор, чтобы переименовать.",
    ],
    look: "Вид",
    background: "Фон",
    thickness: "Толщина линий",
    sensitivity: "Чувствительность",
    motion: "Скорость",
    delay: "Задержка наушников",
    milliseconds: "мс",
    growth: "Столбики растут",
    title: "Название песни",
    reset_look: "Вернуть обычный вид",
    behavior: "Поведение",
    locked: "Закрепить на месте",
    click_through: "Пропускать щелчки мыши",
    click_through_help: "Пропускать щелчки (меню — значок у часов)",
    start_with_windows: "Запускать вместе с Windows",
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

    pub fn growth(&self, growth: Growth) -> &'static str {
        self.growths[growth as usize]
    }

    pub fn title(&self, title: Title) -> &'static str {
        self.titles[title as usize]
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
        assert_eq!(ENGLISH.visual(Visual::Liquid), "Liquid");
        assert_eq!(RUSSIAN.visual(Visual::Bars), "Столбики");
        assert_eq!(RUSSIAN.palette(Palette::Custom), "Свой цвет…");
        assert_eq!(ENGLISH.palette(Palette::Rainbow), "Rainbow");
        assert_eq!(ENGLISH.background(Background::Clear), "None");
        assert_eq!(ENGLISH.growth(Growth::Middle), "Middle");
        assert_eq!(ENGLISH.title(Title::Top), "Top");
    }
}
