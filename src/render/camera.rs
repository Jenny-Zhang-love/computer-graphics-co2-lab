//! Orbit camera used by the scene renderer and the picking code.
//!
//! Both the rendered image and picking use the same camera basis, field of
//! view and aspect ratio. Picking converts window logical coordinates (origin
//! top-left) to framebuffer pixels before building the ray, so high-DPI
//! windows and letterboxing are handled in one place.

use computer_graphics_co2_lab::experiment::ExperimentConfig;

use super::math::{Mat4, Ray, Vec3};

const MAX_PITCH_RAD: f32 = 1.35;
const MIN_DISTANCE_MM: f32 = 180.0;
const MAX_DISTANCE_MM: f32 = 900.0;
const ORBIT_SENSITIVITY: f32 = 0.007;
const ZOOM_SENSITIVITY: f32 = 0.12;
const NEAR_PLANE_MM: f32 = 1.0;
const FAR_PLANE_MM: f32 = 3000.0;
const INITIAL_YAW_RAD: f32 = 0.13;
const INITIAL_PITCH_RAD: f32 = 0.27;
const MIN_FRAMING_ASPECT: f32 = 4.0 / 3.0;
const GROUND_CLEARANCE_MM: f32 = 5.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Camera {
    pub target: Vec3,
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub fov_y_rad: f32,
}

impl Camera {
    pub fn from_config(config: &ExperimentConfig) -> Self {
        let [x, y, z] = config.camera_target_mm;
        Self {
            target: Vec3::new(x, y, z),
            distance: config.camera_distance_mm,
            yaw: INITIAL_YAW_RAD,
            pitch: INITIAL_PITCH_RAD,
            fov_y_rad: config.camera_vertical_fov_deg.to_radians(),
        }
    }

    pub fn eye(&self) -> Vec3 {
        let cos_pitch = self.pitch.cos();
        self.target
            + Vec3::new(
                self.yaw.sin() * cos_pitch,
                self.pitch.sin(),
                self.yaw.cos() * cos_pitch,
            ) * self.distance
    }

    pub fn forward(&self) -> Vec3 {
        (self.target - self.eye()).normalize()
    }

    pub fn right(&self) -> Vec3 {
        self.forward().cross(Vec3::Y).normalize()
    }

    pub fn up(&self) -> Vec3 {
        self.right().cross(self.forward())
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let fov_y_rad = 2.0 * self.tan_half_fov(aspect).atan();
        Mat4::perspective(fov_y_rad, aspect, NEAR_PLANE_MM, FAR_PLANE_MM).multiply(Mat4::look_at(
            self.eye(),
            self.target,
            Vec3::Y,
        ))
    }

    fn tan_half_fov(&self, aspect: f32) -> f32 {
        // Preserve horizontal coverage when the framebuffer is narrower than 4:3.
        (self.fov_y_rad * 0.5).tan() * (MIN_FRAMING_ASPECT / aspect).max(1.0)
    }

    pub fn orbit(&mut self, delta_x: f32, delta_y: f32) {
        self.yaw -= delta_x * ORBIT_SENSITIVITY;
        let min_pitch = self.min_pitch();
        self.pitch = (self.pitch + delta_y * ORBIT_SENSITIVITY).clamp(min_pitch, MAX_PITCH_RAD);
    }

    pub fn zoom(&mut self, scroll_delta: f32) {
        self.distance = (self.distance * (1.0 - scroll_delta * ZOOM_SENSITIVITY))
            .clamp(MIN_DISTANCE_MM, MAX_DISTANCE_MM);
        let min_pitch = self.min_pitch();
        self.pitch = self.pitch.max(min_pitch);
    }

    /// Lowest pitch that keeps the camera above the tabletop.
    fn min_pitch(&self) -> f32 {
        ((GROUND_CLEARANCE_MM - self.target.y) / self.distance)
            .clamp(-1.0, 1.0)
            .asin()
    }

    /// Builds a world-space ray through a window pixel.
    ///
    /// `x` and `y` use window logical coordinates with the origin at the
    /// top-left. `framebuffer` and `window` are the two sizes reported by GLFW;
    /// dividing them converts logical coordinates to physical framebuffer
    /// pixels on high-DPI displays.
    pub fn ray_from_window_pixel(
        &self,
        framebuffer: (i32, i32),
        window: (i32, i32),
        x: f64,
        y: f64,
    ) -> Option<Ray> {
        let framebuffer_width = framebuffer.0 as f32;
        let framebuffer_height = framebuffer.1 as f32;
        let window_width = window.0 as f32;
        let window_height = window.1 as f32;
        if framebuffer_width <= 0.0
            || framebuffer_height <= 0.0
            || window_width <= 0.0
            || window_height <= 0.0
        {
            return None;
        }
        if !x.is_finite() || !y.is_finite() || x < 0.0 || y < 0.0 {
            return None;
        }
        if x > window_width as f64 || y > window_height as f64 {
            return None;
        }

        let pixel_x = x as f32 * framebuffer_width / window_width;
        let pixel_y = y as f32 * framebuffer_height / window_height;
        let ndc_x = 2.0 * pixel_x / framebuffer_width - 1.0;
        let ndc_y = 1.0 - 2.0 * pixel_y / framebuffer_height;

        let aspect = framebuffer_width / framebuffer_height;
        let tan_half_fov = self.tan_half_fov(aspect);
        let direction = (self.forward()
            + self.right() * (ndc_x * tan_half_fov * aspect)
            + self.up() * (ndc_y * tan_half_fov))
            .normalize();

        Some(Ray {
            origin: self.eye(),
            direction,
        })
    }

