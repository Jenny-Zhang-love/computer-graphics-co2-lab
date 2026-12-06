//! CPU liquid-stream particles used during the pouring stage.
//!
//! The same input and acceptance data are kept for the optional CUDA backend
//! in task 5. Gas bubbles and the experiment state stay in Rust; this module
//! only moves the visible liquid droplets.

use std::time::Duration;

/// Default emission rate while pouring.
pub const DEFAULT_RATE_PER_SECOND: f32 = 240.0;
/// Default particle lifetime.
pub const DEFAULT_LIFETIME: Duration = Duration::from_millis(350);
/// Default live-particle cap.
pub const DEFAULT_CAPACITY: usize = 2048;
/// Initial droplet speed along the emission direction.
pub const DEFAULT_SPEED_MM_PER_SECOND: f32 = 320.0;
/// Downward acceleration applied to droplets.
pub const DEFAULT_GRAVITY_MM_PER_SECOND_SQUARED: f32 = 500.0;

const EMISSION_JITTER_MM: f32 = 1.5;
const DIRECTION_JITTER: f32 = 0.06;

#[derive(Clone, Copy, Debug)]
pub struct Particle {
    pub position: [f32; 3],
    pub age: f32,
    velocity: [f32; 3],
}

#[derive(Clone, Copy, Debug)]
pub struct ParticleInput {
    pub dt: Duration,
    pub emission_position: [f32; 3],
    pub direction: [f32; 3],
    pub rate_per_second: f32,
}

impl Default for ParticleInput {
    fn default() -> Self {
        Self {
            dt: Duration::ZERO,
            emission_position: [0.0, 0.0, 0.0],
            direction: [0.0, -1.0, 0.0],
            rate_per_second: 0.0,
        }
    }
}

pub struct ParticleFrame<'a> {
    pub particles: &'a [Particle],
    pub lifetime: f32,
}

pub struct ParticleSystem {
    particles: Vec<Particle>,
    spawn_accumulator: f32,
    capacity: usize,
    lifetime: f32,
    rng: u32,
}

impl Default for ParticleSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl ParticleSystem {
    pub fn new() -> Self {
        Self {
            particles: Vec::new(),
            spawn_accumulator: 0.0,
            capacity: DEFAULT_CAPACITY,
            lifetime: DEFAULT_LIFETIME.as_secs_f32(),
            rng: 0x1234_5678,
        }
    }

    pub fn reset(&mut self) {
        self.particles.clear();
        self.spawn_accumulator = 0.0;
    }

    pub fn frame(&self) -> ParticleFrame<'_> {
        ParticleFrame {
            particles: &self.particles,
            lifetime: self.lifetime,
        }
    }

    pub fn step(&mut self, input: ParticleInput) {
        let dt = input.dt.as_secs_f32();
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }

        for particle in &mut self.particles {
            particle.velocity[1] -= DEFAULT_GRAVITY_MM_PER_SECOND_SQUARED * dt;
            particle.position[0] += particle.velocity[0] * dt;
            particle.position[1] += particle.velocity[1] * dt;
            particle.position[2] += particle.velocity[2] * dt;
            particle.age += dt;
        }
        self.particles
            .retain(|particle| particle.age < self.lifetime);

        let rate = if input.rate_per_second.is_finite() {
            input.rate_per_second.max(0.0)
        } else {
            0.0
        };
        self.spawn_accumulator += rate * dt;
        if !self.spawn_accumulator.is_finite() {
            self.spawn_accumulator = 0.0;
        }

        while self.spawn_accumulator >= 1.0 {
            if self.particles.len() >= self.capacity {
                self.spawn_accumulator = 0.0;
                break;
            }
            self.spawn_accumulator -= 1.0;

            let base = normalize(input.direction);
            let jitter = [
                (self.random() * 2.0 - 1.0) * DIRECTION_JITTER,
                (self.random() * 2.0 - 1.0) * DIRECTION_JITTER,
                (self.random() * 2.0 - 1.0) * DIRECTION_JITTER,
            ];
            let direction = normalize([
                base[0] + jitter[0],
                base[1] + jitter[1],
                base[2] + jitter[2],
            ]);
            let speed = DEFAULT_SPEED_MM_PER_SECOND * (0.85 + 0.30 * self.random());
            let position = [
                input.emission_position[0] + (self.random() * 2.0 - 1.0) * EMISSION_JITTER_MM,
                input.emission_position[1] + (self.random() * 2.0 - 1.0) * EMISSION_JITTER_MM,
                input.emission_position[2] + (self.random() * 2.0 - 1.0) * EMISSION_JITTER_MM,
            ];
            self.particles.push(Particle {
                position,
                age: 0.0,
                velocity: [
                    direction[0] * speed,
                    direction[1] * speed,
                    direction[2] * speed,
                ],
            });
        }
    }

    fn random(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((self.rng >> 8) & 0x00ff_ffff) as f32 / 16_777_216.0
    }
}

