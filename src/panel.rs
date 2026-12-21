//! The settings window. It is made of the same shapes as the pictures, so every change is seen at
//! once in the small previews and in the widget itself.

use std::error::Error;
use std::ops::RangeInclusive;

use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use winit::platform::windows::WindowAttributesExtWindows;
use winit::window::{CursorIcon, Window, WindowButtons, WindowLevel};

use crate::app::{Command, icon};
use crate::audio;
use crate::locale::Text;
use crate::screen::Screen;
use crate::settings::{
    DELAY, MOST_LOOKS, MOTION, SENSITIVITY, SavedLook, Settings, THICKNESS, Title,
};
use crate::spectrum::{Analyzer, Sound, WINDOW};
use crate::visuals::{
    Align, BACKGROUND, Canvas, Color, Colors, Growth, Label, Painter, Palette, Style, Visual,
    WHITE, color_of, mix, with_opacity,
};
use crate::windows;

const WINDOW_CLASS: &str = "WavlingSettings";
/// All places and sizes in this file are in units that Windows makes larger on dense screens.
const SIZE: [f32; 2] = [760.0, 490.0];

const LEFT: f32 = 24.0;
const LEFT_WIDTH: f32 = 344.0;
const RIGHT: f32 = 408.0;
const RIGHT_WIDTH: f32 = 328.0;
/// Sliders and choices start here, after their names.
const VALUE: f32 = RIGHT + 140.0;
const VALUE_WIDTH: f32 = RIGHT_WIDTH - 140.0;
const TILE: [f32; 2] = [80.0, 52.0];
const LONGEST_NAME: usize = 24;

const TEXT: Color = [0.90, 0.90, 0.92];
const PALE: Color = [0.60, 0.60, 0.63];
const RAISED: Color = [0.165, 0.165, 0.176];
const TRACK: Color = [0.25, 0.25, 0.265];

/// Left, top, width and height.
type Area = [f32; 4];

fn contains([x, y, width, height]: Area, point: [f32; 2]) -> bool {
    (x..x + width).contains(&point[0]) && (y..y + height).contains(&point[1])
}

fn wider([x, y, width, height]: Area, by: f32) -> Area {
    [x - by, y - by, width + 2.0 * by, height + 2.0 * by]
}

/// Something that is set with a slider.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Dial {
    Background,
    Thickness,
    Sensitivity,
    Motion,
    Delay,
}

impl Dial {
    const ALL: [Self; 5] = [
        Self::Background,
        Self::Thickness,
        Self::Sensitivity,
        Self::Motion,
        Self::Delay,
    ];

    fn value(self, settings: &Settings) -> f32 {
        match self {
            Self::Background => settings.look.background,
            Self::Thickness => settings.look.thickness,
            Self::Sensitivity => settings.look.sensitivity,
            Self::Motion => settings.look.motion,
            Self::Delay => settings.delay_ms as f32,
        }
    }

    fn range(self) -> RangeInclusive<f32> {
        match self {
            Self::Background => 0.0..=1.0,
            Self::Thickness => THICKNESS,
            Self::Sensitivity => SENSITIVITY,
            Self::Motion => MOTION,
            Self::Delay => DELAY,
        }
    }

    /// These say how many times more than usual, and the usual value is in the middle.
    fn is_ratio(self) -> bool {
        !matches!(self, Self::Background | Self::Delay)
    }

    /// The place of the knob, from 0 to 1.
    fn position(self, value: f32) -> f32 {
        let (least, most) = self.range().into_inner();
        let position = if self.is_ratio() {
            (value / least).ln() / (most / least).ln()
        } else {
            (value - least) / (most - least)
        };
        position.clamp(0.0, 1.0)
    }

    fn at(self, position: f32) -> f32 {
        let (least, most) = self.range().into_inner();
        let position = position.clamp(0.0, 1.0);
        if !self.is_ratio() {
            let value = least + (most - least) * position;
            let step = if self == Self::Delay { 10.0 } else { 0.05 };
            // Divided and not multiplied, so 0.55 is saved as 0.55.
            return (value / step).round() / (1.0 / step);
        }
        // The usual value is easy to find again.
        if (position - 0.5).abs() < 0.03 {
            return 1.0;
        }
        let value = least * (most / least).powf(position);
        ((value * 20.0).round() / 20.0).clamp(least, most)
    }

    fn command(self, value: f32) -> Command {
        match self {
            Self::Background => Command::Background(value),
            Self::Thickness => Command::Thickness(value),
            Self::Sensitivity => Command::Sensitivity(value),
            Self::Motion => Command::Motion(value),
            Self::Delay => Command::Delay(value.round() as u64),
        }
    }

