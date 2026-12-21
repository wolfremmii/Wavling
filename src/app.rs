//! The widget itself: its window, the mouse, the keyboard and the menu.

use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, KeyEvent, MouseButton, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::platform::windows::WindowAttributesExtWindows;
use winit::window::{
    CursorIcon, Fullscreen, ResizeDirection, Window, WindowButtons, WindowId, WindowLevel,
};

use crate::audio::Capture;
use crate::locale::Text;
use crate::screen::Screen;
use crate::settings::{DELAYS, Place, Settings};
use crate::spectrum::{Analyzer, WINDOW};
use crate::visuals::{Canvas, Painter, Palette, Visual, next};
use crate::windows::{self, Item};

/// The name that Windows knows this kind of window by.
pub const WINDOW_CLASS: &str = "Wavling";

const SIZE: LogicalSize<f64> = LogicalSize::new(360.0, 150.0);
const SMALLEST: LogicalSize<f64> = LogicalSize::new(160.0, 80.0);
const CORNER: f64 = 16.0;
/// Between the widget and the edges of the screen at the first launch.
const MARGIN: f64 = 24.0;
/// Pulling the widget by its edge changes its size.
const EDGE: f64 = 7.0;
/// A smaller movement of the mouse is still a click.
const CLICK: f64 = 4.0;

/// How often the widget listens while nothing plays.
const IDLE: Duration = Duration::from_millis(100);
/// Normally the monitor sets the pace. This is a limit for drivers that do not wait for it.
const SHORTEST_FRAME: Duration = Duration::from_millis(5);
const HIDE_CURSOR_AFTER: Duration = Duration::from_secs(2);
const SAVE_AFTER: Duration = Duration::from_secs(1);

/// What can be chosen in the menu or with a key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Show(Visual),
    Paint(Palette),
    Delay(u64),
    FullScreen,
    AlwaysOnTop,
    Close,
}

/// The menu has closed, with a choice or without.
pub struct MenuClosed(Option<Command>);

struct Press {
    position: PhysicalPosition<f64>,
    time: Instant,
}

pub struct App {
    text: &'static Text,
    settings: Settings,
    settings_path: Option<PathBuf>,
    unsaved_since: Option<Instant>,
    proxy: EventLoopProxy<MenuClosed>,

    screen: Option<Screen>,
    pub failure: Option<String>,
    capture: Capture,
    samples: Vec<f32>,
    analyzer: Analyzer,
    painter: Painter,
    last_frame: Instant,

    full_screen: bool,
    menu_open: bool,
    display_kept_on: bool,
    mouse: PhysicalPosition<f64>,
    mouse_moved: Instant,
    mouse_hidden: bool,
    /// The button is down, and it may become a click or a movement of the widget.
    press: Option<Press>,
    last_click: Option<Press>,
}

impl App {
    pub fn new(
        text: &'static Text,
        settings: Settings,
        settings_path: Option<PathBuf>,
        full_screen: bool,
        proxy: EventLoopProxy<MenuClosed>,
    ) -> Self {
        Self {
            text,
            settings,
            settings_path,
            unsaved_since: None,
            proxy,
            screen: None,
            failure: None,
            capture: Capture::start(),
            samples: vec![0.0; WINDOW],
            analyzer: Analyzer::new(),
            painter: Painter::new(),
            last_frame: Instant::now(),
            full_screen,
            menu_open: false,
            display_kept_on: false,
            mouse: PhysicalPosition::new(0.0, 0.0),
            mouse_moved: Instant::now(),
            mouse_hidden: false,
            press: None,
            last_click: None,
        }
    }

