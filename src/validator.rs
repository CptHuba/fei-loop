use crate::graph::{Connection, Graph};
use crate::node::InputKind;
use crate::signal::SignalType;

pub struct VerifiedGraph {
    /// Execution order (nodes) for the engine
    order: Vec<usize>,
    /// Graph that was passed to the validator (moved through)
    graph: Graph,
}

impl VerifiedGraph {
    /// Hands the graph and its execution order to the engine. Consumes the proof.
    pub(crate) fn into_parts(self) -> (Graph, Vec<usize>) {
        (self.graph, self.order)
    }
}

#[derive(Debug)]
pub enum ValidationError {
    /// A connection refers to a node or port that does not exist.
    DanglingReference { connection: usize },
    /// An input port has no connection.
    UnconnectedInput { node: usize, input: usize },
    /// A `Required` input has more than one connection.
    MultipleConnections {
        node: usize,
        input: usize,
        connections: Vec<usize>,
    },
    /// A connection joins ports of different signal types.
    TypeMismatch {
        connection: usize,
        got: SignalType,
        expected: SignalType,
    },
    /// Nodes connected in a cycle with direct feedthrough on every input along it.
    AlgebraicLoop { nodes: Vec<usize> },
}

pub fn validate(graph: Graph) -> Result<VerifiedGraph, (Graph, Vec<ValidationError>)> {
    let mut errors: Vec<ValidationError> = Vec::new();

    // One entry per connection.
    let dangling: Vec<bool> = graph
        .connections
        .iter()
        .map(|connection| is_dangling(&graph, connection))
        .collect();

    for (index, &is_dangling) in dangling.iter().enumerate() {
        if is_dangling {
            errors.push(ValidationError::DanglingReference { connection: index });
        }
    }

    check_input_wire_counts(&graph, &mut errors);

    if !errors.is_empty() {
        return Err((graph, errors));
    }

    // Placeholder until the topological sort is implemented.
    let order: Vec<usize> = (0..graph.nodes.len()).collect();
    Ok(VerifiedGraph { order, graph })
}

/// Checks every input port's wire count against its kind.
///
/// A wire counts towards its destination port whenever that port exists, even if the wire's
/// source is dangling. An error is only reported if it would remain after the other errors
/// are fixed. Errors are appended in node order, then input order.
fn check_input_wire_counts(graph: &Graph, errors: &mut Vec<ValidationError>) {
    // For each node and input port: the indices of the connections into it, ascending.
    let mut wires: Vec<Vec<Vec<usize>>> = graph
        .nodes
        .iter()
        .map(|node| vec![Vec::new(); node.describe().inputs.len()])
        .collect();

    for (index, connection) in graph.connections.iter().enumerate() {
        if destination_exists(graph, connection) {
            wires[connection.to_node][connection.to_input].push(index);
        }
    }

    for (node, ports) in wires.into_iter().enumerate() {
        let descriptor = graph.nodes[node].describe();
        for (input, connections) in ports.into_iter().enumerate() {
            // Exhaustive on purpose, a new InputKind must decide its rule here.
            let error = match descriptor.inputs[input].kind {
                InputKind::One => match connections.len() {
                    0 => Some(ValidationError::UnconnectedInput { node, input }),
                    1 => None,
                    _ => Some(ValidationError::MultipleConnections {
                        node,
                        input,
                        connections,
                    }),
                },
                InputKind::OneOrMore if connections.is_empty() => {
                    Some(ValidationError::UnconnectedInput { node, input })
                }
                InputKind::OneOrMore => None,
                InputKind::ZeroOrMore => None,
            };
            errors.extend(error);
        }
    }
}

/// True if either end of `connection` refers to a node or port that does not exist.
fn is_dangling(graph: &Graph, connection: &Connection) -> bool {
    !(source_exists(graph, connection) && destination_exists(graph, connection))
}

fn source_exists(graph: &Graph, connection: &Connection) -> bool {
    graph
        .nodes
        .get(connection.from_node)
        .is_some_and(|node| connection.from_output < node.describe().outputs.len())
}

