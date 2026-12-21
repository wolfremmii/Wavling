//! What the widget remembers between launches.

use std::fs;
use std::io;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use clap::ValueEnum;
use serde::{Deserialize, Deserializer, Serialize};

use crate::visuals::{Growth, Palette, Rgb, Visual};

/// Longer delays do not fit into the recorded second of sound.
pub const DELAY: RangeInclusive<f32> = 0.0..=400.0;
pub const THICKNESS: RangeInclusive<f32> = 0.4..=2.5;
pub const MOTION: RangeInclusive<f32> = 0.4..=2.5;
pub const SENSITIVITY: RangeInclusive<f32> = 0.5..=2.0;
/// The settings window has room for this many saved looks.
pub const MOST_LOOKS: usize = 6;

/// Where the title and the artist of the song are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Title {
    Off,
    Top,
    #[default]
    Bottom,
}

impl Title {
    pub const ALL: [Self; 3] = [Self::Off, Self::Top, Self::Bottom];
}

/// Everything that can be saved under a name and brought back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub visual: Visual,
    pub palette: Palette,
    /// One or two colors chosen by the user, or nothing yet.
    pub custom_colors: Vec<Rgb>,
    /// The colors of the cover are used instead of the palette while a song with a cover plays.
    pub cover_colors: bool,
    /// Opacity of the card behind the picture.
    #[serde(deserialize_with = "background")]
    pub background: f32,
    /// How many times thicker than usual the lines are.
    #[serde(deserialize_with = "thickness")]
    pub thickness: f32,
    pub growth: Growth,
    /// How many times faster than usual the picture follows the sound.
    #[serde(deserialize_with = "motion")]
    pub motion: f32,
    /// More than 1 makes quiet tones higher.
    pub sensitivity: f32,
    pub title: Title,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            visual: Visual::default(),
            palette: Palette::default(),
            custom_colors: Vec::new(),
            cover_colors: false,
            background: 1.0,
            thickness: 1.0,
            growth: Growth::default(),
            motion: 1.0,
            sensitivity: 1.0,
            title: Title::default(),
        }
    }
}

/// Version 0.2 saved names instead of these numbers.
fn number<'de, D: Deserializer<'de>>(
    deserializer: D,
    names: [(&str, f32); 3],
) -> Result<f32, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Number(f32),
        Name(String),
    }
    Ok(match Saved::deserialize(deserializer)? {
        Saved::Number(number) => number,
        Saved::Name(saved) => names
            .into_iter()
            .find(|(name, _)| *name == saved)
            .map_or(1.0, |(_, number)| number),
    })
}

fn background<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    number(
        deserializer,
        [("dark", 1.0), ("glass", 0.55), ("clear", 0.0)],
    )
}

fn thickness<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    number(
        deserializer,
        [("thin", 0.55), ("normal", 1.0), ("thick", 1.9)],
    )
}

fn motion<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    number(
        deserializer,
        [("calm", 0.42), ("normal", 1.0), ("sharp", 2.2)],
    )
}

impl Look {
    /// A file changed by hand can have any numbers.
    fn correct(&mut self) {
        let within = |value: &mut f32, range: RangeInclusive<f32>| {
            *value = value.clamp(*range.start(), *range.end());
        };
        within(&mut self.background, 0.0..=1.0);
        within(&mut self.thickness, THICKNESS);
        within(&mut self.motion, MOTION);
        within(&mut self.sensitivity, SENSITIVITY);
        self.custom_colors.truncate(2);
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedLook {
    pub name: String,
    #[serde(flatten)]
    pub look: Look,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(flatten)]
    pub look: Look,
    pub looks: Vec<SavedLook>,
    /// The mouse does not move the widget and does not change its size.
    pub locked: bool,
    /// The mouse works with what is under the widget.
    pub click_through: bool,
    /// Otherwise the widget lies on the desktop, under all windows.
    pub always_on_top: bool,
    /// Wireless headphones play later than the computer, so the picture can wait for them.
    pub delay_ms: u64,
    pub place: Option<Place>,
}

/// The widget on the desktop, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Place {
    /// The middle of the widget can be seen on this monitor.
    pub fn is_on(&self, monitor: Place) -> bool {
        let inside = |start: i32, length: u32, from: i32, room: u32| {
            let middle = i64::from(start) + i64::from(length / 2);
            (i64::from(from)..i64::from(from) + i64::from(room)).contains(&middle)
        };
        inside(self.x, self.width, monitor.x, monitor.width)
            && inside(self.y, self.height, monitor.y, monitor.height)
    }
}

pub fn path() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("Wavling").join("settings.json"))
}

impl Settings {
    /// A missing or damaged file means the usual settings.
    pub fn load(path: &Path) -> Self {
        let mut settings: Self = fs::read(path)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default();
        settings.delay_ms = settings.delay_ms.min(*DELAY.end() as u64);
        settings.looks.truncate(MOST_LOOKS);
        settings.look.correct();
        for saved in &mut settings.looks {
            saved.look.correct();
        }
        settings
    }

