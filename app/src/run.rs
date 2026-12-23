//! The running simulation of a document, and what the views need to observe it.

use std::time::Duration;

use fei_loop::document::{Build, Document, NodeId, NodeIds};
use fei_loop::driver::LiveDriver;
use fei_loop::engine::Engine;
use fei_loop::graph::Graph;
use fei_loop::nodes::AnyNode;
use fei_loop::nodes::viewer::Viewer;
use fei_loop::validator::{ValidationError, validate};

use crate::editor::display_name;

pub const DT: f64 = 0.01;
/// History kept when the graph has no Viewer.
const DEFAULT_HISTORY_WINDOW: Duration = Duration::from_secs(10);

/// What one Viewer shows. Taken from the built graph before it goes to the validator.
pub struct ViewerPlot {
    pub window: Duration,
    pub lines: Vec<PlotLine>,
}

/// One wire into a Viewer, which is one line in its plot.
pub struct PlotLine {
    /// Named after where the wire comes from, e.g. "Plant.angle".
    pub label: String,
    /// The document node the signal comes from, so the line can share its wire's color.
    pub source: NodeId,
    pub node: usize,
    pub port: usize,
}

fn viewer_plots(graph: &Graph, ids: &NodeIds) -> Vec<ViewerPlot> {
    graph
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| match node {
            AnyNode::Viewer(viewer) => Some(ViewerPlot {
                window: viewer.window(),
                lines: lines_into(graph, ids, index),
            }),
            _ => None,
        })
        .collect()
}

/// The wires into `viewer`, in connection order.
fn lines_into(graph: &Graph, ids: &NodeIds, viewer: usize) -> Vec<PlotLine> {
    graph
        .connections
        .iter()
        .filter(|c| c.to_node == viewer && c.to_input == Viewer::IN_SIGNALS)
        .filter_map(|c| {
            let source = graph.nodes.get(c.from_node)?.describe();
            let output = source.outputs.get(c.from_output)?;
            Some(PlotLine {
                label: format!("{}.{}", source.type_name, output.name),
                source: ids.id_of(c.from_node),
                node: c.from_node,
                port: c.from_output,
            })
        })
        .collect()
}

/// A validation error in words, with node names taken from the document.
fn describe(error: &ValidationError, ids: &NodeIds, document: &Document) -> String {
    let name = |position: usize| display_name(document, ids.id_of(position));
    let input = |position: usize, input: usize| {
        document
            .spec(ids.id_of(position))
            .and_then(|spec| spec.describe().inputs.get(input).map(|port| port.name))
            .unwrap_or("?")
    };
    let output = |position: usize, output: usize| {
        document
            .spec(ids.id_of(position))
            .and_then(|spec| spec.describe().outputs.get(output).map(|port| port.name))
            .unwrap_or("?")
    };

    match error {
        ValidationError::UnconnectedInput { node, input: port } => {
            format!(
                "{} needs a wire into '{}'",
                name(*node),
                input(*node, *port)
            )
        }
        ValidationError::MultipleConnections {
            node, input: port, ..
        } => {
            format!(
                "{} '{}' takes only one wire",
                name(*node),
                input(*node, *port)
            )
        }
        ValidationError::AlgebraicLoop { nodes } => {
            let names: Vec<String> = nodes.iter().map(|&n| name(n)).collect();
            format!(
                "algebraic loop through {}, add a Delay or Plant to break it",
                names.join(", ")
            )
        }
        ValidationError::DanglingReference { .. } => "a wire points at nothing".to_string(),
        ValidationError::TypeMismatch {
            from_node,
            from_output,
            to_node,
            to_input,
            got,
            expected,
            ..
        } => {
            format!(
                "{}.{} is a {got:?}, but {}.{} needs a {expected:?}",
                name(*from_node),
                output(*from_node, *from_output),
                name(*to_node),
                input(*to_node, *to_input)
            )
        }
    }
}

/// The simulation of the current document, or why there is none.
pub enum Run {
    Running {
        // Boxed, so the Invalid variant doesn't carry a driver-sized hole.
        driver: Box<LiveDriver>,
        plots: Vec<ViewerPlot>,
        /// Positions of the Plants, for the 2D view.
        plants: Vec<usize>,
        /// Positions of the Quadcopters, for the world view.
        quadcopters: Vec<usize>,
        /// Maps document ids to engine positions, for live parameter changes.
        ids: NodeIds,
    },
    /// The graph is invalid, so nothing runs until an edit makes it valid.
    Invalid(Vec<String>),
}

impl Run {
    /// Builds, validates and starts `document` from its initial state.
    pub fn start(document: &Document) -> Self {
        let Build { graph, ids } = document.build();
        let plots = viewer_plots(&graph, &ids);
        let positions = |wanted: fn(&AnyNode) -> bool| -> Vec<usize> {
            let nodes = graph.nodes.iter().enumerate();
            nodes
                .filter(|(_, node)| wanted(node))
                .map(|(index, _)| index)
                .collect()
        };
        let plants = positions(|node| matches!(node, AnyNode::Plant(_)));
        let quadcopters = positions(|node| matches!(node, AnyNode::Quadcopter(_)));
        let history_window = plots
            .iter()
            .map(|plot| plot.window)
            .max()
            .unwrap_or(DEFAULT_HISTORY_WINDOW);

        match validate(graph) {
            Ok(verified) => Run::Running {
                driver: Box::new(LiveDriver::new(Engine::new(verified, DT), history_window)),
                plots,
                plants,
                quadcopters,
                ids,
            },
            Err((_, errors)) => Run::Invalid(
                errors
                    .iter()
                    .map(|error| describe(error, &ids, document))
                    .collect(),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fei_loop::document::{Edit, Position, Wire};
    use fei_loop::nodes::NodeSpec;
    use fei_loop::nodes::plant::{Plant, PlantParams};
    use fei_loop::nodes::source::{Source, SourceParams};
    use fei_loop::nodes::split::Split;

    fn add(document: &mut Document, spec: NodeSpec) -> NodeId {
        let id = document.allocate_id();
        let position = Position { x: 0.0, y: 0.0 };
        document
            .apply(Edit::AddNode { id, spec, position })
            .unwrap();
        id
    }

    fn connect(
        document: &mut Document,
        from: NodeId,
        from_output: usize,
        to: NodeId,
        to_input: usize,
    ) {
        let wire = Wire {
            from,
            from_output,
            to,
            to_input,
        };
        document.apply(Edit::Connect(wire)).unwrap();
    }

    #[test]
    fn type_mismatch_names_both_ports_and_types() {
        let mut document = Document::new();
        let source = add(
            &mut document,
            NodeSpec::Source(SourceParams::Constant { value: 1.0 }),
        );
        let plant = add(
            &mut document,
            NodeSpec::Plant(PlantParams {
                inertia: 1.0,
                damping: 1.0,
                initial_angle: 0.0,
                initial_rate: 0.0,
            }),
        );
        let split = add(&mut document, NodeSpec::Split);
        connect(
            &mut document,
            source,
            Source::OUT_VALUE,
            plant,
            Plant::IN_ACTUATOR,
        );
        // The second output, so mixing up the ports would show in the message.
        connect(
            &mut document,
            plant,
            Plant::OUT_RATE,
            split,
            Split::IN_SIGNAL,
        );

        let Run::Invalid(errors) = Run::start(&document) else {
            panic!("a scalar wired into a Split must be rejected");
        };

        assert_eq!(
            errors,
            ["Plant.rate is a Scalar, but Split.signal needs a Vec3"]
        );
    }
}
