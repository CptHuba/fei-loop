use crate::node::{Inputs, Node, NodeDescriptor, OutputPort, Outputs, ParamChange, StepContext};
use crate::signal::{Signal, SignalType};
use serde::{Deserialize, Serialize};

#[derive(Debug)]
pub struct Source {
    params: SourceParams,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SourceParams {
    Constant {
        value: f64,
    },
    Step {
        offset: f64,
        amplitude: f64,
        step_time: f64,
    },
    Sine {
        offset: f64,
        amplitude: f64,
        frequency_hz: f64,
    },
}

impl Source {
    // PORTS:
    pub const OUT_VALUE: usize = 0;

    pub fn new(params: SourceParams) -> Self {
        Source { params }
    }

    /// Applies live, including a change of mode, since a Source has no state.
    pub fn set_params(&mut self, params: SourceParams) -> ParamChange {
        self.params = params;
        ParamChange::Live
    }
}

impl Node for Source {
    fn compute_outputs(&self, _inputs: &Inputs, ctx: &StepContext, outputs: &mut Outputs) {
        match self.params {
            SourceParams::Constant { value } => {
                outputs.set(Self::OUT_VALUE, Signal::Scalar(value));
            }
            SourceParams::Step {
                offset,
                amplitude,
                step_time,
            } => {
                let value = if ctx.time() < step_time {
                    offset
                } else {
                    offset + amplitude
                };
                outputs.set(Self::OUT_VALUE, Signal::Scalar(value));
            }
            SourceParams::Sine {
                offset,
                amplitude,
                frequency_hz,
            } => {
                // No phase, since that would just add clutter to the ui later.
                let value = offset
                    + amplitude * f64::sin(2.0 * std::f64::consts::PI * frequency_hz * ctx.time());
                outputs.set(Self::OUT_VALUE, Signal::Scalar(value));
            }
        }
    }

    fn describe() -> NodeDescriptor {
        NodeDescriptor {
            type_name: "Source",
            inputs: &[],
            outputs: &[OutputPort {
                name: "value",
                signal_type: SignalType::Scalar,
            }],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Samples the source's output at time `step_index * dt`.
    fn value_at(source: &Source, step_index: u64, dt: f64) -> f64 {
        let mut outputs = [Signal::Scalar(0.0)];
        let mut output_view = Outputs::new(&mut outputs);
        let ctx = StepContext { step_index, dt };
        // No input ports, no values, and port_starts holds only the total (0).
        source.compute_outputs(&Inputs::new(&[], &[0]), &ctx, &mut output_view);
        // output_view is not used anymore, so its borrow has ended and outputs can be read.
        let Signal::Scalar(value) = outputs[Source::OUT_VALUE];
        value
    }

    #[test]
    fn descriptor_has_no_inputs_and_one_value_output() {
        let d = Source::describe();
        assert_eq!(d.inputs.len(), 0);
        assert_eq!(d.outputs.len(), 1);
        assert_eq!(d.outputs[Source::OUT_VALUE].name, "value");
    }

    #[test]
    fn constant_is_the_same_at_all_times() {
        let source = Source::new(SourceParams::Constant { value: 3.5 });
        for step_index in [0, 1, 10, 1000] {
            assert_eq!(value_at(&source, step_index, 0.01), 3.5);
        }
    }

    #[test]
    fn step_switches_at_step_time() {
        // dt = 1.0 keeps sample times exact: step_index 1 → t = 1.0, 2 → t = 2.0, ...
        let source = Source::new(SourceParams::Step {
            offset: 1.0,
            amplitude: 10.0,
            step_time: 2.0,
        });

        assert_eq!(value_at(&source, 1, 1.0), 1.0, "before step_time: offset");
        assert_eq!(
            value_at(&source, 2, 1.0),
            11.0,
            "exactly at step_time: already stepped (offset + amplitude)"
        );
        assert_eq!(value_at(&source, 3, 1.0), 11.0, "after step_time");
    }

    #[test]
    fn sine_follows_its_waveform_over_time() {
        // 0.5 Hz → period 2 s. With dt = 0.25: step 0 → t = 0, step 2 → t = 0.5 (quarter
        // period), step 4 → t = 1.0 (half period), step 6 → t = 1.5 (three quarters).
        let offset = 2.0;
        let amplitude = 3.0;
        let source = Source::new(SourceParams::Sine {
            offset,
            amplitude,
            frequency_hz: 0.5,
        });
        let dt = 0.25;

        let cases = [
            (0, offset, "t = 0"),
            (2, offset + amplitude, "quarter period: peak"),
            (4, offset, "half period: back to offset"),
            (6, offset - amplitude, "three quarters: trough"),
        ];

        for (step_index, expected, label) in cases {
            let value = value_at(&source, step_index, dt);
            assert!(
                (value - expected).abs() < 1e-12,
                "{label}: value = {value}, expected = {expected}"
            );
        }
    }
}
