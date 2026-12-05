//! Scene renderer: simplified equipment, orbit camera and picking.
//!
//! The window and event loop live in `main.rs`. This module owns the GL
//! context, the scene shader, the equipment meshes and the camera. Picking
//! uses the same camera and viewport as rendering, so a clicked pixel and the
//! visible object stay in sync after orbiting, zooming or resizing.

mod camera;
mod math;
mod picking;
mod scene;

use std::ffi::c_void;
use std::fmt;
use std::mem::size_of;

use computer_graphics_co2_lab::experiment::{EquipmentId, ExperimentConfig};
use glow::HasContext as _;

use camera::Camera;
use picking::SceneCollider;
use scene::MeshData;

const SCENE_VERTEX_SHADER: &str = include_str!("shaders/scene.vert");
const SCENE_FRAGMENT_SHADER: &str = include_str!("shaders/scene.frag");

const BACKGROUND_COLOR: [f32; 4] = [0.09, 0.12, 0.16, 1.0];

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

struct GpuMesh {
    vertex_array: glow::VertexArray,
    vertex_buffer: glow::Buffer,
    vertex_count: i32,
}

impl GpuMesh {
    unsafe fn new(gl: &glow::Context, data: &MeshData) -> Result<Self, RenderError> {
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

        unsafe {
            gl.bind_vertex_array(Some(vertex_array));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vertex_buffer));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                f32_as_bytes(&data.vertices),
                glow::STATIC_DRAW,
            );

            let stride = 6 * size_of::<f32>() as i32;
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(
                1,
                3,
                glow::FLOAT,
                false,
                stride,
                3 * size_of::<f32>() as i32,
            );

            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.bind_vertex_array(None);
        }

        Ok(Self {
            vertex_array,
            vertex_buffer,
            vertex_count: (data.vertices.len() / 6) as i32,
        })
    }

    unsafe fn draw(&self, gl: &glow::Context) {
        unsafe {
            gl.bind_vertex_array(Some(self.vertex_array));
            gl.draw_arrays(glow::TRIANGLES, 0, self.vertex_count);
        }
    }

    unsafe fn dispose(&self, gl: &glow::Context) {
        unsafe {
            gl.delete_buffer(self.vertex_buffer);
            gl.delete_vertex_array(self.vertex_array);
        }
    }
}

struct SceneObject {
    id: Option<EquipmentId>,
    color: [f32; 4],
    mesh: GpuMesh,
}

struct Uniforms {
    view_proj: Option<glow::UniformLocation>,
    color: Option<glow::UniformLocation>,
    selected: Option<glow::UniformLocation>,
    camera_position: Option<glow::UniformLocation>,
}

pub struct Renderer {
    gl: glow::Context,
    program: glow::Program,
    uniforms: Uniforms,
    camera: Camera,
    colliders: Vec<SceneCollider>,
    objects: Vec<SceneObject>,
    framebuffer_size: (i32, i32),
    window_size: (i32, i32),
}

impl Renderer {
    /// # Safety
    ///
    /// A window with a current OpenGL 3.3 Core context must exist and outlive
    /// the renderer. The caller must keep the context current when the
    /// renderer is dropped.
    pub unsafe fn new<F>(loader: F, config: &ExperimentConfig) -> Result<Self, RenderError>
    where
        F: FnMut(&str) -> *const c_void,
    {
        let gl = unsafe { glow::Context::from_loader_function(loader) };
        unsafe { Self::from_context(gl, config) }
    }

