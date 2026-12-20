use crate::node::{
    InputKind, InputPort, Inputs, Node, NodeDescriptor, OutputPort, Outputs, StepContext,
};
use crate::signal::{Signal, SignalType};

/// Adds the signals on `plus` and subtracts those on `minus`. No parameters, no state.
#[derive(Debug, Default)]
pub struct Sum;

impl Sum {
    // PORTS:
    pub const IN_PLUS: usize = 0;
    pub const IN_MINUS: usize = 1;
    pub const OUT_SUM: usize = 0;

    pub fn new() -> Self {
        Self
    }
}

/// Sum of scalar signals.
fn total(signals: &[Signal]) -> f64 {
    signals.iter().map(|&Signal::Scalar(v)| v).sum()
}

impl Node for Sum {
    fn compute_outputs(&self, inputs: &Inputs, _ctx: &StepContext, outputs: &mut Outputs) {
        let sum = total(inputs.port(Self::IN_PLUS)) - total(inputs.port(Self::IN_MINUS));
        outputs.set(Self::OUT_SUM, Signal::Scalar(sum));
    }

    fn describe() -> NodeDescriptor {
        NodeDescriptor {
            type_name: "Sum",
            inputs: &[
                InputPort {
                    name: "plus",
                    signal_type: SignalType::Scalar,
                    kind: InputKind::OneOrMore,
                    feedthrough: true,
                },
                InputPort {
                    name: "minus",
                    signal_type: SignalType::Scalar,
                    kind: InputKind::ZeroOrMore,
                    feedthrough: true,
                },
            ],
            outputs: &[OutputPort {
                name: "sum",
                signal_type: SignalType::Scalar,
            }],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs Sum once with `values` and the given port starts, returns the sum.
    fn sum_of(values: &[f64], port_starts: &[usize]) -> f64 {
        let signals: Vec<Signal> = values.iter().map(|&v| Signal::Scalar(v)).collect();
        let mut outputs = [Signal::Scalar(0.0)];
        let ctx = StepContext {
            step_index: 0,
            dt: 0.01,
        };
        Sum::new().compute_outputs(
            &Inputs::new(&signals, port_starts),
            &ctx,
            &mut Outputs::new(&mut outputs),
        );
        let Signal::Scalar(sum) = outputs[Sum::OUT_SUM];
        sum
    }

    #[test]
    fn port_constants_match_descriptor() {
        let d = Sum::describe();

        assert_eq!(d.inputs.len(), 2);
        assert_eq!(d.outputs.len(), 1);

        assert_eq!(d.inputs[Sum::IN_PLUS].name, "plus");
        assert_eq!(d.inputs[Sum::IN_MINUS].name, "minus");
        assert_eq!(d.outputs[Sum::OUT_SUM].name, "sum");
    }

    #[test]
    fn plus_needs_a_wire_and_minus_may_be_empty() {
        let d = Sum::describe();

        assert_eq!(d.inputs[Sum::IN_PLUS].kind, InputKind::OneOrMore);
        assert_eq!(d.inputs[Sum::IN_MINUS].kind, InputKind::ZeroOrMore);
    }

    #[test]
    fn all_inputs_are_feedthrough() {
        // A wrong declaration here silently breaks execution order and loop detection
        let d = Sum::describe();

        assert!(d.inputs[Sum::IN_PLUS].feedthrough);
        assert!(d.inputs[Sum::IN_MINUS].feedthrough);
    }

    #[test]
    fn adds_plus_wires_with_empty_minus() {
        // plus = [5, 3], minus = []
        assert_eq!(sum_of(&[5.0, 3.0], &[0, 2, 2]), 8.0);
    }

    #[test]
    fn subtracts_minus_wires() {
        // plus = [5, 3], minus = [2]
        assert_eq!(sum_of(&[5.0, 3.0, 2.0], &[0, 2, 3]), 6.0);
    }
}