fn normalize(vector: [f32; 3]) -> [f32; 3] {
    let length = (vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2]).sqrt();
    if length > f32::EPSILON {
        [vector[0] / length, vector[1] / length, vector[2] / length]
    } else {
        [0.0, -1.0, 0.0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(rate: f32, dt_millis: u64) -> ParticleInput {
        ParticleInput {
            dt: Duration::from_millis(dt_millis),
            emission_position: [0.0, 100.0, 0.0],
            direction: [0.0, -1.0, 0.0],
            rate_per_second: rate,
        }
    }

    #[test]
    fn fixed_step_spawns_expected_number_of_particles() {
        let mut system = ParticleSystem::new();
        system.step(input(240.0, 100));
        assert_eq!(system.frame().particles.len(), 24);
        assert!(
            system
                .frame()
                .particles
                .iter()
                .all(|particle| particle.age == 0.0)
        );
    }

    #[test]
    fn particles_expire_after_emission_stops() {
        let mut system = ParticleSystem::new();
        system.step(input(240.0, 100));
        assert_eq!(system.frame().particles.len(), 24);
        system.step(input(0.0, 400));
        assert!(system.frame().particles.is_empty());
    }

    #[test]
    fn capacity_is_respected() {
        let mut system = ParticleSystem::new();
        system.step(input(1_000_000.0, 100));
        assert_eq!(system.frame().particles.len(), DEFAULT_CAPACITY);
        system.step(input(1_000_000.0, 100));
        assert!(system.frame().particles.len() <= DEFAULT_CAPACITY);
    }

    #[test]
    fn reset_returns_an_empty_frame() {
        let mut system = ParticleSystem::new();
        system.step(input(240.0, 100));
        system.reset();
        assert!(system.frame().particles.is_empty());
    }

    #[test]
    fn zero_rate_produces_no_particles() {
        let mut system = ParticleSystem::new();
        system.step(input(0.0, 100));
        assert!(system.frame().particles.is_empty());
    }

    #[test]
    fn particles_move_along_the_emission_direction() {
        let mut system = ParticleSystem::new();
        system.step(input(240.0, 100));
        let start_y: f32 = system
            .frame()
            .particles
            .iter()
            .map(|particle| particle.position[1])
            .sum::<f32>()
            / system.frame().particles.len() as f32;
        system.step(input(0.0, 50));
        let end_y: f32 = system
            .frame()
            .particles
            .iter()
            .map(|particle| particle.position[1])
            .sum::<f32>()
            / system.frame().particles.len() as f32;
        assert!(end_y < start_y);
    }

    #[test]
    fn fixed_input_is_repeatable() {
        let mut first = ParticleSystem::new();
        let mut second = ParticleSystem::new();
        first.step(input(240.0, 100));
        second.step(input(240.0, 100));
        let first_frame = first.frame();
        let second_frame = second.frame();
        assert_eq!(first_frame.particles.len(), second_frame.particles.len());
        for (left, right) in first_frame
            .particles
            .iter()
            .zip(second_frame.particles.iter())
        {
            assert!((left.position[0] - right.position[0]).abs() < 1e-6);
            assert!((left.position[1] - right.position[1]).abs() < 1e-6);
            assert!((left.position[2] - right.position[2]).abs() < 1e-6);
        }
    }
}
