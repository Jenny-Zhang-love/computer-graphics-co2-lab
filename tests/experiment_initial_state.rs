use computer_graphics_co2_lab::experiment::{
    ConfigError, Experiment, ExperimentConfig, ExperimentSnapshot, ExperimentStage,
    ExperimentValidation,
};

#[test]
fn reads_initial_state() {
    let config = ExperimentConfig::default();
    let experiment = Experiment::new(config.clone()).unwrap();

    assert_eq!(experiment.config(), &config);
    assert_eq!(
        experiment.snapshot(),
        ExperimentSnapshot {
            stage: ExperimentStage::AwaitReagent,
            selected_equipment: None,
            validation: ExperimentValidation::default(),
            issue: None,
            pour_progress: 0.0,
            reaction_progress: 0.0,
            flask_liquid_ml: 30.0,
            flask_liquid_y_mm: 14.0,
            limewater_turbidity: 0.0,
            gas_active: false,
        }
    );
}

#[test]
fn accepts_later_failure_cases() {
    let mut config = ExperimentConfig {
        pour_volume_ml: 90.0,
        ..ExperimentConfig::default()
    };
    config.funnel_tip_mm[1] = 30.0;
    let experiment = Experiment::new(config).unwrap();

    assert_eq!(experiment.snapshot().stage, ExperimentStage::AwaitReagent);
    assert_eq!(
        experiment.snapshot().validation,
        ExperimentValidation::default()
    );
}

#[test]
fn rejects_invalid_initial_volume() {
    let config = ExperimentConfig {
        flask_initial_liquid_ml: 251.0,
        ..ExperimentConfig::default()
    };

    assert_eq!(
        Experiment::new(config).err(),
        Some(ConfigError::InvalidInitialFlaskVolume)
    );
}