    fn name(self, text: &Text) -> &'static str {
        match self {
            Self::Background => text.background,
            Self::Thickness => text.thickness,
            Self::Sensitivity => text.sensitivity,
            Self::Motion => text.motion,
            Self::Delay => text.delay,
        }
    }

    fn write(self, value: f32, text: &Text) -> String {
        match self {
            Self::Background => format!("{:.0}%", value * 100.0),
            Self::Delay => format!("{value:.0} {}", text.milliseconds),
            _ => format!("×{value:.2}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Picture(Visual),
    Swatch(Palette),
    OwnColor {
        second: bool,
    },
    Slider(Dial),
    Choice {
        name: &'static str,
        chosen: bool,
        command: Command,
    },
    Switch {
        name: &'static str,
        on: bool,
        command: Command,
    },
    Look(usize),
    RemoveLook(usize),
    SaveLook,
    Reset,
}

#[derive(Clone, Copy, Debug)]
struct Control {
    area: Area,
    kind: Kind,
}

/// What the user wants.
#[derive(Debug, PartialEq)]
pub enum Wish {
    Run(Command),
    Rename(usize, String),
    Close,
}

/// Everything that the window shows.
pub struct View<'a> {
    pub text: &'static Text,
    pub settings: &'a Settings,
    /// The colors that are on the widget now.
    pub colors: Colors,
}

/// The contents of the window, which do not need the window itself.
pub struct Board {
    painters: Vec<Painter>,
    /// Shown in the previews while nothing plays.
    sample: Sound,
    starts_with_windows: bool,
    mouse: Option<[f32; 2]>,
    dragged: Option<Dial>,
    /// The control that the keyboard works with.
    focus: Option<usize>,
    /// The name that is being changed.
    editing: Option<(usize, String)>,
}

fn controls(text: &Text, settings: &Settings, starts_with_windows: bool) -> Vec<Control> {
    let look = &settings.look;
    let mut all = Vec::new();
    let mut add = |area: Area, kind: Kind| all.push(Control { area, kind });

    for (index, visual) in Visual::ALL.into_iter().enumerate() {
        let x = LEFT + (index % 4) as f32 * (TILE[0] + 8.0);
        let y = 48.0 + (index / 4) as f32 * 82.0;
        add([x, y, TILE[0], TILE[1] + 20.0], Kind::Picture(visual));
    }

    let mut x = LEFT;
    for palette in Palette::ALL {
        let width = if palette.is_gradient() { 28.0 } else { 20.0 };
        add([x, 254.0, width, 20.0], Kind::Swatch(palette));
        x += width + 5.0;
    }
    for second in [false, true] {
        add([x, 254.0, 20.0, 20.0], Kind::OwnColor { second });
        x += 25.0;
    }
    let mut switch = |area: Area, name: &'static str, on: bool, command: Command| {
        add(area, Kind::Switch { name, on, command });
    };
    switch(
        [LEFT, 286.0, LEFT_WIDTH, 28.0],
        text.cover_colors,
        look.cover_colors,
        Command::CoverColors(!look.cover_colors),
    );

    let behavior = [
        (
            text.always_on_top,
            settings.always_on_top,
            Command::AlwaysOnTop,
        ),
        (text.locked, settings.locked, Command::Lock),
        (
            text.click_through,
            settings.click_through,
            Command::ClickThrough,
        ),
        (
            text.start_with_windows,
            starts_with_windows,
            Command::StartWithWindows(!starts_with_windows),
        ),
    ];
    for (index, (name, on, command)) in behavior.into_iter().enumerate() {
        let y = 354.0 + index as f32 * 30.0;
        switch([RIGHT, y, RIGHT_WIDTH, 28.0], name, on, command);
    }

    for index in 0..=settings.looks.len().min(MOST_LOOKS - 1) {
        let width = (LEFT_WIDTH - 16.0) / 3.0;
        let x = LEFT + (index % 3) as f32 * (width + 8.0);
        let y = 362.0 + (index / 3) as f32 * 38.0;
        if index < settings.looks.len() {
            add([x, y, width, 30.0], Kind::Look(index));
            let remove = [x + width - 24.0, y, 24.0, 30.0];
            add(remove, Kind::RemoveLook(index));
        } else {
            add([x, y, width, 30.0], Kind::SaveLook);
        }
    }

    for (index, dial) in Dial::ALL.into_iter().enumerate() {
        let y = 48.0 + index as f32 * 30.0;
        add([VALUE, y, 136.0, 24.0], Kind::Slider(dial));
    }
    let mut choice = |row: f32, index: usize, name, chosen, command| {
        let width = VALUE_WIDTH / 3.0;
        let area = [VALUE + index as f32 * width, row, width, 28.0];
        let kind = Kind::Choice {
            name,
            chosen,
            command,
        };
        add(area, kind);
    };
    for (index, growth) in Growth::ALL.into_iter().enumerate() {
        let command = Command::Growth(growth);
        choice(
            204.0,
            index,
            text.growth(growth),
            growth == look.growth,
            command,
        );
    }
    for (index, title) in Title::ALL.into_iter().enumerate() {
        let command = Command::Title(title);
        choice(
            240.0,
            index,
            text.title(title),
            title == look.title,
            command,
        );
    }
    add([VALUE, 278.0, VALUE_WIDTH, 28.0], Kind::Reset);
    all
}

