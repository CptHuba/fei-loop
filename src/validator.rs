use crate::graph::Graph;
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

// todo: implement actual validation
pub fn validate(graph: Graph) -> Result<VerifiedGraph, (Graph, Vec<ValidationError>)> {
    let order: Vec<usize> = (0..graph.nodes.len()).collect();
    Ok(VerifiedGraph { order, graph })
}
