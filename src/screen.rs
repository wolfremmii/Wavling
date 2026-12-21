//! A window that OpenGL can draw in.

use std::error::Error;
use std::ffi::CString;

use glutin::config::{Config, ConfigTemplateBuilder};
use glutin::context::{
    ContextApi, ContextAttributesBuilder, NotCurrentGlContext, PossiblyCurrentContext,
    PossiblyCurrentGlContext, Version,
};
use glutin::display::{GetGlDisplay, GlDisplay};
use glutin::surface::{GlSurface, Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface};
use glutin_winit::{DisplayBuilder, GlWindow};
use winit::event_loop::ActiveEventLoop;
use winit::raw_window_handle::HasWindowHandle;
use winit::window::{Window, WindowAttributes};

use crate::render::Renderer;
use crate::visuals::Canvas;

pub struct Screen {
    renderer: Renderer,
    surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
    // Dropped last, because the fields above draw in it.
    pub window: Window,
}

impl Screen {
    pub fn open(
        event_loop: &ActiveEventLoop,
        attributes: WindowAttributes,
    ) -> Result<Self, Box<dyn Error>> {
        let (window, config) = DisplayBuilder::new()
            .with_window_attributes(Some(attributes))
            .build(
                event_loop,
                ConfigTemplateBuilder::new().with_alpha_size(8),
                best_config,
            )?;
        let window = window.ok_or("the window was not created")?;
        let display = config.display();
        let attributes = ContextAttributesBuilder::new()
            .with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3))))
            .build(Some(window.window_handle()?.as_raw()));
        // SAFETY: the window lives longer than the context and the surface, see the struct.
        let context = unsafe { display.create_context(&config, &attributes)? };
        let attributes = window.build_surface_attributes(SurfaceAttributesBuilder::new())?;
        // SAFETY: the same as above.
        let surface = unsafe { display.create_window_surface(&config, &attributes)? };
        let context = context.make_current(&surface)?;
        // Some drivers keep the processor busy while they wait for the monitor, so the widget does
        // it by itself.
        let _ = surface.set_swap_interval(&context, SwapInterval::DontWait);

        // SAFETY: the context is current, and the display returns its functions.
        let gl = unsafe {
            glow::Context::from_loader_function(|name| {
                CString::new(name).map_or(std::ptr::null(), |name| display.get_proc_address(&name))
            })
        };
        Ok(Self {
            renderer: Renderer::new(gl)?,
            surface,
            context,
            window,
        })
    }

    /// The settings have a window and a context of their own.
    fn use_context(&self) {
        if !self.context.is_current() {
            // A failure means one missed picture, and the next one comes in a moment.
            let _ = self.context.make_current(&self.surface);
        }
    }

    pub fn resize(&self) {
        self.use_context();
        self.window.resize_surface(&self.surface, &self.context);
    }

    /// Shows a picture. The caller waits for the monitor.
    pub fn show(&self, canvas: &Canvas) {
        self.use_context();
        self.renderer.draw(canvas);
        let _ = self.surface.swap_buffers(&self.context);
    }

    pub fn snapshot(&self, canvas: &Canvas) -> Result<Vec<u8>, String> {
        self.renderer.snapshot(canvas)
    }
}

/// The corners of the widget need transparency. Edges are smoothed by the shader, so the simplest
/// of the other options is the best.
fn best_config(configs: Box<dyn Iterator<Item = Config> + '_>) -> Config {
    use glutin::config::GlConfig;
    configs
        .min_by_key(|config| {
            let opaque = config.supports_transparency() == Some(false);
            (opaque, config.num_samples())
        })
        .expect("the list of configurations is never empty")
}
