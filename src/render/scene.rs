//! CPU-side geometry for the simplified experiment scene.
//!
//! Meshes are built in world space from `ExperimentConfig`, so the rendered
//! scene and the picking colliders share the same coordinates. The models are
//! intentionally coarse: glass, liquid and bubbles are layered on in later
//! tasks.

use std::f32::consts::{PI, TAU};

use computer_graphics_co2_lab::experiment::{EquipmentId, ExperimentConfig};

use super::math::Vec3;
use super::picking::{Collider, SceneCollider};

const GROUND_COLOR: [f32; 4] = [0.13, 0.15, 0.18, 1.0];
const BOTTLE_COLOR: [f32; 4] = [0.48, 0.30, 0.12, 1.0];
const FLASK_COLOR: [f32; 4] = [0.52, 0.70, 0.78, 1.0];
const FUNNEL_COLOR: [f32; 4] = [0.68, 0.78, 0.84, 1.0];
const TUBE_COLOR: [f32; 4] = [0.72, 0.76, 0.78, 1.0];
const BEAKER_COLOR: [f32; 4] = [0.56, 0.72, 0.78, 1.0];

const CYLINDER_SEGMENTS: u32 = 32;
const TUBE_SEGMENTS: u32 = 16;
const SPHERE_STACKS: u32 = 16;
const SPHERE_SLICES: u32 = 24;

#[derive(Default)]
pub(crate) struct MeshData {
    /// Interleaved position (3 floats) and normal (3 floats) per vertex.
    pub vertices: Vec<f32>,
}

impl MeshData {
    fn push_vertex(&mut self, position: Vec3, normal: Vec3) {
        self.vertices.extend_from_slice(&position.to_array());
        self.vertices.extend_from_slice(&normal.to_array());
    }

    fn push_triangle(&mut self, a: Vec3, na: Vec3, b: Vec3, nb: Vec3, c: Vec3, nc: Vec3) {
        self.push_vertex(a, na);
        self.push_vertex(b, nb);
        self.push_vertex(c, nc);
    }
}

pub(crate) struct SceneObjectData {
    pub id: Option<EquipmentId>,
    pub color: [f32; 4],
    pub mesh: MeshData,
}

/// Builds the tabletop and the five simplified equipment meshes.
pub(crate) fn build_scene(config: &ExperimentConfig) -> Vec<SceneObjectData> {
    let mut objects = Vec::with_capacity(6);

    let mut ground = MeshData::default();
    add_ground(&mut ground);
    objects.push(SceneObjectData {
        id: None,
        color: GROUND_COLOR,
        mesh: ground,
    });

    objects.push(SceneObjectData {
        id: Some(EquipmentId::ReagentBottle),
        color: BOTTLE_COLOR,
        mesh: build_bottle(config),
    });
    objects.push(SceneObjectData {
        id: Some(EquipmentId::ReactionFlask),
        color: FLASK_COLOR,
        mesh: build_flask(config),
    });
    objects.push(SceneObjectData {
        id: Some(EquipmentId::ThistleFunnel),
        color: FUNNEL_COLOR,
        mesh: build_funnel(config),
    });
    objects.push(SceneObjectData {
        id: Some(EquipmentId::DeliveryTube),
        color: TUBE_COLOR,
        mesh: build_delivery_tube(config),
    });
    objects.push(SceneObjectData {
        id: Some(EquipmentId::LimewaterBeaker),
        color: BEAKER_COLOR,
        mesh: build_beaker(config),
    });

    objects
}

