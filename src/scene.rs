//! Everything in the widget together: the card, the picture and the title of the song.

use crate::settings::{Look, Title};
use crate::song::Song;
use crate::spectrum::{Sound, approach};
use crate::visuals::{
    Align, Canvas, Color, Colors, Label, Painter, Style, WHITE, color_of, mix, with_opacity,
};

/// Where the widget is drawn.
pub struct Frame {
    pub width: f32,
    pub height: f32,
    /// Pixels in one unit of Windows.
    pub scale: f32,
    /// Radius of the corners of the card.
    pub corner: f32,
    /// Opacity of the card, which can be higher than usual while the mouse is over the widget.
    pub opacity: f32,
}

pub struct Scene {
    painter: Painter,
    /// The colors of the cover on their way to the colors of the next one.
    cover: Vec<Color>,
    shown: Song,
    /// Of the title.
    opacity: f32,
    /// Share of the room that the picture leaves for the title.
    room: f32,
    changing: bool,
}

/// The colors of the picture without the cover.
pub fn palette(look: &Look, opacity: f32) -> Colors {
    Colors::new(look.palette, &look.custom_colors, opacity)
}

impl Scene {
    pub fn new() -> Self {
        Self {
            painter: Painter::new(),
            cover: Vec::new(),
            shown: Song::default(),
            opacity: 0.0,
            room: 0.0,
            changing: false,
        }
    }

    /// Something still moves although the music has stopped.
    pub fn is_moving(&self, look: &Look) -> bool {
        self.changing || self.painter.is_moving(look.visual)
    }

    /// The colors that are on the screen now, for a card of the given opacity.
    pub fn colors(&self, look: &Look, opacity: f32) -> Colors {
        if look.cover_colors && !self.cover.is_empty() {
            Colors::of_cover(&self.cover, opacity)
        } else {
            palette(look, opacity)
        }
    }

    pub fn draw(
        &mut self,
        look: &Look,
        song: Option<&Song>,
        sound: &Sound,
        frame: &Frame,
        elapsed: f32,
    ) -> Canvas {
        self.changing = false;
        self.follow_cover(song, elapsed);
        self.follow_title(look, song, elapsed);

        let mut canvas = Canvas::new(frame.width, frame.height, frame.scale);
        canvas.background(frame.corner, frame.opacity);
        // On the full screen the card is always there.
        let card = if frame.corner == 0.0 {
            1.0
        } else {
            look.background
        };
        if card == 0.0 {
            canvas.fill();
        }
        let style = Style {
            colors: self.colors(look, card),
            thickness: look.thickness,
            growth: look.growth,
        };

        // A low widget has room for one line only.
        let two_lines = frame.height / frame.scale >= 110.0 && !self.shown.artist.is_empty();
        let margin = canvas.margin.min(13.0);
        let text_height = if two_lines { 35.0 } else { 18.0 };
        let strip = ((margin + text_height - 5.0) * canvas.unit).min(canvas.height * 0.45);
        let strip = strip * smooth(self.room);
        let mut picture = canvas.part(canvas.height - strip);
        self.painter
            .draw(look.visual, &style, &mut picture, sound, elapsed);
        let top = if look.title == Title::Top { strip } else { 0.0 };
        canvas.put(picture, [0.0, top]);

        if self.opacity > 0.0 {
            let first_line = match look.title {
                Title::Top => margin * canvas.unit,
                _ => canvas.height - (margin + text_height) * canvas.unit,
            };
            self.write(&mut canvas, first_line, two_lines, card);
        }
        canvas
    }

    fn follow_cover(&mut self, song: Option<&Song>, elapsed: f32) {
        let mut target: Vec<Color> = song
            .map(|song| song.colors.iter().copied().map(color_of).collect())
            .unwrap_or_default();
        // One color and two colors have to change into each other.
        if let [only] = target[..] {
            target.push(only);
        }
        if self.cover.len() != target.len() {
            self.cover = target;
            return;
        }
        for (color, target) in self.cover.iter_mut().zip(target) {
            for (part, target) in color.iter_mut().zip(target) {
                *part = approach(*part, target, elapsed, 0.35);
                if (*part - target).abs() > 0.004 {
                    self.changing = true;
                } else {
                    *part = target;
                }
            }
        }
    }

    /// The old title fades out before the new one appears.
    fn follow_title(&mut self, look: &Look, song: Option<&Song>, elapsed: f32) {
        let wanted = song.filter(|_| look.title != Title::Off);
        let same = wanted
            .is_some_and(|song| song.title == self.shown.title && song.artist == self.shown.artist);
        let step = elapsed / 0.25;
        if same {
            self.opacity = (self.opacity + step).min(1.0);
        } else {
            self.opacity = (self.opacity - step).max(0.0);
            if self.opacity == 0.0
                && let Some(song) = wanted
            {
                self.shown = song.clone();
            }
        }
        // Between two songs the picture keeps its size.
        let room = if wanted.is_some() { 1.0 } else { 0.0 };
        self.room += (room - self.room).clamp(-step, step);
        self.changing |= self.room != room || self.opacity != room;
    }