    /// Reads the latest sound. Returns the time since the last call in seconds.
    fn listen(&mut self) -> f32 {
        let now = Instant::now();
        // After a pause the picture continues and does not jump.
        let elapsed = (now - self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        let delay = Duration::from_millis(self.settings.delay_ms);
        let rate = self.capture.read(&mut self.samples, delay);
        self.analyzer.update(&self.samples, rate, elapsed);
        elapsed
    }

    fn is_moving(&self) -> bool {
        !self.analyzer.sound.is_silent() || self.painter.is_moving(self.settings.visual)
    }

    fn draw(&mut self) {
        if let Some(rest) = SHORTEST_FRAME.checked_sub(self.last_frame.elapsed()) {
            thread::sleep(rest);
        }
        let elapsed = self.listen();
        let Some(screen) = &self.screen else { return };
        let size = screen.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let scale = screen.window.scale_factor() as f32;
        let mut canvas = Canvas::new(size.width as f32, size.height as f32, scale);
        canvas.background(if self.full_screen {
            0.0
        } else {
            CORNER as f32 * scale
        });
        self.painter.draw(
            self.settings.visual,
            self.settings.palette,
            &mut canvas,
            &self.analyzer.sound,
            elapsed,
        );
        screen.show(&canvas);
    }

    /// Things that happen by themselves after some time.
    fn look_after(&mut self) {
        let playing = self.full_screen && self.is_moving();
        if playing != self.display_kept_on {
            self.display_kept_on = playing;
            windows::keep_display_on(playing);
        }
        if self.full_screen && !self.menu_open && self.mouse_moved.elapsed() > HIDE_CURSOR_AFTER {
            self.show_mouse(false);
        }
        if self
            .unsaved_since
            .is_some_and(|since| since.elapsed() > SAVE_AFTER)
        {
            self.save();
        }
    }

    fn show_mouse(&mut self, visible: bool) {
        if self.mouse_hidden == visible {
            self.mouse_hidden = !visible;
            if let Some(screen) = &self.screen {
                screen.window.set_cursor_visible(visible);
            }
        }
    }

    fn save(&mut self) {
        self.unsaved_since = None;
        if let Some(path) = &self.settings_path {
            // The widget works without its settings file, so this is not worth a message.
            let _ = self.settings.save(path);
        }
    }

    fn changed(&mut self) {
        self.unsaved_since = Some(Instant::now());
        if let Some(screen) = &self.screen {
            screen.window.request_redraw();
        }
    }

    fn remember_place(&mut self) {
        let Some(screen) = &self.screen else { return };
        let window = &screen.window;
        if self.full_screen || window.is_minimized() == Some(true) {
            return;
        }
        let Ok(position) = window.outer_position() else {
            return;
        };
        let size = window.inner_size();
        let place = Some(Place {
            x: position.x,
            y: position.y,
            width: size.width,
            height: size.height,
        });
        if self.settings.place != place {
            self.settings.place = place;
            self.changed();
        }
    }

    fn run(&mut self, command: Command, event_loop: &ActiveEventLoop) {
        match command {
            Command::Show(visual) => self.settings.visual = visual,
            Command::Paint(palette) => self.settings.palette = palette,
            Command::Delay(delay) => self.settings.delay_ms = delay,
            Command::AlwaysOnTop => {
                self.settings.always_on_top = !self.settings.always_on_top;
                if let Some(screen) = &self.screen {
                    let level = level(self.settings.always_on_top);
                    screen.window.set_window_level(level);
                }
            }
            Command::FullScreen => {
                self.full_screen = !self.full_screen;
                self.mouse_moved = Instant::now();
                self.show_mouse(true);
                if let Some(screen) = &self.screen {
                    screen.window.set_cursor(CursorIcon::Default);
                    screen.window.set_fullscreen(full_screen(self.full_screen));
                    screen.window.request_redraw();
                }
                return;
            }
            Command::Close => {
                event_loop.exit();
                return;
            }
        }
        self.changed();
    }

    fn press_key(&mut self, key: &KeyEvent, event_loop: &ActiveEventLoop) {
        // Letters are taken by their place on the keyboard, so they work in any language.
        let PhysicalKey::Code(code) = key.physical_key else {
            return;
        };
        if key.state != ElementState::Pressed {
            return;
        }
        if code == KeyCode::ContextMenu {
            self.open_menu();
            return;
        }
        if let Some(command) = command_for(code, key.repeat, self.full_screen, &self.settings) {
            self.run(command, event_loop);
        }
    }

    fn open_menu(&mut self) {
        if self.menu_open {
            return;
        }
        self.menu_open = true;
        self.press = None;
        self.show_mouse(true);
        let items = menu(self.text, &self.settings, self.full_screen);
        let proxy = self.proxy.clone();
        // The picture keeps moving, because the menu waits in its own thread.
        thread::spawn(move || {
            // The other side is gone only when the program is closing.
            let _ = proxy.send_event(MenuClosed(windows::choose_from_menu(&items)));
        });
    }

    fn edge_under_mouse(&self) -> Option<ResizeDirection> {
        let window = &self.screen.as_ref()?.window;
        if self.full_screen {
            return None;
        }
        edge(
            self.mouse,
            window.inner_size(),
            EDGE * window.scale_factor(),
        )
    }

    fn move_mouse(&mut self, position: PhysicalPosition<f64>) {
        // Windows repeats the last position from time to time.
        if position == self.mouse {
            return;
        }
        self.mouse = position;
        self.mouse_moved = Instant::now();
        self.show_mouse(true);
        let edge = self.edge_under_mouse();
        let Some(screen) = &self.screen else { return };
        let window = &screen.window;
        if let Some(press) = &self.press {
            if !self.full_screen
                && distance(press.position, position) > CLICK * window.scale_factor()
            {
                self.press = None;
                self.last_click = None;
                // From here Windows moves the widget until the button is released.
                let _ = window.drag_window();
            }
        } else {
            window.set_cursor(edge.map_or(CursorIcon::Default, CursorIcon::from));
        }
    }

    fn press_button(&mut self, event_loop: &ActiveEventLoop) {
        if let (Some(edge), Some(screen)) = (self.edge_under_mouse(), &self.screen) {
            let _ = screen.window.drag_resize_window(edge);
            return;
        }
        let now = Instant::now();
        let scale = self
            .screen
            .as_ref()
            .map_or(1.0, |screen| screen.window.scale_factor());
        let second = self.last_click.take().is_some_and(|click| {
            now - click.time < windows::double_click_time()
                && distance(click.position, self.mouse) <= CLICK * scale
        });
        if second {
            self.press = None;
            self.run(Command::FullScreen, event_loop);
        } else {
            self.press = Some(Press {
                position: self.mouse,
                time: now,
            });
        }
    }
}

impl ApplicationHandler<MenuClosed> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.screen.is_some() {
            return;
        }
        let place = first_place(event_loop, self.settings.place);
        let attributes = Window::default_attributes()
            .with_title("Wavling")
            .with_class_name(WINDOW_CLASS)
            .with_position(PhysicalPosition::new(place.x, place.y))
            .with_inner_size(PhysicalSize::new(place.width, place.height))
            .with_min_inner_size(SMALLEST)
            .with_decorations(false)
            .with_transparent(true)
            // Without the other buttons Windows does not stretch the widget near the screen edges.
            .with_enabled_buttons(WindowButtons::CLOSE)
            .with_window_level(level(self.settings.always_on_top))
            .with_fullscreen(full_screen(self.full_screen))
            // Shown after the first picture is ready.
            .with_visible(false);
        match Screen::open(event_loop, attributes) {
            Ok(screen) => self.screen = Some(screen),
            Err(error) => {
                self.failure = Some(error.to_string());
                event_loop.exit();
                return;
            }
        }
        self.draw();
        if let Some(screen) = &self.screen {
            screen.window.set_visible(true);
            screen.window.focus_window();
            screen.window.request_redraw();
        }
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        if !matches!(cause, StartCause::ResumeTimeReached { .. }) {
            return;
        }
        // Nothing moves on the screen. Is there any sound yet?
        self.listen();
        self.look_after();
        if let Some(screen) = &self.screen
            && self.is_moving()
            && screen.window.is_minimized() != Some(true)
        {
            screen.window.request_redraw();
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + IDLE));
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::RedrawRequested => {
                self.draw();
                self.look_after();
                if let Some(screen) = &self.screen
                    && self.is_moving()
                    && screen.window.is_minimized() != Some(true)
                {
                    screen.window.request_redraw();
                }
                event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + IDLE));
            }
            WindowEvent::Resized(_) => {
                if let Some(screen) = &self.screen {
                    screen.resize();
                    screen.window.request_redraw();
                }
                self.remember_place();
            }
            WindowEvent::Moved(_) => self.remember_place(),
            WindowEvent::CursorMoved { position, .. } => self.move_mouse(position),
            WindowEvent::MouseInput { state, button, .. } => match (button, state) {
                (MouseButton::Left, ElementState::Pressed) => self.press_button(event_loop),
                (MouseButton::Left, ElementState::Released) => self.last_click = self.press.take(),
                (MouseButton::Right, ElementState::Released) => self.open_menu(),
                _ => {}
            },
            WindowEvent::KeyboardInput { event, .. } => self.press_key(&event, event_loop),
            WindowEvent::CloseRequested => event_loop.exit(),
            _ => {}
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, MenuClosed(command): MenuClosed) {
        self.menu_open = false;
        self.mouse_moved = Instant::now();
        if let Some(command) = command {
            // The menu has taken the keyboard.
            if let Some(screen) = &self.screen {
                screen.window.focus_window();
            }
            self.run(command, event_loop);
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        if self.unsaved_since.is_some() {
            self.save();
        }
    }
}