/// Simplified collision volumes for picking. They follow the mesh dimensions
/// closely enough to make clicking predictable without doing triangle-level
/// ray casts.
pub(crate) fn equipment_colliders(config: &ExperimentConfig) -> Vec<SceneCollider> {
    let mut colliders = Vec::with_capacity(10);

    let [bottle_x, _, bottle_z] = config.reagent_bottle_base_mm;
    colliders.push(SceneCollider {
        id: EquipmentId::ReagentBottle,
        collider: Collider::VerticalCylinder {
            center_x: bottle_x,
            center_z: bottle_z,
            radius: config.reagent_bottle_diameter_mm * 0.5,
            y_min: 0.0,
            y_max: config.reagent_bottle_height_mm,
        },
    });

    let [flask_x, flask_y, flask_z] = config.flask_base_mm;
    let flask_radius = config.flask_diameter_mm * 0.5;
    let flask_body_height = config.flask_height_mm * 0.68;
    let flask_neck_radius = flask_radius * 0.28;
    colliders.push(SceneCollider {
        id: EquipmentId::ReactionFlask,
        collider: Collider::VerticalCylinder {
            center_x: flask_x,
            center_z: flask_z,
            radius: flask_radius,
            y_min: flask_y,
            y_max: flask_y + flask_body_height,
        },
    });
    colliders.push(SceneCollider {
        id: EquipmentId::ReactionFlask,
        collider: Collider::VerticalCylinder {
            center_x: flask_x,
            center_z: flask_z,
            radius: flask_neck_radius,
            y_min: flask_y + flask_body_height,
            y_max: flask_y + config.flask_height_mm,
        },
    });

    let funnel_tip = to_vec3(config.funnel_tip_mm);
    let funnel_mouth = to_vec3(config.funnel_mouth_mm);
    let funnel_bulb_center = Vec3::new(funnel_mouth.x, funnel_mouth.y - 16.0, funnel_mouth.z);
    colliders.push(SceneCollider {
        id: EquipmentId::ThistleFunnel,
        collider: Collider::Capsule {
            a: funnel_tip,
            b: funnel_bulb_center,
            radius: 4.0,
        },
    });
    colliders.push(SceneCollider {
        id: EquipmentId::ThistleFunnel,
        collider: Collider::Sphere {
            center: funnel_bulb_center,
            radius: 16.0,
        },
    });

    let inlet = to_vec3(config.delivery_inlet_mm);
    let outlet = to_vec3(config.delivery_outlet_mm);
    let bridge_left = Vec3::new(inlet.x, config.delivery_bridge_y_mm, inlet.z);
    let bridge_right = Vec3::new(outlet.x, config.delivery_bridge_y_mm, outlet.z);
    for (a, b) in [
        (inlet, bridge_left),
        (bridge_left, bridge_right),
        (bridge_right, outlet),
    ] {
        colliders.push(SceneCollider {
            id: EquipmentId::DeliveryTube,
            collider: Collider::Capsule { a, b, radius: 4.0 },
        });
    }
    for joint in [bridge_left, bridge_right] {
        colliders.push(SceneCollider {
            id: EquipmentId::DeliveryTube,
            collider: Collider::Sphere {
                center: joint,
                radius: 4.0,
            },
        });
    }

    let [beaker_x, _, beaker_z] = config.beaker_base_mm;
    colliders.push(SceneCollider {
        id: EquipmentId::LimewaterBeaker,
        collider: Collider::VerticalCylinder {
            center_x: beaker_x,
            center_z: beaker_z,
            radius: config.beaker_diameter_mm * 0.5,
            y_min: 0.0,
            y_max: config.beaker_height_mm,
        },
    });

    colliders
}

fn build_bottle(config: &ExperimentConfig) -> MeshData {
    let [x, base_y, z] = config.reagent_bottle_base_mm;
    let radius = config.reagent_bottle_diameter_mm * 0.5;
    let height = config.reagent_bottle_height_mm;
    let body_height = height * 0.74;
    let neck_height = height * 0.19;
    let cap_height = height - body_height - neck_height;

    let mut mesh = MeshData::default();
    add_cylinder(
        &mut mesh,
        x,
        z,
        base_y,
        base_y + body_height,
        radius,
        radius,
        CYLINDER_SEGMENTS,
        true,
        true,
    );
    add_cylinder(
        &mut mesh,
        x,
        z,
        base_y + body_height,
        base_y + body_height + neck_height,
        radius * 0.42,
        radius * 0.42,
        CYLINDER_SEGMENTS,
        false,
        false,
    );
    add_cylinder(
        &mut mesh,
        x,
        z,
        base_y + body_height + neck_height,
        base_y + height,
        radius * 0.46,
        radius * 0.44,
        CYLINDER_SEGMENTS,
        true,
        cap_height > 0.0,
    );
    mesh
}

fn build_flask(config: &ExperimentConfig) -> MeshData {
    let [x, base_y, z] = config.flask_base_mm;
    let radius = config.flask_diameter_mm * 0.5;
    let height = config.flask_height_mm;
    let body_height = height * 0.68;
    let neck_radius = radius * 0.28;

    let mut mesh = MeshData::default();
    add_cylinder(
        &mut mesh,
        x,
        z,
        base_y,
        base_y + body_height,
        radius,
        neck_radius,
        CYLINDER_SEGMENTS + 8,
        true,
        false,
    );
    add_cylinder(
        &mut mesh,
        x,
        z,
        base_y + body_height,
        base_y + height - 6.0,
        neck_radius,
        neck_radius,
        CYLINDER_SEGMENTS,
        false,
        false,
    );
    add_cylinder(
        &mut mesh,
        x,
        z,
        base_y + height - 6.0,
        base_y + height,
        neck_radius * 1.15,
        neck_radius * 1.15,
        CYLINDER_SEGMENTS,
        false,
        true,
    );
    mesh
}

