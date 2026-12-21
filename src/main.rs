//! Wavling draws the music that the computer is playing, in a small widget or on the full screen.

// No console window behind the widget.
#![windows_subsystem = "windows"]

mod app;
mod audio;
mod locale;
mod render;
mod screen;
mod settings;
mod snapshot;
mod spectrum;
mod visuals;
mod windows;

use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use winit::event_loop::EventLoop;

use crate::app::App;
use crate::locale::Language;
use crate::settings::Settings;
use crate::snapshot::Snapshot;
use crate::visuals::{Background, Growth, Palette, Rgb, Thickness, Visual};

/// Draws the music that the computer is playing.
#[derive(Parser)]
#[command(version)]
struct Options {
    /// Start with this picture
    #[arg(long, value_enum)]
    visual: Option<Visual>,

    /// Start with this color
    #[arg(long, value_enum)]
    palette: Option<Palette>,

    /// Start with your own color, or two for a gradual change: "#ff8800" or "#ff8800,#0088ff"
    #[arg(long, value_name = "COLORS", value_parser = colors, conflicts_with = "palette")]
    color: Option<Colors>,

    /// Start with this background
    #[arg(long, value_enum)]
    background: Option<Background>,

    /// Start with lines of this thickness
    #[arg(long, value_enum)]
    thickness: Option<Thickness>,

    /// Where the bars grow from
    #[arg(long, value_enum)]
    growth: Option<Growth>,

    /// Start on the full screen
    #[arg(long)]
    full_screen: bool,

    /// Language of the menu (default: the language of the system)
    #[arg(long, value_enum)]
    lang: Option<Language>,

    /// Save a picture of invented music to this file and exit
    #[arg(long, hide = true, value_name = "FILE")]
    snapshot: Option<PathBuf>,

    /// Size of the saved picture
    #[arg(long, hide = true, value_name = "WIDTHxHEIGHT", default_value = "720x300", value_parser = snapshot::size)]
    size: (u32, u32),

    /// Which second of the invented music to save
    #[arg(long, hide = true, default_value_t = 5.1)]
    time: f32,
}

/// A separate type, because clap treats a list as an option that can be repeated.
#[derive(Clone, Debug, PartialEq)]
struct Colors(Vec<Rgb>);

fn colors(text: &str) -> Result<Colors, String> {
    let color = |text: &str| {
        let digits = text.trim().trim_start_matches('#');
        let number = u32::from_str_radix(digits, 16).ok()?;
        let [_, red, green, blue] = number.to_be_bytes();
        let valid = digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit());
        valid.then_some([red, green, blue])
    };
    text.split(',')
        .map(color)
        .collect::<Option<Vec<_>>>()
        .filter(|colors| colors.len() <= 2)
        .map(Colors)
        .ok_or_else(|| "expected one or two colors such as #ff8800".to_owned())
}

impl Options {
    /// What was asked for on the command line is more important than what was saved.
    fn change(&self, settings: &mut Settings) {
        settings.visual = self.visual.unwrap_or(settings.visual);
        settings.palette = self.palette.unwrap_or(settings.palette);
        if let Some(Colors(colors)) = &self.color {
            settings.palette = Palette::Custom;
            settings.custom_colors.clone_from(colors);
        }
        settings.background = self.background.unwrap_or(settings.background);
        settings.thickness = self.thickness.unwrap_or(settings.thickness);
        settings.growth = self.growth.unwrap_or(settings.growth);
    }
}

fn main() -> ExitCode {
    windows::use_parent_console();
    let options = Options::parse();
    let text = locale::text(options.lang);
    if options.snapshot.is_none() && windows::show_existing(app::WINDOW_CLASS) {
        return ExitCode::SUCCESS;
    }
    match run(options, text) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            windows::show_error(&format!("{}\n\n{error}", text.no_graphics));
            ExitCode::FAILURE
        }
    }
}

fn run(options: Options, text: &'static locale::Text) -> Result<(), Box<dyn Error>> {
    if let Some(path) = &options.snapshot {
        let mut settings = Settings::default();
        options.change(&mut settings);
        let mut snapshot = Snapshot {
            path: path.clone(),
            size: options.size,
            time: options.time,
            settings,
            result: Ok(()),
        };
        EventLoop::new()?.run_app(&mut snapshot)?;
        return snapshot.result;
    }

    windows::prefer_dark_menus();
    let path = settings::path();
    let mut settings = path.as_deref().map(Settings::load).unwrap_or_default();
    options.change(&mut settings);
    let event_loop = EventLoop::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    let mut app = App::new(text, settings, path, options.full_screen, proxy);
    event_loop.run_app(&mut app)?;
    app.failure.map_or(Ok(()), |failure| Err(failure.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_colors() {
        assert_eq!(colors("#ff8800"), Ok(Colors(vec![[255, 136, 0]])));
        let two = Colors(vec![[1, 2, 3], [171, 205, 239]]);
        assert_eq!(colors("010203, #ABCDEF"), Ok(two));
        for wrong in [
            "",
            "#fff",
            "red",
            "#ff88001",
            "#111111,#222222,#333333",
            "+f8800",
        ] {
            assert!(colors(wrong).is_err(), "{wrong}");
        }
    }
}