fn destination_exists(graph: &Graph, connection: &Connection) -> bool {
    graph
        .nodes
        .get(connection.to_node)
        .is_some_and(|node| connection.to_input < node.describe().inputs.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nodes::AnyNode;
    use crate::nodes::plant::{Plant, PlantParams};
    use crate::nodes::source::{Source, SourceParams};
    use crate::nodes::sum::Sum;

    /// A Source node (any mode). It has 0 inputs and 1 output.
    fn source() -> AnyNode {
        AnyNode::Source(Source::new(SourceParams::Constant { value: 1.0 }))
    }

    /// A Plant node (any params). It has 1 input (actuator) and 2 outputs (angle, rate).
    fn plant() -> AnyNode {
        AnyNode::Plant(Plant::new(PlantParams {
            inertia: 2.0,
            damping: 1.0,
            initial_angle: 45.0,
            initial_rate: 1.0,
        }))
    }

    /// A Sum node. Inputs: plus (OneOrMore), minus (ZeroOrMore). One output.
    fn sum() -> AnyNode {
        AnyNode::Sum(Sum::new())
    }

    /// Shorthand for building a Connection, so each test reads as one line per wire.
    fn connection(
        from_node: usize,
        from_output: usize,
        to_node: usize,
        to_input: usize,
    ) -> Connection {
        Connection {
            from_node,
            from_output,
            to_node,
            to_input,
        }
    }

    /// Validates `graph`, expects it to be rejected, and returns only the errors.
    fn errors_of(graph: Graph) -> Vec<ValidationError> {
        match validate(graph) {
            Ok(_) => panic!("Graph accepted but expected rejected"),
            Err((_, errors)) => errors,
        }
    }

    #[test]
    fn valid_graph_is_accepted() {
        let nodes = vec![source(), plant()];
        let connections = vec![connection(0, Source::OUT_VALUE, 1, Plant::IN_ACTUATOR)];

        let graph = Graph { nodes, connections };

        let res = validate(graph);

        assert!(res.is_ok(), "Valid graph was rejected");
    }

    /// Graph of Source (node 0) and Plant (node 1) with the given connections.
    fn source_and_plant(connections: Vec<Connection>) -> Graph {
        Graph {
            nodes: vec![source(), plant()],
            connections,
        }
    }

    #[test]
    fn non_existing_node_errors_dangling_reference() {
        // Nodes are 0 and 1, so 2 is the first that doesn't exist.
        let graph = source_and_plant(vec![connection(2, 0, 1, Plant::IN_ACTUATOR)]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::DanglingReference { connection: 0 }]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn non_existing_destination_node_is_rejected() {
        // Same check on the other end of the wire, there is no node 9. The first wire keeps
        // the actuator connected, so only the dangling error is expected.
        let graph = source_and_plant(vec![
            connection(0, Source::OUT_VALUE, 1, Plant::IN_ACTUATOR),
            connection(0, Source::OUT_VALUE, 9, 0),
        ]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::DanglingReference { connection: 1 }]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn out_of_range_output_port_is_rejected() {
        // Source has one output, so 1 is the first index out of range.
        let graph = source_and_plant(vec![connection(0, 1, 1, Plant::IN_ACTUATOR)]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::DanglingReference { connection: 0 }]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn out_of_range_input_port_is_rejected() {
        // Plant has one input, so 1 is the first index out of range. Plant has 2 outputs:
        // comparing against the output count by mistake would accept this. The first wire
        // keeps the actuator connected.
        let graph = source_and_plant(vec![
            connection(0, Source::OUT_VALUE, 1, Plant::IN_ACTUATOR),
            connection(0, Source::OUT_VALUE, 1, 1),
        ]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::DanglingReference { connection: 1 }]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn every_dangling_connection_is_reported() {
        // One valid wire first, then two dangling ones. Both must be reported, the valid
        // one must not.
        let graph = source_and_plant(vec![
            connection(0, Source::OUT_VALUE, 1, Plant::IN_ACTUATOR),
            connection(0, Source::OUT_VALUE, 2, 0),
            connection(0, Source::OUT_VALUE, 1, 1),
        ]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [
                    ValidationError::DanglingReference { connection: 1 },
                    ValidationError::DanglingReference { connection: 2 },
                ]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn connection_dangling_at_both_ends_gives_one_error() {
        // The editor highlights one wire, so it gets one error, not one per end. The first
        // wire keeps the actuator connected.
        let graph = source_and_plant(vec![
            connection(0, Source::OUT_VALUE, 1, Plant::IN_ACTUATOR),
            connection(2, 0, 3, 0),
        ]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::DanglingReference { connection: 1 }]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn unconnected_one_input_is_rejected() {
        let graph = source_and_plant(vec![]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::UnconnectedInput {
                    node: 1,
                    input: Plant::IN_ACTUATOR
                }]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn two_wires_into_one_input_are_rejected() {
        // Two sources (0, 1) both drive the Plant (2).
        let graph = Graph {
            nodes: vec![source(), source(), plant()],
            connections: vec![
                connection(0, Source::OUT_VALUE, 2, Plant::IN_ACTUATOR),
                connection(1, Source::OUT_VALUE, 2, Plant::IN_ACTUATOR),
            ],
        };

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::MultipleConnections { node: 2, input: Plant::IN_ACTUATOR, connections }]
                    if connections == &[0, 1]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn sum_with_empty_minus_and_several_plus_wires_is_accepted() {
        // plus is OneOrMore (two wires is fine), minus is ZeroOrMore (none is fine).
        let graph = Graph {
            nodes: vec![source(), source(), sum()],
            connections: vec![
                connection(0, Source::OUT_VALUE, 2, Sum::IN_PLUS),
                connection(1, Source::OUT_VALUE, 2, Sum::IN_PLUS),
            ],
        };

        assert!(validate(graph).is_ok(), "Valid Sum graph was rejected");
    }

    #[test]
    fn sum_with_empty_plus_is_rejected() {
        let graph = Graph {
            nodes: vec![source(), sum()],
            connections: vec![connection(0, Source::OUT_VALUE, 1, Sum::IN_MINUS)],
        };

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::UnconnectedInput {
                    node: 1,
                    input: Sum::IN_PLUS
                }]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn dangling_wire_as_only_wire_gives_only_dangling_error() {
        // The wire's source is missing but its destination exists, so the input counts as
        // connected. Fixing the source fixes everything. No UnconnectedInput.
        let graph = source_and_plant(vec![connection(2, 0, 1, Plant::IN_ACTUATOR)]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::DanglingReference { connection: 0 }]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn wire_with_missing_destination_does_not_connect_anything() {
        // The wire points at node 2, which doesn't exist, so it counts towards no port and
        // the Plant's actuator is still unconnected.
        let graph = source_and_plant(vec![connection(0, Source::OUT_VALUE, 2, 0)]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [
                    ValidationError::DanglingReference { connection: 0 },
                    ValidationError::UnconnectedInput {
                        node: 1,
                        input: Plant::IN_ACTUATOR
                    },
                ]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn dangling_wire_next_to_valid_one_also_gives_multiple_connections() {
        // Fixing the dangling source would still leave two wires on a One input, so both
        // errors are real. Dangling errors come first.
        let graph = source_and_plant(vec![
            connection(0, Source::OUT_VALUE, 1, Plant::IN_ACTUATOR),
            connection(2, 0, 1, Plant::IN_ACTUATOR),
        ]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [
                    ValidationError::DanglingReference { connection: 1 },
                    ValidationError::MultipleConnections { node: 1, input: Plant::IN_ACTUATOR, connections },
                ] if connections == &[0, 1]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn port_errors_are_ordered_by_node() {
        // Plant 1 has no wire, Plant 2 has two. Port errors follow node order, and the
        // connection list ascends.
        let graph = Graph {
            nodes: vec![source(), plant(), plant()],
            connections: vec![
                connection(0, Source::OUT_VALUE, 2, Plant::IN_ACTUATOR),
                connection(0, Source::OUT_VALUE, 2, Plant::IN_ACTUATOR),
            ],
        };

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [
                    ValidationError::UnconnectedInput { node: 1, input: Plant::IN_ACTUATOR },
                    ValidationError::MultipleConnections { node: 2, input: Plant::IN_ACTUATOR, connections },
                ] if connections == &[0, 1]
            ),
            "{errors:?}"
        );
    }
}
