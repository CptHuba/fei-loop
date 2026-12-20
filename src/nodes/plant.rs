use crate::node::{
    InputKind, InputPort, Inputs, Node, NodeDescriptor, OutputPort, Outputs, ParamChange,
    StepContext,
};
use crate::signal::{Signal, SignalType};
use serde::{Deserialize, Serialize};

// A simple plant model that simulates a single degree of freedom rotational system with inertia and damping.

#[derive(Debug)]
pub struct Plant {
    params: PlantParams,
    state: PlantState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlantParams {
    pub inertia: f64,
    pub damping: f64,
    pub initial_angle: f64,
    pub initial_rate: f64,
}

#[derive(Debug)]
struct PlantState {
    angle: f64,
    rate: f64,
}

impl Plant {
    // PORTS:
    pub const IN_ACTUATOR: usize = 0;
    pub const OUT_ANGLE: usize = 0;
    pub const OUT_RATE: usize = 1;

    pub fn new(params: PlantParams) -> Self {
        let state = Self::initial_state(&params);
        Plant { params, state }
    }

    /// Inertia and damping apply live. The initial angle and rate take effect on the next
    /// reset, since the current motion is kept.
    pub fn set_params(&mut self, params: PlantParams) -> ParamChange {
        self.params = params;
        ParamChange::Live
    }

    fn initial_state(params: &PlantParams) -> PlantState {
        PlantState {
            angle: params.initial_angle,
            rate: params.initial_rate,
        }
    }
}

impl Node for Plant {
    fn compute_outputs(&self, _inputs: &Inputs, _ctx: &StepContext, outputs: &mut Outputs) {
        outputs.set(Self::OUT_ANGLE, Signal::Scalar(self.state.angle));
        outputs.set(Self::OUT_RATE, Signal::Scalar(self.state.rate));
    }

    fn update(&mut self, inputs: &Inputs, ctx: &StepContext) {
        let Signal::Scalar(torque) = inputs.one(Self::IN_ACTUATOR);
        let acceleration = (torque - self.params.damping * self.state.rate) / self.params.inertia;
        self.state.rate += acceleration * ctx.dt;
        self.state.angle += self.state.rate * ctx.dt;
    }

    fn reset(&mut self) {
        self.state = Self::initial_state(&self.params);
    }

