use crate::math::Vec3;
use crate::signal::{Signal, SignalType};

pub trait Node {
    fn compute_outputs(&self, inputs: &Inputs, ctx: &StepContext, outputs: &mut Outputs);
    fn update(&mut self, _inputs: &Inputs, _ctx: &StepContext) {}
    fn reset(&mut self) {}
    fn describe() -> NodeDescriptor;
}

/// Read-only view of one node's input values for the current step, grouped by port.
pub struct Inputs<'a> {
    values: &'a [Signal],
    port_starts: &'a [usize],
}

impl<'a> Inputs<'a> {
    /// Built by the engine. Port `i`'s values are `values[port_starts[i]..port_starts[i + 1]]`,
    /// so `port_starts` has one entry per port plus the total at the end.
    pub(crate) fn new(values: &'a [Signal], port_starts: &'a [usize]) -> Self {
        debug_assert_eq!(port_starts.last(), Some(&values.len()));
        Inputs {
            values,
            port_starts,
        }
    }

    /// All values on port `i`, in connection order. Empty for a `ZeroOrMore` port with no
    /// wires.
    pub fn port(&self, i: usize) -> &'a [Signal] {
        &self.values[self.port_starts[i]..self.port_starts[i + 1]]
    }

    /// The value on port `i`. Only for `One` ports, which validation guarantees have exactly
    /// one value.
    pub fn one(&self, i: usize) -> Signal {
        let slice = self.port(i);
        debug_assert_eq!(
            slice.len(),
            1,
            "port {i} should have exactly one value, got {}",
            slice.len()
        );
        slice[0]
    }

    /// The value on port `i` as a scalar. Only for `One` ports that declare `Scalar`.
    #[track_caller]
    pub fn scalar(&self, i: usize) -> f64 {
        self.one(i).scalar()
    }

    /// The value on port `i` as a vector. Only for `One` ports that declare `Vec3`.
    #[track_caller]
    pub fn vec3(&self, i: usize) -> Vec3 {
        self.one(i).vec3()
    }
}

/// Write view of one node's outputs for the current step.
pub struct Outputs<'a> {
    values: &'a mut [Signal],
}

impl<'a> Outputs<'a> {
    /// Built by the engine over one node's output region of the signal table.
    pub(crate) fn new(values: &'a mut [Signal]) -> Self {
        Outputs { values }
    }

    /// Writes `signal` to output port `i`.
    pub fn set(&mut self, i: usize, signal: Signal) {
        self.values[i] = signal;
    }
}

#[derive(Debug)]
pub struct NodeDescriptor {
    pub type_name: &'static str,
    pub inputs: &'static [InputPort],
    pub outputs: &'static [OutputPort],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputKind {
    One,
    OneOrMore,
    ZeroOrMore,
}

#[derive(Debug)]
pub struct InputPort {
    pub name: &'static str,
    pub signal_type: SignalType,
    pub kind: InputKind,
    pub feedthrough: bool,
}

#[derive(Debug)]
pub struct OutputPort {
    pub name: &'static str,
    pub signal_type: SignalType,
}

/// What a parameter change needs to take effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamChange {
    /// Applied to the running node, which keeps its state.
    Live,
    /// The node was left unchanged. The graph must be rebuilt and start from its initial
    /// state for the change to take effect.
    NeedsRestart,
}

#[derive(Debug, Clone, Copy)]
pub struct StepContext {
    pub step_index: u64,
    pub dt: f64,
}

impl StepContext {
    pub fn time(&self) -> f64 {
        self.step_index as f64 * self.dt
    }
}
