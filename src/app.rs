//! The widget itself: its window, the mouse, the keyboard and the menu.

use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{
    ElementState, KeyEvent, MouseButton, MouseScrollDelta, StartCause, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::platform::windows::{IconExtWindows, WindowAttributesExtWindows};
use winit::window::{
    CursorIcon, Fullscreen, Icon, ResizeDirection, Window, WindowButtons, WindowId, WindowLevel,
};

use crate::audio::Capture;
use crate::locale::Text;
use crate::screen::Screen;
use crate::settings::{DELAYS, Motion, Place, Settings};
use crate::spectrum::{Analyzer, WINDOW};
use crate::visuals::{Background, Canvas, Growth, Painter, Palette, Rgb, Thickness, Visual, next};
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
/// One step of the mouse wheel makes the widget this many times larger.
const WHEEL_STEP: f64 = 1.08;
/// A widget without a background shows its card while the mouse is over it.
const CARD_UNDER_MOUSE: f32 = 0.45;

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
    /// Opens the color dialog for the only color or for the second one.
    PickColor {
        second: bool,
    },
    Put(Background),
    Thickness(Thickness),
    Growth(Growth),
    Motion(Motion),
    ResetLook,
    Lock,
    ClickThrough,
    StartWithWindows(bool),
    Delay(u64),
    FullScreen,
    AlwaysOnTop,
    Close,
}

/// News from the other threads.
pub enum News {
    /// The menu has closed, with a choice or without.
    MenuClosed(Option<Command>),
    /// The color dialog has closed.
    ColorChosen { color: Option<Rgb>, second: bool },
    /// The icon near the clock was clicked.
    TrayClicked,
}

struct Press {
    position: PhysicalPosition<f64>,
    time: Instant,
}

pub struct App {
    text: &'static Text,
    settings: Settings,
    settings_path: Option<PathBuf>,
    unsaved_since: Option<Instant>,
    proxy: EventLoopProxy<News>,

    screen: Option<Screen>,
    pub failure: Option<String>,
    capture: Capture,
    samples: Vec<f32>,
    analyzer: Analyzer,
    painter: Painter,
    last_frame: Instant,

