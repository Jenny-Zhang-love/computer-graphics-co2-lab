use std::{fmt, time::Duration};

use super::{
    CheckStatus, EquipmentId, ExperimentAction, ExperimentConfig, ExperimentIssue,
    ExperimentSnapshot, ExperimentStage, ExperimentValidation,
};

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
    elapsed: Duration,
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

        Ok(Self {
            config,
            snapshot,
            elapsed: Duration::ZERO,
        })
    }

    pub fn config(&self) -> &ExperimentConfig {
        &self.config
    }

    pub fn snapshot(&self) -> ExperimentSnapshot {
        self.snapshot
    }
    /// 接收拾取结果；动画期间忽略重复点击，终态保持到重置。
    pub fn dispatch(&mut self, action: ExperimentAction) {
        if action == ExperimentAction::Reset {
            *self = Self::new(self.config.clone()).expect("existing configuration is valid");
            return;
        }
        let ExperimentAction::SelectEquipment(equipment) = action else {
            return;
        };
        match (self.snapshot.stage, equipment) {
            (ExperimentStage::AwaitReagent, EquipmentId::ReagentBottle) => {
                self.snapshot.selected_equipment = Some(equipment);
                self.snapshot.issue = None;
                self.snapshot.stage = ExperimentStage::AwaitFlask;
            }
            (ExperimentStage::AwaitFlask, EquipmentId::ReactionFlask) => {
                self.snapshot.selected_equipment = Some(equipment);
                self.snapshot.issue = None;
                self.validate_and_start();
            }
            (ExperimentStage::AwaitReagent | ExperimentStage::AwaitFlask, _) => {
                self.snapshot.issue = Some(ExperimentIssue::UnexpectedEquipment);
            }
            _ => {}
        }
    }

    fn validate_and_start(&mut self) {
        let config = &self.config;
        let final_ml = config.flask_initial_liquid_ml + config.pour_volume_ml;
        let final_y = config.flask_liquid_y_mm(final_ml);
        // 先检查容量；无有效液位时不继续做液封判断。
        let capacity_ok = config.pour_volume_ml.is_finite()
            && config.pour_volume_ml >= 0.0
            && config.pour_volume_ml <= config.flask_capacity_ml / 3.0
            && config.pour_volume_ml <= config.reagent_available_ml
            && final_y.is_some_and(|y| y < config.delivery_inlet_mm[1]);
        if !capacity_ok {
            self.snapshot.validation.capacity = CheckStatus::Failed;
            self.snapshot.issue = Some(ExperimentIssue::CapacityExceeded);
            self.snapshot.stage = ExperimentStage::Failed;
            return;
        }
        self.snapshot.validation.capacity = CheckStatus::Passed;
        if !final_y.is_some_and(|y| y > config.funnel_tip_mm[1]) {
            self.snapshot.validation.liquid_seal = CheckStatus::Failed;
            self.snapshot.issue = Some(ExperimentIssue::LiquidSealMissing);
            self.snapshot.stage = ExperimentStage::Failed;
            return;
        }
        self.snapshot.validation.liquid_seal = CheckStatus::Passed;
        self.elapsed = Duration::ZERO;
        self.snapshot.stage = ExperimentStage::Pouring;
    }

    /// 时间余量跨阶段传递，避免帧率影响实验总时长。
    pub fn tick(&mut self, dt: Duration) {
        if self.snapshot.stage == ExperimentStage::Pouring {
            self.elapsed = self.elapsed.saturating_add(dt);
            let duration = self.config.pour_duration;
            self.snapshot.pour_progress = progress(self.elapsed, duration);
            self.snapshot.flask_liquid_ml = self.config.flask_initial_liquid_ml
                + self.config.pour_volume_ml * self.snapshot.pour_progress;
            self.snapshot.flask_liquid_y_mm = self
                .config
                .flask_liquid_y_mm(self.snapshot.flask_liquid_ml)
                .expect("pour was validated before starting");
            if self.elapsed < duration {
                return;
            }
            self.elapsed = self.elapsed.saturating_sub(duration);
            self.snapshot.stage = ExperimentStage::Reacting;
        } else if self.snapshot.stage == ExperimentStage::Reacting {
            self.elapsed = self.elapsed.saturating_add(dt);
        } else {
            return;
        }
        self.snapshot.reaction_progress = progress(self.elapsed, self.config.reaction_duration);
        self.snapshot.limewater_turbidity = self.snapshot.reaction_progress;
        self.snapshot.gas_active = self.elapsed < self.config.reaction_duration;
        if !self.snapshot.gas_active {
            self.snapshot.stage = ExperimentStage::Completed;
        }
    }
}

fn progress(elapsed: Duration, duration: Duration) -> f32 {
    if duration.is_zero() {
        1.0
    } else {
        (elapsed.as_secs_f64() / duration.as_secs_f64()).min(1.0) as f32
    }
}
