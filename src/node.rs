use crate::signal::{Signal, SignalType};

pub trait Node {
    fn compute_outputs(&self, inputs: &[Signal], ctx: &StepContext, outputs: &mut [Signal]);
    fn update(&mut self, _inputs: &[Signal], _ctx: &StepContext) {}
    fn reset(&mut self) {}
    fn describe() -> NodeDescriptor;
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