    fn write(&self, canvas: &mut Canvas, top: f32, two_lines: bool, card: f32) {
        let unit = canvas.unit;
        let light = mix([0.92, 0.92, 0.94], WHITE, 1.0 - card);
        let pale = mix([0.60, 0.60, 0.63], WHITE, 0.75 * (1.0 - card));
        let mut line = |text: &str, middle: f32, size: f32, bold: bool, color: Color| {
            let label = Label {
                text: text.to_owned(),
                position: [canvas.width / 2.0, top + middle * unit],
                align: Align::Center,
                size: size * unit,
                bold,
                color: with_opacity(color, self.opacity),
                room: canvas.width - 32.0 * unit,
            };
            // Without a card the wallpaper can be of any color.
            if card < 1.0 {
                for [x, y, opacity] in [[0.0, 1.2, 0.55], [0.8, 0.6, 0.3], [-0.8, 0.6, 0.3]] {
                    let mut shadow = label.clone();
                    shadow.position[0] += x * unit;
                    shadow.position[1] += y * unit;
                    shadow.color = [0.0, 0.0, 0.0, opacity * (1.0 - card) * self.opacity];
                    canvas.labels.push(shadow);
                }
            }
            canvas.labels.push(label);
        };
        if two_lines {
            line(&self.shown.title, 9.0, 13.5, true, light);
            line(&self.shown.artist, 27.0, 12.0, false, pale);
        } else {
            line(&self.shown.title, 9.0, 12.5, true, light);
        }
    }
}

/// Starts and ends slowly.
fn smooth(part: f32) -> f32 {
    part * part * (3.0 - 2.0 * part)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spectrum::Analyzer;

    fn song(title: &str, colors: &[[u8; 3]]) -> Song {
        Song {
            title: title.to_owned(),
            artist: "Somebody".to_owned(),
            colors: colors.to_vec(),
        }
    }

    fn play(scene: &mut Scene, look: &Look, song: Option<&Song>, frames: usize) -> Canvas {
        let sound = Analyzer::new().sound;
        let frame = Frame {
            width: 450.0,
            height: 188.0,
            scale: 1.25,
            corner: 20.0,
            opacity: 1.0,
        };
        let mut draw = || scene.draw(look, song, &sound, &frame, 1.0 / 60.0);
        for _ in 1..frames {
            draw();
        }
        draw()
    }

    #[test]
    fn shows_the_title_and_comes_to_rest() {
        let look = Look::default();
        let mut scene = Scene::new();
        assert!(play(&mut scene, &look, None, 2).labels.is_empty());
        assert!(!scene.is_moving(&look));

        let first = song("First", &[[200, 100, 50]]);
        play(&mut scene, &look, Some(&first), 3);
        assert!(scene.is_moving(&look));
        let canvas = play(&mut scene, &look, Some(&first), 60);
        assert!(!scene.is_moving(&look));
        assert_eq!(canvas.labels.len(), 2);
        assert_eq!(canvas.labels[0].text, "First");
        let inside = |label: &Label| {
            let [_, y] = label.position;
            y - label.size > 0.0 && y + label.size < canvas.height
        };
        assert!(canvas.labels.iter().all(inside));

        // The old title is still there right after the change.
        let second = song("Second", &[[50, 100, 200], [200, 100, 50]]);
        assert_eq!(
            play(&mut scene, &look, Some(&second), 3).labels[0].text,
            "First"
        );
        assert_eq!(
            play(&mut scene, &look, Some(&second), 90).labels[0].text,
            "Second"
        );
        let off = Look {
            title: Title::Off,
            ..Look::default()
        };
        assert!(play(&mut scene, &off, Some(&second), 60).labels.is_empty());
        assert!(!scene.is_moving(&off));
    }

    #[test]
    fn takes_the_colors_of_the_cover() {
        let look = Look {
            cover_colors: true,
            ..Look::default()
        };
        let mut scene = Scene::new();
        let usual = scene.colors(&look, 1.0).main();
        let blue = song("Blue", &[[50, 100, 200]]);
        play(&mut scene, &look, Some(&blue), 2);
        assert_eq!(scene.colors(&look, 1.0).main(), [50, 100, 200]);
        assert_eq!(scene.colors(&Look::default(), 1.0).main(), usual);

        // The colors change gradually, and a song without a cover has the usual ones.
        let red = song("Red", &[[200, 100, 50]]);
        play(&mut scene, &look, Some(&red), 12);
        let [middle, _, _] = scene.colors(&look, 1.0).main();
        assert!((60..190).contains(&middle), "{middle}");
        play(&mut scene, &look, Some(&red), 200);
        assert_eq!(scene.colors(&look, 1.0).main(), [200, 100, 50]);
        play(&mut scene, &look, Some(&song("None", &[])), 1);
        assert_eq!(scene.colors(&look, 1.0).main(), usual);
    }
}
