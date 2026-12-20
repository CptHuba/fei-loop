// A PID controls the Plant's angle to a step setpoint, through the validator and engine.

use fei_loop::engine::Engine;
use fei_loop::graph::{Connection, Graph};
use fei_loop::nodes::AnyNode;
use fei_loop::nodes::pid::{Pid, PidParams};
use fei_loop::nodes::plant::{Plant, PlantParams};
use fei_loop::nodes::source::{Source, SourceParams};
use fei_loop::signal::Signal;
use fei_loop::validator;

const DT: f64 = 0.01;

/// Source (0) -> PID setpoint, Plant (2) angle -> PID measurement, PID (1) -> Plant.
fn closed_loop() -> Graph {
    let wire = |from_node, from_output, to_node, to_input| Connection {
        from_node,
        from_output,
        to_node,
        to_input,
    };

    Graph {
        nodes: vec![
            AnyNode::Source(Source::new(SourceParams::Step {
                offset: 0.0,
                amplitude: 1.0,
                step_time: 0.5,
            })),
            AnyNode::Pid(Pid::new(PidParams {
                kp: 8.0,
                ki: 2.0,
                kd: 4.0,
                output_limits: None,
            })),
            AnyNode::Plant(Plant::new(PlantParams {
                inertia: 1.0,
                damping: 1.0,
                initial_angle: 0.0,
                initial_rate: 0.0,
            })),
        ],
        connections: vec![
            wire(0, Source::OUT_VALUE, 1, Pid::IN_SETPOINT),
            wire(2, Plant::OUT_ANGLE, 1, Pid::IN_MEASUREMENT),
            wire(1, Pid::OUT_COMMAND, 2, Plant::IN_ACTUATOR),
        ],
    }
}

fn scalar(signal: Signal) -> f64 {
    let Signal::Scalar(value) = signal;
    value
}

#[test]
fn pid_brings_the_plant_to_the_setpoint() {
    // The loop passes through the Plant's non-feedthrough input, so it is valid.
    let verified = validator::validate(closed_loop()).expect("closed loop should be valid");
    let mut engine = Engine::new(verified, DT);

    // 20 s of simulated time; the step happens at 0.5 s.
    for _ in 0..2000 {
        engine.step();
    }

    // The angle settles on the setpoint and comes to rest.
    let angle = scalar(engine.output(2, Plant::OUT_ANGLE));
    let rate = scalar(engine.output(2, Plant::OUT_RATE));
    assert!((angle - 1.0).abs() < 1e-3, "angle = {angle}");
    assert!(rate.abs() < 1e-3, "rate = {rate}");
}

#[test]
fn plant_stays_at_rest_before_the_step() {
    let verified = validator::validate(closed_loop()).expect("closed loop should be valid");
    let mut engine = Engine::new(verified, DT);

    // Up to 0.4 s the setpoint is 0, so the PID has nothing to correct.
    for _ in 0..40 {
        engine.step();
    }

    assert_eq!(scalar(engine.output(2, Plant::OUT_ANGLE)), 0.0);
}