impl Board {
    pub fn new() -> Self {
        // The previews get a few seconds of invented music to have something to show.
        let mut analyzer = Analyzer::new();
        let mut samples = vec![0.0; WINDOW];
        let mut painters: Vec<_> = Visual::ALL.iter().map(|_| Painter::new()).collect();
        let look = Style {
            colors: Colors::new(Palette::Mist, &[], 1.0),
            thickness: 1.0,
            growth: Growth::Bottom,
        };
        for frame in 0..186 {
            audio::demo(&mut samples, 48_000, 2.0 + f64::from(frame) / 60.0);
            analyzer.update(&samples, 48_000, 1.0 / 60.0);
            for (painter, visual) in painters.iter_mut().zip(Visual::ALL) {
                let mut canvas = Canvas::new(TILE[0], TILE[1], 1.0);
                painter.draw(visual, &look, &mut canvas, &analyzer.sound, 1.0 / 60.0);
            }
        }
        analyzer.sound.beat = false;
        Self {
            painters,
            sample: analyzer.sound,
            starts_with_windows: false,
            mouse: None,
            dragged: None,
            focus: None,
            editing: None,
        }
    }

    fn controls(&self, view: &View) -> Vec<Control> {
        controls(view.text, view.settings, self.starts_with_windows)
    }

    fn under_mouse(&self, controls: &[Control]) -> Option<usize> {
        let mouse = self.mouse?;
        // The last one is on top.
        controls
            .iter()
            .rposition(|control| contains(wider(control.area, 2.0), mouse))
    }

    /// Ends the change of a name.
    fn finish_name(&mut self) -> Option<Wish> {
        let (index, name) = self.editing.take()?;
        let name = name.trim();
        (!name.is_empty()).then(|| Wish::Rename(index, name.to_owned()))
    }

    fn start_name(&mut self, index: usize, looks: &[SavedLook]) {
        self.editing = looks.get(index).map(|saved| (index, saved.name.clone()));
    }

    fn slide(&self, dial: Dial, controls: &[Control]) -> Option<Wish> {
        let [x, _] = self.mouse?;
        let control = controls
            .iter()
            .find(|control| control.kind == Kind::Slider(dial))?;
        let [left, _, width, _] = control.area;
        // The knob does not leave the track.
        let position = (x - left - 7.0) / (width - 14.0);
        Some(Wish::Run(dial.command(dial.at(position))))
    }

    fn use_control(&mut self, kind: Kind, view: &View) -> Option<Wish> {
        let settings = view.settings;
        let look = &settings.look;
        Some(Wish::Run(match kind {
            Kind::Picture(visual) => Command::Show(visual),
            Kind::Swatch(palette) => Command::Paint(palette),
            Kind::OwnColor { second } => {
                // The first click brings back the chosen color, the next one changes it.
                let in_use = look.palette == Palette::Custom && !look.cover_colors;
                if in_use || look.custom_colors.len() <= usize::from(second) {
                    Command::PickColor { second }
                } else {
                    Command::Paint(Palette::Custom)
                }
            }
            Kind::Choice { command, .. } | Kind::Switch { command, .. } => command,
            Kind::Look(index) if settings.current_look() == Some(index) => {
                self.start_name(index, &settings.looks);
                return None;
            }
            Kind::Look(index) => Command::UseLook(index),
            Kind::RemoveLook(index) => Command::RemoveLook(index),
            Kind::SaveLook => Command::SaveLook,
            Kind::Reset => Command::ResetLook,
            Kind::Slider(_) => return None,
        }))
    }

    /// The button went down.
    fn press(&mut self, view: &View) -> Vec<Wish> {
        let mut wishes = Vec::from_iter(self.finish_name());
        self.focus = None;
        let controls = self.controls(view);
        if let Some(index) = self.under_mouse(&controls) {
            let kind = controls[index].kind;
            if let Kind::Slider(dial) = kind {
                self.dragged = Some(dial);
                wishes.extend(self.slide(dial, &controls));
            } else {
                wishes.extend(self.use_control(kind, view));
            }
        }
        wishes
    }

    fn move_mouse(&mut self, position: [f32; 2], view: &View) -> Option<Wish> {
        self.mouse = Some(position);
        self.slide(self.dragged?, &self.controls(view))
    }

