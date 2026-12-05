//! OpenGL 3.3 Core renderer and the temporary startup triangle.
//!
//! The window and event loop live in `main.rs`. This module owns the GL
//! context created from the window's proc-address loader, the shader program
//! and the triangle mesh, and frees those objects when it is dropped.

use std::ffi::c_void;
use std::fmt;
use std::mem::size_of;

use glow::HasContext as _;

const VERTEX_SHADER: &str = include_str!("shaders/triangle.vert");
const FRAGMENT_SHADER: &str = include_str!("shaders/triangle.frag");

const BACKGROUND_COLOR: [f32; 4] = [0.11, 0.15, 0.19, 1.0];

/// A fatal renderer setup error. The message includes the driver log when a
/// shader fails to compile or link.
#[derive(Debug)]
pub struct RenderError {
    message: String,
}

impl RenderError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for RenderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for RenderError {}

/// Owns the GL objects used to draw the placeholder scene.
pub struct Renderer {
    gl: glow::Context,
    program: glow::Program,
    vertex_array: glow::VertexArray,
    vertex_buffer: glow::Buffer,
}

impl Renderer {
    /// Creates the GL context from the window loader and uploads the triangle.
    ///
    /// # Safety
    ///
    /// A window with a current OpenGL 3.3 Core context must exist and outlive
    /// the returned renderer, because the renderer never makes a context
    /// current itself.
    pub unsafe fn new<F>(loader: F) -> Result<Self, RenderError>
    where
        F: FnMut(&str) -> *const c_void,
    {
        let gl = unsafe { glow::Context::from_loader_function(loader) };
        unsafe { Self::from_context(gl) }
    }

    unsafe fn from_context(gl: glow::Context) -> Result<Self, RenderError> {
        unsafe {
            println!("OpenGL version: {}", gl.get_parameter_string(glow::VERSION));
            println!(
                "OpenGL renderer: {}",
                gl.get_parameter_string(glow::RENDERER)
            );
            println!("OpenGL vendor: {}", gl.get_parameter_string(glow::VENDOR));
            println!(
                "GLSL version: {}",
                gl.get_parameter_string(glow::SHADING_LANGUAGE_VERSION)
            );
        }

        let program = unsafe { create_program(&gl) }?;
        let (vertex_array, vertex_buffer) = match unsafe { upload_triangle(&gl) } {
            Ok(objects) => objects,
            Err(error) => {
                unsafe { gl.delete_program(program) };
                return Err(error);
            }
        };

        Ok(Self {
            gl,
            program,
            vertex_array,
            vertex_buffer,
        })
    }

    /// Matches the viewport to the window framebuffer, in physical pixels.
    pub fn resize(&self, width: i32, height: i32) {
        let width = width.max(1);
        let height = height.max(1);
        unsafe { self.gl.viewport(0, 0, width, height) };
    }

