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
pub const WHITE: Color = rgb(0xffffff);

pub fn mix(from: Color, to: Color, part: f32) -> Color {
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
    Ring,
    Stars,
    Liquid,
}

impl Visual {
    pub const ALL: [Self; 7] = [
        Self::Bars,
        Self::Wave,
        Self::Circle,
        Self::Particles,
        Self::Ring,
        Self::Stars,
        Self::Liquid,
    ];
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

pub fn color_of(color: Rgb) -> Color {
    color.map(|part| f32::from(part) / 255.0)
}

/// Dark, middle and light tone of one color.
type Tones = [Color; 3];

/// The colors of a picture. More than one item means a gradual change from the first to the last.
#[derive(Clone)]
pub struct Colors {
    stops: Vec<Tones>,
    /// Makes dark tones lighter where there is no dark card behind them.
    lift: f32,
}

/// Dark and light tones that suit a calm color.
fn soft(middle: Color) -> Tones {
    [
        mix(middle, BACKGROUND, 0.5),
        middle,
        mix(middle, WHITE, 0.62),
    ]
}

impl Colors {
    /// `opacity` is the one of the card behind the picture.
    pub fn new(palette: Palette, custom: &[Rgb], opacity: f32) -> Self {
        let several = |middles: &[u32]| middles.iter().map(|hex| soft(rgb(*hex))).collect();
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
                return Self::new(Palette::Mist, &[], opacity);
            }
            // The brightest places have the chosen color itself.
            Palette::Custom => custom
                .iter()
                .map(|color| {
                    let color = color_of(*color);
                    [
                        mix(color, BACKGROUND, 0.6),
                        mix(color, BACKGROUND, 0.2),
                        mix(color, WHITE, 0.12),
                    ]
                })
                .collect(),
        };
        Self::with_stops(stops, opacity)
    }

    /// Colors taken from the cover of a song, at least one.
    pub fn of_cover(cover: &[Color], opacity: f32) -> Self {
        Self::with_stops(cover.iter().copied().map(soft).collect(), opacity)
    }

    fn with_stops(stops: Vec<Tones>, opacity: f32) -> Self {
        let lift = 0.35 * (1.0 - opacity);
        Self { stops, lift }
    }

    /// The first color, for the start of a color dialog.
    pub fn main(&self) -> Rgb {
        self.stops[0][1].map(|part| (part * 255.0).round() as u8)
    }

    /// `part`: 0 is dark, 1 is light. `place`: 0 is the first color, 1 is the last one.
    pub fn tone(&self, part: f32, place: f32) -> Color {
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

/// What is behind the picture in the widget. The settings window also allows everything between.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Background {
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

/// Where the bars and the liquid grow from.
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
    /// How many times thicker than usual the lines are.
    pub thickness: f32,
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

/// Which side of a text its position belongs to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// One line of text.
#[derive(Clone, Debug)]
pub struct Label {
    pub text: String,
    /// The side given by `align`, and the middle of the height.
    pub position: [f32; 2],
    pub align: Align,
    /// Height of the font in pixels.
    pub size: f32,
    pub bold: bool,
    pub color: [f32; 4],
    /// A longer text is cut and ends with dots.
    pub room: f32,
}

pub struct Canvas {
    pub shapes: Vec<Shape>,
    /// Drawn over all shapes.
    pub labels: Vec<Label>,
    pub width: f32,
    pub height: f32,
    /// The size of one detail unit in pixels. It grows slower than the window, so a full screen
    /// shows more details and not only bigger ones.
    pub unit: f32,
    /// How many times more small details fit in the window than in the usual widget.
    detail: f32,
    /// Between the picture and the edges of the window, in units.
    pub margin: f32,
}

impl Canvas {
    pub fn new(width: f32, height: f32, scale: f32) -> Self {
        let growth = (width / 360.0).min(height / 150.0) / scale;
        Self {
            shapes: Vec::new(),
            labels: Vec::new(),
            width,
            height,
            unit: scale * growth.max(0.1).sqrt(),
            detail: growth.sqrt().clamp(1.0, 2.5),
            margin: 16.0,
        }
    }

    /// An empty canvas with details of the same size and another height.
    pub fn part(&self, height: f32) -> Self {
        Self {
            shapes: Vec::new(),
            labels: Vec::new(),
            height,
            ..*self
        }
    }

    /// Puts another picture on this one.
    pub fn put(&mut self, picture: Self, position: [f32; 2]) {
        let [x, y] = position;
        self.shapes
            .extend(picture.shapes.into_iter().map(|shape| Shape {
                center: [shape.center[0] + x, shape.center[1] + y],
                ..shape
            }));
    }

    pub fn middle(&self) -> [f32; 2] {
        [self.width / 2.0, self.height / 2.0]
    }

    /// A line with round ends.
    pub fn line(&mut self, a: [f32; 2], b: [f32; 2], width: f32, from: Color, to: Color) {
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

    pub fn dot(&mut self, center: [f32; 2], radius: f32, color: Color, opacity: f32, blur: f32) {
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

    /// A rectangle with round corners: left, top, width and height.
    pub fn block(&mut self, [x, y, width, height]: [f32; 4], radius: f32, color: [f32; 4]) {
        let half = [width / 2.0, height / 2.0];
        self.shapes.push(Shape {
            center: [x + half[0], y + half[1]],
            axis: [1.0, 0.0],
            half,
            radius: radius.min(half[0]).min(half[1]),
            blur: 0.0,
            from: color,
            to: color,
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

pub fn with_opacity(color: Color, opacity: f32) -> [f32; 4] {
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

/// A star on its way to the viewer.
struct Star {
    /// Position from the middle at the greatest distance.
    place: [f32; 2],
    /// 1 is far away, and it gets smaller on the way.
    distance: f32,
    /// Which tones make it shine.
    band: f32,
    size: f32,
    color: f32,
}

/// A drop that has jumped out of the liquid.
struct Drop {
    /// Across and up, where 1 is the whole picture.
    position: [f32; 2],
    speed: [f32; 2],
    size: f32,
}

/// Points along the surface of the liquid.
const SURFACE: usize = 160;
/// The liquid that is always there.
const POOL: f32 = 0.05;

/// Draws the pictures and remembers what is moving in them.
pub struct Painter {
    waves: [f32; 3],
    phase: f32,
    turn: f32,
    particles: Vec<Particle>,
    spawn: f32,
    ring: [f32; 7],
    stars: Vec<Star>,
    /// Height and speed of every point.
    surface: Vec<[f32; 2]>,
    drops: Vec<Drop>,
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
            ring: [0.0; 7],
            stars: Vec::new(),
            surface: vec![[0.0; 2]; SURFACE],
            drops: Vec::new(),
            random: 0x9e37_79b9,
        }
    }

    /// Something still moves although the music has stopped.
    pub fn is_moving(&self, visual: Visual) -> bool {
        match visual {
            // The stars stop together with the music.
            Visual::Bars | Visual::Circle | Visual::Stars => false,
            Visual::Wave => self.waves.iter().any(|wave| *wave > 0.0),
            Visual::Particles => !self.particles.is_empty(),
            Visual::Ring => self.ring.iter().any(|part| *part > 0.0),
            Visual::Liquid => {
                !self.drops.is_empty() || self.surface.iter().any(|point| *point != [0.0; 2])
            }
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
            Visual::Ring => self.ring(style, canvas, sound, elapsed),
            Visual::Stars => self.stars(style, canvas, sound, elapsed),
            Visual::Liquid => self.liquid(style, canvas, sound, elapsed),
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
                let thickness = (2.6 - 0.5 * depth) * unit * style.thickness;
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

        let thickness = 2.4 * unit * style.thickness;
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
            let radius = particle.size * unit * canvas.detail.sqrt() * style.thickness.sqrt();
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

    fn ring(&mut self, style: &Style, canvas: &mut Canvas, sound: &Sound, elapsed: f32) {
        let count = self.ring.len() as f32;
        for (index, part) in self.ring.iter_mut().enumerate() {
            let from = index as f32 / count;
            let target = sound.average(from, from + 1.0 / count);
            *part = approach(*part, target, elapsed, 0.08);
            if *part < 0.002 {
                *part = 0.0;
            }
        }
        self.phase += elapsed * (0.5 + 1.8 * sound.level);

        let unit = canvas.unit;
        let middle = canvas.middle();
        let thickness = 2.6 * unit * style.thickness;
        let outside = canvas.width.min(canvas.height) / 2.0 - 0.625 * canvas.margin * unit;
        let room = outside - thickness / 2.0;
        let radius = room * 0.68;
        let glow = 0.08 + 0.22 * sound.pulse;
        let color = style.colors.tone(0.4, 0.0);
        canvas.dot(middle, radius * 0.75, color, glow, radius * 0.7);
        let steps = (TAU * radius / (2.0 * unit)).clamp(90.0, 480.0) as usize;
        for layer in (0..3).rev() {
            let depth = layer as f32;
            let point = |step: usize| {
                let angle = TAU * (step % steps) as f32 / steps as f32;
                // Whole numbers of waves, so the end of the line meets its start.
                let sway: f32 = self
                    .ring
                    .iter()
                    .enumerate()
                    .map(|(index, part)| {
                        let direction = if index % 2 == 0 { 1.0 } else { -1.0 };
                        let turn = direction * self.phase * (1.0 + 0.23 * index as f32);
                        let waves = index as f32 + 2.0;
                        0.55 * part * (waves * angle + turn + 0.8 * depth).sin()
                    })
                    .sum();
                let sway = within_one(sway * (1.0 - 0.2 * depth));
                let distance = radius + (room - radius) * sway;
                [
                    middle[0] + distance * angle.sin(),
                    middle[1] - distance * angle.cos(),
                ]
            };
            let points: Vec<_> = (0..=steps).map(point).collect();
            let tone = [0.8, 0.45, 0.15][layer];
            let color = |step: usize| {
                // The colors come back on the other side.
                let place = 1.0 - (2.0 * step as f32 / steps as f32 - 1.0).abs();
                style.colors.tone(tone, place)
            };
            let thickness = thickness * (1.0 - 0.2 * depth);
            for (step, pair) in points.windows(2).enumerate() {
                canvas.line(pair[0], pair[1], thickness, color(step), color(step + 1));
            }
        }
    }

    fn stars(&mut self, style: &Style, canvas: &mut Canvas, sound: &Sound, elapsed: f32) {
        const NEAREST: f32 = 0.12;
        let count = (130.0 * canvas.detail * canvas.detail) as usize;
        self.stars.truncate(count);
        while self.stars.len() < count {
            let distance = NEAREST + (1.0 - NEAREST) * self.chance();
            let star = self.star(distance);
            self.stars.push(star);
        }

        let speed = 0.42 * sound.level + 0.5 * sound.pulse * sound.level;
        let unit = canvas.unit;
        let middle = canvas.middle();
        for index in 0..count {
            let star = &mut self.stars[index];
            star.distance -= speed * elapsed;
            let at = |star: &Star, distance: f32| star.place.map(|side| side * 0.3 / distance);
            let gone = |[x, y]: [f32; 2]| x.abs().max(y.abs()) >= 1.0;
            if star.distance < NEAREST || gone(at(star, star.distance)) {
                self.stars[index] = self.star(1.0);
            }
            let star = &self.stars[index];
            let near = 1.0 - star.distance;
            let value = sound.loudest(star.band, star.band);
            let radius = star.size * unit * (0.35 + 0.9 * near) * style.thickness.sqrt();
            let [x, y] = at(star, star.distance);
            let border = ((1.0 - x.abs().max(y.abs())) / 0.15).min(1.0);
            let light = (0.3 + 0.7 * value) * (near * 4.0).min(1.0) * border;
            let color = style.colors.tone(0.35 + 0.65 * value, star.color);
            let pixel = |[x, y]: [f32; 2]| {
                [
                    middle[0] + (middle[0] - radius) * x,
                    middle[1] + (middle[1] - radius) * y,
                ]
            };
            // Fast stars leave a trail towards the middle.
            let head = pixel([x, y]);
            let tail = pixel(at(star, star.distance + speed * 0.09));
            canvas.line(tail, head, radius * 2.0, color, color);
            if let Some(shape) = canvas.shapes.last_mut() {
                shape.from[3] = light * 0.15;
                shape.to[3] = light;
            }
        }
    }

    fn star(&mut self, distance: f32) -> Star {
        Star {
            place: [2.0 * self.chance() - 1.0, 2.0 * self.chance() - 1.0],
            distance,
            band: self.chance(),
            size: 0.8 + 1.3 * self.chance() * self.chance(),
            color: self.chance(),
        }
    }

    fn liquid(&mut self, style: &Style, canvas: &mut Canvas, sound: &Sound, elapsed: f32) {
        let unit = canvas.unit;
        let margin = canvas.margin * unit;
        let room = canvas.width - 2.0 * margin;
        let columns = (room / (24.0 * unit * style.thickness)).clamp(3.0, 22.0) as usize;
        self.flow(columns, sound, elapsed);

        let line = 2.0 * unit * style.thickness.sqrt();
        let height = canvas.height - 2.0 * margin - line;
        let middle = canvas.height / 2.0;
        let level = |x: f32| {
            let position = x.clamp(0.0, 1.0) * (SURFACE - 1) as f32;
            // A smooth curve through the points, which are rare on a large screen.
            let at = |step: isize| {
                let point = (position as isize + step).clamp(0, SURFACE as isize - 1);
                self.surface[point as usize][0]
            };
            let part = position.fract();
            let [a, b, c, d] = [at(-1), at(0), at(1), at(2)];
            let bend = 2.0 * a - 5.0 * b + 4.0 * c - d + (3.0 * (b - c) + d - a) * part;
            let value = b + 0.5 * part * (c - a + part * bend);
            POOL + (1.0 - POOL) * value.clamp(0.0, 1.0)
        };
        // Every direction is a start, an end and a share of the height.
        let directions: &[[f32; 2]] = match style.growth {
            Growth::Bottom => &[[0.5, -1.0]],
            Growth::Top => &[[-0.5, 1.0]],
            Growth::Middle => &[[0.0, -0.5], [0.0, 0.5]],
        };
        let corner = if style.growth == Growth::Middle {
            0.0
        } else {
            8.0 * unit
        };
        let step = (room / 450.0).max(1.2 * unit);
        for [start, share] in directions {
            let bottom = middle + start * height;
            let mut next = 0.0;
            while next < room - 0.5 {
                // The round corners need thinner slices.
                let near = next < corner || next > room - corner - step;
                let step = if near { 1.0 } else { step }.min(room - next);
                let x = next + step / 2.0;
                next += step;
                let value = level(x / room);
                // The lower corners are round.
                let edge = if x < room / 2.0 { 0.0 } else { 1.0 };
                let corner = corner.min((share * height * level(edge)).abs());
                let side = (corner - x.min(room - x)).max(0.0);
                let cut = corner - (corner * corner - side * side).max(0.0).sqrt();
                let top = bottom + share * height * value;
                let from = bottom + share.signum() * cut.min((top - bottom).abs());
                let place = x / room;
                canvas.shapes.push(Shape {
                    center: [margin + x, (from + top) / 2.0],
                    axis: [0.0, share.signum()],
                    // Slices overlap a little, so there are no gaps between them.
                    half: [(top - from).abs() / 2.0, step / 2.0 + 0.5],
                    radius: 0.0,
                    blur: 0.0,
                    from: with_opacity(style.colors.tone(0.06, place), 1.0),
                    to: with_opacity(style.colors.tone(0.14 + 0.46 * value, place), 1.0),
                });
            }
            let inset = line / 2.0 / room;
            let steps = (room / (1.6 * unit)).clamp(60.0, 400.0) as usize;
            let point = |step: usize| {
                let x = inset + (1.0 - 2.0 * inset) * step as f32 / steps as f32;
                let value = level(x);
                (
                    [margin + room * x, bottom + share * height * value],
                    style.colors.tone(0.45 + 0.55 * value, x),
                )
            };
            for step in 1..=steps {
                let ((a, from), (b, to)) = (point(step - 1), point(step));
                canvas.line(a, b, line, from, to);
            }
            for drop in &self.drops {
                let [x, y] = drop.position;
                let radius = drop.size * unit * style.thickness.sqrt();
                let center = [
                    margin + radius + (room - 2.0 * radius) * x,
                    bottom + share * (height - radius) * y,
                ];
                canvas.dot(center, radius, style.colors.tone(0.8, x), 1.0, 0.0);
            }
        }
    }

    /// Moves the liquid. Every point is on a spring and pulls its neighbors along.
    fn flow(&mut self, columns: usize, sound: &Sound, elapsed: f32) {
        const SPRING: f32 = 260.0;
        const NEIGHBORS: f32 = 900.0;
        const DAMPING: f32 = 11.0;
        const GRAVITY: f32 = 3.2;
        let targets: Vec<f32> = (0..SURFACE)
            .map(|point| {
                let x = point as f32 / (SURFACE - 1) as f32 * columns as f32;
                (0..columns)
                    .map(|column| {
                        let part = 1.0 / columns as f32;
                        let value = sound.loudest(column as f32 * part, (column + 1) as f32 * part);
                        let away = (x - column as f32 - 0.5) / 0.36;
                        0.9 * value * (-away * away).exp()
                    })
                    .sum::<f32>()
                    .min(1.0)
            })
            .collect();

        if sound.beat {
            for _ in 0..5 {
                let x = 0.04 + 0.92 * self.chance();
                let [height, _] = self.surface[(x * (SURFACE - 1) as f32) as usize];
                // Not so high that the drop leaves the picture.
                let highest = (2.0 * GRAVITY * (0.95 - height).max(0.0)).sqrt();
                let drop = Drop {
                    position: [x, height],
                    speed: [
                        0.1 * (self.chance() - 0.5),
                        highest * (0.45 + 0.5 * self.chance()),
                    ],
                    size: 1.4 + 1.6 * self.chance(),
                };
                if self.drops.len() < 60 {
                    self.drops.push(drop);
                }
            }
        }

        // Short steps keep the springs calm after a long frame.
        let steps = (elapsed * 120.0).ceil().max(1.0);
        let time = elapsed / steps;
        for _ in 0..steps as usize {
            let heights: Vec<f32> = self.surface.iter().map(|point| point[0]).collect();
            for (index, [height, speed]) in self.surface.iter_mut().enumerate() {
                let left = heights[index.saturating_sub(1)];
                let right = heights[(index + 1).min(SURFACE - 1)];
                let force = SPRING * (targets[index] - *height)
                    + NEIGHBORS * (left + right - 2.0 * *height)
                    - DAMPING * *speed;
                *speed += force * time;
                *height += *speed * time;
            }
            let surface = &mut self.surface;
            self.drops.retain_mut(|drop| {
                drop.speed[1] -= GRAVITY * time;
                drop.position[0] = (drop.position[0] + drop.speed[0] * time).clamp(0.0, 1.0);
                drop.position[1] = (drop.position[1] + drop.speed[1] * time).min(1.0);
                let point = (drop.position[0] * (SURFACE - 1) as f32) as usize;
                let falls = drop.speed[1] < 0.0 && drop.position[1] <= surface[point][0];
                if falls {
                    // The drop makes a small wave.
                    let end = (point + 3).min(SURFACE);
                    for place in &mut surface[point.saturating_sub(2)..end] {
                        place[1] += 0.35 * drop.speed[1];
                    }
                }
                !falls
            });
        }
        let still = |[height, speed]: &[f32; 2]| height.abs() < 0.002 && speed.abs() < 0.01;
        if sound.is_silent() && self.surface.iter().all(still) {
            self.surface.fill([0.0; 2]);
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
    let width = 4.6 * unit * style.thickness;
    let step = width + 3.4 * unit * style.thickness.sqrt();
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

    fn style(palette: Palette, thickness: f32, growth: Growth) -> Style {
        Style {
            colors: Colors::new(palette, &[], 1.0),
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
            (1.0, Growth::Bottom, false),
            (0.4, Growth::Middle, true),
            (2.5, Growth::Top, true),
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
                            let [length, width] = shape.half.map(|half| half - shape.radius);
                            shape.axis[side].abs() * length + across * width + shape.radius
                        });
                        for (side, limit) in [canvas.width, canvas.height].into_iter().enumerate() {
                            let from = shape.center[side] - reach[side];
                            let to = shape.center[side] + reach[side];
                            let inside = from >= -0.5 && to <= limit + 0.5;
                            assert!(inside, "{visual:?} {size:?}: {from}..{to} of {limit}");
                        }
                    }
                }
                assert!(!painter.is_moving(visual), "{visual:?} {size:?}");
            }
        }
    }

    #[test]
    fn colors_change_along_the_picture() {
        let near = |a: Color, b: Color| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01);
        let plain = Colors::new(Palette::Mist, &[], 1.0);
        assert!(near(plain.tone(0.5, 0.0), plain.tone(0.5, 1.0)));
        assert_eq!(plain.main(), [0x80, 0x90, 0xad]);

        let two = [[255, 0, 0], [0, 0, 255]];
        let colors = Colors::new(Palette::Custom, &two, 1.0);
        let [red, _, blue] = colors.tone(1.0, 0.0);
        assert!(red > 0.95 && blue < 0.2);
        let [red, _, blue] = colors.tone(1.0, 1.0);
        assert!(red < 0.2 && blue > 0.95);
        let [red, _, blue] = colors.tone(1.0, 0.5);
        assert!((red - blue).abs() < 0.01);

        // Nothing is chosen yet, and dark tones are lighter without a card.
        let clear = Colors::new(Palette::Custom, &[], 0.0);
        assert!(clear.tone(0.0, 0.0)[0] > plain.tone(0.0, 0.0)[0] + 0.05);
        assert!(near(clear.tone(1.0, 0.0), plain.tone(1.0, 0.0)));
    }

    #[test]
    fn choices_go_around() {
        assert_eq!(next(&Visual::ALL, Visual::Bars, 1), Visual::Wave);
        assert_eq!(next(&Visual::ALL, Visual::Liquid, 1), Visual::Bars);
        assert_eq!(next(&Visual::ALL, Visual::Bars, -1), Visual::Liquid);
    }
}
