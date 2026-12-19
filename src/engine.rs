//! Steps a graph of nodes forward in time, one fixed dt at a time.
//!
//! Every step runs in two phases (ADR 0001): first all nodes compute their outputs,
//! then all nodes update their state.

use crate::node::StepContext;
use crate::nodes::AnyNode;
use crate::signal::Signal;

/// Wires an output port of one node to an input port of another.
/// Nodes are referred to by their index in the engine's node list.
pub struct Connection {
    pub from_node: usize,
    pub from_output: usize,
    pub to_node: usize,
    pub to_input: usize,
}

pub struct Engine {
    /// All nodes in the graph. Everything else refers to them by index.
    nodes: Vec<AnyNode>,
    /// Outputs of all nodes in one buffer.
    signals: Vec<Signal>,
    /// Index in `signals` where each node's outputs start, plus the total output count at
    /// the end. Node `i`'s outputs are `output_offsets[i]..output_offsets[i + 1]`.
    /// E.g. Source (1 output) then Plant (2 outputs) gives `[0, 1, 3]`.
    output_offsets: Vec<usize>,
    /// For each node, the `signals` index each of its inputs reads from.
    input_sources: Vec<Vec<usize>>,
    /// Execution order for the output phase.
    order: Vec<usize>,
    step_index: u64,
    dt: f64,
}

impl Engine {
    /// Expects a valid graph: every input connected and no algebraic loops.
    /// Nothing checks this yet, the validator will.
    pub fn new(nodes: Vec<AnyNode>, connections: &[Connection], dt: f64) -> Self {
        let mut output_offsets = Vec::with_capacity(nodes.len() + 1);
        let mut total_outputs = 0;
        for node in &nodes {
            output_offsets.push(total_outputs);
            total_outputs += node.describe().outputs.len();
        }
        output_offsets.push(total_outputs);

        let signals = vec![Signal::Scalar(0.0); total_outputs];

        // Unconnected inputs keep 0 and read signals[0].
        let mut input_sources: Vec<Vec<usize>> = nodes
            .iter()
            .map(|node| vec![0; node.describe().inputs.len()])
            .collect();

        for conn in connections {
            input_sources[conn.to_node][conn.to_input] =
                output_offsets[conn.from_node] + conn.from_output;
        }

        // Temporary evaluation order the validator will compute the real topological order later
        let order = (0..nodes.len()).collect();

        Engine {
            nodes,
            signals,
            output_offsets,
            input_sources,
            order,
            step_index: 0,
            dt,
        }
    }

    pub fn step(&mut self) {
        let ctx = StepContext {
            step_index: self.step_index,
            dt: self.dt,
        };

        // Output phase
        for &i in &self.order {
            let inputs = self.gather_inputs(i);
            let start = self.output_offsets[i];
            let end = self.output_offsets[i + 1];
            self.nodes[i].compute_outputs(&inputs, &ctx, &mut self.signals[start..end]);
        }

        // Update phase
        // signals doesn't change anymore here, so order doesn't matter.
        for i in 0..self.nodes.len() {
            let inputs = self.gather_inputs(i);
            self.nodes[i].update(&inputs, &ctx);
        }

        // Step
        self.step_index += 1;
    }

    /// Copies the current input values of node `i` out of `signals`.
    ///
    /// Both phases read inputs through here, so they always see the same values. Copying
    /// is needed because a node can't borrow `signals` as input and output at once.
    fn gather_inputs(&self, i: usize) -> Vec<Signal> {
        self.input_sources[i]
            .iter()
            .map(|&slot| self.signals[slot])
            .collect()
    }

    /// Value of an output from the last step's output phase.
    pub fn output(&self, node: usize, port: usize) -> Signal {
        self.signals[self.output_offsets[node] + port]
    }
}
