//! Minimal vector and matrix math for the orbit camera and scene picking.
//!
//! Only the operations this crate needs are implemented, so the binary keeps
//! its dependency list small. `Mat4` is column-major to match OpenGL.

use std::ops::{Add, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const Y: Self = Self {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    };

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    pub fn normalize(self) -> Self {
        let length = self.length();
        if length > f32::EPSILON {
            self * (1.0 / length)
        } else {
            Self::new(0.0, 0.0, 0.0)
        }
    }

    pub fn to_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }
}

impl Add for Vec3 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;

    fn mul(self, scale: f32) -> Self {
        Self::new(self.x * scale, self.y * scale, self.z * scale)
    }
}

impl Neg for Vec3 {
    type Output = Self;

    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Ray {
    pub origin: Vec3,
    pub direction: Vec3,
}

/// Column-major 4x4 matrix: `columns[column][row]`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mat4 {
    columns: [[f32; 4]; 4],
}

impl Mat4 {
    pub fn perspective(fov_y_rad: f32, aspect: f32, near: f32, far: f32) -> Self {
        let mut matrix = Self {
            columns: [[0.0; 4]; 4],
        };
        let focal = 1.0 / (fov_y_rad * 0.5).tan();
        matrix.columns[0][0] = focal / aspect;
        matrix.columns[1][1] = focal;
        matrix.columns[2][2] = (far + near) / (near - far);
        matrix.columns[3][2] = (2.0 * far * near) / (near - far);
        matrix.columns[2][3] = -1.0;
        matrix
    }

    pub fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Self {
        let forward = (target - eye).normalize();
        let right = forward.cross(up).normalize();
        let camera_up = right.cross(forward);
        let mut matrix = Self {
            columns: [[0.0; 4]; 4],
        };
        matrix.columns[0][0] = right.x;
        matrix.columns[1][0] = right.y;
        matrix.columns[2][0] = right.z;
        matrix.columns[3][0] = -right.dot(eye);

        matrix.columns[0][1] = camera_up.x;
        matrix.columns[1][1] = camera_up.y;
        matrix.columns[2][1] = camera_up.z;
        matrix.columns[3][1] = -camera_up.dot(eye);

        matrix.columns[0][2] = -forward.x;
        matrix.columns[1][2] = -forward.y;
        matrix.columns[2][2] = -forward.z;
        matrix.columns[3][2] = forward.dot(eye);

        matrix.columns[3][3] = 1.0;
        matrix
    }

    pub fn identity() -> Self {
        let mut matrix = Self {
            columns: [[0.0; 4]; 4],
        };
        for index in 0..4 {
            matrix.columns[index][index] = 1.0;
        }
        matrix
    }

    pub fn translation(offset: Vec3) -> Self {
        let mut matrix = Self::identity();
        matrix.columns[3][0] = offset.x;
        matrix.columns[3][1] = offset.y;
        matrix.columns[3][2] = offset.z;
        matrix
    }

    pub fn scale(factor: f32) -> Self {
        let mut matrix = Self::identity();
        matrix.columns[0][0] = factor;
        matrix.columns[1][1] = factor;
        matrix.columns[2][2] = factor;
        matrix
    }

    pub fn rotation_z(angle: f32) -> Self {
        let mut matrix = Self::identity();
        let (sin, cos) = angle.sin_cos();
        matrix.columns[0][0] = cos;
        matrix.columns[0][1] = sin;
        matrix.columns[1][0] = -sin;
        matrix.columns[1][1] = cos;
        matrix
    }

    pub fn rotation_x(angle: f32) -> Self {
        let mut matrix = Self::identity();
        let (sin, cos) = angle.sin_cos();
        matrix.columns[1][1] = cos;
        matrix.columns[1][2] = sin;
        matrix.columns[2][1] = -sin;
        matrix.columns[2][2] = cos;
        matrix
    }

    /// Returns `self * other`.
    pub fn multiply(self, other: Self) -> Self {
        let mut product = Self {
            columns: [[0.0; 4]; 4],
        };
        for column in 0..4 {
            for row in 0..4 {
                let mut value = 0.0;
                for index in 0..4 {
                    value += self.columns[index][row] * other.columns[column][index];
                }
                product.columns[column][row] = value;
            }
        }
        product
    }

    pub fn to_array(self) -> [f32; 16] {
        let mut array = [0.0; 16];
        for column in 0..4 {
            for row in 0..4 {
                array[column * 4 + row] = self.columns[column][row];
            }
        }
        array
    }

    pub fn transform_point(self, point: Vec3) -> [f32; 4] {
        let mut result = [0.0; 4];
        for row in 0..4 {
            result[row] = self.columns[0][row] * point.x
                + self.columns[1][row] * point.y
                + self.columns[2][row] * point.z
                + self.columns[3][row];
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_at_maps_target_to_negative_z() {
        let eye = Vec3::new(0.0, 0.0, 10.0);
        let target = Vec3::new(0.0, 0.0, 0.0);
        let view = Mat4::look_at(eye, target, Vec3::Y);
        let target_in_view = view.transform_point(target);
        assert!((target_in_view[2] + 10.0).abs() < 1e-5);
        assert!(target_in_view[0].abs() < 1e-5);
        assert!(target_in_view[1].abs() < 1e-5);
    }

    #[test]
    fn perspective_puts_near_plane_at_negative_one() {
        let projection = Mat4::perspective(60.0_f32.to_radians(), 1.0, 1.0, 100.0);
        let near_point = projection.transform_point(Vec3::new(0.0, 0.0, -1.0));
        assert!((near_point[2] / near_point[3] + 1.0).abs() < 1e-5);
    }
}
