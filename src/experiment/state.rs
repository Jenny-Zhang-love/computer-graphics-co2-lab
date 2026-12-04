use std::fmt;

use super::{ExperimentConfig, ExperimentSnapshot, ExperimentStage, ExperimentValidation};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigError {
    InvalidInitialFlaskVolume,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInitialFlaskVolume => {
                formatter.write_str("initial flask volume is outside the calibrated capacity")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

#[derive(Debug)]
pub struct Experiment {
    config: ExperimentConfig,
    snapshot: ExperimentSnapshot,
}

impl Experiment {
    pub fn new(config: ExperimentConfig) -> Result<Self, ConfigError> {
        let flask_liquid_ml = config.flask_initial_liquid_ml;
        let flask_liquid_y_mm = config
            .flask_liquid_y_mm(flask_liquid_ml)
            .ok_or(ConfigError::InvalidInitialFlaskVolume)?;

        let snapshot = ExperimentSnapshot {
            stage: ExperimentStage::AwaitReagent,
            selected_equipment: None,
            validation: ExperimentValidation::default(),
            issue: None,
            pour_progress: 0.0,
            reaction_progress: 0.0,
            flask_liquid_ml,
            flask_liquid_y_mm,
            limewater_turbidity: 0.0,
            gas_active: false,
        };

        Ok(Self { config, snapshot })
    }

    pub fn config(&self) -> &ExperimentConfig {
        &self.config
    }

    pub fn snapshot(&self) -> ExperimentSnapshot {
        self.snapshot
    }
}
