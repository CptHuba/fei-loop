use crate::signal::Signal;

pub trait Node {
    fn compute_outputs(&self, inputs: &[Signal], ctx: &StepContext, outputs: &mut [Signal]);
    fn update(&mut self, inputs: &[Signal], ctx: &StepContext);
    fn reset(&mut self);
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
