//! Puts the shapes on the screen with OpenGL. Every shape is a rectangle with round corners, and the
//! graphics card calculates its smooth edges, so no picture files are needed.

use std::cell::RefCell;
use std::collections::HashMap;

use glow::HasContext;

use crate::visuals::{Align, Canvas, Label, Shape};
use crate::windows;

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

const LABEL_VERTEX_SHADER: &str = "#version 330 core
uniform vec2 window;
uniform vec4 place;
out vec2 point;

void main() {
    point = vec2(gl_VertexID & 1, gl_VertexID >> 1);
    vec2 position = (place.xy + place.zw * point) / window * 2.0 - 1.0;
    gl_Position = vec4(position.x, -position.y, 0.0, 1.0);
}";

const LABEL_FRAGMENT_SHADER: &str = "#version 330 core
in vec2 point;
uniform sampler2D letters;
uniform vec4 ink;
out vec4 color;

void main() {
    float opacity = ink.a * texture(letters, point).r;
    color = vec4(ink.rgb * opacity, opacity);
}";

/// What a drawn text depends on: the text, its size, its weight and its room.
type Key = (String, u32, bool, u32);

struct Letters {
    texture: glow::Texture,
    width: u32,
    height: u32,
    used: bool,
}

pub struct Renderer {
    gl: glow::Context,
    shapes: glow::Program,
    window: Option<glow::UniformLocation>,
    labels: glow::Program,
    label_window: Option<glow::UniformLocation>,
    label_place: Option<glow::UniformLocation>,
    label_ink: Option<glow::UniformLocation>,
    /// Texts that were on the last picture. Most of them are on the next one too.
    letters: RefCell<HashMap<Key, Letters>>,
}

/// The context of `gl` must be current.
unsafe fn program(gl: &glow::Context, sources: [&str; 2]) -> Result<glow::Program, String> {
    // SAFETY: every object is created right here.
    unsafe {
        let program = gl.create_program()?;
        for (kind, source) in [glow::VERTEX_SHADER, glow::FRAGMENT_SHADER]
            .into_iter()
            .zip(sources)
        {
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
        Ok(program)
    }
}

impl Renderer {
    /// The OpenGL context of `gl` must be current, and stay so while the renderer is used.
    pub fn new(gl: glow::Context) -> Result<Self, String> {
        // SAFETY: the context is current, and every object is created right here.
        unsafe {
            let shapes = program(&gl, [VERTEX_SHADER, FRAGMENT_SHADER])?;
            let labels = program(&gl, [LABEL_VERTEX_SHADER, LABEL_FRAGMENT_SHADER])?;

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
            // Rows of a text picture follow each other without gaps.
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            Ok(Self {
                shapes,
                window: gl.get_uniform_location(shapes, "window"),
                labels,
                label_window: gl.get_uniform_location(labels, "window"),
                label_place: gl.get_uniform_location(labels, "place"),
                label_ink: gl.get_uniform_location(labels, "ink"),
                letters: RefCell::default(),
                gl,
            })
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
            gl.use_program(Some(self.shapes));
            gl.uniform_2_f32(self.window.as_ref(), canvas.width, canvas.height);
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STREAM_DRAW);
            gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, shapes.len() as i32);
        }
        self.draw_labels(canvas);
    }

    fn draw_labels(&self, canvas: &Canvas) {
        let gl = &self.gl;
        let mut known = self.letters.borrow_mut();
        // SAFETY: the context is current, see `new`, and every texture is deleted only once.
        unsafe {
            if !canvas.labels.is_empty() {
                gl.use_program(Some(self.labels));
                gl.uniform_2_f32(self.label_window.as_ref(), canvas.width, canvas.height);
            }
            for label in &canvas.labels {
                let size = label.size.round().max(1.0) as u32;
                let room = label.room.max(1.0) as u32;
                let key = (label.text.clone(), size, label.bold, room);
                if !known.contains_key(&key) {
                    let Some(letters) = self.write(label, size, room) else {
                        continue;
                    };
                    known.insert(key.clone(), letters);
                }
                let Some(letters) = known.get_mut(&key) else {
                    continue;
                };
                letters.used = true;
                let (width, height) = (letters.width as f32, letters.height as f32);
                let left = match label.align {
                    Align::Left => label.position[0],
                    Align::Center => label.position[0] - width / 2.0,
                    Align::Right => label.position[0] - width,
                };
                // Letters are sharp only when their pixels match the pixels of the screen.
                // Capital letters are a little lower than the middle of their line.
                let top = (label.position[1] - height / 2.0 - 0.06 * label.size).round();
                gl.uniform_4_f32(self.label_place.as_ref(), left.round(), top, width, height);
                gl.uniform_4_f32_slice(self.label_ink.as_ref(), &label.color);
                gl.bind_texture(glow::TEXTURE_2D, Some(letters.texture));
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            }
            known.retain(|_, letters| {
                if !letters.used {
                    gl.delete_texture(letters.texture);
                }
                std::mem::take(&mut letters.used)
            });
        }
    }

    /// The context must be current.
    unsafe fn write(&self, label: &Label, size: u32, room: u32) -> Option<Letters> {
        let picture = windows::write_text(&label.text, size, label.bold, room)?;
        let gl = &self.gl;
        // SAFETY: the picture has one byte for each of its pixels.
        unsafe {
            let texture = gl.create_texture().ok()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::R8 as i32,
                picture.width as i32,
                picture.height as i32,
                0,
                glow::RED,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(&picture.pixels)),
            );
            for (name, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::NEAREST),
                (glow::TEXTURE_MAG_FILTER, glow::NEAREST),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
            }
            Some(Letters {
                texture,
                width: picture.width,
                height: picture.height,
                used: false,
            })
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