    fn press_key(&mut self, key: &Key, typed: Option<&str>, back: bool, view: &View) -> Vec<Wish> {
        if let Some((_, name)) = &mut self.editing {
            match key {
                Key::Named(NamedKey::Enter | NamedKey::Tab) => {
                    return Vec::from_iter(self.finish_name());
                }
                Key::Named(NamedKey::Escape) => self.editing = None,
                Key::Named(NamedKey::Backspace) => {
                    name.pop();
                }
                _ => {
                    let letters = typed.unwrap_or_default().chars();
                    let room = LONGEST_NAME.saturating_sub(name.chars().count());
                    name.extend(letters.filter(|letter| !letter.is_control()).take(room));
                }
            }
            return Vec::new();
        }

        let controls = self.controls(view);
        let focus = self.focus.filter(|index| *index < controls.len());
        let kind = focus.map(|index| controls[index].kind);
        let turn = |step: f32| match kind {
            Some(Kind::Slider(dial)) => {
                let old = dial.value(view.settings);
                let position = dial.position(old);
                // Steps grow until the value changes, because values are rounded.
                (1..=10)
                    .map(|times| dial.at(position + step * times as f32))
                    .find(|value| (value - old).abs() > 0.001)
                    .map(|value| Wish::Run(dial.command(value)))
            }
            _ => None,
        };
        let wish = match key {
            Key::Named(NamedKey::Escape) => Some(Wish::Close),
            Key::Named(NamedKey::Tab) => {
                let count = controls.len();
                self.focus = Some(match (focus, back) {
                    (None, false) => 0,
                    (None, true) => count - 1,
                    (Some(index), false) => (index + 1) % count,
                    (Some(index), true) => (index + count - 1) % count,
                });
                None
            }
            Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowDown) => turn(-0.02),
            Key::Named(NamedKey::ArrowRight | NamedKey::ArrowUp) => turn(0.02),
            Key::Named(NamedKey::Enter | NamedKey::Space) => {
                kind.and_then(|kind| self.use_control(kind, view))
            }
            Key::Named(NamedKey::Delete) => match kind {
                Some(Kind::Look(index)) => Some(Wish::Run(Command::RemoveLook(index))),
                _ => None,
            },
            _ => None,
        };
        Vec::from_iter(wish)
    }

    /// `sound` is what plays now. Without it the previews stand still.
    pub fn draw(&mut self, view: &View, sound: Option<&Sound>, scale: f32, elapsed: f32) -> Canvas {
        let controls = self.controls(view);
        let hovered = self.under_mouse(&controls);
        let [width, height] = SIZE.map(|side| (side * scale).round());
        let mut pen = Pen {
            canvas: Canvas::new(width, height, scale),
            scale,
            accent: view.colors.tone(0.55, 0.0),
        };
        pen.canvas.background(0.0, 1.0);

        let text = view.text;
        let look = &view.settings.look;
        pen.heading(text.picture, LEFT, 30.0);
        pen.heading(text.color, LEFT, 236.0);
        pen.heading(text.looks, LEFT, 344.0);
        pen.heading(text.look, RIGHT, 30.0);
        pen.heading(text.behavior, RIGHT, 338.0);
        for (line, y) in text.looks_help.into_iter().zip([450.0, 467.0]) {
            pen.write(line, [LEFT, y], Align::Left, 12.0, PALE, LEFT_WIDTH);
        }
        for (name, y) in [(text.growth, 218.0), (text.title, 254.0)] {
            pen.write(name, [RIGHT, y], Align::Left, 13.0, TEXT, 136.0);
        }
        for y in [204.0, 240.0] {
            pen.block([VALUE, y, VALUE_WIDTH, 28.0], 8.0, RAISED, 1.0);
        }

        // Names of colors do not fit under them.
        let current = (!look.cover_colors).then_some(look.palette);
        let palette = match hovered.map(|index| controls[index].kind) {
            Some(Kind::Swatch(palette)) => Some(palette),
            Some(Kind::OwnColor { .. }) => Some(Palette::Custom),
            _ => current,
        };
        if let Some(palette) = palette {
            let place = [LEFT + LEFT_WIDTH, 236.0];
            let name = text.palette(palette).trim_end_matches('…');
            pen.write(name, place, Align::Right, 12.0, PALE, 200.0);
        }

        for (index, control) in controls.iter().enumerate() {
            let hovered = hovered == Some(index);
            if self.focus == Some(index) {
                pen.block(wider(control.area, 3.0), 9.0, WHITE, 0.7);
                pen.block(wider(control.area, 1.5), 7.5, BACKGROUND, 1.0);
            }
            match control.kind {
                Kind::Picture(visual) => {
                    let area = [control.area[0], control.area[1], TILE[0], TILE[1]];
                    pen.card(area, visual == look.visual, hovered);
                    self.preview(&mut pen, visual, area, view, sound, elapsed);
                    let place = [area[0] + TILE[0] / 2.0, area[1] + TILE[1] + 12.0];
                    let color = if visual == look.visual { TEXT } else { PALE };
                    let name = text.visual(visual);
                    pen.write(name, place, Align::Center, 12.0, color, TILE[0] + 6.0);
                }
                Kind::Swatch(palette) => {
                    let chosen = current == Some(palette);
                    pen.swatch(control.area, &Colors::new(palette, &[], 1.0), chosen);
                }
                Kind::OwnColor { second } => {
                    let color = look.custom_colors.get(usize::from(second)).copied();
                    let chosen = current == Some(Palette::Custom) && color.is_some();
                    pen.own_color(control.area, color.map(color_of), chosen, hovered);
                }
                Kind::Slider(dial) => {
                    let value = dial.value(view.settings);
                    let active = hovered || self.dragged == Some(dial);
                    pen.slider(control.area, dial.position(value), active);
                    let y = control.area[1] + 12.0;
                    pen.write(dial.name(text), [RIGHT, y], Align::Left, 13.0, TEXT, 136.0);
                    let place = [RIGHT + RIGHT_WIDTH, y];
                    let value = dial.write(value, text);
                    pen.write(&value, place, Align::Right, 12.0, PALE, 60.0);
                }
                Kind::Choice { name, chosen, .. } => {
                    if chosen {
                        pen.block(wider(control.area, -2.0), 6.5, mix(TRACK, WHITE, 0.08), 1.0);
                    }
                    let color = if chosen || hovered { TEXT } else { PALE };
                    pen.write_in(control.area, name, color);
                }
                Kind::Switch { name, on, .. } => pen.switch(control.area, name, on, hovered),
                Kind::Look(look) => {
                    let chosen = view.settings.current_look() == Some(look);
                    pen.card(control.area, chosen, hovered);
                    match &self.editing {
                        Some((edited, name)) if *edited == look => {
                            pen.write_in(control.area, &format!("{name}|"), WHITE);
                        }
                        _ => {
                            let name = &view.settings.looks[look].name;
                            pen.write_in(control.area, name, TEXT);
                        }
                    }
                }
                Kind::RemoveLook(look) => {
                    let near = self.mouse.is_some_and(|mouse| {
                        contains(controls[index - 1].area, mouse) && self.editing.is_none()
                    });
                    if near || self.focus == Some(index) {
                        debug_assert_eq!(controls[index - 1].kind, Kind::Look(look));
                        pen.cross(control.area, if hovered { WHITE } else { PALE });
                    }
                }
                Kind::SaveLook => {
                    let saved = view.settings.current_look().is_some();
                    pen.card(control.area, false, hovered && !saved);
                    let color = if saved { mix(PALE, RAISED, 0.5) } else { TEXT };
                    pen.write_in(control.area, text.save_look, color);
                }
                Kind::Reset => {
                    pen.card(control.area, false, hovered);
                    pen.write_in(control.area, text.reset_look, TEXT);
                }
            }
        }
        pen.canvas
    }

    fn preview(
        &mut self,
        pen: &mut Pen,
        visual: Visual,
        area: Area,
        view: &View,
        sound: Option<&Sound>,
        elapsed: f32,
    ) {
        let look = &view.settings.look;
        let colors = match look.visual == visual || look.cover_colors {
            true => view.colors.clone(),
            false => Colors::new(look.palette, &look.custom_colors, 1.0),
        };
        let style = Style {
            colors,
            thickness: look.thickness,
            growth: look.growth,
        };
        let [x, y, width, height] = area.map(|side| (side * pen.scale).round());
        let mut canvas = Canvas::new(width, height, pen.scale);
        canvas.margin = 14.0;
        let painter = &mut self.painters[visual as usize];
        match sound {
            Some(sound) => painter.draw(visual, &style, &mut canvas, sound, elapsed),
            None => painter.draw(visual, &style, &mut canvas, &self.sample, 0.0),
        }
        pen.canvas.put(canvas, [x, y]);
    }
}