fn level(always_on_top: bool) -> WindowLevel {
    if always_on_top {
        WindowLevel::AlwaysOnTop
    } else {
        WindowLevel::Normal
    }
}

fn full_screen(enabled: bool) -> Option<Fullscreen> {
    enabled.then_some(Fullscreen::Borderless(None))
}

fn distance(a: PhysicalPosition<f64>, b: PhysicalPosition<f64>) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// The place from the last time, or the bottom right corner if that monitor is gone.
fn first_place(event_loop: &ActiveEventLoop, saved: Option<Place>) -> Place {
    let monitors: Vec<_> = event_loop
        .available_monitors()
        .map(|monitor| Place {
            x: monitor.position().x,
            y: monitor.position().y,
            width: monitor.size().width,
            height: monitor.size().height,
        })
        .collect();
    if let Some(place) = saved
        && monitors.iter().any(|monitor| place.is_on(*monitor))
    {
        return place;
    }
    let scale = event_loop
        .primary_monitor()
        .map_or(1.0, |monitor| monitor.scale_factor());
    let size: PhysicalSize<u32> = SIZE.to_physical(scale);
    let margin = (MARGIN * scale) as i32;
    let corner = windows::work_area()
        .or(monitors.first().copied())
        .map_or((0, 0), |area| {
            let right = area.x + area.width as i32;
            let bottom = area.y + area.height as i32;
            (
                right - margin - size.width as i32,
                bottom - margin - size.height as i32,
            )
        });
    Place {
        x: corner.0,
        y: corner.1,
        width: size.width,
        height: size.height,
    }
}

