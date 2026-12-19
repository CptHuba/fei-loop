// Runs Source -> Plant through the engine and checks the result against the
// semi-implicit Euler solution.

use fei_loop::engine::Engine;
use fei_loop::graph::{Connection, Graph};
use fei_loop::nodes::AnyNode;
use fei_loop::nodes::plant::{Plant, PlantParams};
use fei_loop::nodes::source::{Source, SourceParams};
use fei_loop::signal::Signal;
use fei_loop::validator;

const TORQUE: f64 = 2.0;
const INERTIA: f64 = 4.0;
const DT: f64 = 0.01;
const STEPS: u64 = 100;

fn source() -> AnyNode {
    AnyNode::Source(Source::new(SourceParams::Constant { value: TORQUE }))
}

fn plant() -> AnyNode {
    AnyNode::Plant(Plant::new(PlantParams {
        inertia: INERTIA,
        damping: 0.0,
        initial_angle: 0.0,
        initial_rate: 0.0,
    }))
}

fn build_engine(nodes: Vec<AnyNode>, connections: Vec<Connection>) -> Engine {
    let graph = Graph { nodes, connections };
    let verified_graph = validator::validate(graph);

    Engine::new(verified_graph.expect("graph should be valid"), DT)
}

/// Angle after `STEPS` calls to `step()`, as read through `Engine::output`.
fn expected_angle() -> f64 {
    let acceleration = TORQUE / INERTIA;

    // output() returns what the last output phase computed, and that runs before the
    // update in the same step. So after STEPS steps the angle has had STEPS - 1 updates.
    let n = STEPS - 1;
    let t = n as f64 * DT;

    0.5 * acceleration * t * t + 0.5 * acceleration * t * DT
}

fn assert_close(angle: f64, expected: f64) {
    assert!(
        (angle - expected).abs() < 1e-9,
        "angle = {angle}, expected = {expected}"
    );
}

#[test]
fn source_drives_plant_like_semi_implicit_euler() {
    let nodes = vec![source(), plant()];

    let connections = vec![Connection {
        from_node: 0,
        from_output: 0,
        to_node: 1,
        to_input: 0,
    }];

    let mut engine = build_engine(nodes, connections);

    for _ in 0..STEPS {
        engine.step();
    }

    let Signal::Scalar(angle) = engine.output(1, 0);
    assert_close(angle, expected_angle());
}

#[test]
fn node_order_in_vec_does_not_matter() {
    // Plant first this time. Its input is not feedthrough, so it only reads the torque in
    // the update phase, after the Source has written it. The result must be the same.
    let nodes = vec![plant(), source()];

    let connections = vec![Connection {
        from_node: 1,
        from_output: 0,
        to_node: 0,
        to_input: 0,
    }];

    let mut engine = build_engine(nodes, connections);

    for _ in 0..STEPS {
        engine.step();
    }

    let Signal::Scalar(angle) = engine.output(0, 0);
    assert_close(angle, expected_angle());
}
