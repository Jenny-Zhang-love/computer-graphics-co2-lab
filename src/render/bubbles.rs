//! Small CPU bubble system for the gas animation.
//!
//! This is deliberately separate from the pour-stream particles in task 4:
//! gas bubbles spawn inside the flask and at the delivery-tube outlet, rise to
//! the liquid surface and disappear.

use computer_graphics_co2_lab::experiment::ExperimentConfig;

use super::math::Vec3;

const MAX_BUBBLES: usize = 96;
const FLASK_RATE_PER_SECOND: f32 = 22.0;
const BEAKER_RATE_PER_SECOND: f32 = 12.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Bubble {
    pub position: Vec3,
    pub radius: f32,
    speed: f32,
    age: f32,
    max_age: f32,
    surface_y: f32,
}

pub(crate) struct BubbleSystem {
    bubbles: Vec<Bubble>,
    spawn_accumulator: f32,
    rng: u32,
}

impl BubbleSystem {
    pub fn new() -> Self {
        Self {
            bubbles: Vec::new(),
            spawn_accumulator: 0.0,
            rng: 0x1234_5678,
        }
    }

    pub fn reset(&mut self) {
        self.bubbles.clear();
        self.spawn_accumulator = 0.0;
    }

    pub fn bubbles(&self) -> &[Bubble] {
        &self.bubbles
    }

    pub fn update(
        &mut self,
        dt: f32,
        gas_active: bool,
        config: &ExperimentConfig,
        flask_surface_y: f32,
    ) {
        if !gas_active {
            self.reset();
            return;
        }

        let dt = dt.clamp(0.0, 0.1);
        for bubble in &mut self.bubbles {
            bubble.position.y += bubble.speed * dt;
            bubble.age += dt;
        }
        self.bubbles
            .retain(|bubble| bubble.position.y <= bubble.surface_y && bubble.age <= bubble.max_age);

        let [flask_x, flask_y, flask_z] = config.flask_base_mm;
        let [outlet_x, outlet_y, outlet_z] = config.delivery_outlet_mm;
        let beaker_surface_y = config.beaker_initial_liquid_y_mm;

        self.spawn_accumulator += (FLASK_RATE_PER_SECOND + BEAKER_RATE_PER_SECOND) * dt;
        while self.spawn_accumulator >= 1.0 && self.bubbles.len() < MAX_BUBBLES {
            self.spawn_accumulator -= 1.0;
            let from_flask = self.random() < 0.65;
            let bubble = if from_flask {
                Bubble {
                    position: Vec3::new(
                        flask_x + (self.random() * 2.0 - 1.0) * 26.0,
                        flask_y + 4.0 + self.random() * 5.0,
                        flask_z + (self.random() * 2.0 - 1.0) * 26.0,
                    ),
                    radius: 1.0 + self.random() * 1.3,
                    speed: 28.0 + self.random() * 20.0,
                    age: 0.0,
                    max_age: 1.8 + self.random() * 0.8,
                    surface_y: flask_surface_y,
                }
            } else {
                Bubble {
                    position: Vec3::new(
                        outlet_x + (self.random() * 2.0 - 1.0) * 4.0,
                        outlet_y + self.random() * 2.0,
                        outlet_z + (self.random() * 2.0 - 1.0) * 4.0,
                    ),
                    radius: 0.8 + self.random() * 0.9,
                    speed: 18.0 + self.random() * 14.0,
                    age: 0.0,
                    max_age: 1.0 + self.random() * 0.6,
                    surface_y: beaker_surface_y,
                }
            };
            self.bubbles.push(bubble);
        }
    }

    fn random(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((self.rng >> 8) & 0x00ff_ffff) as f32 / 16_777_216.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gas_off_clears_all_bubbles() {
        let config = ExperimentConfig::default();
        let mut system = BubbleSystem::new();
        system.update(0.1, true, &config, 25.0);
        assert!(!system.bubbles().is_empty());
        system.update(0.1, false, &config, 25.0);
        assert!(system.bubbles().is_empty());
    }

    #[test]
    fn bubbles_rise_towards_the_surface() {
        let config = ExperimentConfig::default();
        let mut system = BubbleSystem::new();
        system.update(0.1, true, &config, 60.0);
        let start: Vec<f32> = system.bubbles().iter().map(|b| b.position.y).collect();
        system.update(0.1, true, &config, 60.0);
        let end: Vec<f32> = system.bubbles().iter().map(|b| b.position.y).collect();
        assert!(end.len() >= start.len());
        for (before, after) in start.iter().zip(&end) {
            assert!(after > before);
        }
    }

    #[test]
    fn reset_clears_bubbles() {
        let config = ExperimentConfig::default();
        let mut system = BubbleSystem::new();
        system.update(0.1, true, &config, 25.0);
        system.reset();
        assert!(system.bubbles().is_empty());
    }

    #[test]
    fn bubble_count_is_capped() {
        let config = ExperimentConfig::default();
        let mut system = BubbleSystem::new();
        for _ in 0..200 {
            system.update(0.1, true, &config, 60.0);
            assert!(system.bubbles().len() <= MAX_BUBBLES);
        }
    }
}