fn build_funnel(config: &ExperimentConfig) -> MeshData {
    let tip = to_vec3(config.funnel_tip_mm);
    let mouth = to_vec3(config.funnel_mouth_mm);
    let bulb_center = Vec3::new(mouth.x, mouth.y - 16.0, mouth.z);
    let mut mesh = MeshData::default();

    add_cylinder_between(&mut mesh, tip, bulb_center, 3.2, TUBE_SEGMENTS, true);
    add_sphere(&mut mesh, bulb_center, 16.0, SPHERE_STACKS, SPHERE_SLICES);
    add_cylinder(
        &mut mesh,
        mouth.x,
        mouth.z,
        mouth.y - 4.0,
        mouth.y,
        18.0,
        18.0,
        CYLINDER_SEGMENTS,
        true,
        true,
    );
    mesh
}

fn build_delivery_tube(config: &ExperimentConfig) -> MeshData {
    let inlet = to_vec3(config.delivery_inlet_mm);
    let outlet = to_vec3(config.delivery_outlet_mm);
    let bridge_left = Vec3::new(inlet.x, config.delivery_bridge_y_mm, inlet.z);
    let bridge_right = Vec3::new(outlet.x, config.delivery_bridge_y_mm, outlet.z);
    let mut mesh = MeshData::default();

    add_cylinder_between(&mut mesh, inlet, bridge_left, 3.0, TUBE_SEGMENTS, true);
    add_cylinder_between(
        &mut mesh,
        bridge_left,
        bridge_right,
        3.0,
        TUBE_SEGMENTS,
        false,
    );
    add_cylinder_between(&mut mesh, bridge_right, outlet, 3.0, TUBE_SEGMENTS, true);
    for joint in [bridge_left, bridge_right] {
        add_sphere(&mut mesh, joint, 3.0, 8, 12);
    }
    mesh
}

fn build_beaker(config: &ExperimentConfig) -> MeshData {
    let [x, base_y, z] = config.beaker_base_mm;
    let radius = config.beaker_diameter_mm * 0.5;
    let mut mesh = MeshData::default();
    add_cylinder(
        &mut mesh,
        x,
        z,
        base_y,
        base_y + config.beaker_height_mm,
        radius,
        radius * 1.03,
        CYLINDER_SEGMENTS,
        true,
        false,
    );
    mesh
}

fn add_ground(mesh: &mut MeshData) {
    let y = -1.0;
    let up = Vec3::Y;
    let corners = [
        Vec3::new(-400.0, y, -250.0),
        Vec3::new(400.0, y, -250.0),
        Vec3::new(400.0, y, 250.0),
        Vec3::new(-400.0, y, 250.0),
    ];
    mesh.push_triangle(corners[0], up, corners[1], up, corners[2], up);
    mesh.push_triangle(corners[0], up, corners[2], up, corners[3], up);
}

fn add_cylinder(
    mesh: &mut MeshData,
    center_x: f32,
    center_z: f32,
    y_bottom: f32,
    y_top: f32,
    radius_bottom: f32,
    radius_top: f32,
    segments: u32,
    bottom_cap: bool,
    top_cap: bool,
) {
    if segments < 3 {
        return;
    }
    let down = Vec3::new(0.0, -1.0, 0.0);
    let up = Vec3::Y;
    let bottom_center = Vec3::new(center_x, y_bottom, center_z);
    let top_center = Vec3::new(center_x, y_top, center_z);

    for index in 0..segments {
        let angle_0 = TAU * index as f32 / segments as f32;
        let angle_1 = TAU * (index + 1) as f32 / segments as f32;
        let (sin_0, cos_0) = angle_0.sin_cos();
        let (sin_1, cos_1) = angle_1.sin_cos();
        let normal_0 = Vec3::new(cos_0, 0.0, sin_0);
        let normal_1 = Vec3::new(cos_1, 0.0, sin_1);
        let bottom_0 = Vec3::new(
            center_x + radius_bottom * cos_0,
            y_bottom,
            center_z + radius_bottom * sin_0,
        );
        let bottom_1 = Vec3::new(
            center_x + radius_bottom * cos_1,
            y_bottom,
            center_z + radius_bottom * sin_1,
        );
        let top_0 = Vec3::new(
            center_x + radius_top * cos_0,
            y_top,
            center_z + radius_top * sin_0,
        );
        let top_1 = Vec3::new(
            center_x + radius_top * cos_1,
            y_top,
            center_z + radius_top * sin_1,
        );

        mesh.push_triangle(bottom_0, normal_0, bottom_1, normal_1, top_1, normal_1);
        mesh.push_triangle(bottom_0, normal_0, top_1, normal_1, top_0, normal_0);

        if bottom_cap {
            mesh.push_triangle(bottom_center, down, bottom_1, down, bottom_0, down);
        }
        if top_cap {
            mesh.push_triangle(top_center, up, top_0, up, top_1, up);
        }
    }
}

