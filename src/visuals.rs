//! The pictures. Each one turns the sound into simple shapes; `render.rs` puts them on the screen.

use std::f32::consts::{PI, TAU};

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

use crate::spectrum::{Sound, approach};

pub type Color = [f32; 3];

const fn rgb(hex: u32) -> Color {
    [
        ((hex >> 16) & 255) as f32 / 255.0,
        ((hex >> 8) & 255) as f32 / 255.0,
        (hex & 255) as f32 / 255.0,
    ]
}

pub const BACKGROUND: Color = rgb(0x1c1c1e);
const WHITE: Color = rgb(0xffffff);

fn mix(from: Color, to: Color, part: f32) -> Color {
    let part = part.clamp(0.0, 1.0);
    std::array::from_fn(|index| from[index] + (to[index] - from[index]) * part)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Visual {
    #[default]
    Bars,
    Wave,
    Circle,
    Particles,
}

impl Visual {
    pub const ALL: [Self; 4] = [Self::Bars, Self::Wave, Self::Circle, Self::Particles];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Palette {
    #[default]
    Mist,
    Sage,
    Rose,
    Sand,
    Sky,
    Lavender,
    Coral,
    Snow,
    // These change from one side of the picture to the other.
    Sunset,
    Ocean,
    Rainbow,
    /// The colors that the user has chosen.
    #[value(skip)]
    Custom,
}

impl Palette {
    /// Without the custom one, which may be not chosen yet.
    pub const ALL: [Self; 11] = [
        Self::Mist,
        Self::Sage,
        Self::Rose,
        Self::Sand,
        Self::Sky,
        Self::Lavender,
        Self::Coral,
        Self::Snow,
        Self::Sunset,
        Self::Ocean,
        Self::Rainbow,
    ];

    pub fn is_gradient(self) -> bool {
        matches!(self, Self::Sunset | Self::Ocean | Self::Rainbow)
    }
}

/// A color as people write it: red, green, blue.
pub type Rgb = [u8; 3];

/// Dark, middle and light tone of one color.
type Tones = [Color; 3];

/// The colors of a picture. More than one item means a gradual change from the first to the last.
pub struct Colors {
    stops: Vec<Tones>,
    /// Makes dark tones lighter where there is no dark card behind them.
    lift: f32,
}

impl Colors {
    pub fn new(palette: Palette, custom: &[Rgb], background: Background) -> Self {
        let soft = |middle: u32| {
            let middle = rgb(middle);
            [
                mix(middle, BACKGROUND, 0.5),
                middle,
                mix(middle, WHITE, 0.62),
            ]
        };
        let several = |middles: &[u32]| middles.iter().copied().map(soft).collect();
        let stops = match palette {
            Palette::Mist => vec![[rgb(0x465069), rgb(0x8090ad), rgb(0xcbd4e6)]],
            Palette::Sage => vec![[rgb(0x465a4e), rgb(0x86a893), rgb(0xd2e3d7)]],
            Palette::Rose => vec![[rgb(0x64465a), rgb(0xb0879c), rgb(0xecd5de)]],
            Palette::Sand => vec![[rgb(0x62543f), rgb(0xb39b7a), rgb(0xeee2cd)]],
            Palette::Sky => several(&[0x7aa7cc]),
            Palette::Lavender => several(&[0x9d90c4]),
            Palette::Coral => several(&[0xcc8a7a]),
            Palette::Snow => several(&[0xb4b6bc]),
            Palette::Sunset => several(&[0x8a7ab8, 0xc98a94, 0xd9a877]),
            Palette::Ocean => several(&[0x6f8fc4, 0x6fb0b5, 0x86b894]),
            Palette::Rainbow => {
                several(&[0xc98585, 0xccab78, 0x8fb585, 0x74a9b8, 0x8c8cc4, 0xb585b0])
            }
            Palette::Custom if custom.is_empty() => {
                return Self::new(Palette::Mist, &[], background);
            }
            // The brightest places have the chosen color itself.
            Palette::Custom => custom
                .iter()
                .map(|color| {
                    let color = color.map(|part| f32::from(part) / 255.0);
                    [
                        mix(color, BACKGROUND, 0.6),
                        mix(color, BACKGROUND, 0.2),
                        mix(color, WHITE, 0.12),
                    ]
                })
                .collect(),
        };
        let lift = match background {
            Background::Dark => 0.0,
            Background::Glass => 0.15,
            Background::Clear => 0.35,
        };
        Self { stops, lift }
    }

    /// The first color, for the start of a color dialog.
    pub fn main(&self) -> Rgb {
        self.stops[0][1].map(|part| (part * 255.0).round() as u8)
    }

    /// `part`: 0 is dark, 1 is light. `place`: 0 is the first color, 1 is the last one.
    fn tone(&self, part: f32, place: f32) -> Color {
        let last = self.stops.len() - 1;
        let position = place.clamp(0.0, 1.0) * last as f32;
        let stop = position as usize;
        let [dark, middle, light]: Tones = std::array::from_fn(|tone| {
            let next = self.stops[(stop + 1).min(last)][tone];
            mix(self.stops[stop][tone], next, position.fract())
        });
        let part = self.lift + (1.0 - self.lift) * part;
        if part < 0.5 {
            mix(dark, middle, part * 2.0)
        } else {
            mix(middle, light, part * 2.0 - 1.0)
        }
    }
}

/// What is behind the picture in the widget.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Background {
    #[default]
    Dark,
    Glass,
    Clear,
}

impl Background {
    pub const ALL: [Self; 3] = [Self::Dark, Self::Glass, Self::Clear];

    pub fn opacity(self) -> f32 {
        match self {
            Self::Dark => 1.0,
            Self::Glass => 0.55,
            Self::Clear => 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Thickness {
    Thin,
    #[default]
    Normal,
    Thick,
}

impl Thickness {
    pub const ALL: [Self; 3] = [Self::Thin, Self::Normal, Self::Thick];

    fn times(self) -> f32 {
        match self {
            Self::Thin => 0.55,
            Self::Normal => 1.0,
            Self::Thick => 1.9,
        }
    }
}

/// Where the bars grow from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Growth {
    #[default]
    Bottom,
    Middle,
    Top,
}

impl Growth {
    pub const ALL: [Self; 3] = [Self::Bottom, Self::Middle, Self::Top];
}

/// How a picture looks, besides what it shows.
pub struct Style {
    pub colors: Colors,
    pub thickness: Thickness,
    pub growth: Growth,
}

/// The item after the current one, starting again after the last.
pub fn next<T: Copy + PartialEq>(all: &[T], current: T, step: isize) -> T {
    let index = all.iter().position(|item| *item == current).unwrap_or(0) as isize;
    all[(index + step).rem_euclid(all.len() as isize) as usize]
}

/// A rectangle with round corners, turned in any direction. Lines and dots are special cases.
/// The layout is the one the graphics card reads.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub center: [f32; 2],
    /// The direction of the length, one unit long.
    pub axis: [f32; 2],
    /// Half of the length and half of the width.
    pub half: [f32; 2],
    pub radius: f32,
    /// How far the edge fades out, in pixels.
    pub blur: f32,
    /// Red, green, blue and opacity at the start and at the end.
    pub from: [f32; 4],
    pub to: [f32; 4],
}

pub struct Canvas {
    pub shapes: Vec<Shape>,
    pub width: f32,
    pub height: f32,
    /// The size of one detail unit in pixels. It grows slower than the window, so a full screen
    /// shows more details and not only bigger ones.
    unit: f32,
    /// How many times more small details fit in the window than in the usual widget.
    detail: f32,
    /// Between the picture and the edges of the window, in units.
    margin: f32,
}

impl Canvas {
    pub fn new(width: f32, height: f32, scale: f32) -> Self {
        let growth = (width / 360.0).min(height / 150.0) / scale;
        Self {
            shapes: Vec::new(),
            width,
            height,
            unit: scale * growth.max(0.1).sqrt(),
            detail: growth.sqrt().clamp(1.0, 2.5),
            margin: 16.0,
        }
    }

    fn middle(&self) -> [f32; 2] {
        [self.width / 2.0, self.height / 2.0]
    }

    /// A line with round ends.
    fn line(&mut self, a: [f32; 2], b: [f32; 2], width: f32, from: Color, to: Color) {
        let [x, y] = [b[0] - a[0], b[1] - a[1]];
        let length = x.hypot(y);
        let axis = if length > 0.0 {
            [x / length, y / length]
        } else {
            [1.0, 0.0]
        };
        self.shapes.push(Shape {
            center: [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
            axis,
            half: [(length + width) / 2.0, width / 2.0],
            radius: width / 2.0,
            blur: 0.0,
            from: with_opacity(from, 1.0),
            to: with_opacity(to, 1.0),
        });
    }

    fn dot(&mut self, center: [f32; 2], radius: f32, color: Color, opacity: f32, blur: f32) {
        self.shapes.push(Shape {
            center,
            axis: [1.0, 0.0],
            half: [radius, radius],
            radius,
            blur,
            from: with_opacity(color, opacity),
            to: with_opacity(color, opacity),
        });
    }

    /// The dark card behind the picture.
    pub fn background(&mut self, corner: f32, opacity: f32) {
        if opacity == 0.0 {
            return;
        }
        self.shapes.push(Shape {
            center: self.middle(),
            axis: [1.0, 0.0],
            half: self.middle(),
            radius: corner,
            blur: 0.0,
            from: with_opacity(BACKGROUND, opacity),
            to: with_opacity(BACKGROUND, opacity),
        });
    }

    /// Without a card the picture can use almost the whole window.
    pub fn fill(&mut self) {
        self.margin = 4.0;
    }
}

fn with_opacity(color: Color, opacity: f32) -> [f32; 4] {
    [color[0], color[1], color[2], opacity]
}

struct Particle {
    /// Position from the middle, where 1 is the edge of the window.
    position: [f32; 2],
    speed: [f32; 2],
    age: f32,
    lifetime: f32,
    size: f32,
    tone: f32,
    /// Which of the colors it has.
    place: f32,
}

/// Draws the pictures and remembers what is moving in them.
pub struct Painter {
    waves: [f32; 3],
    phase: f32,
    turn: f32,
    particles: Vec<Particle>,
    spawn: f32,
    random: u32,
}

const MAX_PARTICLES: usize = 1200;

impl Painter {
    pub fn new() -> Self {
        Self {
            waves: [0.0; 3],
            phase: 0.0,
            turn: 0.0,
            particles: Vec::new(),
            spawn: 0.0,
            random: 0x9e37_79b9,
        }
    }

    /// Something still moves although the music has stopped.
    pub fn is_moving(&self, visual: Visual) -> bool {
        match visual {
            Visual::Bars | Visual::Circle => false,
            Visual::Wave => self.waves.iter().any(|wave| *wave > 0.0),
            Visual::Particles => !self.particles.is_empty(),
        }
    }

    pub fn draw(
        &mut self,
        visual: Visual,
        style: &Style,
        canvas: &mut Canvas,
        sound: &Sound,
        elapsed: f32,
    ) {
        match visual {
            Visual::Bars => bars(style, canvas, sound),
            Visual::Wave => self.wave(style, canvas, sound, elapsed),
            Visual::Circle => self.circle(style, canvas, sound, elapsed),
            Visual::Particles => self.particles(style, canvas, sound, elapsed),
        }
    }

    fn wave(&mut self, style: &Style, canvas: &mut Canvas, sound: &Sound, elapsed: f32) {
        const PARTS: [(f32, f32); 3] = [(0.0, 0.3), (0.3, 0.62), (0.62, 1.0)];
        for (wave, (from, to)) in self.waves.iter_mut().zip(PARTS) {
            *wave = approach(*wave, sound.average(from, to), elapsed, 0.09);
            if *wave < 0.002 {
                *wave = 0.0;
            }
        }
        self.phase += elapsed * (0.9 + 2.4 * sound.level);

        let unit = canvas.unit;
        let margin = canvas.margin * unit;
        let width = canvas.width - 2.0 * margin;
        let height = (canvas.height / 2.0 - margin).min(width * 0.24);
        let steps = (width / (3.0 * unit)).clamp(24.0, 320.0) as usize;
        let [low, middle, high] = self.waves;
        for layer in (0..3).rev() {
            let depth = layer as f32;
            let phase = self.phase * (1.0 - 0.17 * depth) + depth * 1.1;
            let point = |step: usize| {
                let x = step as f32 / steps as f32;
                let sway = 0.62 * low * (TAU * 1.15 * x - phase).sin()
                    + 0.36 * middle * (TAU * 2.6 * x + 1.4 * phase).sin()
                    + 0.22 * high * (TAU * 5.3 * x - 2.1 * phase).sin();
                // Both ends of the line stay in place.
                let grip = (PI * x).sin().max(0.0).powf(0.8);
                let sway = within_one(sway * 1.25 * (1.0 - 0.2 * depth));
                let y = canvas.height / 2.0 + height * grip * sway;
                [margin + width * x, y]
            };
            let points: Vec<_> = (0..=steps).map(point).collect();
            let tone = [0.78, 0.45, 0.12][layer];
            for (step, pair) in points.windows(2).enumerate() {
                // The line is brighter in the middle.
                let glow = |step: usize| (PI * step as f32 / steps as f32).sin().max(0.0);
                let color = |step: usize| {
                    let place = step as f32 / steps as f32;
                    style.colors.tone(tone * (0.45 + 0.55 * glow(step)), place)
                };
                let thickness = (2.6 - 0.5 * depth) * unit * style.thickness.times();
                canvas.line(pair[0], pair[1], thickness, color(step), color(step + 1));
            }
        }
    }

    fn circle(&mut self, style: &Style, canvas: &mut Canvas, sound: &Sound, elapsed: f32) {
        self.turn = (self.turn + elapsed * 0.35 * sound.level) % TAU;
        let unit = canvas.unit;
        let middle = canvas.middle();
        let outside = canvas.width.min(canvas.height) / 2.0 - 0.625 * canvas.margin * unit;
        let radius = outside * 0.5 * (1.0 + 0.07 * sound.pulse);
        let longest = outside - outside * 0.5 * 1.07;

        let thickness = 2.4 * unit * style.thickness.times();
        let step = 2.2 * unit + thickness;
        // The left half mirrors the right one, so the lowest and the highest tones never meet.
        let half = ((PI * radius / step) as usize).clamp(14, 130);
        let glow = 0.10 + 0.25 * sound.pulse;
        let core = radius * (0.32 + 0.3 * sound.average(0.0, 0.25));
        let color = style.colors.tone(0.4, 0.0);
        canvas.dot(middle, core, color, glow, radius * 0.5);
        for ray in 0..half * 2 {
            let step = if ray < half { ray } else { half * 2 - 1 - ray };
            let value = sound.loudest(step as f32 / half as f32, (step + 1) as f32 / half as f32);
            let angle = self.turn - PI / 2.0 + TAU * (ray as f32 + 0.5) / (half * 2) as f32;
            let direction = [angle.cos(), angle.sin()];
            let at = |distance: f32| {
                [
                    middle[0] + direction[0] * distance,
                    middle[1] + direction[1] * distance,
                ]
            };
            let end = radius + longest * value;
            let place = step as f32 / (half - 1) as f32;
            let from = style.colors.tone(0.3 + 0.2 * value, place);
            let to = style.colors.tone(0.25 + 0.75 * value, place);
            canvas.line(at(radius), at(end), thickness, from, to);
        }
    }

    fn particles(&mut self, style: &Style, canvas: &mut Canvas, sound: &Sound, elapsed: f32) {
        self.spawn += elapsed * 70.0 * sound.level * canvas.detail;
        let burst = if sound.beat {
            26.0 * canvas.detail
        } else {
            0.0
        };
        let count = self.spawn as usize + burst as usize;
        self.spawn = self.spawn.fract();
        for _ in 0..count {
            if self.particles.len() >= MAX_PARTICLES {
                break;
            }
            let angle = TAU * self.chance();
            let speed = (0.12 + 0.5 * self.chance()) * (0.6 + 0.9 * sound.level);
            let particle = Particle {
                position: [angle.cos() * 0.1, angle.sin() * 0.1],
                speed: [angle.cos() * speed, angle.sin() * speed],
                age: 0.0,
                lifetime: 1.4 + 1.8 * self.chance(),
                size: 0.9 + 2.0 * self.chance() * self.chance(),
                tone: 0.3 + 0.7 * self.chance(),
                place: self.chance(),
            };
            self.particles.push(particle);
        }

        // Everything speeds up a little on a beat.
        let push = 1.0 + 1.6 * sound.pulse;
        self.particles.retain_mut(|particle| {
            particle.age += elapsed;
            for (position, speed) in particle.position.iter_mut().zip(particle.speed) {
                *position += speed * push * elapsed;
            }
            particle.age < particle.lifetime
                && particle.position.iter().all(|side| side.abs() < 1.0)
        });

        let unit = canvas.unit;
        let middle = canvas.middle();
        let side = canvas.width.min(canvas.height) / 2.0;
        let core = side * (0.1 + 0.16 * sound.average(0.0, 0.25) + 0.05 * sound.pulse);
        canvas.dot(middle, core, style.colors.tone(0.35, 0.0), 0.35, core * 0.9);
        canvas.dot(
            middle,
            core * 0.45,
            style.colors.tone(0.8, 0.0),
            0.9,
            core * 0.2,
        );
        for particle in &self.particles {
            let [x, y] = particle.position;
            // A soft start, a slow end, and nothing is cut off at the edge.
            let appear = (particle.age / 0.2).min(1.0);
            let fade = 1.0 - particle.age / particle.lifetime;
            let border = ((1.0 - x.abs().max(y.abs())) / 0.2).min(1.0);
            let radius =
                particle.size * unit * canvas.detail.sqrt() * style.thickness.times().sqrt();
            canvas.dot(
                [
                    middle[0] + (middle[0] - radius) * x,
                    middle[1] + (middle[1] - radius) * y,
                ],
                radius,
                style.colors.tone(particle.tone, particle.place),
                appear * fade * border,
                0.0,
            );
        }
    }

    /// A random number from 0 to 1 (xorshift).
    fn chance(&mut self) -> f32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 17;
        self.random ^= self.random << 5;
        self.random as f32 / u32::MAX as f32
    }
}

/// Leaves small numbers almost the same and keeps large ones between -1 and 1.
fn within_one(value: f32) -> f32 {
    value / (1.0 + value.powi(4)).powf(0.25)
}

fn bars(style: &Style, canvas: &mut Canvas, sound: &Sound) {
    let unit = canvas.unit;
    let margin = canvas.margin * unit;
    let width = 4.6 * unit * style.thickness.times();
    let step = width + 3.4 * unit * style.thickness.times().sqrt();
    let room = canvas.width - 2.0 * margin;
    let count = (((room - width) / step) as usize + 1).clamp(4, crate::spectrum::BANDS);
    // With a card the bars keep a pleasant shape, without it they use all the room.
    let tallest = if canvas.margin < 16.0 { 1.0 } else { 0.42 };
    let height = (canvas.height - 2.0 * margin).min(room * tallest);
    // Round ends stick out of the line by half of its width.
    let reach = (height - width) / 2.0;
    let middle = canvas.height / 2.0;
    let left = (canvas.width - (count - 1) as f32 * step) / 2.0;
    for bar in 0..count {
        let value = sound.loudest(bar as f32 / count as f32, (bar + 1) as f32 / count as f32);
        let x = left + bar as f32 * step;
        let place = bar as f32 / (count - 1) as f32;
        let dark = style.colors.tone(0.12, place);
        let light = style.colors.tone(0.12 + 0.78 * value, place);
        let mut grow = |from: f32, to: f32| canvas.line([x, from], [x, to], width, dark, light);
        match style.growth {
            Growth::Bottom => grow(middle + reach, middle + reach - 2.0 * reach * value),
            Growth::Top => grow(middle - reach, middle - reach + 2.0 * reach * value),
            Growth::Middle => {
                grow(middle, middle - reach * value);
                grow(middle, middle + reach * value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spectrum::{Analyzer, WINDOW};

    /// Four seconds of invented music and four seconds of silence after it.
    fn concert() -> Vec<Sound> {
        let mut analyzer = Analyzer::new();
        let mut samples = vec![0.0; WINDOW];
        (0..480)
            .map(|frame| {
                if frame < 240 {
                    crate::audio::demo(&mut samples, 48_000, f64::from(frame) / 60.0);
                } else {
                    samples.fill(0.0);
                }
                analyzer.update(&samples, 48_000, 1.0 / 60.0);
                analyzer.sound.clone()
            })
            .collect()
    }

    fn style(palette: Palette, thickness: Thickness, growth: Growth) -> Style {
        Style {
            colors: Colors::new(palette, &[], Background::Dark),
            thickness,
            growth,
        }
    }

    #[test]
    fn pictures_stay_inside_the_window_and_come_to_rest() {
        let concert = concert();
        assert!(concert[200].level > 0.1);
        assert!(concert[479].is_silent());
        // Every look is shown once, and not with every other one.
        let looks = [
            (Thickness::Normal, Growth::Bottom, false),
            (Thickness::Thin, Growth::Middle, true),
            (Thickness::Thick, Growth::Top, true),
        ];
        for (visual, (thickness, growth, fill)) in Visual::ALL
            .into_iter()
            .flat_map(|visual| looks.map(|look| (visual, look)))
        {
            let style = style(Palette::Mist, thickness, growth);
            for size in [
                (450.0, 187.5),
                (200.0, 100.0),
                (300.0, 900.0),
                (1920.0, 1080.0),
            ] {
                let mut painter = Painter::new();
                for sound in &concert {
                    let mut canvas = Canvas::new(size.0, size.1, 1.25);
                    if fill {
                        canvas.fill();
                    }
                    painter.draw(visual, &style, &mut canvas, sound, 1.0 / 60.0);
                    assert!((1..2000).contains(&canvas.shapes.len()));
                    for shape in &canvas.shapes {
                        let reach = [0, 1].map(|side| {
                            let across = [shape.axis[1], shape.axis[0]][side].abs();
                            shape.axis[side].abs() * shape.half[0] + across * shape.half[1]
                        });
                        for (side, limit) in [canvas.width, canvas.height].into_iter().enumerate() {
                            let from = shape.center[side] - reach[side];
                            let to = shape.center[side] + reach[side];
                            let inside = from >= -0.5 && to <= limit + 0.5;
                            assert!(inside, "{visual:?} {size:?}: {from}..{to} of {limit}");
                        }
                    }
                }
                assert!(!painter.is_moving(visual), "{visual:?}");
            }
        }
    }

    #[test]
    fn colors_change_along_the_picture() {
        let near = |a: Color, b: Color| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01);
        let plain = Colors::new(Palette::Mist, &[], Background::Dark);
        assert!(near(plain.tone(0.5, 0.0), plain.tone(0.5, 1.0)));
        assert_eq!(plain.main(), [0x80, 0x90, 0xad]);

        let two = [[255, 0, 0], [0, 0, 255]];
        let colors = Colors::new(Palette::Custom, &two, Background::Dark);
        let [red, _, blue] = colors.tone(1.0, 0.0);
        assert!(red > 0.95 && blue < 0.2);
        let [red, _, blue] = colors.tone(1.0, 1.0);
        assert!(red < 0.2 && blue > 0.95);
        let [red, _, blue] = colors.tone(1.0, 0.5);
        assert!((red - blue).abs() < 0.01);

        // Nothing is chosen yet, and dark tones are lighter without a card.
        let clear = Colors::new(Palette::Custom, &[], Background::Clear);
        assert!(clear.tone(0.0, 0.0)[0] > plain.tone(0.0, 0.0)[0] + 0.05);
        assert!(near(clear.tone(1.0, 0.0), plain.tone(1.0, 0.0)));
    }

    #[test]
    fn choices_go_around() {
        assert_eq!(next(&Visual::ALL, Visual::Bars, 1), Visual::Wave);
        assert_eq!(next(&Visual::ALL, Visual::Particles, 1), Visual::Bars);
        assert_eq!(next(&Visual::ALL, Visual::Bars, -1), Visual::Particles);
    }
}