/// Draws the parts of the window.
struct Pen {
    canvas: Canvas,
    scale: f32,
    accent: Color,
}

impl Pen {
    fn block(&mut self, area: Area, radius: f32, color: Color, opacity: f32) {
        let area = area.map(|side| side * self.scale);
        let color = with_opacity(color, opacity);
        self.canvas.block(area, radius * self.scale, color);
    }

    fn write(
        &mut self,
        text: &str,
        position: [f32; 2],
        align: Align,
        size: f32,
        color: Color,
        room: f32,
    ) {
        self.canvas.labels.push(Label {
            text: text.to_owned(),
            position: position.map(|side| side * self.scale),
            align,
            size: size * self.scale,
            bold: false,
            color: with_opacity(color, 1.0),
            room: room * self.scale,
        });
    }

    fn write_in(&mut self, [x, y, width, height]: Area, text: &str, color: Color) {
        let middle = [x + width / 2.0, y + height / 2.0];
        self.write(text, middle, Align::Center, 12.5, color, width - 10.0);
    }

    fn heading(&mut self, text: &str, x: f32, y: f32) {
        self.write(text, [x, y], Align::Left, 14.0, WHITE, 200.0);
        if let Some(label) = self.canvas.labels.last_mut() {
            label.bold = true;
        }
    }

