//! Puts the shapes on the screen with OpenGL. Every shape is a rectangle with round corners, and the
//! graphics card calculates its smooth edges, so no picture files are needed.

use glow::HasContext;

use crate::visuals::{Canvas, Shape};

const VERTEX_SHADER: &str = "#version 330 core
layout(location = 0) in vec4 place;
layout(location = 1) in vec4 form;
layout(location = 2) in vec4 from_color;
layout(location = 3) in vec4 to_color;
uniform vec2 window;
out vec2 point;
flat out vec4 shape;
flat out vec4 start;
flat out vec4 finish;

void main() {
    vec2 corner = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2.0 - 1.0;
    // One pixel more for the smooth edge.
    point = corner * (form.xy + 1.0);
    vec2 axis = place.zw;
    vec2 pixel = place.xy + axis * point.x + vec2(-axis.y, axis.x) * point.y;
    vec2 position = pixel / window * 2.0 - 1.0;
    gl_Position = vec4(position.x, -position.y, 0.0, 1.0);
    shape = form;
    start = from_color;
    finish = to_color;
}";

const FRAGMENT_SHADER: &str = "#version 330 core
in vec2 point;
flat in vec4 shape;
flat in vec4 start;
flat in vec4 finish;
out vec4 color;

void main() {
    vec2 side = abs(point) - shape.xy + shape.z;
    float outside = length(max(side, 0.0)) + min(max(side.x, side.y), 0.0) - shape.z;
    float coverage = shape.w > 1.0
        ? 1.0 - smoothstep(-shape.w, 0.0, outside)
        : clamp(0.5 - outside, 0.0, 1.0);
    vec4 mixed = mix(start, finish, clamp(point.x / shape.x * 0.5 + 0.5, 0.0, 1.0));
    float opacity = mixed.a * coverage;
    color = vec4(mixed.rgb * opacity, opacity);
}";

pub struct Renderer {
    gl: glow::Context,
    window: Option<glow::UniformLocation>,
}

impl Renderer {
    /// The OpenGL context of `gl` must be current, and stay so while the renderer is used.
    pub fn new(gl: glow::Context) -> Result<Self, String> {
        // SAFETY: the context is current, and every object is created right here.
        unsafe {
            let program = gl.create_program()?;
            for (kind, source) in [
                (glow::VERTEX_SHADER, VERTEX_SHADER),
                (glow::FRAGMENT_SHADER, FRAGMENT_SHADER),
            ] {
                let shader = gl.create_shader(kind)?;
                gl.shader_source(shader, source);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    return Err(gl.get_shader_info_log(shader));
                }
                gl.attach_shader(program, shader);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            gl.use_program(Some(program));

            let vertices = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(vertices));
            let buffer = gl.create_buffer()?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffer));
            // A shape is four groups of four numbers.
            for group in 0..4 {
                let start = group as i32 * 16;
                let step = size_of::<Shape>() as i32;
                gl.enable_vertex_attrib_array(group);
                gl.vertex_attrib_pointer_f32(group, 4, glow::FLOAT, false, step, start);
                gl.vertex_attrib_divisor(group, 1);
            }

            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.clear_color(0.0, 0.0, 0.0, 0.0);
            let window = gl.get_uniform_location(program, "window");
            Ok(Self { gl, window })
        }
    }

    pub fn draw(&self, canvas: &Canvas) {
        let shapes = &canvas.shapes;
        // SAFETY: a shape is 16 numbers without gaps, so it can be read as bytes. The context is
        // current, see `new`.
        unsafe {
            let bytes =
                std::slice::from_raw_parts(shapes.as_ptr().cast::<u8>(), size_of_val(&shapes[..]));
            let gl = &self.gl;
            gl.viewport(0, 0, canvas.width as i32, canvas.height as i32);
            gl.clear(glow::COLOR_BUFFER_BIT);
            gl.uniform_2_f32(self.window.as_ref(), canvas.width, canvas.height);
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STREAM_DRAW);
            gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, shapes.len() as i32);
        }
    }

    /// Draws outside of the screen and returns the pixels: red, green, blue, opacity.
    pub fn snapshot(&self, canvas: &Canvas) -> Result<Vec<u8>, String> {
        let (width, height) = (canvas.width as usize, canvas.height as usize);
        let mut pixels = vec![0; width * height * 4];
        // SAFETY: the context is current, and `pixels` has room for the whole picture.
        unsafe {
            let gl = &self.gl;
            let buffer = gl.create_renderbuffer()?;
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(buffer));
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::RGBA8, width as i32, height as i32);
            let frame = gl.create_framebuffer()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(frame));
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::RENDERBUFFER,
                Some(buffer),
            );
            if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                return Err("the picture is too large for this graphics card".to_owned());
            }
            self.draw(canvas);
            gl.read_pixels(
                0,
                0,
                width as i32,
                height as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut pixels)),
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
        // OpenGL starts at the bottom, and its colors are already multiplied by the opacity.
        let mut picture = Vec::with_capacity(pixels.len());
        for row in pixels.chunks_exact(width * 4).rev() {
            for &[red, green, blue, opacity] in row.as_chunks().0 {
                let part = u32::from(opacity).max(1);
                let plain = |value: u8| (u32::from(value) * 255 / part).min(255) as u8;
                picture.extend([plain(red), plain(green), plain(blue), opacity]);
            }
        }
        Ok(picture)
    }
}