/// The edge or the corner of the window under the mouse.
fn edge(
    mouse: PhysicalPosition<f64>,
    size: PhysicalSize<u32>,
    width: f64,
) -> Option<ResizeDirection> {
    let side = |position: f64, length: u32| {
        if position < width {
            -1
        } else if position >= f64::from(length) - width {
            1
        } else {
            0
        }
    };
    Some(
        match (side(mouse.x, size.width), side(mouse.y, size.height)) {
            (-1, -1) => ResizeDirection::NorthWest,
            (0, -1) => ResizeDirection::North,
            (1, -1) => ResizeDirection::NorthEast,
            (-1, 0) => ResizeDirection::West,
            (1, 0) => ResizeDirection::East,
            (-1, 1) => ResizeDirection::SouthWest,
            (0, 1) => ResizeDirection::South,
            (1, 1) => ResizeDirection::SouthEast,
            _ => return None,
        },
    )
}

fn command_for(
    key: KeyCode,
    repeat: bool,
    full_screen: bool,
    settings: &Settings,
) -> Option<Command> {
    let step = |step| Some(Command::Show(next(&Visual::ALL, settings.visual, step)));
    match key {
        KeyCode::Space | KeyCode::ArrowRight => step(1),
        KeyCode::ArrowLeft => step(-1),
        KeyCode::KeyC => Some(Command::Paint(next(&Palette::ALL, settings.palette, 1))),
        // Holding these keys would switch back and forth.
        _ if repeat => None,
        KeyCode::KeyF | KeyCode::F11 | KeyCode::Enter => Some(Command::FullScreen),
        KeyCode::Escape if full_screen => Some(Command::FullScreen),
        KeyCode::KeyT => Some(Command::AlwaysOnTop),
        _ => None,
    }
}

