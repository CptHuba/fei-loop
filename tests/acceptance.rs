// Milestone 1 acceptance demo, step 8: correctness checks that run headless.

use fei_loop::engine::Engine;
use fei_loop::graph::{Connection, Graph};
use fei_loop::nodes::AnyNode;
use fei_loop::nodes::low_pass::{LowPass, LowPassParams};
use fei_loop::nodes::noise::{Noise, NoiseParams};
use fei_loop::nodes::pid::{Pid, PidParams};
use fei_loop::nodes::plant::{Plant, PlantParams};
use fei_loop::nodes::source::{Source, SourceParams};
use fei_loop::signal::Signal;
use fei_loop::validator::validate;

fn wire(from_node: usize, from_output: usize, to_node: usize, to_input: usize) -> Connection {
    Connection {
        from_node,
        from_output,
        to_node,
        to_input,
    }
}

fn engine(graph: Graph, dt: f64) -> Engine {
    Engine::new(validate(graph).expect("the test graph is valid"), dt)
}

fn scalar(signal: Signal) -> f64 {
    let Signal::Scalar(value) = signal;
    value
}

#[test]
fn open_loop_plant_matches_the_analytical_parabola() {
    // Constant torque on an undamped plant from rest: θ(t) = ½·(τ/I)·t².
    // Stated tolerance: 0.2 % of the analytical angle at t = 1 s. The integrator's error is
    // ½·a·t·dt, which is dt / t = 0.1 % of the angle here.
    let (torque, inertia, dt) = (2.0, 4.0, 0.001);
    let graph = Graph {
        nodes: vec![
            AnyNode::Source(Source::new(SourceParams::Constant { value: torque })),
            AnyNode::Plant(Plant::new(PlantParams {
                inertia,
                damping: 0.0,
                initial_angle: 0.0,
                initial_rate: 0.0,
            })),
        ],
        connections: vec![wire(0, Source::OUT_VALUE, 1, Plant::IN_ACTUATOR)],
    };
    let mut engine = engine(graph, dt);

    let steps = 1001;
    for _ in 0..steps {
        engine.step();
    }
    // Outputs come from the start of the last step, so the angle has had steps - 1 updates.
    let t = (steps - 1) as f64 * dt;
    let expected = 0.5 * (torque / inertia) * t * t;
    let angle = scalar(engine.output(1, Plant::OUT_ANGLE));

    let relative_error = (angle - expected).abs() / expected;
    assert!(
        relative_error < 0.002,
        "angle = {angle}, expected = {expected}, relative error = {relative_error}"
    );
}

/// A noisy closed loop: Source -> PID -> Plant, with the angle measured through Noise and a
/// Low-pass before it reaches the PID.
fn noisy_loop(seed: u64) -> Graph {
    const SOURCE: usize = 0;
    const PID: usize = 1;
    const PLANT: usize = 2;
    const NOISE: usize = 3;
    const LOW_PASS: usize = 4;

    Graph {
        nodes: vec![
            AnyNode::Source(Source::new(SourceParams::Step {
                offset: 0.0,
                amplitude: 10f64.to_radians(),
                step_time: 1.0,
            })),
            AnyNode::Pid(Pid::new(PidParams {
                kp: 8.0,
                ki: 1.0,
                kd: 3.5,
                output_limits: None,
            })),
            AnyNode::Plant(Plant::new(PlantParams {
                inertia: 1.0,
                damping: 1.0,
                initial_angle: 0.0,
                initial_rate: 0.0,
            })),
            AnyNode::Noise(Noise::new(NoiseParams {
                std_dev: 0.01,
                seed,
            })),
            AnyNode::LowPass(LowPass::new(LowPassParams {
                time_constant: 0.05,
            })),
        ],
        connections: vec![
            wire(SOURCE, Source::OUT_VALUE, PID, Pid::IN_SETPOINT),
            wire(PID, Pid::OUT_COMMAND, PLANT, Plant::IN_ACTUATOR),
            wire(PLANT, Plant::OUT_ANGLE, NOISE, Noise::IN_SIGNAL),
            wire(NOISE, Noise::OUT_SIGNAL, LOW_PASS, LowPass::IN_SIGNAL),
            wire(LOW_PASS, LowPass::OUT_SIGNAL, PID, Pid::IN_MEASUREMENT),
        ],
    }
}

/// Every output of every node, for every step of a 5 s run.
fn record(graph: Graph) -> Vec<Vec<f64>> {
    let outputs: Vec<(usize, usize)> = graph
        .nodes
        .iter()
        .enumerate()
        .flat_map(|(node, n)| (0..n.describe().outputs.len()).map(move |port| (node, port)))
        .collect();
    let mut engine = engine(graph, 0.01);

    (0..500)
        .map(|_| {
            engine.step();
            outputs
                .iter()
                .map(|&(node, port)| scalar(engine.output(node, port)))
                .collect()
        })
        .collect()
}

#[test]
fn same_graph_and_seed_give_identical_output() {
    let first = record(noisy_loop(42));
    let second = record(noisy_loop(42));

    // Exactly equal, bit for bit, not just close.
    assert_eq!(first, second);
}

#[test]
fn a_different_seed_gives_different_noise() {
    // Guards the test above: if the seed had no effect, identical output would prove nothing.
    assert_ne!(record(noisy_loop(42)), record(noisy_loop(43)));
}