    fn card(&mut self, area: Area, chosen: bool, hovered: bool) {
        if chosen {
            self.block(wider(area, 2.0), 10.0, self.accent, 1.0);
        }
        let color = mix(RAISED, WHITE, if hovered { 0.05 } else { 0.0 });
        self.block(area, 8.0, color, 1.0);
    }

    fn ring(&mut self, area: Area) {
        let radius = area[3] / 2.0;
        self.block(wider(area, 2.5), radius + 2.5, WHITE, 1.0);
        self.block(wider(area, 1.0), radius + 1.0, BACKGROUND, 1.0);
    }

    fn swatch(&mut self, area: Area, colors: &Colors, chosen: bool) {
        if chosen {
            self.ring(area);
        }
        let [x, y, width, height] = area.map(|side| side * self.scale);
        let radius = height / 2.0;
        // Narrow slices, so the colors change from one side to the other.
        let count = width.ceil() as usize;
        for slice in 0..count {
            let place = (slice as f32 + 0.5) / count as f32;
            let left = width * place;
            let side = (radius - left.min(width - left)).max(0.0);
            let half = (radius * radius - side * side).max(0.0).sqrt();
            let [red, green, blue] = colors.tone(0.5, place);
            let overlap = if slice + 1 < count { 1.5 } else { 1.0 };
            let area = [x + slice as f32, y + radius - half, overlap, half * 2.0];
            self.canvas.block(area, 0.0, [red, green, blue, 1.0]);
        }
    }

    fn own_color(&mut self, area: Area, color: Option<Color>, chosen: bool, hovered: bool) {
        let radius = area[3] / 2.0;
        if chosen {
            self.ring(area);
        }
        if let Some(color) = color {
            self.block(area, radius, color, 1.0);
            return;
        }
        let light = if hovered { TEXT } else { PALE };
        self.block(area, radius, mix(TRACK, WHITE, 0.1), 1.0);
        self.block(wider(area, -1.0), radius - 1.0, BACKGROUND, 1.0);
        let [x, y] = [area[0] + radius, area[1] + radius];
        self.block([x - 4.5, y - 0.75, 9.0, 1.5], 0.75, light, 1.0);
        self.block([x - 0.75, y - 4.5, 1.5, 9.0], 0.75, light, 1.0);
    }

    fn slider(&mut self, area: Area, position: f32, active: bool) {
        let [x, y, width, height] = area;
        let middle = y + height / 2.0;
        let knob = x + 7.0 + (width - 14.0) * position;
        self.block([x, middle - 2.0, width, 4.0], 2.0, TRACK, 1.0);
        self.block([x, middle - 2.0, knob - x, 4.0], 2.0, self.accent, 1.0);
        let radius = if active { 8.0 } else { 7.0 };
        let side = radius * 2.0;
        let area = [knob - radius, middle - radius, side, side];
        self.block(area, radius, TEXT, 1.0);
    }

    fn switch(&mut self, area: Area, name: &str, on: bool, hovered: bool) {
        let [x, y, width, height] = area;
        let middle = y + height / 2.0;
        let color = if hovered { WHITE } else { TEXT };
        self.write(name, [x, middle], Align::Left, 13.0, color, width - 46.0);
        let track = [x + width - 34.0, middle - 10.0, 34.0, 20.0];
        self.block(track, 10.0, if on { self.accent } else { TRACK }, 1.0);
        let knob = track[0] + if on { 16.0 } else { 2.0 };
        self.block([knob, middle - 8.0, 16.0, 16.0], 8.0, TEXT, 1.0);
    }

    fn cross(&mut self, [x, y, width, height]: Area, color: Color) {
        let middle = [x + width / 2.0, y + height / 2.0];
        let at = |dx: f32, dy: f32| [middle[0] + dx, middle[1] + dy].map(|side| side * self.scale);
        let lines = [
            (at(-3.5, -3.5), at(3.5, 3.5)),
            (at(-3.5, 3.5), at(3.5, -3.5)),
        ];
        // The name can be long, and the cross stays readable over it.
        self.block([x, y + 1.0, width - 1.0, height - 2.0], 7.0, RAISED, 1.0);
        for (from, to) in lines {
            self.canvas.line(from, to, 1.5 * self.scale, color, color);
        }
    }
}

pub struct Panel {
    screen: Screen,
    board: Board,
    shift: bool,
}

