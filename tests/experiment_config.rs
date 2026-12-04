use computer_graphics_co2_lab::experiment::ExperimentConfig;

#[test]
fn converts_flask_volume_to_height() {
    let config = ExperimentConfig::default();
    let final_volume_ml = config.flask_initial_liquid_ml + config.pour_volume_ml;
    assert_eq!(final_volume_ml, 60.0);
    assert_eq!(config.flask_liquid_y_mm(final_volume_ml), Some(25.0));
    assert_eq!(config.flask_liquid_y_mm(45.0), Some(19.5));
}

#[test]
fn checks_flask_volume_bounds() {
    let config = ExperimentConfig::default();
    assert_eq!(config.flask_liquid_y_mm(0.0), Some(4.0));
    assert_eq!(config.flask_liquid_y_mm(250.0), Some(128.0));
    for invalid in [-1.0, 251.0, f32::NAN, f32::INFINITY] {
        assert_eq!(config.flask_liquid_y_mm(invalid), None);
    }
}
