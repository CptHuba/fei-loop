//! The quadcopter flown open loop through the whole engine.

use fei_loop::engine::Engine;
use fei_loop::graph::{Connection, Graph};
use fei_loop::nodes::NodeSpec;
use fei_loop::nodes::quadcopter::{Quadcopter, QuadcopterParams};
use fei_loop::nodes::source::{Source, SourceParams};
use fei_loop::nodes::split::Split;
use fei_loop::validator;

const QUADCOPTER: usize = 1;
const SPLIT: usize = 2;

/// Altitude after two seconds with the same command on all motors.
fn altitude_with(command: f64) -> f64 {
    let specs = [
        NodeSpec::Source(SourceParams::Constant { value: command }),
        NodeSpec::Quadcopter(QuadcopterParams::default()),
        NodeSpec::Split,
    ];
    let mut connections: Vec<Connection> = (Quadcopter::IN_MOTOR_1..=Quadcopter::IN_MOTOR_4)
        .map(|motor| Connection {
            from_node: 0,
            from_output: Source::OUT_VALUE,
            to_node: QUADCOPTER,
            to_input: motor,
        })
        .collect();
    connections.push(Connection {
        from_node: QUADCOPTER,
        from_output: Quadcopter::OUT_POSITION,
        to_node: SPLIT,
        to_input: Split::IN_SIGNAL,
    });
    let graph = Graph {
        nodes: specs.iter().map(NodeSpec::build).collect(),
        connections,
    };
    let Ok(verified) = validator::validate(graph) else {
        panic!("the graph must be valid");
    };

    let mut engine = Engine::new(verified, 0.01);
    for _ in 0..200 {
        engine.step();
    }
    engine.output(SPLIT, Split::OUT_Z).scalar()
}

#[test]
fn hover_command_holds_the_altitude() {
    let altitude = altitude_with(495.23);

    assert!((altitude - 1.0).abs() < 0.001, "{altitude}");
}

#[test]
fn faster_rotors_climb_and_slower_ones_sink() {
    assert!(altitude_with(500.0) > 1.1);
    assert!(altitude_with(490.0) < 0.9);
}
