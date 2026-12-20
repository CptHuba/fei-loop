use std::collections::VecDeque;

use crate::node::{
    InputKind, InputPort, Inputs, Node, NodeDescriptor, OutputPort, Outputs, ParamChange,
    StepContext,
};
use crate::signal::{Signal, SignalType};
use serde::{Deserialize, Serialize};

/// Outputs its input from `steps` steps ago, and `initial` until then.
///
/// The input has no direct feedthrough, so a Delay breaks algebraic loops and can feed its
/// own input. It also models a sampling or transport delay.
#[derive(Debug)]
pub struct Delay {
    params: DelayParams,
    /// The last `steps` inputs, oldest first. Always exactly `steps` long.
    buffer: VecDeque<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DelayParams {
    /// Delay in steps. Values below 1 are treated as 1.
    pub steps: usize,
    /// Output before `steps` inputs have arrived.
    pub initial: f64,
}

impl Delay {
    // PORTS:
    pub const IN_SIGNAL: usize = 0;
    pub const OUT_SIGNAL: usize = 0;

    pub fn new(params: DelayParams) -> Self {
        let buffer = Self::initial_buffer(&params);
        Delay { params, buffer }
    }

    /// The initial value takes effect on the next reset. The number of steps sets the
    /// buffer length, so changing it needs a restart.
    pub fn set_params(&mut self, params: DelayParams) -> ParamChange {
        if params.steps != self.params.steps {
            return ParamChange::NeedsRestart;
        }
        self.params = params;
        ParamChange::Live
    }

    fn initial_buffer(params: &DelayParams) -> VecDeque<f64> {
        VecDeque::from(vec![params.initial; params.steps.max(1)])
    }
}

impl Node for Delay {
    fn compute_outputs(&self, _inputs: &Inputs, _ctx: &StepContext, outputs: &mut Outputs) {
        let oldest = *self
            .buffer
            .front()
            .expect("buffer holds at least one value");
        outputs.set(Self::OUT_SIGNAL, Signal::Scalar(oldest));
    }

    fn update(&mut self, inputs: &Inputs, _ctx: &StepContext) {
        let Signal::Scalar(input) = inputs.one(Self::IN_SIGNAL);
        self.buffer.pop_front();
        self.buffer.push_back(input);
    }

    fn reset(&mut self) {
        self.buffer = Self::initial_buffer(&self.params);
    }

    fn describe() -> NodeDescriptor {
        NodeDescriptor {
            type_name: "Delay",
            inputs: &[InputPort {
                name: "signal",
                signal_type: SignalType::Scalar,
                kind: InputKind::One,
                feedthrough: false,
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
    use crate::graph::{Connection, Graph};
    use crate::nodes::AnyNode;
    use crate::nodes::testing::run_single_port;
    use crate::validator::validate;

    fn delay(steps: usize, initial: f64) -> Delay {
        Delay::new(DelayParams { steps, initial })
    }

    #[test]
    fn input_is_not_feedthrough() {
        assert!(!Delay::describe().inputs[Delay::IN_SIGNAL].feedthrough);
    }

    #[test]
    fn outputs_the_input_from_steps_ago() {
        let outputs = run_single_port(&mut delay(2, -1.0), &[1.0, 2.0, 3.0, 4.0], 0.1);

        assert_eq!(outputs, vec![-1.0, -1.0, 1.0, 2.0]);
    }

    #[test]
    fn zero_steps_is_treated_as_one() {
        let outputs = run_single_port(&mut delay(0, 0.0), &[1.0, 2.0], 0.1);

        assert_eq!(outputs, vec![0.0, 1.0]);
    }

    #[test]
    fn reset_refills_with_the_initial_value() {
        let mut node = delay(1, 0.0);
        run_single_port(&mut node, &[5.0], 0.1);

        node.reset();

        assert_eq!(run_single_port(&mut node, &[9.0], 0.1), vec![0.0]);
    }

    #[test]
    fn delay_feeding_itself_is_a_valid_graph() {
        // Its input is not feedthrough, so the self-loop is not algebraic.
        let graph = Graph {
            nodes: vec![AnyNode::Delay(delay(1, 0.0))],
            connections: vec![Connection {
                from_node: 0,
                from_output: Delay::OUT_SIGNAL,
                to_node: 0,
                to_input: Delay::IN_SIGNAL,
            }],
        };

        assert!(validate(graph).is_ok());
    }

    #[test]
    fn changing_the_number_of_steps_needs_a_restart() {
        let mut node = delay(2, 0.0);

        assert_eq!(
            node.set_params(DelayParams {
                steps: 3,
                initial: 0.0
            }),
            ParamChange::NeedsRestart
        );
        // Left unchanged, so the old 2-step delay still applies.
        assert_eq!(
            run_single_port(&mut node, &[1.0, 2.0, 3.0], 0.1),
            vec![0.0, 0.0, 1.0]
        );
    }

    #[test]
    fn changing_the_initial_value_is_live() {
        let mut node = delay(1, 0.0);

        assert_eq!(
            node.set_params(DelayParams {
                steps: 1,
                initial: 5.0
            }),
            ParamChange::Live
        );
        node.reset();
        assert_eq!(run_single_port(&mut node, &[1.0], 0.1), vec![5.0]);
    }
}