impl Panel {
    pub fn open(
        event_loop: &ActiveEventLoop,
        text: &Text,
        on_top: bool,
    ) -> Result<Self, Box<dyn Error>> {
        let level = if on_top {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        };
        let mut attributes = Window::default_attributes()
            .with_title(text.settings)
            .with_window_icon(icon())
            .with_class_name(WINDOW_CLASS)
            .with_inner_size(LogicalSize::new(SIZE[0], SIZE[1]))
            .with_resizable(false)
            .with_enabled_buttons(WindowButtons::CLOSE | WindowButtons::MINIMIZE)
            .with_window_level(level)
            // Shown after the first picture is ready.
            .with_visible(false);
        if let Some(monitor) = event_loop.primary_monitor() {
            let size: PhysicalSize<u32> =
                LogicalSize::new(SIZE[0], SIZE[1]).to_physical(monitor.scale_factor());
            let room = |all: u32, own: u32| (all as i32 - own as i32).max(0);
            attributes = attributes.with_position(PhysicalPosition::new(
                monitor.position().x + room(monitor.size().width, size.width) / 2,
                monitor.position().y + room(monitor.size().height, size.height) / 3,
            ));
        }
        let screen = Screen::open(event_loop, attributes)?;
        windows::make_title_dark(WINDOW_CLASS);
        let mut board = Board::new();
        board.starts_with_windows = windows::starts_with_windows();
        Ok(Self {
            screen,
            board,
            shift: false,
        })
    }

    pub fn window(&self) -> &Window {
        &self.screen.window
    }

    /// Something was done, so the window may have to show other things.
    pub fn after(&mut self, command: Command, settings: &Settings) {
        match command {
            Command::StartWithWindows(_) => {
                self.board.starts_with_windows = windows::starts_with_windows();
            }
            // A new look is named right away.
            Command::SaveLook => {
                if let Some(index) = settings.current_look() {
                    self.board.start_name(index, &settings.looks);
                }
            }
            Command::RemoveLook(_) => self.board.focus = None,
            _ => {}
        }
        self.window().request_redraw();
    }

    pub fn draw(&mut self, view: &View, sound: &Sound, elapsed: f32) {
        let playing = (!sound.is_silent()).then_some(sound);
        let scale = self.window().scale_factor() as f32;
        let canvas = self.board.draw(view, playing, scale, elapsed);
        self.screen.show(&canvas);
    }

    pub fn handle(&mut self, event: &WindowEvent, view: &View) -> Vec<Wish> {
        let mut wishes = Vec::new();
        match event {
            WindowEvent::CloseRequested => {
                wishes.extend(self.board.finish_name());
                wishes.push(Wish::Close);
            }
            WindowEvent::Resized(_) => self.screen.resize(),
            WindowEvent::ModifiersChanged(modifiers) => {
                self.shift = modifiers.state().shift_key();
                return wishes;
            }
            WindowEvent::CursorMoved { position, .. } => {
                let scale = self.window().scale_factor();
                let position = [position.x / scale, position.y / scale].map(|side| side as f32);
                wishes.extend(self.board.move_mouse(position, view));
                let controls = self.board.controls(view);
                let over = self.board.under_mouse(&controls).is_some();
                self.window().set_cursor(if over {
                    CursorIcon::Pointer
                } else {
                    CursorIcon::Default
                });
            }
            WindowEvent::CursorLeft { .. } if self.board.dragged.is_none() => {
                self.board.mouse = None;
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => wishes.extend(self.board.press(view)),
                ElementState::Released => self.board.dragged = None,
            },
            WindowEvent::KeyboardInput { event, .. } => {
                let KeyEvent {
                    logical_key, text, ..
                } = event;
                if event.state == ElementState::Pressed {
                    let typed = text.as_deref();
                    let pressed = self.board.press_key(logical_key, typed, self.shift, view);
                    wishes.extend(pressed);
                }
            }
            WindowEvent::Focused(false) => {
                wishes.extend(self.board.finish_name());
                self.board.dragged = None;
            }
            WindowEvent::ScaleFactorChanged { .. } => {}
            _ => return wishes,
        }
        self.window().request_redraw();
        wishes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locale::{Language, text};

    fn view(settings: &Settings) -> View<'_> {
        View {
            text: text(Some(Language::En)),
            settings,
            colors: Colors::new(Palette::Mist, &[], 1.0),
        }
    }

    fn full() -> Settings {
        let mut settings = Settings::default();
        for step in 0..MOST_LOOKS {
            settings.look.thickness = 0.5 + step as f32 / 10.0;
            settings.save_look("Look");
        }
        settings
    }

    #[test]
    fn controls_fit_and_do_not_cover_each_other() {
        for settings in [Settings::default(), full()] {
            let all = controls(text(None), &settings, false);
            for (index, one) in all.iter().enumerate() {
                let [x, y, width, height] = one.area;
                assert!(x >= 20.0 && x + width <= SIZE[0] - 20.0, "{one:?}");
                assert!(y >= 40.0 && y + height <= SIZE[1] - 10.0, "{one:?}");
                for other in &all[index + 1..] {
                    // The cross is a part of its look.
                    if matches!(other.kind, Kind::RemoveLook(_)) {
                        continue;
                    }
                    let [left, top, wide, high] = other.area;
                    let apart = x + width <= left + 0.01
                        || left + wide <= x + 0.01
                        || y + height <= top + 0.01
                        || top + high <= y + 0.01;
                    let own = matches!(one.kind, Kind::RemoveLook(_));
                    assert!(apart || own, "{one:?} {other:?}");
                }
            }
        }
    }