fn menu(text: &Text, settings: &Settings, full_screen: bool) -> Vec<Item<Command>> {
    let choice = |label: &str, checked, action| Item::Choice {
        label: label.to_owned(),
        checked,
        action,
    };
    let mut items: Vec<_> = Visual::ALL
        .iter()
        .map(|visual| {
            choice(
                text.visual(*visual),
                *visual == settings.visual,
                Command::Show(*visual),
            )
        })
        .collect();
    let palettes = Palette::ALL
        .iter()
        .map(|palette| {
            choice(
                text.palette(*palette),
                *palette == settings.palette,
                Command::Paint(*palette),
            )
        })
        .collect();
    let delays = DELAYS
        .iter()
        .map(|delay| {
            let label = match delay {
                0 => text.no_delay.to_owned(),
                delay => format!("{delay} {}", text.milliseconds),
            };
            choice(&label, *delay == settings.delay_ms, Command::Delay(*delay))
        })
        .collect();
    items.extend([
        Item::Line,
        Item::Group(text.color.to_owned(), palettes),
        Item::Group(text.delay.to_owned(), delays),
        Item::Line,
        choice(
            &format!("{}\tF11", text.full_screen),
            full_screen,
            Command::FullScreen,
        ),
        choice(
            &format!("{}\tT", text.always_on_top),
            settings.always_on_top,
            Command::AlwaysOnTop,
        ),
        Item::Line,
        choice(text.close, false, Command::Close),
    ]);
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_change_the_size() {
        let size = PhysicalSize::new(450, 188);
        let at = |x, y| edge(PhysicalPosition::new(x, y), size, 8.0);
        assert_eq!(at(200.0, 90.0), None);
        assert_eq!(at(2.0, 90.0), Some(ResizeDirection::West));
        assert_eq!(at(449.0, 90.0), Some(ResizeDirection::East));
        assert_eq!(at(200.0, 0.0), Some(ResizeDirection::North));
        assert_eq!(at(448.0, 187.0), Some(ResizeDirection::SouthEast));
        assert_eq!(at(1.0, 187.0), Some(ResizeDirection::SouthWest));
    }

    #[test]
    fn keys_run_commands() {
        let settings = Settings::default();
        let press = |key, repeat, full_screen| command_for(key, repeat, full_screen, &settings);
        let wave = Some(Command::Show(Visual::Wave));
        assert_eq!(press(KeyCode::Space, false, false), wave);
        assert_eq!(press(KeyCode::Space, true, false), wave);
        let last = Some(Command::Show(Visual::Particles));
        assert_eq!(press(KeyCode::ArrowLeft, false, false), last);
        let full_screen = Some(Command::FullScreen);
        assert_eq!(press(KeyCode::F11, false, false), full_screen);
        assert_eq!(press(KeyCode::F11, true, false), None);
        // Escape leaves the full screen and never closes the widget.
        assert_eq!(press(KeyCode::Escape, false, true), full_screen);
        assert_eq!(press(KeyCode::Escape, false, false), None);
    }
}
