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
use crate::screen::Screen;
use crate::settings::Settings;
use crate::spectrum::{Analyzer, WINDOW};
use crate::visuals::{Background, Canvas, Painter};

const RATE: u32 = 48_000;
const FRAME: f32 = 1.0 / 60.0;

pub struct Snapshot {
    pub path: PathBuf,
    pub size: (u32, u32),
    pub time: f32,
    pub settings: Settings,
    pub result: Result<(), Box<dyn Error>>,
}

/// Reads a size such as "1920x1080".
pub fn size(text: &str) -> Result<(u32, u32), String> {
    let side = |side: &str| side.parse().ok().filter(|side| (1..=8192).contains(side));
    text.split_once('x')
        .and_then(|(width, height)| Some((side(width)?, side(height)?)))
        .ok_or_else(|| "expected a size such as 1920x1080".to_owned())
}

impl Snapshot {
    fn save(&self, event_loop: &ActiveEventLoop) -> Result<(), Box<dyn Error>> {
        let attributes = Window::default_attributes().with_visible(false);
        let screen = Screen::open(event_loop, attributes)?;
        let (width, height) = self.size;
        let small = width < 1200;
        let background = if small {
            self.settings.background
        } else {
            Background::Dark
        };
        let style = self.settings.style(background);

        // The picture depends on what happened before, so the music is played from the start.
        let mut analyzer = Analyzer::new();
        let mut painter = Painter::new();
        let mut samples = vec![0.0; WINDOW];
        let mut canvas = Canvas::new(0.0, 0.0, 1.0);
        for frame in 0..=(self.time / FRAME) as u32 {
            audio::demo(&mut samples, RATE, f64::from(frame) * f64::from(FRAME));
            analyzer.update(&samples, RATE, FRAME);
            // The small widget is saved twice as large as it is, a wide screen is not.
            let scale = if small { 2.0 } else { 1.0 };
            canvas = Canvas::new(width as f32, height as f32, scale);
            let corner = if small { 16.0 * scale } else { 0.0 };
            canvas.background(corner, background.opacity());
            if background == Background::Clear {
                canvas.fill();
            }
            painter.draw(
                self.settings.visual,
                &style,
                &mut canvas,
                &analyzer.sound,
                FRAME,
            );
        }

        let pixels = screen.snapshot(&canvas)?;
        let file = BufWriter::new(File::create(&self.path)?);
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&pixels)?;
        Ok(())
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
