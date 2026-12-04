use std::time::Duration;

const FLASK_CALIBRATION: [(f32, f32); 7] = [
    (0.0, 4.0),
    (30.0, 14.0),
    (60.0, 25.0),
    (90.0, 38.0),
    (150.0, 66.0),
    (220.0, 108.0),
    (250.0, 128.0),
];

/// Shared virtual scene dimensions. Positions are [x, y, z] in millimeters.
#[derive(Debug, Clone, PartialEq)]
pub struct ExperimentConfig {
    pub reagent_bottle_base_mm: [f32; 3],
    pub reagent_bottle_diameter_mm: f32,
    pub reagent_bottle_height_mm: f32,
    pub reagent_available_ml: f32,
    pub flask_base_mm: [f32; 3],
    pub flask_diameter_mm: f32,
    pub flask_height_mm: f32,
    pub flask_capacity_ml: f32,
    pub flask_initial_liquid_ml: f32,
    pub pour_volume_ml: f32,
    pub funnel_mouth_mm: [f32; 3],
    pub funnel_tip_mm: [f32; 3],
    pub delivery_inlet_mm: [f32; 3],
    pub delivery_bridge_y_mm: f32,
    pub delivery_outlet_mm: [f32; 3],
    pub beaker_base_mm: [f32; 3],
    pub beaker_diameter_mm: f32,
    pub beaker_height_mm: f32,
    pub beaker_capacity_ml: f32,
    pub beaker_initial_liquid_ml: f32,
    pub beaker_initial_liquid_y_mm: f32,
    pub camera_target_mm: [f32; 3],
    pub camera_distance_mm: f32,
    pub camera_vertical_fov_deg: f32,
    pub pour_duration: Duration,
    pub reaction_duration: Duration,
}

impl Default for ExperimentConfig {
    fn default() -> Self {
        Self {
            reagent_bottle_base_mm: [-135.0, 0.0, 0.0],
            reagent_bottle_diameter_mm: 48.0,
            reagent_bottle_height_mm: 105.0,
            reagent_available_ml: 100.0,
            flask_base_mm: [0.0, 0.0, 0.0],
            flask_diameter_mm: 86.0,
            flask_height_mm: 132.0,
            flask_capacity_ml: 250.0,
            flask_initial_liquid_ml: 30.0,
            pour_volume_ml: 30.0,
            funnel_mouth_mm: [-9.0, 174.0, 0.0],
            funnel_tip_mm: [-9.0, 11.0, 0.0],
            delivery_inlet_mm: [9.0, 112.0, 0.0],
            delivery_bridge_y_mm: 155.0,
            delivery_outlet_mm: [150.0, 18.0, 0.0],
            beaker_base_mm: [150.0, 0.0, 0.0],
            beaker_diameter_mm: 62.0,
            beaker_height_mm: 72.0,
            beaker_capacity_ml: 150.0,
            beaker_initial_liquid_ml: 65.0,
            beaker_initial_liquid_y_mm: 29.0,
            camera_target_mm: [0.0, 67.0, 0.0],
            camera_distance_mm: 445.0,
            camera_vertical_fov_deg: 40.0,
            pour_duration: Duration::from_millis(1_500),
            reaction_duration: Duration::from_secs(12),
        }
    }
}

impl ExperimentConfig {
    /// Returns world-space liquid height using the standard flask calibration.
    /// Volumes outside the configured capacity or calibration range return None.
    pub fn flask_liquid_y_mm(&self, liquid_ml: f32) -> Option<f32> {
        if !(0.0..=self.flask_capacity_ml).contains(&liquid_ml) {
            return None;
        }

        FLASK_CALIBRATION.windows(2).find_map(|pair| {
            let (start_ml, start_y) = pair[0];
            let (end_ml, end_y) = pair[1];
            if !(start_ml..=end_ml).contains(&liquid_ml) {
                return None;
            }
            let progress = (liquid_ml - start_ml) / (end_ml - start_ml);
            Some(self.flask_base_mm[1] + start_y + progress * (end_y - start_y))
        })
    }
}
