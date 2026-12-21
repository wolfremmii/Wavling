//! Saves a picture of invented music. The pictures in the README are made this way.

use std::error::Error;
use std::fs::File;
use std::io::BufWriter;
use std::path::PathBuf;

use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowId};

use crate::audio;
use crate::locale::Text;
use crate::panel::{Board, View};
use crate::scene::{Frame, Scene};
use crate::screen::Screen;
use crate::settings::Settings;
use crate::song::Song;
use crate::spectrum::{Analyzer, WINDOW};
use crate::visuals::Canvas;

const RATE: u32 = 48_000;
const FRAME: f32 = 1.0 / 60.0;

pub struct Snapshot {
    pub path: PathBuf,
    pub size: (u32, u32),
    pub time: f32,
    pub settings: Settings,
    pub song: Option<Song>,
    /// Save the settings window and not the widget.
    pub settings_window: bool,
    pub text: &'static Text,
    pub result: Result<(), Box<dyn Error>>,
}

/// Reads a size such as "1920x1080".
pub fn size(text: &str) -> Result<(u32, u32), String> {
    let side = |side: &str| side.parse().ok().filter(|side| (1..=8192).contains(side));
    text.split_once('x')
        .and_then(|(width, height)| Some((side(width)?, side(height)?)))
        .ok_or_else(|| "expected a size such as 1920x1080".to_owned())
}

/// Reads an invented song such as "Title|Artist".
pub fn song(text: &str) -> Song {
    let (title, artist) = text.split_once('|').unwrap_or((text, ""));
    Song {
        title: title.to_owned(),
        artist: artist.to_owned(),
        colors: vec![[178, 126, 150], [122, 150, 196]],
    }
}

impl Snapshot {
    fn save(&self, event_loop: &ActiveEventLoop) -> Result<(), Box<dyn Error>> {
        let attributes = Window::default_attributes().with_visible(false);
        let screen = Screen::open(event_loop, attributes)?;
        let canvas = if self.settings_window {
            self.panel()
        } else {
            self.widget()
        };
        let pixels = screen.snapshot(&canvas)?;
        let file = BufWriter::new(File::create(&self.path)?);
        let mut encoder = png::Encoder::new(file, canvas.width as u32, canvas.height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&pixels)?;
        Ok(())
    }

    fn panel(&self) -> Canvas {
        let view = View {
            text: self.text,
            settings: &self.settings,
            colors: Scene::new().colors(&self.settings.look, 1.0),
        };
        Board::new().draw(&view, None, 2.0, 0.0)
    }

    fn widget(&self) -> Canvas {
        let (width, height) = self.size;
        // The small widget is saved twice as large as it is, a wide screen is not.
        let small = width < 1200;
        let scale = if small { 2.0 } else { 1.0 };
        let look = &self.settings.look;
        let frame = Frame {
            width: width as f32,
            height: height as f32,
            scale,
            corner: if small { 16.0 * scale } else { 0.0 },
            opacity: if small { look.background } else { 1.0 },
        };

        // The picture depends on what happened before, so the music is played from the start.
        let mut analyzer = Analyzer::new();
        let mut scene = Scene::new();
        let mut samples = vec![0.0; WINDOW];
        let mut canvas = Canvas::new(0.0, 0.0, 1.0);
        for index in 0..=(self.time / FRAME) as u32 {
            audio::demo(&mut samples, RATE, f64::from(index) * f64::from(FRAME));
            analyzer.update(&samples, RATE, FRAME);
            canvas = scene.draw(look, self.song.as_ref(), &analyzer.sound, &frame, FRAME);
        }
        canvas
    }
}

impl ApplicationHandler for Snapshot {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.result = self.save(event_loop);
        event_loop.exit();
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_sizes() {
        assert_eq!(size("720x300"), Ok((720, 300)));
        for wrong in ["720", "x", "0x10", "10x-5", "99999x10", "10x10x10"] {
            assert!(size(wrong).is_err(), "{wrong}");
        }
    }
}
