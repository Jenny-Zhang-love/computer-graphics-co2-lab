mod config;
mod state;

pub use config::ExperimentConfig;
pub use state::{ConfigError, Experiment};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EquipmentId {
    ReagentBottle,
    ReactionFlask,
    ThistleFunnel,
    DeliveryTube,
    LimewaterBeaker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExperimentAction {
    SelectEquipment(EquipmentId),
    Reset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExperimentStage {
    AwaitReagent,
    AwaitFlask,
    Pouring,
    Reacting,
    Completed,
    Failed,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
    #[default]
    NotChecked,
    Passed,
    Failed,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ExperimentValidation {
    pub liquid_seal: CheckStatus,
    pub capacity: CheckStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExperimentIssue {
    UnexpectedEquipment,
    LiquidSealMissing,
    CapacityExceeded,
}

/// Read-only frame data produced by the experiment logic for the scene and sidebar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExperimentSnapshot {
    pub stage: ExperimentStage,
    pub selected_equipment: Option<EquipmentId>,
    pub validation: ExperimentValidation,
    pub issue: Option<ExperimentIssue>,
    pub pour_progress: f32,
    pub reaction_progress: f32,
    pub flask_liquid_ml: f32,
    pub flask_liquid_y_mm: f32,
    pub limewater_turbidity: f32,
    pub gas_active: bool,
}