fn add_cylinder_between(
    mesh: &mut MeshData,
    start: Vec3,
    end: Vec3,
    radius: f32,
    segments: u32,
    caps: bool,
) {
    let axis = (end - start).normalize();
    if axis.length() < f32::EPSILON {
        return;
    }
    let helper = if axis.y.abs() < 0.9 {
        Vec3::Y
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    let basis_u = axis.cross(helper).normalize();
    let basis_v = axis.cross(basis_u);

    for index in 0..segments {
        let angle_0 = TAU * index as f32 / segments as f32;
        let angle_1 = TAU * (index + 1) as f32 / segments as f32;
        let (sin_0, cos_0) = angle_0.sin_cos();
        let (sin_1, cos_1) = angle_1.sin_cos();
        let normal_0 = (basis_u * cos_0 + basis_v * sin_0).normalize();
        let normal_1 = (basis_u * cos_1 + basis_v * sin_1).normalize();
        let ring_0_start = start + normal_0 * radius;
        let ring_1_start = start + normal_1 * radius;
        let ring_0_end = end + normal_0 * radius;
        let ring_1_end = end + normal_1 * radius;

        mesh.push_triangle(
            ring_0_start,
            normal_0,
            ring_1_start,
            normal_1,
            ring_1_end,
            normal_1,
        );
        mesh.push_triangle(
            ring_0_start,
            normal_0,
            ring_1_end,
            normal_1,
            ring_0_end,
            normal_0,
        );

        if caps {
            mesh.push_triangle(start, -axis, ring_1_start, -axis, ring_0_start, -axis);
            mesh.push_triangle(end, axis, ring_0_end, axis, ring_1_end, axis);
        }
    }
}

fn add_sphere(mesh: &mut MeshData, center: Vec3, radius: f32, stacks: u32, slices: u32) {
    if stacks < 2 || slices < 3 {
        return;
    }
    for stack in 0..stacks {
        let phi_0 = PI * stack as f32 / stacks as f32;
        let phi_1 = PI * (stack + 1) as f32 / stacks as f32;
        for slice in 0..slices {
            let theta_0 = TAU * slice as f32 / slices as f32;
            let theta_1 = TAU * (slice + 1) as f32 / slices as f32;
            let p00 = sphere_point(center, radius, phi_0, theta_0);
            let p01 = sphere_point(center, radius, phi_0, theta_1);
            let p10 = sphere_point(center, radius, phi_1, theta_0);
            let p11 = sphere_point(center, radius, phi_1, theta_1);
            let n00 = (p00 - center).normalize();
            let n01 = (p01 - center).normalize();
            let n10 = (p10 - center).normalize();
            let n11 = (p11 - center).normalize();

            mesh.push_triangle(p00, n00, p10, n10, p11, n11);
            mesh.push_triangle(p00, n00, p11, n11, p01, n01);
        }
    }
}

fn sphere_point(center: Vec3, radius: f32, phi: f32, theta: f32) -> Vec3 {
    let (sin_phi, cos_phi) = phi.sin_cos();
    let (sin_theta, cos_theta) = theta.sin_cos();
    center
        + Vec3::new(
            radius * sin_phi * cos_theta,
            radius * cos_phi,
            radius * sin_phi * sin_theta,
        )
}

fn to_vec3(point: [f32; 3]) -> Vec3 {
    Vec3::new(point[0], point[1], point[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_one_object_per_equipment_and_ground() {
        let config = ExperimentConfig::default();
        let scene = build_scene(&config);
        assert_eq!(scene.len(), 6);
        assert_eq!(scene.iter().filter(|object| object.id.is_none()).count(), 1);
        for object in &scene {
            assert!(!object.mesh.vertices.is_empty());
        }
    }

    #[test]
    fn builds_colliders_for_all_five_equipment() {
        let colliders = equipment_colliders(&ExperimentConfig::default());
        let mut ids = std::collections::BTreeSet::new();
        for collider in &colliders {
            ids.insert(format!("{:?}", collider.id));
        }
        assert_eq!(ids.len(), 5);
    }
}