    /// Clears the framebuffer and draws the startup triangle.
    pub fn render(&self) {
        unsafe {
            self.gl.clear_color(
                BACKGROUND_COLOR[0],
                BACKGROUND_COLOR[1],
                BACKGROUND_COLOR[2],
                BACKGROUND_COLOR[3],
            );
            self.gl.clear(glow::COLOR_BUFFER_BIT);
            self.gl.use_program(Some(self.program));
            self.gl.bind_vertex_array(Some(self.vertex_array));
            self.gl.draw_arrays(glow::TRIANGLES, 0, 3);
            self.gl.bind_vertex_array(None);
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        // The caller must keep the GL context current until this drop runs.
        unsafe {
            self.gl.delete_buffer(self.vertex_buffer);
            self.gl.delete_vertex_array(self.vertex_array);
            self.gl.delete_program(self.program);
        }
    }
}

unsafe fn upload_triangle(
    gl: &glow::Context,
) -> Result<(glow::VertexArray, glow::Buffer), RenderError> {
    let vertex_array = unsafe { gl.create_vertex_array() }
        .map_err(|error| RenderError::new(format!("failed to create vertex array: {error}")))?;

    let vertex_buffer = match unsafe { gl.create_buffer() } {
        Ok(buffer) => buffer,
        Err(error) => {
            unsafe { gl.delete_vertex_array(vertex_array) };
            return Err(RenderError::new(format!(
                "failed to create vertex buffer: {error}"
            )));
        }
    };

    const VERTICES: [f32; 9] = [
        0.0, 0.62, 0.0, // top
        -0.55, -0.46, 0.0, // bottom left
        0.55, -0.46, 0.0, // bottom right
    ];
    const FLOATS_PER_VERTEX: i32 = 3;

    unsafe {
        gl.bind_vertex_array(Some(vertex_array));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vertex_buffer));
        gl.buffer_data_u8_slice(
            glow::ARRAY_BUFFER,
            f32_as_bytes(&VERTICES),
            glow::STATIC_DRAW,
        );
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(
            0,
            FLOATS_PER_VERTEX,
            glow::FLOAT,
            false,
            FLOATS_PER_VERTEX * size_of::<f32>() as i32,
            0,
        );
        gl.bind_buffer(glow::ARRAY_BUFFER, None);
        gl.bind_vertex_array(None);
    }

    Ok((vertex_array, vertex_buffer))
}

unsafe fn create_program(gl: &glow::Context) -> Result<glow::Program, RenderError> {
    let vertex_shader =
        unsafe { compile_shader(gl, glow::VERTEX_SHADER, VERTEX_SHADER, "vertex") }?;
    let fragment_shader =
        match unsafe { compile_shader(gl, glow::FRAGMENT_SHADER, FRAGMENT_SHADER, "fragment") } {
            Ok(shader) => shader,
            Err(error) => {
                unsafe { gl.delete_shader(vertex_shader) };
                return Err(error);
            }
        };

    let program = match unsafe { gl.create_program() } {
        Ok(program) => program,
        Err(error) => {
            unsafe {
                gl.delete_shader(vertex_shader);
                gl.delete_shader(fragment_shader);
            }
            return Err(RenderError::new(format!(
                "failed to create shader program: {error}"
            )));
        }
    };

    unsafe {
        gl.attach_shader(program, vertex_shader);
        gl.attach_shader(program, fragment_shader);
        gl.link_program(program);
        gl.detach_shader(program, vertex_shader);
        gl.detach_shader(program, fragment_shader);

        let linked = gl.get_program_link_status(program);
        let log = gl.get_program_info_log(program);

        gl.delete_shader(vertex_shader);
        gl.delete_shader(fragment_shader);

        if !linked {
            gl.delete_program(program);
            return Err(RenderError::new(format!(
                "shader program link failed:\n{log}"
            )));
        }
    }

    Ok(program)
}

unsafe fn compile_shader(
    gl: &glow::Context,
    shader_type: u32,
    source: &str,
    label: &str,
) -> Result<glow::Shader, RenderError> {
    let shader = unsafe { gl.create_shader(shader_type) }
        .map_err(|error| RenderError::new(format!("failed to create {label} shader: {error}")))?;

    unsafe {
        gl.shader_source(shader, source);
        gl.compile_shader(shader);

        if !gl.get_shader_compile_status(shader) {
            let log = gl.get_shader_info_log(shader);
            gl.delete_shader(shader);
            return Err(RenderError::new(format!(
                "{label} shader compilation failed:\n{log}"
            )));
        }
    }

    Ok(shader)
}

fn f32_as_bytes(values: &[f32]) -> &[u8] {
    // SAFETY: `f32` has no padding and every byte of an initialized `f32` may
    // be read as `u8`; the returned slice borrows `values` and keeps its length.
    unsafe { std::slice::from_raw_parts(values.as_ptr().cast(), size_of::<f32>() * values.len()) }
}
