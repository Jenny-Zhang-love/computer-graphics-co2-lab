//! Scene renderer: snapshot-driven experiment visuals, orbit camera and picking.
//!
//! The window and event loop live in `main.rs`. This module owns the GL
//! context, the scene shader, the equipment meshes, the camera and the gas
//! bubble system. Picking uses the same camera and viewport as rendering, so a
//! clicked pixel and the visible object stay in sync after orbiting, zooming
//! or resizing.

#[cfg(test)]
pub(crate) mod demo;

mod bubbles;
mod camera;
mod math;
mod picking;
mod scene;
pub(crate) mod sidebar;

use std::ffi::c_void;
use std::fmt;
use std::mem::size_of;
use std::time::Duration;

use computer_graphics_co2_lab::experiment::{
    EquipmentId, ExperimentConfig, ExperimentSnapshot, ExperimentStage,
};
use computer_graphics_co2_lab::particles::{
    DEFAULT_RATE_PER_SECOND, ParticleInput, ParticleSystem,
};
use glow::HasContext as _;

use bubbles::BubbleSystem;
use camera::Camera;
use math::{Mat4, Vec3};
use picking::{Collider, SceneCollider};
use scene::{Layer, MeshData, ObjectTransform};

const SCENE_VERTEX_SHADER: &str = include_str!("shaders/scene.vert");
const SCENE_FRAGMENT_SHADER: &str = include_str!("shaders/scene.frag");
const PARTICLE_VERTEX_SHADER: &str = include_str!("shaders/particles.vert");
const PARTICLE_FRAGMENT_SHADER: &str = include_str!("shaders/particles.frag");
const BACKGROUND_VERTEX_SHADER: &str = include_str!("shaders/background.vert");
const BACKGROUND_FRAGMENT_SHADER: &str = include_str!("shaders/background.frag");
const LABEL_VERTEX_SHADER: &str = include_str!("shaders/label.vert");
const LABEL_FRAGMENT_SHADER: &str = include_str!("shaders/label.frag");
const LABEL_TEXTURE_BYTES: &[u8] = include_bytes!("../../assets/reagent_label.ppm");

const BACKGROUND_COLOR: [f32; 4] = [0.37, 0.43, 0.49, 1.0];
const BUBBLE_COLOR: [f32; 4] = [0.84, 0.94, 1.0, 0.55];
const FLASK_MENISCUS_COLOR: [f32; 4] = [0.72, 0.88, 0.92, 0.62];
const BEAKER_MENISCUS_COLOR: [f32; 4] = [0.78, 0.86, 0.88, 0.62];

#[derive(Clone, Copy)]
struct Material {
    fresnel: f32,
    reflectivity: f32,
    specular: f32,
    alpha_edge: f32,
}

const OPAQUE_MATERIAL: Material = Material {
    fresnel: 0.0,
    reflectivity: 0.0,
    specular: 0.18,
    alpha_edge: 0.0,
};
const GLASS_MATERIAL: Material = Material {
    fresnel: 1.0,
    reflectivity: 0.74,
    specular: 0.74,
    alpha_edge: 0.30,
};
const LIQUID_MATERIAL: Material = Material {
    fresnel: 0.45,
    reflectivity: 0.35,
    specular: 0.65,
    alpha_edge: 0.10,
};
const BUBBLE_MATERIAL: Material = Material {
    fresnel: 1.0,
    reflectivity: 0.25,
    specular: 0.60,
    alpha_edge: 0.20,
};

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

        let mut mesh = Self {
            vertex_array,
            vertex_buffer,
            vertex_count: 0,
        };
        unsafe {
            gl.bind_vertex_array(Some(mesh.vertex_array));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(mesh.vertex_buffer));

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
        }
        unsafe { mesh.update(gl, data) };
        Ok(mesh)
    }

    unsafe fn update(&mut self, gl: &glow::Context, data: &MeshData) {
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vertex_buffer));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                f32_as_bytes(&data.vertices),
                glow::DYNAMIC_DRAW,
            );
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
        }
        self.vertex_count = (data.vertices.len() / 6) as i32;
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

struct ParticleGpu {
    vertex_array: glow::VertexArray,
    vertex_buffer: glow::Buffer,
}

impl ParticleGpu {
    unsafe fn new(gl: &glow::Context) -> Result<Self, RenderError> {
        let vertex_array = unsafe { gl.create_vertex_array() }
            .map_err(|error| RenderError::new(format!("failed to create particle VAO: {error}")))?;
        let vertex_buffer = match unsafe { gl.create_buffer() } {
            Ok(buffer) => buffer,
            Err(error) => {
                unsafe { gl.delete_vertex_array(vertex_array) };
                return Err(RenderError::new(format!(
                    "failed to create particle VBO: {error}"
                )));
            }
        };

        unsafe {
            gl.bind_vertex_array(Some(vertex_array));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vertex_buffer));
            let stride = 4 * size_of::<f32>() as i32;
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(
                1,
                1,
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
        })
    }

    unsafe fn upload(&self, gl: &glow::Context, data: &[f32]) {
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vertex_buffer));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, f32_as_bytes(data), glow::DYNAMIC_DRAW);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
        }
    }

    unsafe fn draw(&self, gl: &glow::Context, count: i32) {
        unsafe {
            gl.bind_vertex_array(Some(self.vertex_array));
            gl.draw_arrays(glow::POINTS, 0, count);
        }
    }

    unsafe fn dispose(&self, gl: &glow::Context) {
        unsafe {
            gl.delete_buffer(self.vertex_buffer);
            gl.delete_vertex_array(self.vertex_array);
        }
    }
}

