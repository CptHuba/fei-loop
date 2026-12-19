use crate::graph::{Connection, Graph};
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

    if !errors.is_empty() {
        return Err((graph, errors));
    }

    // Placeholder until the topological sort is implemented.
    let order: Vec<usize> = (0..graph.nodes.len()).collect();
    Ok(VerifiedGraph { order, graph })
}

/// True if either end of `connection` refers to a node or port that does not exist.
fn is_dangling(graph: &Graph, connection: &Connection) -> bool {
    let source_exists = graph
        .nodes
        .get(connection.from_node)
        .is_some_and(|node| connection.from_output < node.describe().outputs.len());

    let destination_exists = graph
        .nodes
        .get(connection.to_node)
        .is_some_and(|node| connection.to_input < node.describe().inputs.len());

    !(source_exists && destination_exists)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nodes::AnyNode;
    use crate::nodes::plant::{Plant, PlantParams};
    use crate::nodes::source::{Source, SourceParams};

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
        // Same check on the other end of the wire, there is no node 9.
        let graph = source_and_plant(vec![connection(0, Source::OUT_VALUE, 9, 0)]);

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
        // comparing against the output count by mistake would accept this.
        let graph = source_and_plant(vec![connection(0, Source::OUT_VALUE, 1, 1)]);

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
        // The editor highlights one wire, so it gets one error, not one per end.
        let graph = source_and_plant(vec![connection(2, 0, 3, 0)]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::DanglingReference { connection: 0 }]
            ),
            "{errors:?}"
        );
    }
}
