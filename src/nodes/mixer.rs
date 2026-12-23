use crate::node::{
    InputKind, InputPort, Inputs, Node, NodeDescriptor, OutputPort, Outputs, ParamChange,
    StepContext,
};
use crate::signal::{Signal, SignalType};
use serde::{Deserialize, Serialize};
use std::f64::consts::FRAC_1_SQRT_2;

/// Turns a wanted thrust and torque into four motor speeds, for rotors in an X layout.
#[derive(Debug)]
pub struct Mixer {
    params: MixerParams,
}

/// What the controller believes about the vehicle. It should match the vehicle's own values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MixerParams {
    /// Distance from the center to each rotor, in m.
    pub arm_length: f64,
    /// Thrust of one rotor per squared rotor speed, in N/(rad/s)².
    pub thrust_coefficient: f64,
    /// Yaw torque of one rotor per squared rotor speed, in N·m/(rad/s)².
    pub torque_coefficient: f64,
    /// In rad/s.
    pub max_rotor_speed: f64,
}

/// Fits the default quadcopter.
impl Default for MixerParams {
    fn default() -> Self {
        Self {
            arm_length: 0.2,
            thrust_coefficient: 1e-5,
            torque_coefficient: 1.5e-7,
            max_rotor_speed: 1000.0,
        }
    }
}

/// Signs of the roll, pitch and yaw torque that motors 1 to 4 cause.
const SIGNS: [[f64; 3]; 4] = [
    [1.0, -1.0, 1.0],
    [1.0, 1.0, -1.0],
    [-1.0, 1.0, 1.0],
    [-1.0, -1.0, -1.0],
];

impl Mixer {
    // PORTS:
    pub const IN_THRUST: usize = 0;
    pub const IN_ROLL_TORQUE: usize = 1;
    pub const IN_PITCH_TORQUE: usize = 2;
    pub const IN_YAW_TORQUE: usize = 3;
    pub const OUT_MOTOR_1: usize = 0;
    pub const OUT_MOTOR_2: usize = 1;
    pub const OUT_MOTOR_3: usize = 2;
    pub const OUT_MOTOR_4: usize = 3;

    pub fn new(params: MixerParams) -> Self {
        Mixer { params }
    }

    pub fn set_params(&mut self, params: MixerParams) -> ParamChange {
        self.params = params;
        ParamChange::Live
    }

    /// Motor speeds in rad/s. Each one is limited on its own, so torque is lost at the limits.
    fn motor_speeds(&self, thrust: f64, torque: [f64; 3]) -> [f64; 4] {
        let params = &self.params;
        // In an X layout the arms point diagonally.
        let offset = params.arm_length * FRAC_1_SQRT_2;
        let [roll, pitch, yaw] = torque;
        // Every part is the thrust that one rotor adds or removes.
        let roll_part = roll / (4.0 * offset);
        let pitch_part = pitch / (4.0 * offset);
        let yaw_part = yaw * params.thrust_coefficient / (4.0 * params.torque_coefficient);

        SIGNS.map(|[roll_sign, pitch_sign, yaw_sign]| {
            let rotor_thrust = thrust / 4.0
                + roll_sign * roll_part
                + pitch_sign * pitch_part
                + yaw_sign * yaw_part;
            // A rotor can't pull down, so stopping it is the closest it gets.
            let speed = (rotor_thrust.max(0.0) / params.thrust_coefficient).sqrt();
            speed.min(params.max_rotor_speed)
        })
    }
}

impl Node for Mixer {
    fn compute_outputs(&self, inputs: &Inputs, _ctx: &StepContext, outputs: &mut Outputs) {
        let speeds = self.motor_speeds(
            inputs.scalar(Self::IN_THRUST),
            [
                inputs.scalar(Self::IN_ROLL_TORQUE),
                inputs.scalar(Self::IN_PITCH_TORQUE),
                inputs.scalar(Self::IN_YAW_TORQUE),
            ],
        );
        outputs.set(Self::OUT_MOTOR_1, Signal::Scalar(speeds[0]));
        outputs.set(Self::OUT_MOTOR_2, Signal::Scalar(speeds[1]));
        outputs.set(Self::OUT_MOTOR_3, Signal::Scalar(speeds[2]));
        outputs.set(Self::OUT_MOTOR_4, Signal::Scalar(speeds[3]));
    }