    /// Projects a world point to window logical coordinates. Used by the
    /// deterministic picking tests to verify that rendering and picking agree.
    #[cfg(test)]
    pub fn project_to_window(
        &self,
        point: Vec3,
        framebuffer: (i32, i32),
        window: (i32, i32),
    ) -> Option<(f32, f32)> {
        let framebuffer_width = framebuffer.0 as f32;
        let framebuffer_height = framebuffer.1 as f32;
        if framebuffer_width <= 0.0 || framebuffer_height <= 0.0 || window.0 <= 0 || window.1 <= 0 {
            return None;
        }
        let clip = self
            .view_proj(framebuffer_width / framebuffer_height)
            .transform_point(point);
        if clip[3] <= 0.0 {
            return None;
        }
        let ndc_x = clip[0] / clip[3];
        let ndc_y = clip[1] / clip[3];
        let pixel_x = (ndc_x * 0.5 + 0.5) * framebuffer_width;
        let pixel_y = (0.5 - ndc_y * 0.5) * framebuffer_height;
        Some((
            pixel_x * window.0 as f32 / framebuffer_width,
            pixel_y * window.1 as f32 / framebuffer_height,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_camera() -> Camera {
        Camera::from_config(&ExperimentConfig::default())
    }

    #[test]
    fn default_view_keeps_all_equipment_in_frame() {
        use crate::render::scene::{Layer, build_scene};

        let config = ExperimentConfig::default();
        let camera = Camera::from_config(&config);
        let scene = build_scene(&config);
        for (width, height) in [(1280, 720), (600, 720)] {
            let view_proj = camera.view_proj(width as f32 / height as f32);
            for object in scene
                .iter()
                .filter(|object| object.id.is_some() && object.layer != Layer::Shadow)
            {
                for vertex in object.mesh.vertices.chunks_exact(6) {
                    let point = Vec3::new(vertex[0], vertex[1], vertex[2]);
                    let [x, y, _, w] = view_proj.transform_point(point);
                    assert!(
                        w > 0.0 && x.abs() < 0.9 * w && y.abs() < 0.9 * w,
                        "{:?} at {point:?} exceeds the frame margin for {width}x{height}",
                        object.id,
                    );
                }
            }
        }
    }

    #[test]
    fn narrow_view_picking_matches_off_center_projection() {
        let camera = default_camera();
        let window = (600, 720);
        let framebuffer = (1200, 1440);
        let point = Vec3::new(150.0, 29.0, 0.0);
        let (x, y) = camera
            .project_to_window(point, framebuffer, window)
            .unwrap();
        let ray = camera
            .ray_from_window_pixel(framebuffer, window, x.into(), y.into())
            .unwrap();
        assert!(ray.direction.dot((point - ray.origin).normalize()) > 0.9999);
    }

    #[test]
    fn center_pixel_ray_matches_forward_direction() {
        let camera = default_camera();
        let center = camera
            .ray_from_window_pixel((1280, 720), (1280, 720), 640.0, 360.0)
            .expect("center pixel should produce a ray");
        let alignment = center.direction.dot(camera.forward());
        assert!(alignment > 0.9999, "alignment was {alignment}");
    }

    #[test]
    fn high_dpi_center_maps_to_same_ray() {
        let camera = default_camera();
        let low_dpi = camera
            .ray_from_window_pixel((1280, 720), (1280, 720), 640.0, 360.0)
            .unwrap();
        let high_dpi = camera
            .ray_from_window_pixel((2560, 1440), (1280, 720), 640.0, 360.0)
            .unwrap();
        let alignment = low_dpi.direction.dot(high_dpi.direction);
        assert!(alignment > 0.9999, "alignment was {alignment}");
    }

    #[test]
    fn rejects_pixels_outside_the_window() {
        let camera = default_camera();
        assert!(
            camera
                .ray_from_window_pixel((1280, 720), (1280, 720), -1.0, 360.0)
                .is_none()
        );
        assert!(
            camera
                .ray_from_window_pixel((1280, 720), (1280, 720), 1281.0, 360.0)
                .is_none()
        );
    }

    #[test]
    fn camera_stays_above_the_tabletop() {
        let mut camera = default_camera();
        camera.zoom(-100.0);
        camera.orbit(0.0, -1000.0);
        assert!(camera.eye().y >= 0.0);
    }
}
