use crate::nodes::AnyNode;

/// Wires an output port of one node to an input port of another.
/// Nodes are referred to by their index in the graph's node list.
#[derive(Debug)]
pub struct Connection {
    pub from_node: usize,
    pub from_output: usize,
    pub to_node: usize,
    pub to_input: usize,
}

#[derive(Debug)]
pub struct Graph {
    pub nodes: Vec<AnyNode>,
    pub connections: Vec<Connection>,
}
