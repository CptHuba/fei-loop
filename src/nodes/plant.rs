use crate::node::{Node, StepContext};
use crate::signal::Signal;

pub struct Plant {
    params: PlantParams,
    state: PlantState,
}

pub struct PlantParams {
    pub inertia: f64,
    pub damping: f64,
    pub initial_angle: f64,
    pub initial_rate: f64,
}

struct PlantState {
    angle: f64,
    rate: f64,
}

impl Plant {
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
        outputs[0] = Signal::Scalar(self.state.angle);
        outputs[1] = Signal::Scalar(self.state.rate);
    }

    fn update(&mut self, inputs: &[Signal], ctx: &StepContext) {
        let Signal::Scalar(torque) = inputs[0];
        let acceleration = (torque - self.params.damping * self.state.rate) / self.params.inertia;
        self.state.rate += acceleration * ctx.dt;
        self.state.angle += self.state.rate * ctx.dt;
    }

    fn reset(&mut self) {
        self.state = Self::initial_state(&self.params);
    }
}