    fn describe() -> NodeDescriptor {
        NodeDescriptor {
            type_name: "Plant",
            inputs: &[InputPort {
                name: "actuator",
                signal_type: SignalType::Scalar,
                kind: InputKind::One,
                feedthrough: false,
            }],
            outputs: &[
                OutputPort {
                    name: "angle",
                    signal_type: SignalType::Scalar,
                },
                OutputPort {
                    name: "rate",
                    signal_type: SignalType::Scalar,
                },
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_constants_match_descriptor() {
        let d = Plant::describe();

        assert_eq!(d.inputs.len(), 1);
        assert_eq!(d.outputs.len(), 2);

        assert_eq!(d.inputs[Plant::IN_ACTUATOR].name, "actuator");
        assert_eq!(d.outputs[Plant::OUT_ANGLE].name, "angle");
        assert_eq!(d.outputs[Plant::OUT_RATE].name, "rate");
    }

    #[test]
    fn input_is_not_feedthrough() {
        let d = Plant::describe();

        assert!(!d.inputs[Plant::IN_ACTUATOR].feedthrough);
    }

    // ---- Integration against analytical solutions ----
    // (Moved from tests/plant_analytical.rs Inputs and Outputs can only be built inside the crate.)

    /// Inputs for the Plant's single port carrying `torque`.
    fn torque_input(torque: &[Signal; 1]) -> Inputs<'_> {
        Inputs::new(torque, &[0, 1])
    }

    /// Advances the plant `steps` times with a constant torque.
    fn run(plant: &mut Plant, steps: u64, dt: f64, torque: f64) {
        let torque = [Signal::Scalar(torque)];
        for step_index in 0..steps {
            let ctx = StepContext { step_index, dt };
            plant.update(&torque_input(&torque), &ctx);
        }
    }

    /// Reads the plant's outputs as (angle, rate) through the Node interface.
    fn read_outputs(plant: &Plant) -> (f64, f64) {
        let mut outputs = [Signal::Scalar(0.0); 2];
        let ctx = StepContext {
            step_index: 0,
            dt: 0.0,
        };
        plant.compute_outputs(
            &torque_input(&[Signal::Scalar(0.0)]),
            &ctx,
            &mut Outputs::new(&mut outputs),
        );

        let Signal::Scalar(angle) = outputs[Plant::OUT_ANGLE];
        let Signal::Scalar(rate) = outputs[Plant::OUT_RATE];
        (angle, rate)
    }

    fn final_angle(dt: f64, steps: u64, torque: f64, inertia: f64) -> f64 {
        let mut plant = Plant::new(PlantParams {
            inertia,
            damping: 0.0,
            initial_angle: 0.0,
            initial_rate: 0.0,
        });

        run(&mut plant, steps, dt, torque);

        let (angle, _rate) = read_outputs(&plant);
        angle
    }

    #[test]
    fn angle_match_semi_implicit_euler_exactly() {
        let torque = 2.0;
        let inertia = 4.0;

        let dt = 0.01;
        let steps = 100;
        let acceleration = torque / inertia;
        let t = dt * steps as f64;

        let expected = 0.5 * acceleration * t * t + 0.5 * acceleration * t * dt;

        let angle = final_angle(dt, steps, torque, inertia);

        assert!(
            (angle - expected).abs() < 1e-9,
            "angle = {angle}, expected = {expected}"
        );
    }

    #[test]
    fn error_halves_when_dt_halves() {
        let torque = 2.0;
        let inertia = 4.0;
        let acceleration = torque / inertia;
        let exact = 0.5 * acceleration * 1.0 * 1.0; // exact angle at t = 1 s

        // Compute the error with dt = 0.01, steps 100 for 1 s
        let angle_1 = final_angle(0.01, 100, torque, inertia);

        // Compute the error with dt = 0.005, steps 200 for 1 s
        let angle_2 = final_angle(0.005, 200, torque, inertia);

        let error_1 = (angle_1 - exact).abs();
        let error_2 = (angle_2 - exact).abs();

        // The ratio between error 1 and error 2 should be about 2, since halving dt should have the error halve.
        let ratio = error_1 / error_2;

        assert!(
            (ratio - 2.0).abs() < 0.1,
            "ratio = {ratio}, error_1 = {error_1}, error_2 = {error_2}"
        );
    }

    #[test]
    fn damping_decays_rate_exactly_as_discrete_solution() {
        // No torque, only damping: rate' = -(damping / inertia) * rate.
        // Each semi-implicit step multiplies the rate by (1 - damping * dt / inertia),
        // so after n steps: rate_n = rate_0 * (1 - damping * dt / inertia)^n.
        let inertia = 4.0;
        let damping = 2.0;
        let initial_rate = 1.0;
        let dt = 0.01;
        let steps = 100;

        let mut plant = Plant::new(PlantParams {
            inertia,
            damping,
            initial_angle: 0.0,
            initial_rate,
        });

        run(&mut plant, steps, dt, 0.0);
        let (_angle, rate) = read_outputs(&plant);

        let expected = initial_rate * (1.0 - damping * dt / inertia).powi(steps as i32);

        // A sign error in the damping term would make the rate grow instead of shrink.
        assert!(
            rate > 0.0 && rate < initial_rate,
            "rate should decay toward 0 without changing sign, got {rate}"
        );
        assert!(
            (rate - expected).abs() < 1e-9,
            "rate = {rate}, expected = {expected}"
        );
    }

    #[test]
    fn reset_restores_initial_state() {
        let initial_angle = 0.3;
        let initial_rate = -0.5;

        let mut plant = Plant::new(PlantParams {
            inertia: 4.0,
            damping: 1.0,
            initial_angle,
            initial_rate,
        });

        run(&mut plant, 50, 0.01, 2.0);
        assert_ne!(
            read_outputs(&plant),
            (initial_angle, initial_rate),
            "the run should have changed the state, otherwise this test proves nothing"
        );

        plant.reset();

        assert_eq!(read_outputs(&plant), (initial_angle, initial_rate));
    }
}