    fn describe() -> NodeDescriptor {
        NodeDescriptor {
            type_name: "Mixer",
            inputs: &[
                InputPort {
                    name: "thrust",
                    signal_type: SignalType::Scalar,
                    kind: InputKind::One,
                    feedthrough: true,
                },
                InputPort {
                    name: "roll_torque",
                    signal_type: SignalType::Scalar,
                    kind: InputKind::One,
                    feedthrough: true,
                },
                InputPort {
                    name: "pitch_torque",
                    signal_type: SignalType::Scalar,
                    kind: InputKind::One,
                    feedthrough: true,
                },
                InputPort {
                    name: "yaw_torque",
                    signal_type: SignalType::Scalar,
                    kind: InputKind::One,
                    feedthrough: true,
                },
            ],
            outputs: &[
                OutputPort {
                    name: "motor_1",
                    signal_type: SignalType::Scalar,
                },
                OutputPort {
                    name: "motor_2",
                    signal_type: SignalType::Scalar,
                },
                OutputPort {
                    name: "motor_3",
                    signal_type: SignalType::Scalar,
                },
                OutputPort {
                    name: "motor_4",
                    signal_type: SignalType::Scalar,
                },
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the node once and returns the four motor speeds.
    fn mix(thrust: f64, roll: f64, pitch: f64, yaw: f64) -> [f64; 4] {
        let inputs = [thrust, roll, pitch, yaw].map(Signal::Scalar);
        let ctx = StepContext {
            step_index: 0,
            dt: 0.001,
        };
        let mut outputs = [Signal::Scalar(0.0); 4];
        Mixer::new(MixerParams::default()).compute_outputs(
            &Inputs::new(&inputs, &[0, 1, 2, 3, 4]),
            &ctx,
            &mut Outputs::new(&mut outputs),
        );
        outputs.map(|signal| signal.scalar())
    }

    #[test]
    fn port_constants_match_descriptor() {
        let d = Mixer::describe();

        assert_eq!(d.inputs.len(), 4);
        assert_eq!(d.outputs.len(), 4);

        assert_eq!(d.inputs[Mixer::IN_THRUST].name, "thrust");
        assert_eq!(d.inputs[Mixer::IN_ROLL_TORQUE].name, "roll_torque");
        assert_eq!(d.inputs[Mixer::IN_PITCH_TORQUE].name, "pitch_torque");
        assert_eq!(d.inputs[Mixer::IN_YAW_TORQUE].name, "yaw_torque");
        assert_eq!(d.outputs[Mixer::OUT_MOTOR_1].name, "motor_1");
        assert_eq!(d.outputs[Mixer::OUT_MOTOR_2].name, "motor_2");
        assert_eq!(d.outputs[Mixer::OUT_MOTOR_3].name, "motor_3");
        assert_eq!(d.outputs[Mixer::OUT_MOTOR_4].name, "motor_4");
    }

    #[test]
    fn every_input_is_feedthrough() {
        assert!(Mixer::describe().inputs.iter().all(|port| port.feedthrough));
    }

    #[test]
    fn thrust_alone_is_shared_equally() {
        // 2.5 N per rotor, which is 1e-5 · 500².
        for speed in mix(10.0, 0.0, 0.0, 0.0) {
            assert!((speed - 500.0).abs() < 1e-9, "{speed}");
        }
    }

    #[test]
    fn each_torque_speeds_up_the_right_pair() {
        let cases = [
            ("roll", mix(10.0, 0.1, 0.0, 0.0), [true, true, false, false]),
            (
                "pitch",
                mix(10.0, 0.0, 0.1, 0.0),
                [false, true, true, false],
            ),
            ("yaw", mix(10.0, 0.0, 0.0, 0.01), [true, false, true, false]),
        ];
        for (name, speeds, faster) in cases {
            assert_eq!(speeds.map(|speed| speed > 500.0), faster, "{name}");
        }
    }

    #[test]
    fn speeds_stay_within_the_limits() {
        assert_eq!(mix(1000.0, 0.0, 0.0, 0.0), [1000.0; 4]);
        assert_eq!(mix(-10.0, 0.0, 0.0, 0.0), [0.0; 4]);
        assert_eq!(mix(0.0, 100.0, 0.0, 0.0), [1000.0, 1000.0, 0.0, 0.0]);
    }
}
