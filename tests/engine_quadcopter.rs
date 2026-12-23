//! The quadcopter flown open loop through the whole engine.

use fei_loop::engine::Engine;
use fei_loop::graph::{Connection, Graph};
use fei_loop::nodes::NodeSpec;
use fei_loop::nodes::mixer::{Mixer, MixerParams};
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

#[test]
fn control_loop_through_the_quadcopter_needs_no_delay() {
    let wire = |from_node, from_output, to_node, to_input| Connection {
        from_node,
        from_output,
        to_node,
        to_input,
    };
    // Source 0, Quadcopter 1, Split 2, Mixer 3, with the body rates fed back as torques.
    let specs = [
        NodeSpec::Source(SourceParams::Constant { value: 9.81 }),
        NodeSpec::Quadcopter(QuadcopterParams::default()),
        NodeSpec::Split,
        NodeSpec::Mixer(MixerParams::default()),
    ];
    let graph = Graph {
        nodes: specs.iter().map(NodeSpec::build).collect(),
        connections: vec![
            wire(1, Quadcopter::OUT_BODY_RATES, 2, Split::IN_SIGNAL),
            wire(0, Source::OUT_VALUE, 3, Mixer::IN_THRUST),
            wire(2, Split::OUT_X, 3, Mixer::IN_ROLL_TORQUE),
            wire(2, Split::OUT_Y, 3, Mixer::IN_PITCH_TORQUE),
            wire(2, Split::OUT_Z, 3, Mixer::IN_YAW_TORQUE),
            wire(3, Mixer::OUT_MOTOR_1, 1, Quadcopter::IN_MOTOR_1),
            wire(3, Mixer::OUT_MOTOR_2, 1, Quadcopter::IN_MOTOR_2),
            wire(3, Mixer::OUT_MOTOR_3, 1, Quadcopter::IN_MOTOR_3),
            wire(3, Mixer::OUT_MOTOR_4, 1, Quadcopter::IN_MOTOR_4),
        ],
    };

    assert!(validator::validate(graph).is_ok());
}
