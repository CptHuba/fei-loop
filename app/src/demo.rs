//! The graph the app starts with, built through edits like everything else.

use fei_loop::document::{Document, Edit, NodeId, Position, Wire};
use fei_loop::nodes::pid::Pid;
use fei_loop::nodes::plant::Plant;
use fei_loop::nodes::source::Source;
use fei_loop::nodes::viewer::Viewer;

use crate::editor::default_spec;

/// Source step into a PID that holds a Plant's angle, with a Viewer on setpoint, angle and
/// command.
pub fn closed_loop() -> Document {
    let mut doc = Document::new();
    let mut add = |name: &str, x: f32, y: f32| -> NodeId {
        let id = doc.allocate_id();
        let edit = Edit::AddNode {
            id,
            spec: default_spec(name),
            position: Position { x, y },
        };
        doc.apply(edit).expect("demo node");
        id
    };

    // Far enough apart that nodes with their parameter fields don't overlap.
    let source = add("Source", 0.0, 0.0);
    let pid = add("PID", 340.0, 0.0);
    let plant = add("Plant", 720.0, 0.0);
    let viewer = add("Viewer", 1080.0, 160.0);

    let wires = [
        (source, Source::OUT_VALUE, pid, Pid::IN_SETPOINT),
        (plant, Plant::OUT_ANGLE, pid, Pid::IN_MEASUREMENT),
        (pid, Pid::OUT_COMMAND, plant, Plant::IN_ACTUATOR),
        (source, Source::OUT_VALUE, viewer, Viewer::IN_SIGNALS),
        (plant, Plant::OUT_ANGLE, viewer, Viewer::IN_SIGNALS),
        (pid, Pid::OUT_COMMAND, viewer, Viewer::IN_SIGNALS),
    ];
    for (from, from_output, to, to_input) in wires {
        let wire = Wire {
            from,
            from_output,
            to,
            to_input,
        };
        doc.apply(Edit::Connect(wire)).expect("demo wire");
    }
    doc
}