    /// The saved look that is on the screen now.
    pub fn current_look(&self) -> Option<usize> {
        self.looks.iter().position(|saved| saved.look == self.look)
    }

    /// Saves the current look under the first free name, for example "Look 2".
    pub fn save_look(&mut self, word: &str) {
        if self.looks.len() >= MOST_LOOKS || self.current_look().is_some() {
            return;
        }
        let name = (1..)
            .map(|number| format!("{word} {number}"))
            .find(|name| self.looks.iter().all(|saved| saved.name != *name));
        self.looks.push(SavedLook {
            name: name.unwrap_or_default(),
            look: self.look.clone(),
        });
    }

    /// Brings back the usual look. The picture, the place and the behavior of the widget stay.
    pub fn reset_look(&mut self) {
        self.look = Look {
            visual: self.look.visual,
            custom_colors: std::mem::take(&mut self.look.custom_colors),
            ..Look::default()
        };
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        // The old file stays whole if the computer turns off in the middle of writing.
        let draft = path.with_extension("tmp");
        fs::write(&draft, serde_json::to_string_pretty(self)?)?;
        fs::rename(draft, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("wavling-{name}-{}", std::process::id()))
    }

    #[test]
    fn keeps_the_settings() {
        let folder = folder("settings");
        let path = folder.join("deep").join("settings.json");
        assert_eq!(Settings::load(&path), Settings::default());

        let look = Look {
            visual: Visual::Liquid,
            palette: Palette::Custom,
            custom_colors: vec![[255, 128, 0], [1, 2, 3]],
            cover_colors: true,
            background: 0.25,
            thickness: 1.6,
            growth: Growth::Middle,
            motion: 0.7,
            sensitivity: 1.4,
            title: Title::Top,
        };
        let mut settings = Settings {
            look,
            looks: Vec::new(),
            locked: true,
            click_through: true,
            always_on_top: true,
            delay_ms: 200,
            place: Some(Place {
                x: -300,
                y: 40,
                width: 450,
                height: 188,
            }),
        };
        settings.save_look("Look");
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), settings);

        settings.reset_look();
        assert_eq!(settings.look.background, 1.0);
        assert_eq!(settings.look.visual, Visual::Liquid);
        assert!(settings.place.is_some() && settings.locked);

        fs::write(
            &path,
            r#"{ "palette": "sage", "delay_ms": 99999, "thickness": 50, "new": 1 }"#,
        )
        .unwrap();
        let settings = Settings::load(&path);
        assert_eq!(
            (settings.look.palette, settings.delay_ms),
            (Palette::Sage, 400)
        );
        assert_eq!(settings.look.thickness, 2.5);
        fs::write(&path, "{ broken").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn reads_the_previous_version() {
        let folder = folder("previous");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("settings.json");
        let old = r#"{ "visual": "wave", "palette": "custom", "custom_colors": [[1, 2, 3]],
            "background": "glass", "thickness": "thick", "growth": "top", "motion": "calm",
            "locked": true, "delay_ms": 100 }"#;
        fs::write(&path, old).unwrap();
        let settings = Settings::load(&path);
        let look = &settings.look;
        assert_eq!(
            (look.background, look.thickness, look.motion),
            (0.55, 1.9, 0.42)
        );
        assert_eq!((look.visual, look.growth), (Visual::Wave, Growth::Top));
        assert_eq!((look.custom_colors.len(), settings.delay_ms), (1, 100));
        assert!(settings.locked);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn saves_looks_under_free_names() {
        let mut settings = Settings::default();
        settings.save_look("Look");
        // The same look is not saved twice.
        settings.save_look("Look");
        assert_eq!(settings.looks.len(), 1);
        for step in 1..20 {
            settings.look.thickness = 1.0 + step as f32 / 20.0;
            settings.save_look("Look");
        }
        assert_eq!(settings.looks.len(), MOST_LOOKS);
        assert_eq!(settings.looks[1].name, "Look 2");
        settings.looks.remove(1);
        settings.save_look("Look");
        assert_eq!(settings.looks[MOST_LOOKS - 1].name, "Look 2");
        assert_eq!(settings.current_look(), Some(MOST_LOOKS - 1));
    }

    #[test]
    fn finds_the_monitor() {
        let place = |x, y, width, height| Place {
            x,
            y,
            width,
            height,
        };
        let monitor = place(0, 0, 1920, 1080);
        assert!(place(1400, 800, 450, 188).is_on(monitor));
        assert!(place(-200, 0, 450, 188).is_on(monitor));
        assert!(!place(1800, 800, 450, 188).is_on(monitor));
        assert!(!place(100, 2000, 450, 188).is_on(monitor));
        assert!(place(-1500, 100, 450, 188).is_on(place(-1920, 0, 1920, 1080)));
    }
}
