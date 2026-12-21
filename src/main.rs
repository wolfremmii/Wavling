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
use crate::visuals::{Palette, Visual};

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
    if let Some(path) = options.snapshot {
        let mut snapshot = Snapshot {
            path,
            size: options.size,
            time: options.time,
            visual: options.visual.unwrap_or_default(),
            palette: options.palette.unwrap_or_default(),
            result: Ok(()),
        };
        EventLoop::new()?.run_app(&mut snapshot)?;
        return snapshot.result;
    }

    windows::prefer_dark_menus();
    let path = settings::path();
    let mut settings = path.as_deref().map(Settings::load).unwrap_or_default();
    settings.visual = options.visual.unwrap_or(settings.visual);
    settings.palette = options.palette.unwrap_or(settings.palette);
    let event_loop = EventLoop::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    let mut app = App::new(text, settings, path, options.full_screen, proxy);
    event_loop.run_app(&mut app)?;
    app.failure.map_or(Ok(()), |failure| Err(failure.into()))
}
