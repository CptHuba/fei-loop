use crate::node::{
    InputKind, InputPort, Inputs, Node, NodeDescriptor, OutputPort, Outputs, StepContext,
};
use crate::signal::{Signal, SignalType};

/// Takes a `Vec3` apart into its three components. No parameters, no state.
#[derive(Debug, Default)]
pub struct Split;

impl Split {
    // PORTS:
    pub const IN_SIGNAL: usize = 0;
    pub const OUT_X: usize = 0;
    pub const OUT_Y: usize = 1;
    pub const OUT_Z: usize = 2;

    pub fn new() -> Self {
        Self
    }
}

impl Node for Split {
    fn compute_outputs(&self, inputs: &Inputs, _ctx: &StepContext, outputs: &mut Outputs) {
        let input = inputs.vec3(Self::IN_SIGNAL);
        outputs.set(Self::OUT_X, Signal::Scalar(input.x));
        outputs.set(Self::OUT_Y, Signal::Scalar(input.y));
        outputs.set(Self::OUT_Z, Signal::Scalar(input.z));
    }

    fn describe() -> NodeDescriptor {
        NodeDescriptor {
            type_name: "Split",
            inputs: &[InputPort {
                name: "signal",
                signal_type: SignalType::Vec3,
                kind: InputKind::One,
                feedthrough: true,
            }],
            outputs: &[
                OutputPort {
                    name: "x",
                    signal_type: SignalType::Scalar,
                },
                OutputPort {
                    name: "y",
                    signal_type: SignalType::Scalar,
                },
                OutputPort {
                    name: "z",
                    signal_type: SignalType::Scalar,
                },
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Vec3;

    #[test]
    fn port_constants_match_descriptor() {
        let d = Split::describe();

        assert_eq!(d.inputs.len(), 1);
        assert_eq!(d.outputs.len(), 3);

        assert_eq!(d.inputs[Split::IN_SIGNAL].name, "signal");
        assert_eq!(d.outputs[Split::OUT_X].name, "x");
        assert_eq!(d.outputs[Split::OUT_Y].name, "y");
        assert_eq!(d.outputs[Split::OUT_Z].name, "z");
    }

    #[test]
    fn takes_a_vector_and_gives_scalars() {
        let d = Split::describe();

        assert_eq!(d.inputs[Split::IN_SIGNAL].signal_type, SignalType::Vec3);
        assert!(
            d.outputs
                .iter()
                .all(|port| port.signal_type == SignalType::Scalar)
        );
    }

    #[test]
    fn input_is_feedthrough() {
        assert!(Split::describe().inputs[Split::IN_SIGNAL].feedthrough);
    }

    #[test]
    fn each_output_gets_its_own_component() {
        let values = [Signal::Vec3(Vec3 {
            x: 1.0,
            y: -2.0,
            z: 3.0,
        })];
        let ctx = StepContext {
            step_index: 0,
            dt: 0.001,
        };
        let mut outputs = [Signal::Scalar(0.0); 3];

        Split::new().compute_outputs(
            &Inputs::new(&values, &[0, 1]),
            &ctx,
            &mut Outputs::new(&mut outputs),
        );

        assert_eq!(outputs[Split::OUT_X], Signal::Scalar(1.0));
        assert_eq!(outputs[Split::OUT_Y], Signal::Scalar(-2.0));
        assert_eq!(outputs[Split::OUT_Z], Signal::Scalar(3.0));
    }
}
