use crate::node::{InputKind, InputPort, Node, NodeDescriptor, OutputPort, StepContext};
use crate::signal::{Signal, SignalType};

// A simple plant model that simulates a single degree of freedom rotational system with inertia and damping.

#[derive(Debug)]
pub struct Plant {
    params: PlantParams,
    state: PlantState,
}

#[derive(Debug)]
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

    fn initial_state(params: &PlantParams) -> PlantState {
        PlantState {
            angle: params.initial_angle,
            rate: params.initial_rate,
        }
    }
}

impl Node for Plant {
    fn compute_outputs(&self, _inputs: &[Signal], _ctx: &StepContext, outputs: &mut [Signal]) {
        outputs[Self::OUT_ANGLE] = Signal::Scalar(self.state.angle);
        outputs[Self::OUT_RATE] = Signal::Scalar(self.state.rate);
    }

    fn update(&mut self, inputs: &[Signal], ctx: &StepContext) {
        let Signal::Scalar(torque) = inputs[Self::IN_ACTUATOR];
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
                kind: InputKind::Required,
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
}