struct LabelGpu {
    vertex_array: glow::VertexArray,
    vertex_buffer: glow::Buffer,
    count: i32,
}

impl LabelGpu {
    fn new(gl: &glow::Context, config: &ExperimentConfig) -> Result<Self, RenderError> {
        let [base_x, base_y, base_z] = config.reagent_bottle_base_mm;
        let radius = config.reagent_bottle_diameter_mm * 0.5 * 1.02;
        let height = config.reagent_bottle_height_mm;
        let bottom = base_y + height * 0.30;
        let top = base_y + height * 0.52;
        let start_angle = -0.78_f32;
        let end_angle = 0.78_f32;
        let segments = 24_u32;
        let mut data = Vec::with_capacity((segments * 6 * 5) as usize);

        for index in 0..segments {
            let t0 = index as f32 / segments as f32;
            let t1 = (index + 1) as f32 / segments as f32;
            let a0 = start_angle + (end_angle - start_angle) * t0;
            let a1 = start_angle + (end_angle - start_angle) * t1;
            let (sin0, cos0) = a0.sin_cos();
            let (sin1, cos1) = a1.sin_cos();
            let x0 = base_x + radius * sin0;
            let z0 = base_z + radius * cos0;
            let x1 = base_x + radius * sin1;
            let z1 = base_z + radius * cos1;
            let mut vertex = |x: f32, y: f32, z: f32, u: f32, v: f32| {
                data.extend_from_slice(&[x, y, z, u, v]);
            };
            vertex(x0, bottom, z0, t0, 1.0);
            vertex(x0, top, z0, t0, 0.0);
            vertex(x1, top, z1, t1, 0.0);
            vertex(x0, bottom, z0, t0, 1.0);
            vertex(x1, top, z1, t1, 0.0);
            vertex(x1, bottom, z1, t1, 1.0);
        }

        let vertex_array = unsafe {
            gl.create_vertex_array()
                .map_err(|error| RenderError::new(format!("failed to create label VAO: {error}")))?
        };
        let vertex_buffer = match unsafe { gl.create_buffer() } {
            Ok(buffer) => buffer,
            Err(error) => {
                unsafe { gl.delete_vertex_array(vertex_array) };
                return Err(RenderError::new(format!(
                    "failed to create label VBO: {error}"
                )));
            }
        };

        unsafe {
            gl.bind_vertex_array(Some(vertex_array));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vertex_buffer));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, f32_as_bytes(&data), glow::STATIC_DRAW);
            let stride = 5 * size_of::<f32>() as i32;
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(
                1,
                2,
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
            count: (segments * 6) as i32,
        })
    }

    unsafe fn draw(&self, gl: &glow::Context) {
        unsafe {
            gl.bind_vertex_array(Some(self.vertex_array));
            gl.draw_arrays(glow::TRIANGLES, 0, self.count);
            gl.bind_vertex_array(None);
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
    layer: Layer,
    center: Vec3,
    transform: ObjectTransform,
}

struct Uniforms {
    view_proj: Option<glow::UniformLocation>,
    model: Option<glow::UniformLocation>,
    color: Option<glow::UniformLocation>,
    selected: Option<glow::UniformLocation>,
    unlit: Option<glow::UniformLocation>,
    shadow_center: Option<glow::UniformLocation>,
    shadow_radius: Option<glow::UniformLocation>,
    fresnel: Option<glow::UniformLocation>,
    reflectivity: Option<glow::UniformLocation>,
    specular: Option<glow::UniformLocation>,
    alpha_edge: Option<glow::UniformLocation>,
    camera_position: Option<glow::UniformLocation>,
    beaker_glass: Option<glow::UniformLocation>,
    flask_glass: Option<glow::UniformLocation>,
    beaker_center: Option<glow::UniformLocation>,
    camera_right: Option<glow::UniformLocation>,
    camera_up: Option<glow::UniformLocation>,
    scene_color: Option<glow::UniformLocation>,
}

pub struct Renderer {
    gl: glow::Context,
    sidebar: sidebar::Sidebar,
    program: glow::Program,
    uniforms: Uniforms,
    particle_program: glow::Program,
    particle_view_proj: Option<glow::UniformLocation>,
    particle_gpu: ParticleGpu,
    particles: ParticleSystem,
    background_program: glow::Program,
    background_aspect: Option<glow::UniformLocation>,
    background_vao: glow::VertexArray,
    label_program: glow::Program,
    label_view_proj: Option<glow::UniformLocation>,
    label_model: Option<glow::UniformLocation>,
    label_texture_uniform: Option<glow::UniformLocation>,
    label_texture: glow::Texture,
    scene_color_texture: Option<glow::Texture>,
    scene_color_size: (i32, i32),
    label_mesh: LabelGpu,
    camera: Camera,
    colliders: Vec<SceneCollider>,
    objects: Vec<SceneObject>,
    bubble_mesh: GpuMesh,
    bubbles: BubbleSystem,
    flask_meniscus_mesh: GpuMesh,
    beaker_meniscus_mesh: GpuMesh,
    config: ExperimentConfig,
    bottle_mouth: Vec3,
    bottle_base: Vec3,
    bottle_radius: f32,
    current_bottle_transform: Mat4,
    current_pouring: bool,
    current_pour_progress: f32,
    funnel_mouth: Vec3,
    cap_center: Vec3,
    cap_table_position: Vec3,
    flask_base: Vec3,
    flask_liquid_index: Option<usize>,
    beaker_liquid_index: Option<usize>,
    last_flask_liquid_y: f32,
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

        let program = unsafe { create_program(&gl, SCENE_VERTEX_SHADER, SCENE_FRAGMENT_SHADER) }?;
        let uniforms = Uniforms {
            view_proj: unsafe { gl.get_uniform_location(program, "u_view_proj") },
            model: unsafe { gl.get_uniform_location(program, "u_model") },
            color: unsafe { gl.get_uniform_location(program, "u_color") },
            selected: unsafe { gl.get_uniform_location(program, "u_selected") },
            unlit: unsafe { gl.get_uniform_location(program, "u_unlit") },
            shadow_center: unsafe { gl.get_uniform_location(program, "u_shadow_center") },
            shadow_radius: unsafe { gl.get_uniform_location(program, "u_shadow_radius") },
            fresnel: unsafe { gl.get_uniform_location(program, "u_fresnel") },
            reflectivity: unsafe { gl.get_uniform_location(program, "u_reflectivity") },
            specular: unsafe { gl.get_uniform_location(program, "u_specular") },
            alpha_edge: unsafe { gl.get_uniform_location(program, "u_alpha_edge") },
            camera_position: unsafe { gl.get_uniform_location(program, "u_camera_position") },
            beaker_glass: unsafe { gl.get_uniform_location(program, "u_beaker_glass") },
            flask_glass: unsafe { gl.get_uniform_location(program, "u_flask_glass") },
            beaker_center: unsafe { gl.get_uniform_location(program, "u_beaker_center") },
            camera_right: unsafe { gl.get_uniform_location(program, "u_camera_right") },
            camera_up: unsafe { gl.get_uniform_location(program, "u_camera_up") },
            scene_color: unsafe { gl.get_uniform_location(program, "u_scene_color") },
        };

        let particle_program = match unsafe {
            create_program(&gl, PARTICLE_VERTEX_SHADER, PARTICLE_FRAGMENT_SHADER)
        } {
            Ok(program) => program,
            Err(error) => {
                unsafe { gl.delete_program(program) };
                return Err(error);
            }
        };
        let particle_view_proj =
            unsafe { gl.get_uniform_location(particle_program, "u_view_proj") };
        let particle_gpu = match unsafe { ParticleGpu::new(&gl) } {
            Ok(gpu) => gpu,
            Err(error) => {
                unsafe {
                    gl.delete_program(particle_program);
                    gl.delete_program(program);
                }
                return Err(error);
            }
        };

        let background_program = match unsafe {
            create_program(&gl, BACKGROUND_VERTEX_SHADER, BACKGROUND_FRAGMENT_SHADER)
        } {
            Ok(program) => program,
            Err(error) => {
                unsafe {
                    particle_gpu.dispose(&gl);
                    gl.delete_program(particle_program);
                    gl.delete_program(program);
                }
                return Err(error);
            }
        };
        let background_aspect = unsafe { gl.get_uniform_location(background_program, "u_aspect") };
        let background_vao = match unsafe { gl.create_vertex_array() } {
            Ok(vao) => vao,
            Err(error) => {
                unsafe {
                    gl.delete_program(background_program);
                    particle_gpu.dispose(&gl);
                    gl.delete_program(particle_program);
                    gl.delete_program(program);
                }
                return Err(RenderError::new(format!(
                    "failed to create background VAO: {error}"
                )));
            }
        };

        let scene_data = scene::build_scene(config);
        let mut objects = Vec::with_capacity(scene_data.len());
        for data in scene_data {
            match unsafe { GpuMesh::new(&gl, &data.mesh) } {
                Ok(mesh) => objects.push(SceneObject {
                    id: data.id,
                    color: data.color,
                    mesh,
                    layer: data.layer,
                    center: data.center,
                    transform: data.transform,
                }),
                Err(error) => {
                    unsafe {
                        for object in &objects {
                            object.mesh.dispose(&gl);
                        }
                        particle_gpu.dispose(&gl);
                        gl.delete_vertex_array(background_vao);
                        gl.delete_program(background_program);
                        gl.delete_program(particle_program);
                        gl.delete_program(program);
                    }
                    return Err(error);
                }
            }
        }

        let bubble_data = scene::build_bubble_mesh();
        let bubble_mesh = match unsafe { GpuMesh::new(&gl, &bubble_data) } {
            Ok(mesh) => mesh,
            Err(error) => {
                unsafe {
                    for object in &objects {
                        object.mesh.dispose(&gl);
                    }
                    particle_gpu.dispose(&gl);
                    gl.delete_vertex_array(background_vao);
                    gl.delete_program(background_program);
                    gl.delete_program(particle_program);
                    gl.delete_program(program);
                }
                return Err(error);
            }
        };

        let label_program =
            match unsafe { create_program(&gl, LABEL_VERTEX_SHADER, LABEL_FRAGMENT_SHADER) } {
                Ok(program) => program,
                Err(error) => {
                    unsafe {
                        for object in &objects {
                            object.mesh.dispose(&gl);
                        }
                        particle_gpu.dispose(&gl);
                        gl.delete_vertex_array(background_vao);
                        gl.delete_program(background_program);
                        gl.delete_program(particle_program);
                        gl.delete_program(program);
                    }
                    return Err(error);
                }
            };
        let label_view_proj = unsafe { gl.get_uniform_location(label_program, "u_view_proj") };
        let label_model = unsafe { gl.get_uniform_location(label_program, "u_model") };
        let label_texture_uniform = unsafe { gl.get_uniform_location(label_program, "u_texture") };
        let label_texture = match load_label_texture(&gl) {
            Ok(texture) => texture,
            Err(error) => {
                unsafe {
                    gl.delete_program(label_program);
                    for object in &objects {
                        object.mesh.dispose(&gl);
                    }
                    particle_gpu.dispose(&gl);
                    gl.delete_vertex_array(background_vao);
                    gl.delete_program(background_program);
                    gl.delete_program(particle_program);
                    gl.delete_program(program);
                }
                return Err(error);
            }
        };
        let label_mesh = match LabelGpu::new(&gl, config) {
            Ok(mesh) => mesh,
            Err(error) => {
                unsafe {
                    gl.delete_texture(label_texture);
                    gl.delete_program(label_program);
                    for object in &objects {
                        object.mesh.dispose(&gl);
                    }
                    particle_gpu.dispose(&gl);
                    gl.delete_vertex_array(background_vao);
                    gl.delete_program(background_program);
                    gl.delete_program(particle_program);
                    gl.delete_program(program);
                }
                return Err(error);
            }
        };

        let flask_liquid_index = objects.iter().position(|object| {
            object.layer == Layer::Liquid && object.id == Some(EquipmentId::ReactionFlask)
        });
        let beaker_liquid_index = objects.iter().position(|object| {
            object.layer == Layer::Liquid && object.id == Some(EquipmentId::LimewaterBeaker)
        });
        let last_flask_liquid_y = config
            .flask_liquid_y_mm(config.flask_initial_liquid_ml)
            .unwrap_or(config.flask_base_mm[1] + 14.0);
        let flask_meniscus_mesh = match unsafe {
            GpuMesh::new(
                &gl,
                &scene::build_flask_meniscus(config, last_flask_liquid_y),
            )
        } {
            Ok(mesh) => mesh,
            Err(error) => {
                unsafe {
                    label_mesh.dispose(&gl);
                    gl.delete_texture(label_texture);
                    gl.delete_program(label_program);
                    for object in &objects {
                        object.mesh.dispose(&gl);
                    }
                    particle_gpu.dispose(&gl);
                    gl.delete_vertex_array(background_vao);
                    gl.delete_program(background_program);
                    gl.delete_program(particle_program);
                    gl.delete_program(program);
                }
                return Err(error);
            }
        };
        let beaker_meniscus_mesh =
            match unsafe { GpuMesh::new(&gl, &scene::build_beaker_meniscus(config)) } {
                Ok(mesh) => mesh,
                Err(error) => {
                    unsafe {
                        flask_meniscus_mesh.dispose(&gl);
                        label_mesh.dispose(&gl);
                        gl.delete_texture(label_texture);
                        gl.delete_program(label_program);
                        for object in &objects {
                            object.mesh.dispose(&gl);
                        }
                        particle_gpu.dispose(&gl);
                        gl.delete_vertex_array(background_vao);
                        gl.delete_program(background_program);
                        gl.delete_program(particle_program);
                        gl.delete_program(program);
                    }
                    return Err(error);
                }
            };

        unsafe {
            gl.enable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);
            gl.enable(glow::PROGRAM_POINT_SIZE);
            gl.use_program(Some(program));
            gl.uniform_1_i32(uniforms.scene_color.as_ref(), 0);
            let [x, _, z] = config.beaker_base_mm;
            gl.uniform_2_f32(uniforms.beaker_center.as_ref(), x, z);
            gl.use_program(None);
        }
        let scene_color_texture = unsafe { gl.create_texture() }
            .inspect_err(|error| eprintln!("Glass refraction texture unavailable: {error}"))
            .ok();
        if let Some(texture) = scene_color_texture {
            unsafe {
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_MIN_FILTER,
                    glow::LINEAR as i32,
                );
                gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_MAG_FILTER,
                    glow::LINEAR as i32,
                );
                gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_WRAP_S,
                    glow::CLAMP_TO_EDGE as i32,
                );
                gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_WRAP_T,
                    glow::CLAMP_TO_EDGE as i32,
                );
                gl.bind_texture(glow::TEXTURE_2D, None);
            }
        }

        let sidebar = unsafe { sidebar::Sidebar::new(&gl) }?;
        Ok(Self {
            gl,
            sidebar,
            program,
            uniforms,
            particle_program,
            particle_view_proj,
            particle_gpu,
            particles: ParticleSystem::new(),
            background_program,
            background_aspect,
            background_vao,
            label_program,
            label_view_proj,
            label_model,
            label_texture_uniform,
            label_texture,
            scene_color_texture,
            scene_color_size: (0, 0),
            label_mesh,
            camera: Camera::from_config(config),
            colliders: scene::equipment_colliders(config)
                .into_iter()
                .filter(|collider| collider.id != EquipmentId::ReagentBottle)
                .collect(),
            objects,
            bubble_mesh,
            bubbles: BubbleSystem::new(),
            flask_meniscus_mesh,
            beaker_meniscus_mesh,
            config: config.clone(),
            bottle_mouth: Vec3::new(
                config.reagent_bottle_base_mm[0],
                config.reagent_bottle_base_mm[1] + config.reagent_bottle_height_mm,
                config.reagent_bottle_base_mm[2],
            ),
            bottle_base: Vec3::new(
                config.reagent_bottle_base_mm[0],
                config.reagent_bottle_base_mm[1],
                config.reagent_bottle_base_mm[2],
            ),
            bottle_radius: config.reagent_bottle_diameter_mm * 0.5,
            current_bottle_transform: Mat4::identity(),
            current_pouring: false,
            current_pour_progress: 0.0,
            funnel_mouth: Vec3::new(
                config.funnel_mouth_mm[0],
                config.funnel_mouth_mm[1],
                config.funnel_mouth_mm[2],
            ),
            cap_center: Vec3::new(
                config.reagent_bottle_base_mm[0],
                config.reagent_bottle_base_mm[1] + config.reagent_bottle_height_mm * 0.965,
                config.reagent_bottle_base_mm[2],
            ),
            cap_table_position: Vec3::new(
                config.reagent_bottle_base_mm[0] + 40.0,
                config.reagent_bottle_height_mm * 0.07 * 0.5,
                config.reagent_bottle_base_mm[2] + 20.0,
            ),
            flask_base: Vec3::new(
                config.flask_base_mm[0],
                config.flask_base_mm[1],
                config.flask_base_mm[2],
            ),
            flask_liquid_index,
            beaker_liquid_index,
            last_flask_liquid_y,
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

    pub fn reset_effects(&mut self) {
        self.particles.reset();
        self.bubbles.reset();
    }

    pub fn draw_sidebar(
        &self,
        snapshot: &ExperimentSnapshot,
        window: (i32, i32),
        framebuffer: (i32, i32),
        cursor: (f64, f64),
    ) {
        unsafe {
            self.sidebar
                .draw(&self.gl, snapshot, window, framebuffer, cursor);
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
        let mut colliders = self.colliders.clone();
        let base = self
            .current_bottle_transform
            .transform_point(self.bottle_base);
        let mouth = self
            .current_bottle_transform
            .transform_point(self.bottle_mouth);
        colliders.push(SceneCollider {
            id: EquipmentId::ReagentBottle,
            collider: Collider::Capsule {
                a: Vec3::new(base[0], base[1], base[2]),
                b: Vec3::new(mouth[0], mouth[1], mouth[2]),
                radius: self.bottle_radius,
            },
        });
        if self.current_pouring && self.current_pour_progress > 0.05 {
            colliders.push(SceneCollider {
                id: EquipmentId::ReagentBottle,
                collider: Collider::Sphere {
                    center: self.cap_table_position,
                    radius: 12.0,
                },
            });
        }
        picking::pick(
            &self.camera,
            self.framebuffer_size,
            self.window_size,
            x,
            y,
            &colliders,
        )
    }

    pub fn render(&mut self, snapshot: &ExperimentSnapshot, dt: f32) {
        self.update_dynamic(snapshot, dt);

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

            self.gl.disable(glow::DEPTH_TEST);
            self.gl.depth_mask(false);
            self.gl.disable(glow::BLEND);
            self.gl.use_program(Some(self.background_program));
            self.gl
                .uniform_1_f32(self.background_aspect.as_ref(), aspect);
            self.gl.bind_vertex_array(Some(self.background_vao));
            self.gl.draw_arrays(glow::TRIANGLES, 0, 3);
            self.gl.bind_vertex_array(None);
            self.gl.depth_mask(true);
            self.gl.enable(glow::DEPTH_TEST);

            let view_proj = self.camera.view_proj(aspect).to_array();
            self.gl.use_program(Some(self.program));
            self.gl
                .uniform_matrix_4_f32_slice(self.uniforms.view_proj.as_ref(), false, &view_proj);
            let eye = self.camera.eye();
            self.gl
                .uniform_3_f32(self.uniforms.camera_position.as_ref(), eye.x, eye.y, eye.z);

            let identity = Mat4::identity().to_array();
            let bottle_model = self.current_bottle_transform.to_array();
            let cap_on_bottle = self
                .current_bottle_transform
                .multiply(Mat4::translation(self.cap_center))
                .to_array();
            let cap_on_table = Mat4::translation(self.cap_table_position)
                .multiply(Mat4::rotation_x(std::f32::consts::PI))
                .to_array();
            let cap_model = if self.current_pouring && self.current_pour_progress > 0.05 {
                cap_on_table
            } else {
                cap_on_bottle
            };
            let marble_model = Mat4::translation(self.flask_base)
                .multiply(Mat4::scale(scene::marble_scale(snapshot.reaction_progress)))
                .multiply(Mat4::translation(-self.flask_base))
                .to_array();
            let model_for = |transform| match transform {
                ObjectTransform::Static => identity,
                ObjectTransform::Bottle => bottle_model,
                ObjectTransform::BottleCap => cap_model,
                ObjectTransform::Marble => marble_model,
                ObjectTransform::Shadow(_) => identity,
            };
            let selected = snapshot.selected_equipment;

            self.gl.disable(glow::BLEND);
            self.gl.depth_mask(true);
            for object in &self.objects {
                if object.layer != Layer::Opaque {
                    continue;
                }
                self.draw_object(object, model_for(object.transform), selected, false);
            }
            self.draw_label(&view_proj);
            self.gl.use_program(Some(self.program));

            self.gl.enable(glow::BLEND);
            self.gl
                .blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            self.gl.depth_mask(false);

            for index in self.sorted_indices(Layer::Shadow) {
                let object = &self.objects[index];
                let is_bottle_shadow = (object.center.x - self.bottle_base.x).abs() < 0.5
                    && (object.center.z - self.bottle_base.z).abs() < 0.5;
                if is_bottle_shadow && self.current_pouring {
                    continue;
                }
                self.draw_object(object, identity, selected, true);
            }
            for index in self.sorted_indices(Layer::Liquid) {
                let object = &self.objects[index];
                self.draw_object(object, identity, selected, false);
            }
            let flask_selected = selected == Some(EquipmentId::ReactionFlask);
            self.draw_mesh(
                &self.flask_meniscus_mesh,
                identity,
                FLASK_MENISCUS_COLOR,
                flask_selected,
                false,
                LIQUID_MATERIAL,
                [0.0, 0.0],
                0.0,
            );
            let beaker_selected = selected == Some(EquipmentId::LimewaterBeaker);
            self.draw_mesh(
                &self.beaker_meniscus_mesh,
                identity,
                BEAKER_MENISCUS_COLOR,
                beaker_selected,
                false,
                LIQUID_MATERIAL,
                [0.0, 0.0],
                0.0,
            );
            self.draw_bubbles();
            let mut beaker_glass = None;
            for index in self.sorted_indices(Layer::Glass) {
                let object = &self.objects[index];
                if object.id == Some(EquipmentId::LimewaterBeaker)
                    && self.scene_color_texture.is_some()
                {
                    beaker_glass = Some(index);
                } else {
                    self.draw_object(object, identity, selected, false);
                }
            }
            if let (Some(index), Some(texture)) = (beaker_glass, self.scene_color_texture) {
                // Capture the equipment and liquids before drawing the receiving glass.
                self.gl.active_texture(glow::TEXTURE0);
                self.gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                if self.scene_color_size != (width, height) {
                    self.gl.copy_tex_image_2d(
                        glow::TEXTURE_2D,
                        0,
                        glow::RGB8,
                        0,
                        0,
                        width,
                        height,
                        0,
                    );
                    self.scene_color_size = (width, height);
                } else {
                    self.gl
                        .copy_tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, 0, 0, width, height);
                }
                let right = self.camera.right();
                let up = self.camera.up();
                self.gl.uniform_3_f32(
                    self.uniforms.camera_right.as_ref(),
                    right.x,
                    right.y,
                    right.z,
                );
                self.gl
                    .uniform_3_f32(self.uniforms.camera_up.as_ref(), up.x, up.y, up.z);
                self.gl
                    .uniform_1_i32(self.uniforms.beaker_glass.as_ref(), 1);
                self.draw_object(&self.objects[index], identity, selected, false);
                self.gl
                    .uniform_1_i32(self.uniforms.beaker_glass.as_ref(), 0);
                self.gl.bind_texture(glow::TEXTURE_2D, None);
            }

            let (particle_data, particle_count) = {
                let frame = self.particles.frame();
                let mut data = Vec::with_capacity(frame.particles.len() * 4);
                for particle in frame.particles {
                    data.push(particle.position[0]);
                    data.push(particle.position[1]);
                    data.push(particle.position[2]);
                    let normalized_age = if frame.lifetime > 0.0 {
                        (particle.age / frame.lifetime).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    data.push(normalized_age);
                }
                (data, frame.particles.len() as i32)
            };
            if particle_count > 0 {
                self.particle_gpu.upload(&self.gl, &particle_data);
                self.gl.use_program(Some(self.particle_program));
                self.gl.uniform_matrix_4_f32_slice(
                    self.particle_view_proj.as_ref(),
                    false,
                    &view_proj,
                );
                self.particle_gpu.draw(&self.gl, particle_count);
            }

            self.gl.depth_mask(true);
            self.gl.disable(glow::BLEND);
            self.gl.bind_vertex_array(None);
        }
    }

    fn update_dynamic(&mut self, snapshot: &ExperimentSnapshot, dt: f32) {
        let pouring = snapshot.stage == ExperimentStage::Pouring;
        let bottle_progress = if pouring { snapshot.pour_progress } else { 0.0 };
        let full_angle = scene::bottle_pour_angle(1.0);
        let (sin_angle, cos_angle) = full_angle.sin_cos();
        let bottle_up = Vec3::new(-sin_angle, cos_angle, 0.0);
        let gravity = Vec3::new(0.0, -1.0, 0.0);
        let lip_direction = gravity - bottle_up * gravity.dot(bottle_up);
        let lip_offset = if lip_direction.length() > 1e-4 {
            lip_direction.normalize() * 9.0
        } else {
            Vec3::new(0.0, 0.0, 0.0)
        };
        let pour_target = self.funnel_mouth + Vec3::new(0.0, 8.0, 0.0) - lip_offset;
        self.current_bottle_transform =
            scene::bottle_pour_transform(bottle_progress, self.bottle_mouth, pour_target);
        self.current_pouring = pouring;
        self.current_pour_progress = snapshot.pour_progress;

        if let Some(index) = self.flask_liquid_index {
            let level = snapshot.flask_liquid_y_mm;
            if (level - self.last_flask_liquid_y).abs() > 0.01 {
                let mesh = scene::build_flask_liquid(&self.config, level);
                let gl = &self.gl;
                let object = &mut self.objects[index];
                unsafe { object.mesh.update(gl, &mesh) };
                let meniscus = scene::build_flask_meniscus(&self.config, level);
                unsafe { self.flask_meniscus_mesh.update(&self.gl, &meniscus) };
                object.center.y = (self.flask_base.y + level) * 0.5;
                self.last_flask_liquid_y = level;
            }
        }
        if let Some(index) = self.beaker_liquid_index {
            self.objects[index].color = scene::limewater_color(snapshot.limewater_turbidity);
        }
        self.bubbles.update(
            dt,
            snapshot.gas_active,
            &self.config,
            snapshot.flask_liquid_y_mm,
        );

        if snapshot.stage == ExperimentStage::AwaitReagent {
            self.particles.reset();
        } else {
            let mouth = self
                .current_bottle_transform
                .transform_point(self.bottle_mouth);
            let above_mouth = self
                .current_bottle_transform
                .transform_point(self.bottle_mouth - Vec3::new(0.0, 1.0, 0.0));
            let mouth = Vec3::new(mouth[0], mouth[1], mouth[2]);
            let above_mouth = Vec3::new(above_mouth[0], above_mouth[1], above_mouth[2]);
            let bottle_up = (mouth - above_mouth).normalize();
            let gravity = Vec3::new(0.0, -1.0, 0.0);
            let lip_direction = gravity - bottle_up * gravity.dot(bottle_up);
            let lip = if lip_direction.length() > 1e-4 {
                mouth + lip_direction.normalize() * 9.0
            } else {
                mouth
            };
            let rate = if pouring {
                DEFAULT_RATE_PER_SECOND
            } else {
                0.0
            };
            self.particles.step(ParticleInput {
                dt: Duration::from_secs_f32(dt.max(0.0)),
                emission_position: [lip.x, lip.y, lip.z],
                direction: [0.0, -1.0, 0.0],
                rate_per_second: rate,
            });
        }
    }

    fn sorted_indices(&self, layer: Layer) -> Vec<usize> {
        let eye = self.camera.eye();
        let mut indices: Vec<usize> = self
            .objects
            .iter()
            .enumerate()
            .filter(|(_, object)| object.layer == layer)
            .map(|(index, _)| index)
            .collect();
        indices.sort_by(|left, right| {
            let left_distance = (self.objects[*left].center - eye).length();
            let right_distance = (self.objects[*right].center - eye).length();
            right_distance
                .partial_cmp(&left_distance)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        indices
    }

    unsafe fn draw_label(&self, view_proj: &[f32; 16]) {
        let model = self.current_bottle_transform.to_array();
        unsafe {
            self.gl.use_program(Some(self.label_program));
            self.gl
                .uniform_matrix_4_f32_slice(self.label_view_proj.as_ref(), false, view_proj);
            self.gl
                .uniform_matrix_4_f32_slice(self.label_model.as_ref(), false, &model);
            self.gl.active_texture(glow::TEXTURE0);
            self.gl
                .bind_texture(glow::TEXTURE_2D, Some(self.label_texture));
            self.gl
                .uniform_1_i32(self.label_texture_uniform.as_ref(), 0);
            self.label_mesh.draw(&self.gl);
            self.gl.bind_texture(glow::TEXTURE_2D, None);
        }
    }

    unsafe fn draw_object(
        &self,
        object: &SceneObject,
        model: [f32; 16],
        selected: Option<EquipmentId>,
        unlit: bool,
    ) {
        unsafe {
            self.gl
                .uniform_matrix_4_f32_slice(self.uniforms.model.as_ref(), false, &model);
            self.gl.uniform_4_f32(
                self.uniforms.color.as_ref(),
                object.color[0],
                object.color[1],
                object.color[2],
                object.color[3],
            );
            let is_selected = object.id.is_some() && object.id == selected;
            self.gl.uniform_1_f32(
                self.uniforms.selected.as_ref(),
                if is_selected { 1.0 } else { 0.0 },
            );
            self.gl
                .uniform_1_f32(self.uniforms.unlit.as_ref(), if unlit { 1.0 } else { 0.0 });
            let material = match object.layer {
                Layer::Glass => GLASS_MATERIAL,
                Layer::Liquid => LIQUID_MATERIAL,
                _ => OPAQUE_MATERIAL,
            };
            self.gl
                .uniform_1_f32(self.uniforms.fresnel.as_ref(), material.fresnel);
            self.gl
                .uniform_1_f32(self.uniforms.reflectivity.as_ref(), material.reflectivity);
            self.gl
                .uniform_1_f32(self.uniforms.specular.as_ref(), material.specular);
            self.gl
                .uniform_1_f32(self.uniforms.alpha_edge.as_ref(), material.alpha_edge);
            let (shadow_center, shadow_radius) = match object.transform {
                ObjectTransform::Shadow(radius) => ([object.center.x, object.center.z], radius),
                _ => ([0.0, 0.0], 0.0),
            };
            self.gl.uniform_2_f32(
                self.uniforms.shadow_center.as_ref(),
                shadow_center[0],
                shadow_center[1],
            );
            self.gl
                .uniform_1_f32(self.uniforms.shadow_radius.as_ref(), shadow_radius);
            let flask_glass =
                object.layer == Layer::Glass && object.id == Some(EquipmentId::ReactionFlask);
            if flask_glass {
                self.gl.uniform_1_i32(self.uniforms.flask_glass.as_ref(), 1);
            }
            object.mesh.draw(&self.gl);
            if flask_glass {
                self.gl.uniform_1_i32(self.uniforms.flask_glass.as_ref(), 0);
            }
        }
    }

    unsafe fn draw_mesh(
        &self,
        mesh: &GpuMesh,
        model: [f32; 16],
        color: [f32; 4],
        selected: bool,
        unlit: bool,
        material: Material,
        shadow_center: [f32; 2],
        shadow_radius: f32,
    ) {
        unsafe {
            self.gl
                .uniform_matrix_4_f32_slice(self.uniforms.model.as_ref(), false, &model);
            self.gl.uniform_4_f32(
                self.uniforms.color.as_ref(),
                color[0],
                color[1],
                color[2],
                color[3],
            );
            self.gl.uniform_1_f32(
                self.uniforms.selected.as_ref(),
                if selected { 1.0 } else { 0.0 },
            );
            self.gl
                .uniform_1_f32(self.uniforms.unlit.as_ref(), if unlit { 1.0 } else { 0.0 });
            self.gl.uniform_2_f32(
                self.uniforms.shadow_center.as_ref(),
                shadow_center[0],
                shadow_center[1],
            );
            self.gl
                .uniform_1_f32(self.uniforms.shadow_radius.as_ref(), shadow_radius);
            self.gl
                .uniform_1_f32(self.uniforms.fresnel.as_ref(), material.fresnel);
            self.gl
                .uniform_1_f32(self.uniforms.reflectivity.as_ref(), material.reflectivity);
            self.gl
                .uniform_1_f32(self.uniforms.specular.as_ref(), material.specular);
            self.gl
                .uniform_1_f32(self.uniforms.alpha_edge.as_ref(), material.alpha_edge);
            mesh.draw(&self.gl);
        }
    }

    unsafe fn draw_bubbles(&self) {
        let eye = self.camera.eye();
        let mut bubbles: Vec<_> = self.bubbles.bubbles().iter().collect();
        bubbles.sort_by(|left, right| {
            let left_distance = (left.position - eye).length();
            let right_distance = (right.position - eye).length();
            right_distance
                .partial_cmp(&left_distance)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        for bubble in bubbles {
            let model = Mat4::translation(bubble.position)
                .multiply(Mat4::scale(bubble.radius))
                .to_array();
            unsafe {
                self.gl
                    .uniform_matrix_4_f32_slice(self.uniforms.model.as_ref(), false, &model);
                self.gl.uniform_4_f32(
                    self.uniforms.color.as_ref(),
                    BUBBLE_COLOR[0],
                    BUBBLE_COLOR[1],
                    BUBBLE_COLOR[2],
                    BUBBLE_COLOR[3],
                );
                self.gl.uniform_1_f32(self.uniforms.selected.as_ref(), 0.0);
                self.gl.uniform_1_f32(self.uniforms.unlit.as_ref(), 0.0);
                self.gl
                    .uniform_1_f32(self.uniforms.fresnel.as_ref(), BUBBLE_MATERIAL.fresnel);
                self.gl.uniform_1_f32(
                    self.uniforms.reflectivity.as_ref(),
                    BUBBLE_MATERIAL.reflectivity,
                );
                self.gl
                    .uniform_1_f32(self.uniforms.specular.as_ref(), BUBBLE_MATERIAL.specular);
                self.gl.uniform_1_f32(
                    self.uniforms.alpha_edge.as_ref(),
                    BUBBLE_MATERIAL.alpha_edge,
                );
                self.bubble_mesh.draw(&self.gl);
            }
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe {
            self.gl.delete_program(self.background_program);
            self.gl.delete_vertex_array(self.background_vao);
            self.gl.delete_texture(self.label_texture);
            if let Some(texture) = self.scene_color_texture {
                self.gl.delete_texture(texture);
            }
            self.gl.delete_program(self.label_program);
            self.label_mesh.dispose(&self.gl);
            self.sidebar.dispose(&self.gl);
            self.gl.delete_program(self.particle_program);
            self.gl.delete_program(self.program);
            for object in &self.objects {
                object.mesh.dispose(&self.gl);
            }
            self.bubble_mesh.dispose(&self.gl);
            self.flask_meniscus_mesh.dispose(&self.gl);
            self.beaker_meniscus_mesh.dispose(&self.gl);
            self.particle_gpu.dispose(&self.gl);
        }
    }
}

unsafe fn create_program(
    gl: &glow::Context,
    vertex_source: &str,
    fragment_source: &str,
) -> Result<glow::Program, RenderError> {
    let vertex_shader =
        unsafe { compile_shader(gl, glow::VERTEX_SHADER, vertex_source, "vertex") }?;
    let fragment_shader =
        match unsafe { compile_shader(gl, glow::FRAGMENT_SHADER, fragment_source, "fragment") } {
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

fn decode_ppm(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), RenderError> {
    let mut position = 0;
    let token = |position: &mut usize| -> Result<String, RenderError> {
        while *position < bytes.len() && bytes[*position].is_ascii_whitespace() {
            *position += 1;
        }
        if *position < bytes.len() && bytes[*position] == b'#' {
            while *position < bytes.len() && bytes[*position] != b'\n' {
                *position += 1;
            }
            while *position < bytes.len() && bytes[*position].is_ascii_whitespace() {
                *position += 1;
            }
        }
        let start = *position;
        while *position < bytes.len() && !bytes[*position].is_ascii_whitespace() {
            *position += 1;
        }
        if start == *position {
            return Err(RenderError::new("unexpected end of PPM header"));
        }
        std::str::from_utf8(&bytes[start..*position])
            .map(str::to_owned)
            .map_err(|error| RenderError::new(format!("invalid PPM header: {error}")))
    };

    let magic = token(&mut position)?;
    if magic != "P6" {
        return Err(RenderError::new("label texture must be a binary PPM (P6)"));
    }
    let width = token(&mut position)?
        .parse::<u32>()
        .map_err(|error| RenderError::new(format!("invalid PPM width: {error}")))?;
    let height = token(&mut position)?
        .parse::<u32>()
        .map_err(|error| RenderError::new(format!("invalid PPM height: {error}")))?;
    let max_value = token(&mut position)?
        .parse::<u32>()
        .map_err(|error| RenderError::new(format!("invalid PPM max value: {error}")))?;
    if max_value != 255 {
        return Err(RenderError::new("label texture must use 8-bit PPM data"));
    }
    if position >= bytes.len() {
        return Err(RenderError::new("missing PPM pixel data"));
    }
    let data_start = position + 1;
    let expected = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(3);
    if bytes.len() < data_start + expected {
        return Err(RenderError::new("truncated PPM pixel data"));
    }
    Ok((
        width,
        height,
        bytes[data_start..data_start + expected].to_vec(),
    ))
}

fn load_label_texture(gl: &glow::Context) -> Result<glow::Texture, RenderError> {
    let (width, height, pixels) = decode_ppm(LABEL_TEXTURE_BYTES)?;
    let texture = unsafe { gl.create_texture() }
        .map_err(|error| RenderError::new(format!("failed to create label texture: {error}")))?;
    unsafe {
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGB8 as i32,
            width as i32,
            height as i32,
            0,
            glow::RGB,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&pixels)),
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MIN_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MAG_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_WRAP_S,
            glow::CLAMP_TO_EDGE as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_WRAP_T,
            glow::CLAMP_TO_EDGE as i32,
        );
        gl.bind_texture(glow::TEXTURE_2D, None);
    }
    Ok(texture)
}