    unsafe fn from_context(
        gl: glow::Context,
        config: &ExperimentConfig,
    ) -> Result<Self, RenderError> {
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
        let uniforms = Uniforms {
            view_proj: unsafe { gl.get_uniform_location(program, "u_view_proj") },
            color: unsafe { gl.get_uniform_location(program, "u_color") },
            selected: unsafe { gl.get_uniform_location(program, "u_selected") },
            camera_position: unsafe { gl.get_uniform_location(program, "u_camera_position") },
        };

        let scene_data = scene::build_scene(config);
        let mut objects = Vec::with_capacity(scene_data.len());
        for data in scene_data {
            match unsafe { GpuMesh::new(&gl, &data.mesh) } {
                Ok(mesh) => objects.push(SceneObject {
                    id: data.id,
                    color: data.color,
                    mesh,
                }),
                Err(error) => {
                    unsafe {
                        for object in &objects {
                            object.mesh.dispose(&gl);
                        }
                        gl.delete_program(program);
                    }
                    return Err(error);
                }
            }
        }

        unsafe {
            gl.enable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);
        }

        Ok(Self {
            gl,
            program,
            uniforms,
            camera: Camera::from_config(config),
            colliders: scene::equipment_colliders(config),
            objects,
            framebuffer_size: (1, 1),
            window_size: (1, 1),
        })
    }

    pub fn resize(&mut self, framebuffer: (i32, i32), window: (i32, i32)) {
        self.framebuffer_size = framebuffer;
        self.window_size = window;
        unsafe {
            self.gl
                .viewport(0, 0, framebuffer.0.max(1), framebuffer.1.max(1));
        }
    }

    pub fn orbit(&mut self, delta_x: f32, delta_y: f32) {
        self.camera.orbit(delta_x, delta_y);
    }

    pub fn zoom(&mut self, scroll_delta: f32) {
        self.camera.zoom(scroll_delta);
    }

    /// Returns the equipment under a window-space cursor position, using the
    /// current camera and the current framebuffer/window sizes.
    pub fn pick_equipment(&self, x: f64, y: f64) -> Option<EquipmentId> {
        picking::pick(
            &self.camera,
            self.framebuffer_size,
            self.window_size,
            x,
            y,
            &self.colliders,
        )
    }

    pub fn render(&self, selected: Option<EquipmentId>) {
        unsafe {
            let width = self.framebuffer_size.0.max(1);
            let height = self.framebuffer_size.1.max(1);
            self.gl.viewport(0, 0, width, height);
            self.gl.clear_color(
                BACKGROUND_COLOR[0],
                BACKGROUND_COLOR[1],
                BACKGROUND_COLOR[2],
                BACKGROUND_COLOR[3],
            );
            self.gl
                .clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);

            let aspect = width as f32 / height as f32;
            let view_proj = self.camera.view_proj(aspect).to_array();
            self.gl.use_program(Some(self.program));
            self.gl
                .uniform_matrix_4_f32_slice(self.uniforms.view_proj.as_ref(), false, &view_proj);

            let eye = self.camera.eye();
            self.gl
                .uniform_3_f32(self.uniforms.camera_position.as_ref(), eye.x, eye.y, eye.z);

            for object in &self.objects {
                let is_selected = object.id.is_some() && object.id == selected;
                self.gl.uniform_4_f32(
                    self.uniforms.color.as_ref(),
                    object.color[0],
                    object.color[1],
                    object.color[2],
                    object.color[3],
                );
                self.gl.uniform_1_f32(
                    self.uniforms.selected.as_ref(),
                    if is_selected { 1.0 } else { 0.0 },
                );
                object.mesh.draw(&self.gl);
            }

            self.gl.bind_vertex_array(None);
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe {
            self.gl.delete_program(self.program);
            for object in &self.objects {
                object.mesh.dispose(&self.gl);
            }
        }
    }
}

unsafe fn create_program(gl: &glow::Context) -> Result<glow::Program, RenderError> {
    let vertex_shader =
        unsafe { compile_shader(gl, glow::VERTEX_SHADER, SCENE_VERTEX_SHADER, "vertex") }?;
    let fragment_shader = match unsafe {
        compile_shader(gl, glow::FRAGMENT_SHADER, SCENE_FRAGMENT_SHADER, "fragment")
    } {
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
    // be read as `u8`; the returned slice borrows `values`.
    unsafe { std::slice::from_raw_parts(values.as_ptr().cast(), size_of::<f32>() * values.len()) }
}
