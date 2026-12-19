// Verifies the Plant's integration against analytical solutions

use vector::node::Node;
use vector::node::StepContext;
use vector::nodes::plant::{Plant, PlantParams};
use vector::signal::Signal;

fn final_angle(dt: f64, steps: u64, torque: f64, inertia: f64) -> f64 {
    let params = PlantParams {
        inertia,
        damping: 0.0,
        initial_angle: 0.0,
        initial_rate: 0.0,
    };

    let mut plant = Plant::new(params);

    for step_index in 0..steps {
        let ctx = StepContext { step_index, dt };
        plant.update(&[Signal::Scalar(torque)], &ctx);
    }

    let mut outputs = [Signal::Scalar(0.0); 2];
    plant.compute_outputs(
        &[Signal::Scalar(torque)],
        &StepContext {
            step_index: steps,
            dt,
        },
        &mut outputs,
    );

    let Signal::Scalar(angle) = outputs[0];
    angle
}

#[test]
fn angle_match_semi_implicit_euler_exactly() {
    let torque = 2.0;
    let inertia = 4.0;

    let dt = 0.01;
    let steps = 100;
    let acceleration = torque / inertia;
    let t = dt * steps as f64;

    let expected = 0.5 * acceleration * t * t + 0.5 * acceleration * t * dt;

    let angle = final_angle(dt, steps, torque, inertia);

    assert!(
        (angle - expected).abs() < 1e-9,
        "angle = {angle}, expected = {expected}"
    );
}

#[test]
fn error_halves_when_dt_halves() {
    let torque = 2.0;
    let inertia = 4.0;
    let acceleration = torque / inertia;
    let exact = 0.5 * acceleration * 1.0 * 1.0; // exact angle at t = 1 s

    // Compute the error with dt = 0.01, steps 100 for 1 s
    let angle_1 = final_angle(0.01, 100, torque, inertia);

    // Compute the error with dt = 0.005, steps 200 for 1 s
    let angle_2 = final_angle(0.005, 200, torque, inertia);

    let error_1 = (angle_1 - exact).abs();
    let error_2 = (angle_2 - exact).abs();

    // The ratio between error 1 and error 2 should be about 2, since halving dt should have the error halve.
    let ratio = error_1 / error_2;

    assert!(
        (ratio - 2.0).abs() < 0.1,
        "ratio = {ratio}, error_1 = {error_1}, error_2 = {error_2}"
    );
}
