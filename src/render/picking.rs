//! Ray picking for the simplified equipment colliders.
//!
//! A click is converted to one ray from the camera, then tested against
//! vertical cylinders, spheres and capsules. The nearest hit wins.

use computer_graphics_co2_lab::experiment::EquipmentId;

use super::camera::Camera;
use super::math::{Ray, Vec3};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Collider {
    VerticalCylinder {
        center_x: f32,
        center_z: f32,
        radius: f32,
        y_min: f32,
        y_max: f32,
    },
    Sphere {
        center: Vec3,
        radius: f32,
    },
    Capsule {
        a: Vec3,
        b: Vec3,
        radius: f32,
    },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SceneCollider {
    pub id: EquipmentId,
    pub collider: Collider,
}

impl Collider {
    fn hit(&self, ray: &Ray) -> Option<f32> {
        match *self {
            Self::VerticalCylinder {
                center_x,
                center_z,
                radius,
                y_min,
                y_max,
            } => hit_vertical_cylinder(ray, center_x, center_z, radius, y_min, y_max),
            Self::Sphere { center, radius } => hit_sphere(ray, center, radius),
            Self::Capsule { a, b, radius } => hit_capsule(ray, a, b, radius),
        }
    }
}

pub(crate) fn pick(
    camera: &Camera,
    framebuffer: (i32, i32),
    window: (i32, i32),
    x: f64,
    y: f64,
    colliders: &[SceneCollider],
) -> Option<EquipmentId> {
    let ray = camera.ray_from_window_pixel(framebuffer, window, x, y)?;
    let mut nearest: Option<(f32, EquipmentId)> = None;
    for candidate in colliders {
        if let Some(distance) = candidate.collider.hit(&ray) {
            if distance > 0.0
                && nearest.map_or(true, |(nearest_distance, _)| distance < nearest_distance)
            {
                nearest = Some((distance, candidate.id));
            }
        }
    }
    nearest.map(|(_, id)| id)
}

fn hit_vertical_cylinder(
    ray: &Ray,
    center_x: f32,
    center_z: f32,
    radius: f32,
    y_min: f32,
    y_max: f32,
) -> Option<f32> {
    let ox = ray.origin.x - center_x;
    let oz = ray.origin.z - center_z;
    let dx = ray.direction.x;
    let dy = ray.direction.y;
    let dz = ray.direction.z;
    let mut nearest = None;

    let a = dx * dx + dz * dz;
    if a > 1e-8 {
        let b = 2.0 * (ox * dx + oz * dz);
        let c = ox * ox + oz * oz - radius * radius;
        let discriminant = b * b - 4.0 * a * c;
        if discriminant >= 0.0 {
            let root = discriminant.sqrt();
            for distance in [(-b - root) / (2.0 * a), (-b + root) / (2.0 * a)] {
                if distance > 0.0 {
                    let y = ray.origin.y + distance * dy;
                    if (y_min..=y_max).contains(&y) {
                        nearest = Some(nearest.map_or(distance, |best: f32| best.min(distance)));
                    }
                }
            }
        }
    }

    if dy.abs() > 1e-8 {
        for cap_y in [y_min, y_max] {
            let distance = (cap_y - ray.origin.y) / dy;
            if distance > 0.0 {
                let x = ray.origin.x + distance * dx;
                let z = ray.origin.z + distance * dz;
                let x_offset = x - center_x;
                let z_offset = z - center_z;
                if x_offset * x_offset + z_offset * z_offset <= radius * radius {
                    nearest = Some(nearest.map_or(distance, |best: f32| best.min(distance)));
                }
            }
        }
    }

    nearest
}

fn hit_sphere(ray: &Ray, center: Vec3, radius: f32) -> Option<f32> {
    let offset = ray.origin - center;
    let b = offset.dot(ray.direction);
    let c = offset.dot(offset) - radius * radius;
    let discriminant = b * b - c;
    if discriminant < 0.0 {
        return None;
    }
    let root = discriminant.sqrt();
    let near = -b - root;
    let far = -b + root;
    if near > 0.0 {
        Some(near)
    } else if far > 0.0 {
        Some(far)
    } else {
        None
    }
}

fn hit_capsule(ray: &Ray, a: Vec3, b: Vec3, radius: f32) -> Option<f32> {
    let segment = b - a;
    let segment_length_squared = segment.dot(segment);
    if segment_length_squared < 1e-8 {
        return hit_sphere(ray, a, radius);
    }

    let offset = ray.origin - a;
    let direction = ray.direction;
    let offset_dot_segment = offset.dot(segment);
    let direction_dot_segment = direction.dot(segment);
    let offset_dot_direction = offset.dot(direction);
    let denominator = segment_length_squared - direction_dot_segment * direction_dot_segment;

    let (distance, segment_fraction) = if denominator.abs() < 1e-8 {
        // The ray is parallel to the capsule. Project the segment midpoint.
        let midpoint = (a + b) * 0.5;
        ((midpoint - ray.origin).dot(direction), 0.5)
    } else {
        let segment_fraction =
            ((offset_dot_segment - offset_dot_direction * direction_dot_segment) / denominator)
                .clamp(0.0, 1.0);
        let closest_segment_point = a + segment * segment_fraction;
        (
            (closest_segment_point - ray.origin).dot(direction),
            segment_fraction,
        )
    };

    if distance <= 0.0 {
        return None;
    }

    let closest_segment_point = a + segment * segment_fraction;
    let closest_ray_point = ray.origin + direction * distance;
    if (closest_ray_point - closest_segment_point).length() <= radius {
        Some(distance)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::math::Vec3;
    use crate::render::scene;
    use computer_graphics_co2_lab::experiment::ExperimentConfig;

    const FRAMEBUFFER: (i32, i32) = (1280, 720);
    const WINDOW: (i32, i32) = (1280, 720);

    #[test]
    fn center_click_hits_the_flask() {
        let config = ExperimentConfig::default();
        let camera = Camera::from_config(&config);
        let colliders = scene::equipment_colliders(&config);
        let picked = pick(&camera, FRAMEBUFFER, WINDOW, 640.0, 360.0, &colliders);
        assert_eq!(picked, Some(EquipmentId::ReactionFlask));
    }

    #[test]
    fn blank_click_returns_none() {
        let config = ExperimentConfig::default();
        let camera = Camera::from_config(&config);
        let colliders = scene::equipment_colliders(&config);
        assert_eq!(
            pick(&camera, FRAMEBUFFER, WINDOW, 2.0, 2.0, &colliders),
            None
        );
    }

    #[test]
    fn overlapping_colliders_return_the_nearest() {
        let camera = Camera::from_config(&ExperimentConfig::default());
        let front_center = camera.target - camera.forward() * 100.0;
        let colliders = [
            SceneCollider {
                id: EquipmentId::ReagentBottle,
                collider: Collider::Sphere {
                    center: front_center,
                    radius: 20.0,
                },
            },
            SceneCollider {
                id: EquipmentId::LimewaterBeaker,
                collider: Collider::Sphere {
                    center: camera.target,
                    radius: 20.0,
                },
            },
        ];
        let picked = pick(&camera, FRAMEBUFFER, WINDOW, 640.0, 360.0, &colliders);
        assert_eq!(picked, Some(EquipmentId::ReagentBottle));
    }

    #[test]
    fn projected_bottle_center_picks_bottle() {
        let config = ExperimentConfig::default();
        let camera = Camera::from_config(&config);
        let colliders = scene::equipment_colliders(&config);
        let centre = Vec3::new(-135.0, 52.5, 0.0);
        let (x, y) = camera
            .project_to_window(centre, FRAMEBUFFER, WINDOW)
            .expect("bottle should be on screen");
        assert_eq!(
            pick(&camera, FRAMEBUFFER, WINDOW, x as f64, y as f64, &colliders),
            Some(EquipmentId::ReagentBottle)
        );
    }

    #[test]
    fn picking_stays_consistent_after_orbit_zoom_and_resize() {
        let config = ExperimentConfig::default();
        let mut camera = Camera::from_config(&config);
        let colliders = scene::equipment_colliders(&config);
        let centre = Vec3::new(0.0, 40.0, 0.0);

        camera.orbit(70.0, -15.0);
        camera.zoom(1.5);
        let resized = (1024, 768);
        let (x, y) = camera
            .project_to_window(centre, resized, resized)
            .expect("flask should stay visible");
        assert!((0.0..=resized.0 as f32).contains(&x));
        assert!((0.0..=resized.1 as f32).contains(&y));
        assert_eq!(
            pick(&camera, resized, resized, x as f64, y as f64, &colliders),
            Some(EquipmentId::ReactionFlask)
        );
    }

    #[test]
    fn high_dpi_click_uses_window_coordinates() {
        let config = ExperimentConfig::default();
        let camera = Camera::from_config(&config);
        let colliders = scene::equipment_colliders(&config);
        let framebuffer = (2560, 1440);
        let window = (1280, 720);
        let centre = Vec3::new(0.0, 40.0, 0.0);
        let (x, y) = camera
            .project_to_window(centre, framebuffer, window)
            .expect("flask should be on screen");
        assert_eq!(
            pick(&camera, framebuffer, window, x as f64, y as f64, &colliders),
            Some(EquipmentId::ReactionFlask)
        );
        assert_eq!(
            pick(&camera, framebuffer, window, 640.0, 360.0, &colliders),
            Some(EquipmentId::ReactionFlask)
        );
    }

    #[test]
    fn clicks_outside_the_window_are_ignored() {
        let config = ExperimentConfig::default();
        let camera = Camera::from_config(&config);
        let colliders = scene::equipment_colliders(&config);
        assert_eq!(
            pick(&camera, FRAMEBUFFER, WINDOW, -1.0, 10.0, &colliders),
            None
        );
        assert_eq!(
            pick(&camera, FRAMEBUFFER, WINDOW, 1281.0, 10.0, &colliders),
            None
        );
    }
}