    full_screen: bool,
    /// The menu or the color dialog.
    menu_open: bool,
    display_kept_on: bool,
    mouse: PhysicalPosition<f64>,
    mouse_moved: Instant,
    mouse_hidden: bool,
    mouse_inside: bool,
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
        proxy: EventLoopProxy<News>,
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
            mouse_inside: false,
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
        self.analyzer.smoothness = self.settings.motion.smoothness();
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
        let background = if self.full_screen {
            canvas.background(0.0, 1.0);
            Background::Dark
        } else {
            let background = self.settings.background;
            let mut opacity = background.opacity();
            if self.mouse_inside && !self.settings.locked {
                opacity = opacity.max(CARD_UNDER_MOUSE);
            }
            canvas.background(CORNER as f32 * scale, opacity);
            if background == Background::Clear {
                canvas.fill();
            }
            background
        };
        self.painter.draw(
            self.settings.visual,
            &self.settings.style(background),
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
            Command::PickColor { second } => {
                self.pick_color(second);
                return;
            }
            Command::Put(background) => self.settings.background = background,
            Command::Thickness(thickness) => self.settings.thickness = thickness,
            Command::Growth(growth) => self.settings.growth = growth,
            Command::Motion(motion) => self.settings.motion = motion,
            Command::ResetLook => self.settings.reset_look(),
            Command::Lock => {
                self.settings.locked = !self.settings.locked;
                if let Some(screen) = &self.screen {
                    screen.window.set_cursor(CursorIcon::Default);
                }
            }
            Command::ClickThrough => {
                self.settings.click_through = !self.settings.click_through;
                self.apply_click_through();
            }
            Command::StartWithWindows(enabled) => {
                windows::start_with_windows(enabled);
                return;
            }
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
                self.apply_click_through();
                return;
            }
            Command::Close => {
                event_loop.exit();
                return;
            }
        }
        self.changed();
    }

    /// On the full screen there is nothing under the widget to click.
    fn apply_click_through(&mut self) {
        let through = self.settings.click_through && !self.full_screen;
        if let Some(screen) = &self.screen {
            let _ = screen.window.set_cursor_hittest(!through);
        }
        if through {
            self.mouse_inside = false;
            windows::make_opaque(WINDOW_CLASS);
        }
    }

    fn pick_color(&mut self, second: bool) {
        if self.menu_open {
            return;
        }
        self.menu_open = true;
        let start = match (&self.settings.custom_colors[..], second) {
            ([_, color], true) | ([color, ..], false) => *color,
            _ => self.settings.style(Background::Dark).colors.main(),
        };
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            let color = windows::choose_color(start);
            let _ = proxy.send_event(News::ColorChosen { color, second });
        });
    }

    fn use_color(&mut self, color: Rgb, second: bool) {
        if second {
            // The second color joins the one that is on the screen now.
            let first = match self.settings.custom_colors.first() {
                Some(first) if self.settings.palette == Palette::Custom => *first,
                _ => self.settings.style(Background::Dark).colors.main(),
            };
            self.settings.custom_colors = vec![first, color];
        } else {
            self.settings.custom_colors = vec![color];
        }
        self.settings.palette = Palette::Custom;
        self.changed();
    }

    /// The wheel changes the size and keeps the middle in place.
    fn turn_wheel(&mut self, steps: f64) {
        let Some(screen) = &self.screen else { return };
        if self.full_screen || self.settings.locked {
            return;
        }
        let window = &screen.window;
        let (Ok(position), Some(monitor)) = (window.outer_position(), window.current_monitor())
        else {
            return;
        };
        let old = window.inner_size();
        let smallest = SMALLEST.to_physical(window.scale_factor());
        let new = scaled(old, WHEEL_STEP.powf(steps), smallest, monitor.size());
        if new != old {
            let shift = |old: u32, new: u32| (i64::from(old) - i64::from(new)) as i32 / 2;
            window.set_outer_position(PhysicalPosition::new(
                position.x + shift(old.width, new.width),
                position.y + shift(old.height, new.height),
            ));
            let _ = window.request_inner_size(new);
        }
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
        let items = menu(
            self.text,
            &self.settings,
            self.full_screen,
            windows::starts_with_windows(),
        );
        let proxy = self.proxy.clone();
        // The picture keeps moving, because the menu waits in its own thread.
        thread::spawn(move || {
            // The other side is gone only when the program is closing.
            let _ = proxy.send_event(News::MenuClosed(windows::choose_from_menu(&items)));
        });
    }

    fn edge_under_mouse(&self) -> Option<ResizeDirection> {
        let window = &self.screen.as_ref()?.window;
        if self.full_screen || self.settings.locked {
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
                && !self.settings.locked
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

impl ApplicationHandler<News> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.screen.is_some() {
            return;
        }
        let place = first_place(event_loop, self.settings.place);
        let attributes = Window::default_attributes()
            .with_title("Wavling")
            .with_window_icon(icon())
            .with_taskbar_icon(icon())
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
        self.apply_click_through();
        let proxy = self.proxy.clone();
        windows::show_tray_icon(move || {
            let _ = proxy.send_event(News::TrayClicked);
        });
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
            WindowEvent::CursorEntered { .. } | WindowEvent::CursorLeft { .. } => {
                self.mouse_inside = matches!(event, WindowEvent::CursorEntered { .. });
                if let Some(screen) = &self.screen {
                    screen.window.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => self.turn_wheel(match delta {
                MouseScrollDelta::LineDelta(_, lines) => lines.into(),
                MouseScrollDelta::PixelDelta(pixels) => pixels.y / 50.0,
            }),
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

    fn user_event(&mut self, event_loop: &ActiveEventLoop, news: News) {
        if matches!(news, News::TrayClicked) {
            self.open_menu();
            return;
        }
        self.menu_open = false;
        self.mouse_moved = Instant::now();
        // The menu has taken the keyboard.
        if let (Some(screen), News::MenuClosed(Some(_)) | News::ColorChosen { .. }) =
            (&self.screen, &news)
        {
            screen.window.focus_window();
        }
        match news {
            News::MenuClosed(Some(command)) => self.run(command, event_loop),
            News::ColorChosen {
                color: Some(color),
                second,
            } => self.use_color(color, second),
            _ => {}
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        windows::hide_tray_icon();
        if self.unsaved_since.is_some() {
            self.save();
        }
    }
}

fn icon() -> Option<Icon> {
    Icon::from_resource(windows::ICON, None).ok()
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

/// Another size with the same proportions, not smaller and not larger than allowed.
fn scaled(
    size: PhysicalSize<u32>,
    times: f64,
    smallest: PhysicalSize<f64>,
    largest: PhysicalSize<u32>,
) -> PhysicalSize<u32> {
    let (width, height) = (f64::from(size.width), f64::from(size.height));
    let least = (smallest.width / width).max(smallest.height / height);
    let most = (f64::from(largest.width) / width).min(f64::from(largest.height) / height);
    let times = times.min(most).max(least);
    PhysicalSize::new(
        (width * times).round() as u32,
        (height * times).round() as u32,
    )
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
        KeyCode::KeyC => {
            let mut all = Palette::ALL.to_vec();
            if !settings.custom_colors.is_empty() {
                all.push(Palette::Custom);
            }
            Some(Command::Paint(next(&all, settings.palette, 1)))
        }
        KeyCode::Digit1 => Some(Command::Show(Visual::Bars)),
        KeyCode::Digit2 => Some(Command::Show(Visual::Wave)),
        KeyCode::Digit3 => Some(Command::Show(Visual::Circle)),
        KeyCode::Digit4 => Some(Command::Show(Visual::Particles)),
        // Holding these keys would switch back and forth.
        _ if repeat => None,
        KeyCode::KeyF | KeyCode::F11 | KeyCode::Enter => Some(Command::FullScreen),
        KeyCode::Escape if full_screen => Some(Command::FullScreen),
        KeyCode::KeyT => Some(Command::AlwaysOnTop),
        KeyCode::KeyB => {
            let background = next(&Background::ALL, settings.background, 1);
            Some(Command::Put(background))
        }
        KeyCode::KeyL => Some(Command::Lock),
        _ => None,
    }
}

fn menu(
    text: &Text,
    settings: &Settings,
    full_screen: bool,
    starts_with_windows: bool,
) -> Vec<Item<Command>> {
    let mut items: Vec<_> = Visual::ALL
        .iter()
        .enumerate()
        .map(|(index, visual)| {
            let label = format!("{}\t{}", text.visual(*visual), index + 1);
            choice(&label, *visual == settings.visual, Command::Show(*visual))
        })
        .collect();

    let has_second = settings.palette == Palette::Custom && settings.custom_colors.len() == 2;
    let own = settings.palette == Palette::Custom && !has_second;
    let (gradients, plain): (Vec<_>, Vec<_>) = Palette::ALL
        .into_iter()
        .partition(|palette| palette.is_gradient());
    let paint = |all: &[Palette]| {
        choices(
            all,
            settings.palette,
            |palette| text.palette(palette),
            Command::Paint,
        )
    };
    let mut colors = paint(&plain);
    colors.push(Item::Line);
    colors.extend(paint(&gradients));
    colors.extend([
        Item::Line,
        choice(
            text.palette(Palette::Custom),
            own,
            Command::PickColor { second: false },
        ),
        choice(
            text.second_color,
            has_second,
            Command::PickColor { second: true },
        ),
    ]);

    let backgrounds = choices(
        &Background::ALL,
        settings.background,
        |background| text.background(background),
        Command::Put,
    );
    let thicknesses = choices(
        &Thickness::ALL,
        settings.thickness,
        |thickness| text.thickness(thickness),
        Command::Thickness,
    );
    let growths = choices(
        &Growth::ALL,
        settings.growth,
        |growth| text.growth(growth),
        Command::Growth,
    );
    let motions = choices(
        &Motion::ALL,
        settings.motion,
        |motion| text.motion(motion),
        Command::Motion,
    );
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
        Item::Group(format!("{}\tC", text.color), colors),
        Item::Group(format!("{}\tB", text.background), backgrounds),
        Item::Group(text.thickness.to_owned(), thicknesses),
        Item::Group(text.growth.to_owned(), growths),
        Item::Group(text.motion.to_owned(), motions),
        choice(text.reset_look, false, Command::ResetLook),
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
        choice(
            &format!("{}\tL", text.locked),
            settings.locked,
            Command::Lock,
        ),
        choice(
            text.click_through,
            settings.click_through,
            Command::ClickThrough,
        ),
        Item::Line,
        Item::Group(text.delay.to_owned(), delays),
        choice(
            text.start_with_windows,
            starts_with_windows,
            Command::StartWithWindows(!starts_with_windows),
        ),
        Item::Line,
        choice(text.close, false, Command::Close),
    ]);
    items
}

fn choice(label: &str, checked: bool, action: Command) -> Item<Command> {
    Item::Choice {
        label: label.to_owned(),
        checked,
        action,
    }
}

/// One menu item for every value, with a mark at the current one.
fn choices<T: Copy + PartialEq>(
    all: &[T],
    current: T,
    label: impl Fn(T) -> &'static str,
    action: impl Fn(T) -> Command,
) -> Vec<Item<Command>> {
    all.iter()
        .map(|item| choice(label(*item), *item == current, action(*item)))
        .collect()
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
        let glass = Some(Command::Put(Background::Glass));
        assert_eq!(press(KeyCode::KeyB, false, false), glass);
    }

    #[test]
    fn own_color_joins_the_others() {
        let mut settings = Settings {
            palette: Palette::Rainbow,
            ..Settings::default()
        };
        let next = |settings: &Settings| command_for(KeyCode::KeyC, false, false, settings);
        assert_eq!(next(&settings), Some(Command::Paint(Palette::Mist)));
        settings.custom_colors = vec![[1, 2, 3]];
        assert_eq!(next(&settings), Some(Command::Paint(Palette::Custom)));
        settings.palette = Palette::Custom;
        assert_eq!(next(&settings), Some(Command::Paint(Palette::Mist)));
    }

    #[test]
    fn wheel_keeps_proportions_and_limits() {
        let size = PhysicalSize::new(400, 200);
        let resize = |times| {
            let smallest = PhysicalSize::new(200.0, 80.0);
            scaled(size, times, smallest, PhysicalSize::new(1000, 400))
        };
        assert_eq!(resize(1.5), PhysicalSize::new(600, 300));
        assert_eq!(resize(9.0), PhysicalSize::new(800, 400));
        assert_eq!(resize(0.1), PhysicalSize::new(200, 100));
    }
}
