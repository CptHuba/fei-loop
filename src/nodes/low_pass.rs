use crate::node::{
    InputKind, InputPort, Inputs, Node, NodeDescriptor, OutputPort, Outputs, ParamChange,
    StepContext,
};
use crate::signal::{Signal, SignalType};
use serde::{Deserialize, Serialize};

/// First-order low-pass filter, `y += α · (x − y)` with `α = dt / (τ + dt)`.
///
/// This is the backward-Euler form of `τ·y' + y = x`, so it is stable for every `τ ≥ 0` and
/// `dt > 0`, and `τ = 0` passes the input straight through. The first output equals the first
/// input, so the filter has no start-up jump from an arbitrary initial value.
#[derive(Debug)]
pub struct LowPass {
    params: LowPassParams,
    /// Last output, or `None` before the first step.
    state: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LowPassParams {
    /// Time constant in seconds. Negative values are treated as 0.
    pub time_constant: f64,
}

impl LowPass {
    // PORTS:
    pub const IN_SIGNAL: usize = 0;
    pub const OUT_SIGNAL: usize = 0;

    pub fn new(params: LowPassParams) -> Self {
        LowPass {
            params,
            state: None,
        }
    }

    /// Applies live. The filter continues from its current output.
    pub fn set_params(&mut self, params: LowPassParams) -> ParamChange {
        self.params = params;
        ParamChange::Live
    }

    fn filtered(&self, input: f64, dt: f64) -> f64 {
        match self.state {
            None => input,
            Some(previous) => {
                let tau = self.params.time_constant.max(0.0);
                let alpha = dt / (tau + dt);
                previous + alpha * (input - previous)
            }
        }
    }
}

impl Node for LowPass {
    fn compute_outputs(&self, inputs: &Inputs, ctx: &StepContext, outputs: &mut Outputs) {
        let Signal::Scalar(input) = inputs.one(Self::IN_SIGNAL);
        outputs.set(
            Self::OUT_SIGNAL,
            Signal::Scalar(self.filtered(input, ctx.dt)),
        );
    }

    fn update(&mut self, inputs: &Inputs, ctx: &StepContext) {
        let Signal::Scalar(input) = inputs.one(Self::IN_SIGNAL);
        self.state = Some(self.filtered(input, ctx.dt));
    }

    fn reset(&mut self) {
        self.state = None;
    }

    fn describe() -> NodeDescriptor {
        NodeDescriptor {
            type_name: "Low-pass",
            inputs: &[InputPort {
                name: "signal",
                signal_type: SignalType::Scalar,
                kind: InputKind::One,
                feedthrough: true,
            }],
            outputs: &[OutputPort {
                name: "signal",
                signal_type: SignalType::Scalar,
            }],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nodes::testing::run_single_port;

    fn low_pass(time_constant: f64) -> LowPass {
        LowPass::new(LowPassParams { time_constant })
    }

    #[test]
    fn input_is_feedthrough() {
        // The output depends on this step's input, so a loop through a Low-pass alone is
        // algebraic.
        assert!(LowPass::describe().inputs[LowPass::IN_SIGNAL].feedthrough);
    }

    #[test]
    fn first_output_is_the_first_input() {
        let outputs = run_single_port(&mut low_pass(1.0), &[3.0], 0.1);

        assert_eq!(outputs, vec![3.0]);
    }

    #[test]
    fn step_response_follows_the_discrete_solution() {
        // After the first sample (0) the input is 1. Each step closes the gap by α, so the
        // gap after n steps of input 1 is (1 - α)^n.
        let (tau, dt) = (0.5, 0.1);
        let alpha = dt / (tau + dt);
        let mut inputs = vec![0.0];
        inputs.extend([1.0; 20]);

        let outputs = run_single_port(&mut low_pass(tau), &inputs, dt);

        for (n, output) in outputs.iter().enumerate().skip(1) {
            let expected = 1.0 - (1.0 - alpha).powi(n as i32);
            assert!((output - expected).abs() < 1e-12, "step {n}: {output}");
        }
    }

    #[test]
    fn zero_time_constant_passes_through() {
        let outputs = run_single_port(&mut low_pass(0.0), &[0.0, 1.0, -2.0], 0.1);

        assert_eq!(outputs, vec![0.0, 1.0, -2.0]);
    }

    #[test]
    fn reset_forgets_the_previous_output() {
        let mut filter = low_pass(1.0);
        run_single_port(&mut filter, &[5.0, 5.0], 0.1);

        filter.reset();

        assert_eq!(run_single_port(&mut filter, &[-1.0], 0.1), vec![-1.0]);
    }
}
