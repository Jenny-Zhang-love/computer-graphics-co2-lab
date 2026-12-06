//! Development snapshots for the visual states defined in the handoff.
//!
//! The real experiment loop (`dispatch`/`tick`) is owned by the other
//! developer. Until it is merged, the window switches between these snapshots
//! with the number keys so the renderer can be checked against every state.

use computer_graphics_co2_lab::experiment::{
    CheckStatus, EquipmentId, ExperimentConfig, ExperimentIssue, ExperimentSnapshot,
    ExperimentStage, ExperimentValidation,
};

pub(crate) fn initial(config: &ExperimentConfig) -> ExperimentSnapshot {
    let volume = config.flask_initial_liquid_ml;
    let level = config
        .flask_liquid_y_mm(volume)
        .unwrap_or(config.flask_base_mm[1] + 14.0);
    ExperimentSnapshot {
        stage: ExperimentStage::AwaitReagent,
        selected_equipment: None,
        validation: ExperimentValidation::default(),
        issue: None,
        pour_progress: 0.0,
        reaction_progress: 0.0,
        flask_liquid_ml: volume,
        flask_liquid_y_mm: level,
        limewater_turbidity: 0.0,
        gas_active: false,
    }
}

pub(crate) fn pouring(config: &ExperimentConfig, progress: f32) -> ExperimentSnapshot {
    let progress = progress.clamp(0.0, 1.0);
    let volume = config.flask_initial_liquid_ml + config.pour_volume_ml * progress;
    let level = config
        .flask_liquid_y_mm(volume)
        .unwrap_or(config.flask_base_mm[1] + 4.0);
    ExperimentSnapshot {
        stage: ExperimentStage::Pouring,
        selected_equipment: Some(EquipmentId::ReagentBottle),
        validation: ExperimentValidation {
            liquid_seal: CheckStatus::Passed,
            capacity: CheckStatus::Passed,
        },
        issue: None,
        pour_progress: progress,
        reaction_progress: 0.0,
        flask_liquid_ml: volume,
        flask_liquid_y_mm: level,
        limewater_turbidity: 0.0,
        gas_active: false,
    }
}

pub(crate) fn reacting(config: &ExperimentConfig, progress: f32) -> ExperimentSnapshot {
    let progress = progress.clamp(0.0, 1.0);
    let volume = config.flask_initial_liquid_ml + config.pour_volume_ml;
    let level = config
        .flask_liquid_y_mm(volume)
        .unwrap_or(config.flask_base_mm[1] + 25.0);
    ExperimentSnapshot {
        stage: ExperimentStage::Reacting,
        selected_equipment: Some(EquipmentId::ReactionFlask),
        validation: ExperimentValidation {
            liquid_seal: CheckStatus::Passed,
            capacity: CheckStatus::Passed,
        },
        issue: None,
        pour_progress: 1.0,
        reaction_progress: progress,
        flask_liquid_ml: volume,
        flask_liquid_y_mm: level,
        limewater_turbidity: progress,
        gas_active: true,
    }
}

pub(crate) fn completed(config: &ExperimentConfig) -> ExperimentSnapshot {
    let mut snapshot = reacting(config, 1.0);
    snapshot.stage = ExperimentStage::Completed;
    snapshot.selected_equipment = None;
    snapshot.gas_active = false;
    snapshot
}

pub(crate) fn failed(config: &ExperimentConfig) -> ExperimentSnapshot {
    let mut snapshot = initial(config);
    snapshot.stage = ExperimentStage::Failed;
    snapshot.validation = ExperimentValidation {
        liquid_seal: CheckStatus::Failed,
        capacity: CheckStatus::NotChecked,
    };
    snapshot.issue = Some(ExperimentIssue::LiquidSealMissing);
    snapshot
}

pub(crate) fn reset(config: &ExperimentConfig) -> ExperimentSnapshot {
    initial(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_matches_the_default_experiment() {
        let config = ExperimentConfig::default();
        let snapshot = initial(&config);
        assert_eq!(snapshot.stage, ExperimentStage::AwaitReagent);
        assert_eq!(snapshot.flask_liquid_ml, 30.0);
        assert_eq!(snapshot.flask_liquid_y_mm, 14.0);
        assert_eq!(snapshot.selected_equipment, None);
        assert!(!snapshot.gas_active);
    }

    #[test]
    fn pouring_reaches_sixty_millilitres() {
        let config = ExperimentConfig::default();
        let snapshot = pouring(&config, 1.0);
        assert_eq!(snapshot.stage, ExperimentStage::Pouring);
        assert_eq!(snapshot.flask_liquid_ml, 60.0);
        assert_eq!(snapshot.flask_liquid_y_mm, 25.0);
        assert_eq!(
            snapshot.selected_equipment,
            Some(EquipmentId::ReagentBottle)
        );
    }

    #[test]
    fn reacting_enables_gas_and_turbidity() {
        let config = ExperimentConfig::default();
        let snapshot = reacting(&config, 0.5);
        assert_eq!(snapshot.stage, ExperimentStage::Reacting);
        assert!(snapshot.gas_active);
        assert!((snapshot.limewater_turbidity - 0.5).abs() < 1e-6);
        assert_eq!(
            snapshot.selected_equipment,
            Some(EquipmentId::ReactionFlask)
        );
    }

    #[test]
    fn completed_is_milky_and_stops_gas() {
        let config = ExperimentConfig::default();
        let snapshot = completed(&config);
        assert_eq!(snapshot.stage, ExperimentStage::Completed);
        assert!(!snapshot.gas_active);
        assert!((snapshot.limewater_turbidity - 1.0).abs() < 1e-6);
    }

    #[test]
    fn failed_does_not_emit_gas() {
        let config = ExperimentConfig::default();
        let snapshot = failed(&config);
        assert_eq!(snapshot.stage, ExperimentStage::Failed);
        assert!(!snapshot.gas_active);
        assert_eq!(snapshot.validation.liquid_seal, CheckStatus::Failed);
        assert_eq!(snapshot.flask_liquid_ml, 30.0);
    }

    #[test]
    fn reset_matches_the_initial_snapshot() {
        let config = ExperimentConfig::default();
        assert_eq!(reset(&config), initial(&config));
    }
}
