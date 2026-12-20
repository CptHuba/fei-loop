use crate::node::{
    InputKind, InputPort, Inputs, Node, NodeDescriptor, OutputPort, Outputs, ParamChange,
    StepContext,
};
use crate::signal::{Signal, SignalType};
use serde::{Deserialize, Serialize};

/// Adds Gaussian noise to its input, simulating a messy sensor.
///
/// The next noise sample is kept as state, so computing outputs only reads it and the update
/// phase draws the following one. The same seed always gives the same noise sequence.
#[derive(Debug)]
pub struct Noise {
    params: NoiseParams,
    state: NoiseState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoiseParams {
    /// Standard deviation of the added noise. Negative values are treated as their magnitude.
    pub std_dev: f64,
    pub seed: u64,
}

#[derive(Debug)]
struct NoiseState {
    generator: SplitMix64,
    /// Standard normal sample used in the current step, scaled by `std_dev` when output.
    next: f64,
}

impl Noise {
    // PORTS:
    pub const IN_SIGNAL: usize = 0;
    pub const OUT_SIGNAL: usize = 0;

    pub fn new(params: NoiseParams) -> Self {
        let state = Self::initial_state(&params);
        Noise { params, state }
    }

    /// The standard deviation applies live. A new seed means a new sequence, which only a
    /// restart can give.
    pub fn set_params(&mut self, params: NoiseParams) -> ParamChange {
        if params.seed != self.params.seed {
            return ParamChange::NeedsRestart;
        }
        self.params = params;
        ParamChange::Live
    }

    fn initial_state(params: &NoiseParams) -> NoiseState {
        let mut generator = SplitMix64(params.seed);
        let next = generator.standard_normal();
        NoiseState { generator, next }
    }
}

impl Node for Noise {
    fn compute_outputs(&self, inputs: &Inputs, _ctx: &StepContext, outputs: &mut Outputs) {
        let Signal::Scalar(input) = inputs.one(Self::IN_SIGNAL);
        let noisy = input + self.params.std_dev.abs() * self.state.next;
        outputs.set(Self::OUT_SIGNAL, Signal::Scalar(noisy));
    }

    fn update(&mut self, _inputs: &Inputs, _ctx: &StepContext) {
        self.state.next = self.state.generator.standard_normal();
    }

    fn reset(&mut self) {
        self.state = Self::initial_state(&self.params);
    }

    fn describe() -> NodeDescriptor {
        NodeDescriptor {
            type_name: "Noise",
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

/// SplitMix64, a small, fast pseudo-random generator. Plenty for simulated sensor noise and
/// fully deterministic, which keeps runs reproducible without a dependency.
#[derive(Debug, Clone)]
struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in (0, 1], never 0, so the logarithm below is finite.
    fn uniform(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64 + 1.0) / (1u64 << 53) as f64
    }

    /// Standard normal sample with the Box-Muller transform.
    fn standard_normal(&mut self) -> f64 {
        let (u1, u2) = (self.uniform(), self.uniform());
        (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nodes::testing::run_single_port;

    fn noise(std_dev: f64, seed: u64) -> Noise {
        Noise::new(NoiseParams { std_dev, seed })
    }

    #[test]
    fn input_is_feedthrough() {
        assert!(Noise::describe().inputs[Noise::IN_SIGNAL].feedthrough);
    }

    #[test]
    fn zero_std_dev_passes_the_input_through() {
        let outputs = run_single_port(&mut noise(0.0, 1), &[1.0, 2.0, 3.0], 0.1);

        assert_eq!(outputs, vec![1.0, 2.0, 3.0]);
    }

    #[test]
    fn same_seed_gives_the_same_noise() {
        let inputs = [0.0; 50];
        let first = run_single_port(&mut noise(1.0, 42), &inputs, 0.1);
        let second = run_single_port(&mut noise(1.0, 42), &inputs, 0.1);
        let other = run_single_port(&mut noise(1.0, 43), &inputs, 0.1);

        assert_eq!(first, second);
        assert_ne!(first, other);
    }

    #[test]
    fn noise_has_the_requested_spread() {
        // Over many samples the mean is near 0 and the standard deviation near the parameter.
        let outputs = run_single_port(&mut noise(2.0, 7), &[0.0; 20_000], 0.01);
        let n = outputs.len() as f64;
        let mean = outputs.iter().sum::<f64>() / n;
        let std_dev = (outputs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n).sqrt();

        assert!(mean.abs() < 0.05, "mean = {mean}");
        assert!((std_dev - 2.0).abs() < 0.05, "std_dev = {std_dev}");
    }

    #[test]
    fn reset_restarts_the_sequence() {
        let mut node = noise(1.0, 3);
        let first = run_single_port(&mut node, &[0.0; 5], 0.1);

        node.reset();

        assert_eq!(run_single_port(&mut node, &[0.0; 5], 0.1), first);
    }

    #[test]
    fn changing_the_seed_needs_a_restart() {
        let mut node = noise(1.0, 1);

        assert_eq!(
            node.set_params(NoiseParams {
                std_dev: 1.0,
                seed: 2
            }),
            ParamChange::NeedsRestart
        );
        assert_eq!(
            node.set_params(NoiseParams {
                std_dev: 0.5,
                seed: 1
            }),
            ParamChange::Live
        );
    }
}
