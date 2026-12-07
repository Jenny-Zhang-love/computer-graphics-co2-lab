use computer_graphics_co2_lab::experiment::*;
use std::time::Duration;

fn start(config: ExperimentConfig) -> Experiment {
    let mut e = Experiment::new(config).unwrap();
    e.dispatch(ExperimentAction::SelectEquipment(
        EquipmentId::ReagentBottle,
    ));
    e.dispatch(ExperimentAction::SelectEquipment(
        EquipmentId::ReactionFlask,
    ));
    e
}

#[test]
fn normal_route_and_terminal_state() {
    let mut e = start(ExperimentConfig::default());
    assert_eq!(e.snapshot().stage, ExperimentStage::Pouring);
    e.tick(Duration::from_millis(750));
    assert_eq!(e.snapshot().flask_liquid_ml, 45.0);
    e.tick(Duration::from_millis(750));
    assert_eq!(e.snapshot().stage, ExperimentStage::Reacting);
    assert_eq!(e.snapshot().flask_liquid_y_mm, 25.0);
    assert!(e.snapshot().gas_active);
    e.tick(Duration::from_secs(6));
    assert_eq!(e.snapshot().limewater_turbidity, 0.5);
    e.tick(Duration::from_secs(6));
    assert_eq!(e.snapshot().stage, ExperimentStage::Completed);
    assert!(!e.snapshot().gas_active);
    let done = e.snapshot();
    e.tick(Duration::MAX);
    e.dispatch(ExperimentAction::SelectEquipment(
        EquipmentId::ReagentBottle,
    ));
    assert_eq!(e.snapshot(), done);
}

#[test]
fn seal_boundary_fails_before_pouring() {
    for height in [25.0, 30.0] {
        let mut c = ExperimentConfig::default();
        c.funnel_tip_mm[1] = height;
        let mut e = start(c.clone());
        assert_eq!(e.snapshot().issue, Some(ExperimentIssue::LiquidSealMissing));
        assert_eq!(e.snapshot().validation.capacity, CheckStatus::Passed);
        let failed = e.snapshot();
        e.tick(Duration::from_secs(20));
        assert_eq!(e.snapshot(), failed);
        assert_eq!(failed.flask_liquid_ml, 30.0);
        e.dispatch(ExperimentAction::Reset);
        assert_eq!(e.snapshot(), Experiment::new(c).unwrap().snapshot());
    }
}

#[test]
fn capacity_and_delivery_clearance() {
    for case in 0..4 {
        let mut c = ExperimentConfig::default();
        match case {
            0 => c.pour_volume_ml = 90.0,
            1 => c.delivery_inlet_mm[1] = 25.0,
            2 => c.pour_volume_ml = 251.0,
            _ => c.pour_volume_ml = f32::NAN,
        }
        let e = start(c);
        assert_eq!(e.snapshot().stage, ExperimentStage::Failed);
        assert_eq!(e.snapshot().issue, Some(ExperimentIssue::CapacityExceeded));
        assert_eq!(e.snapshot().validation.liquid_seal, CheckStatus::NotChecked);
        assert_eq!(e.snapshot().pour_progress, 0.0);
    }
}

#[test]
fn reset_during_each_animation_and_restart() {
    for dt in [Duration::from_millis(500), Duration::from_secs(3)] {
        let c = ExperimentConfig::default();
        let initial = Experiment::new(c.clone()).unwrap().snapshot();
        let mut e = start(c);
        e.tick(dt);
        e.dispatch(ExperimentAction::Reset);
        assert_eq!(e.snapshot(), initial);
        e.dispatch(ExperimentAction::SelectEquipment(
            EquipmentId::ReagentBottle,
        ));
        e.dispatch(ExperimentAction::SelectEquipment(
            EquipmentId::ReactionFlask,
        ));
        assert_eq!(e.snapshot().stage, ExperimentStage::Pouring);
    }
}

#[test]
fn wrong_and_repeated_clicks_preserve_progress() {
    let mut e = Experiment::new(ExperimentConfig::default()).unwrap();
    e.dispatch(ExperimentAction::SelectEquipment(
        EquipmentId::ReactionFlask,
    ));
    assert_eq!(e.snapshot().stage, ExperimentStage::AwaitReagent);
    assert_eq!(
        e.snapshot().issue,
        Some(ExperimentIssue::UnexpectedEquipment)
    );
    e.dispatch(ExperimentAction::SelectEquipment(
        EquipmentId::ReagentBottle,
    ));
    assert_eq!(e.snapshot().issue, None);
    e.dispatch(ExperimentAction::SelectEquipment(EquipmentId::DeliveryTube));
    assert_eq!(
        e.snapshot().selected_equipment,
        Some(EquipmentId::ReagentBottle)
    );
    e.dispatch(ExperimentAction::SelectEquipment(
        EquipmentId::ReactionFlask,
    ));
    for dt in [Duration::from_millis(500), Duration::from_secs(2)] {
        e.tick(dt);
        let before = e.snapshot();
        e.dispatch(ExperimentAction::SelectEquipment(
            EquipmentId::ReactionFlask,
        ));
        assert_eq!(e.snapshot(), before);
    }
}

#[test]
fn large_and_zero_time_steps() {
    let mut e = start(ExperimentConfig::default());
    let initial = e.snapshot();
    e.tick(Duration::ZERO);
    assert_eq!(e.snapshot(), initial);
    e.tick(Duration::from_millis(7500));
    assert_eq!(e.snapshot().reaction_progress, 0.5);
    e.tick(Duration::MAX);
    assert_eq!(e.snapshot().stage, ExperimentStage::Completed);
    let c = ExperimentConfig {
        pour_duration: Duration::ZERO,
        reaction_duration: Duration::ZERO,
        ..ExperimentConfig::default()
    };
    let mut e = start(c);
    e.tick(Duration::ZERO);
    assert_eq!(e.snapshot().stage, ExperimentStage::Completed);
    assert_eq!(e.snapshot().flask_liquid_ml, 60.0);
}

#[test]
fn zero_pour_volume_never_starts_reaction() {
    let config = ExperimentConfig {
        pour_volume_ml: 0.0,
        ..ExperimentConfig::default()
    };
    let initial = Experiment::new(config.clone()).unwrap().snapshot();
    let mut e = start(config);
    let failed = e.snapshot();

    assert_eq!(failed.stage, ExperimentStage::Failed);
    assert_eq!(failed.issue, Some(ExperimentIssue::CapacityExceeded));
    assert_eq!(failed.validation.capacity, CheckStatus::Failed);
    assert_eq!(failed.validation.liquid_seal, CheckStatus::NotChecked);
    assert_eq!(failed.flask_liquid_ml, initial.flask_liquid_ml);
    assert_eq!(failed.flask_liquid_y_mm, initial.flask_liquid_y_mm);
    assert_eq!(failed.pour_progress, 0.0);
    assert_eq!(failed.reaction_progress, 0.0);
    assert_eq!(failed.limewater_turbidity, 0.0);
    assert!(!failed.gas_active);

    e.tick(Duration::from_secs(20));
    assert_eq!(e.snapshot(), failed);
}
