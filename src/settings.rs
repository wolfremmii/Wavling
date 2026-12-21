//! What the widget remembers between launches.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::visuals::{Palette, Visual};

/// Longer delays do not fit into the recorded second of sound.
pub const DELAYS: [u64; 5] = [0, 100, 200, 300, 400];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub visual: Visual,
    pub palette: Palette,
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
        settings.delay_ms = settings.delay_ms.min(DELAYS[DELAYS.len() - 1]);
        settings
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

    #[test]
    fn keeps_the_settings() {
        let folder = std::env::temp_dir().join(format!("wavling-test-{}", std::process::id()));
        let path = folder.join("deep").join("settings.json");
        assert_eq!(Settings::load(&path), Settings::default());

        let settings = Settings {
            visual: Visual::Circle,
            palette: Palette::Rose,
            always_on_top: true,
            delay_ms: 200,
            place: Some(Place {
                x: -300,
                y: 40,
                width: 450,
                height: 188,
            }),
        };
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), settings);

        fs::write(
            &path,
            r#"{ "palette": "sage", "delay_ms": 99999, "new": 1 }"#,
        )
        .unwrap();
        let settings = Settings::load(&path);
        assert_eq!((settings.palette, settings.delay_ms), (Palette::Sage, 400));
        fs::write(&path, "{ broken").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        fs::remove_dir_all(folder).unwrap();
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
