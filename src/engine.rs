//! Steps a graph of nodes forward in time, one fixed dt at a time.
//!
//! Every step runs in two phases (ADR 0001): first all nodes compute their outputs,
//! then all nodes update their state.

use crate::node::ParamChange;
use crate::node::{Inputs, Outputs, StepContext};
use crate::nodes::{AnyNode, NodeSpec};
use crate::signal::Signal;
use crate::validator::VerifiedGraph;

pub struct Engine {
    /// All nodes in the graph. Everything else refers to them by index.
    nodes: Vec<AnyNode>,
    /// Outputs of all nodes in one buffer.
    signals: Vec<Signal>,
    /// Index in `signals` where each node's outputs start, plus the total output count at
    /// the end. Node `i`'s outputs are `output_offsets[i]..output_offsets[i + 1]`.
    /// E.g. Source (1 output) then Plant (2 outputs) gives `[0, 1, 3]`.
    output_offsets: Vec<usize>,
    /// For each node, the `signals` index of every wire into it, grouped by input port and in
    /// connection order within a port.
    input_sources: Vec<Vec<usize>>,
    /// For each node, where each input port starts in `input_sources[node]`, plus the total
    /// at the end. Same layout as `Inputs`. Fixed for the engine's lifetime.
    input_port_starts: Vec<Vec<usize>>,
    /// Execution order for the output phase.
    order: Vec<usize>,
    step_index: u64,
    dt: f64,
}

impl Engine {
    /// Takes a verified graph, the validator guarantees its validity
    pub fn new(verified_graph: VerifiedGraph, dt: f64) -> Self {
        let (graph, order) = verified_graph.into_parts();

        let mut output_offsets = Vec::with_capacity(graph.nodes.len() + 1);
        let mut total_outputs = 0;
        for node in &graph.nodes {
            output_offsets.push(total_outputs);
            total_outputs += node.describe().outputs.len();
        }
        output_offsets.push(total_outputs);

        let signals = vec![Signal::Scalar(0.0); total_outputs];

        // Bucket every wire by (node, input port), keeping connection order within a port.
        let mut wires: Vec<Vec<Vec<usize>>> = graph
            .nodes
            .iter()
            .map(|node| vec![Vec::new(); node.describe().inputs.len()])
            .collect();

        for conn in &graph.connections {
            wires[conn.to_node][conn.to_input]
                .push(output_offsets[conn.from_node] + conn.from_output);
        }

        // Flatten each node's buckets into one list plus port starts (the Inputs layout).
        let mut input_sources = Vec::with_capacity(wires.len());
        let mut input_port_starts = Vec::with_capacity(wires.len());
        for ports in wires {
            let mut sources = Vec::new();
            let mut starts = Vec::with_capacity(ports.len() + 1);
            for port in ports {
                starts.push(sources.len());
                sources.extend(port);
            }
            starts.push(sources.len());
            input_sources.push(sources);
            input_port_starts.push(starts);
        }

        Engine {
            nodes: graph.nodes,
            signals,
            output_offsets,
            input_sources,
            input_port_starts,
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
            let values = self.gather_inputs(i);
            let inputs = Inputs::new(&values, &self.input_port_starts[i]);
            let start = self.output_offsets[i];
            let end = self.output_offsets[i + 1];
            // Borrows different fields: input_port_starts (shared) and signals (mutable).
            let mut outputs = Outputs::new(&mut self.signals[start..end]);
            self.nodes[i].compute_outputs(&inputs, &ctx, &mut outputs);
        }

        // Update phase
        // signals doesn't change anymore here, so order doesn't matter.
        for i in 0..self.nodes.len() {
            let values = self.gather_inputs(i);
            let inputs = Inputs::new(&values, &self.input_port_starts[i]);
            self.nodes[i].update(&inputs, &ctx);
        }

        // Step
        self.step_index += 1;
    }

    /// Copies the current input values of node `i` out of `signals`, grouped by port.
    ///
    /// Both phases read inputs through here, so they always see the same values. Copying
    /// is needed because a node can't borrow `signals` as input and output at once.
    fn gather_inputs(&self, i: usize) -> Vec<Signal> {
        self.input_sources[i]
            .iter()
            .map(|&slot| self.signals[slot])
            .collect()
    }

    /// Changes the parameters of the node at position `node`, between steps.
    pub fn set_params(&mut self, node: usize, spec: &NodeSpec) -> ParamChange {
        self.nodes[node].set_params(spec)
    }

    /// Fixed time step in seconds.
    pub fn dt(&self) -> f64 {
        self.dt
    }

    /// Number of steps taken so far; also the index of the next step.
    pub fn step_index(&self) -> u64 {
        self.step_index
    }

    /// The whole signal table from the last step's output phase. Crate-only, since its layout
    /// (`output_offsets`) is an engine detail; outside code reads values through `output`.
    pub(crate) fn signals(&self) -> &[Signal] {
        &self.signals
    }

    /// Value of an output from the last step's output phase.
    pub fn output(&self, node: usize, port: usize) -> Signal {
        self.signals[self.signal_index(node, port)]
    }

    /// Position of output `port` of `node` in the signal table.
    pub(crate) fn signal_index(&self, node: usize, port: usize) -> usize {
        let start = self.output_offsets[node];
        debug_assert!(
            start + port < self.output_offsets[node + 1],
            "node {node} has no output port {port}"
        );
        start + port
    }
}