    #[test]
    fn sliders_go_there_and_back() {
        for dial in Dial::ALL {
            let (least, most) = dial.range().into_inner();
            assert_eq!((dial.at(-1.0), dial.at(2.0)), (least, most), "{dial:?}");
            for step in 0..=20 {
                let value = dial.at(step as f32 / 20.0);
                let again = dial.at(dial.position(value));
                assert!(
                    (value - again).abs() < 0.051 * most.max(1.0),
                    "{dial:?} {value}"
                );
            }
        }
        assert_eq!(Dial::Thickness.at(0.49), 1.0);
        assert_eq!(Dial::Background.at(0.55), 0.55);
        assert_eq!(Dial::Delay.at(0.5), 200.0);
    }

    #[test]
    fn mouse_and_keyboard_make_wishes() {
        let settings = full();
        let view = view(&settings);
        let mut board = Board::new();
        let all = board.controls(&view);
        let click = |board: &mut Board, kind: Kind| {
            let control = all.iter().find(|control| control.kind == kind).unwrap();
            let [x, y, width, height] = control.area;
            board.mouse = Some([x + width / 2.0, y + height / 2.0]);
            board.press(&view)
        };
        let run = |command| vec![Wish::Run(command)];
        let picture = click(&mut board, Kind::Picture(Visual::Stars));
        assert_eq!(picture, run(Command::Show(Visual::Stars)));
        let slider = click(&mut board, Kind::Slider(Dial::Delay));
        assert_eq!(slider, run(Command::Delay(200)));
        // The slider follows the mouse outside of itself too.
        let far = board.move_mouse([700.0, 10.0], &view);
        assert_eq!(far, Some(Wish::Run(Command::Delay(400))));
        board.dragged = None;
        assert_eq!(board.move_mouse([10.0, 10.0], &view), None);
        let look = click(&mut board, Kind::Look(1));
        assert_eq!(look, run(Command::UseLook(1)));
        let remove = click(&mut board, Kind::RemoveLook(1));
        assert_eq!(remove, run(Command::RemoveLook(1)));

        // A click on the current look changes its name.
        assert!(click(&mut board, Kind::Look(MOST_LOOKS - 1)).is_empty());
        let mut press = |key: NamedKey, typed: Option<&str>| {
            board.press_key(&Key::Named(key), typed, false, &view)
        };
        for _ in 0..30 {
            press(NamedKey::Backspace, None);
        }
        press(NamedKey::F1, Some("Evening"));
        press(NamedKey::Space, Some(" "));
        let renamed = Wish::Rename(MOST_LOOKS - 1, "Evening".to_owned());
        assert_eq!(press(NamedKey::Enter, Some("\r")), [renamed]);

        // The first control is the first picture.
        press(NamedKey::Tab, None);
        assert_eq!(
            press(NamedKey::Enter, None),
            run(Command::Show(Visual::Bars))
        );
        assert_eq!(press(NamedKey::Escape, None), [Wish::Close]);
    }

    #[test]
    fn keyboard_moves_sliders() {
        let settings = Settings::default();
        let view = view(&settings);
        let mut board = Board::new();
        let sliders = |board: &Board, dial| {
            let all = board.controls(&view);
            all.iter().position(|one| one.kind == Kind::Slider(dial))
        };
        board.focus = sliders(&board, Dial::Thickness);
        let right = board.press_key(&Key::Named(NamedKey::ArrowRight), None, false, &view);
        let [Wish::Run(Command::Thickness(thickness))] = right[..] else {
            panic!("{right:?}");
        };
        assert!(thickness > 1.0 && thickness < 1.2);
        board.focus = sliders(&board, Dial::Background);
        let right = board.press_key(&Key::Named(NamedKey::ArrowRight), None, false, &view);
        assert!(right.is_empty(), "it is already the most");
    }

    #[test]
    fn draws_everything_inside_the_window() {
        let settings = full();
        let mut board = Board::new();
        board.focus = Some(3);
        let canvas = board.draw(&view(&settings), None, 1.25, 0.0);
        assert!(canvas.labels.len() > 40);
        let inside = |label: &Label| {
            let [x, y] = label.position;
            x >= 0.0 && x <= canvas.width && y > 0.0 && y < canvas.height
        };
        assert!(canvas.labels.iter().all(inside));
        assert!(canvas.shapes.iter().all(|shape| {
            let [x, y] = shape.center;
            x > 0.0 && x < canvas.width && y > 0.0 && y < canvas.height
        }));
    }
}
