use crate::math::{Quaternion, Vec3};
use crate::node::{
    InputKind, InputPort, Inputs, Node, NodeDescriptor, OutputPort, Outputs, ParamChange,
    StepContext,
};
use crate::physics::GRAVITY;
use crate::signal::{Signal, SignalType};
use serde::{Deserialize, Serialize};
use std::f64::consts::FRAC_1_SQRT_2;

/// A quadcopter as a rigid body with four rotors in an X layout.
///
/// World axes are x forward, y left and z up. Position and velocity are in world axes, body
/// rates are in body axes, and the attitude rotates from body to world.
#[derive(Debug)]
pub struct Quadcopter {
    params: QuadcopterParams,
    state: QuadcopterState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuadcopterParams {
    /// In kg.
    pub mass: f64,
    /// Distance from the center to each rotor, in m.
    pub arm_length: f64,
    /// Moments of inertia about the body axes, in kg·m².
    pub inertia: Vec3,
    /// Thrust of one rotor per squared rotor speed, in N/(rad/s)².
    pub thrust_coefficient: f64,
    /// Yaw torque of one rotor per squared rotor speed, in N·m/(rad/s)².
    pub torque_coefficient: f64,
    /// In rad/s.
    pub max_rotor_speed: f64,
    /// Time constant with which the rotor speeds follow their commands, in s.
    pub motor_lag: f64,
    /// In world axes, in m.
    pub initial_position: Vec3,
}

/// A calm quadcopter that starts in the air. The values are plausible, not measured.
impl Default for QuadcopterParams {
    fn default() -> Self {
        Self {
            mass: 1.0,
            arm_length: 0.2,
            inertia: Vec3 {
                x: 0.01,
                y: 0.01,
                z: 0.02,
            },
            thrust_coefficient: 1e-5,
            torque_coefficient: 1.5e-7,
            max_rotor_speed: 1000.0,
            motor_lag: 0.05,
            initial_position: Vec3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
        }
    }
}

#[derive(Debug)]
struct QuadcopterState {
    /// In world axes, in m.
    position: Vec3,
    /// In world axes, in m/s.
    velocity: Vec3,
    /// Rotates from body to world axes.
    attitude: Quaternion,
    /// About the body axes, in rad/s.
    body_rates: Vec3,
    /// Actual speeds of motors 1 to 4 in rad/s, which lag behind the commands.
    rotor_speeds: [f64; 4],
}

/// Where a rotor sits and which way it turns the frame, as signs.
struct Rotor {
    x: f64,
    y: f64,
    yaw: f64,
}

/// Motors 1 to 4, counterclockwise from the front left as seen from above.
#[rustfmt::skip]
const ROTORS: [Rotor; 4] = [
    Rotor { x: 1.0, y: 1.0, yaw: 1.0 },
    Rotor { x: -1.0, y: 1.0, yaw: -1.0 },
    Rotor { x: -1.0, y: -1.0, yaw: 1.0 },
    Rotor { x: 1.0, y: -1.0, yaw: -1.0 },
];

impl Quadcopter {
    // PORTS:
    pub const IN_MOTOR_1: usize = 0;
    pub const IN_MOTOR_2: usize = 1;
    pub const IN_MOTOR_3: usize = 2;
    pub const IN_MOTOR_4: usize = 3;
    pub const OUT_POSITION: usize = 0;
    pub const OUT_VELOCITY: usize = 1;
    pub const OUT_ATTITUDE: usize = 2;
    pub const OUT_BODY_RATES: usize = 3;

    pub fn new(params: QuadcopterParams) -> Self {
        let state = Self::initial_state(&params);
        Quadcopter { params, state }
    }

    /// All parameters apply live, except that the initial position takes effect on the next
    /// reset, since the current motion is kept.
    pub fn set_params(&mut self, params: QuadcopterParams) -> ParamChange {
        self.params = params;
        ParamChange::Live
    }

    fn initial_state(params: &QuadcopterParams) -> QuadcopterState {
        // Start in balance, since stopped rotors would mean a drop at the start.
        let thrust_per_rotor = params.mass * GRAVITY / 4.0;
        let hover_speed = (thrust_per_rotor / params.thrust_coefficient).sqrt();

        QuadcopterState {
            position: params.initial_position,
            velocity: Vec3::ZERO,
            attitude: Quaternion::IDENTITY,
            body_rates: Vec3::ZERO,
            rotor_speeds: [hover_speed.min(params.max_rotor_speed); 4],
        }
    }

    /// Moves the rotor speeds towards their commands, which are limited to what is possible.
    fn update_rotors(&mut self, commands: [f64; 4], dt: f64) {
        let max_speed = self.params.max_rotor_speed.max(0.0);
        let alpha = dt / (self.params.motor_lag.max(0.0) + dt);
        for (speed, command) in self.state.rotor_speeds.iter_mut().zip(commands) {
            let target = command.max(0.0).min(max_speed);
            *speed += alpha * (target - *speed);
        }
    }

    /// Total thrust along body z, and the torque about the body axes.
    fn thrust_and_torque(&self) -> (f64, Vec3) {
        let params = &self.params;
        // In an X layout the arms point diagonally.
        let offset = params.arm_length * FRAC_1_SQRT_2;
        let mut total_thrust = 0.0;
        let mut torque = Vec3::ZERO;
        for (rotor, speed) in ROTORS.iter().zip(self.state.rotor_speeds) {
            let thrust = params.thrust_coefficient * speed * speed;
            total_thrust += thrust;
            torque += Vec3 {
                x: rotor.y * offset * thrust,
                y: -rotor.x * offset * thrust,
                z: rotor.yaw * params.torque_coefficient * speed * speed,
            };
        }
        (total_thrust, torque)
    }

    fn update_motion(&mut self, thrust: f64, dt: f64) {
        let up = Vec3 {
            x: 0.0,
            y: 0.0,
            z: 1.0,
        };
        let state = &mut self.state;
        let acceleration =
            state.attitude.rotate_vec(up) * (thrust / self.params.mass) - up * GRAVITY;
        state.velocity += acceleration * dt;
        state.position += state.velocity * dt;
    }

    fn update_rotation(&mut self, torque: Vec3, dt: f64) {
        let inertia = self.params.inertia;
        let inverse_inertia = Vec3 {
            x: 1.0 / inertia.x,
            y: 1.0 / inertia.y,
            z: 1.0 / inertia.z,
        };
        let state = &mut self.state;
        let gyroscopic = state
            .body_rates
            .cross(inertia.component_mul(state.body_rates));
        let acceleration = inverse_inertia.component_mul(torque - gyroscopic);
        state.body_rates += acceleration * dt;
        state.attitude = state.attitude.integrate_body_rates(state.body_rates, dt);
    }
}

impl Node for Quadcopter {
    fn compute_outputs(&self, _inputs: &Inputs, _ctx: &StepContext, outputs: &mut Outputs) {
        let state = &self.state;
        outputs.set(Self::OUT_POSITION, Signal::Vec3(state.position));
        outputs.set(Self::OUT_VELOCITY, Signal::Vec3(state.velocity));
        outputs.set(Self::OUT_ATTITUDE, Signal::Quaternion(state.attitude));
        outputs.set(Self::OUT_BODY_RATES, Signal::Vec3(state.body_rates));
    }

    fn update(&mut self, inputs: &Inputs, ctx: &StepContext) {
        let commands = [
            inputs.scalar(Self::IN_MOTOR_1),
            inputs.scalar(Self::IN_MOTOR_2),
            inputs.scalar(Self::IN_MOTOR_3),
            inputs.scalar(Self::IN_MOTOR_4),
        ];
        self.update_rotors(commands, ctx.dt);
        let (thrust, torque) = self.thrust_and_torque();
        self.update_motion(thrust, ctx.dt);
        self.update_rotation(torque, ctx.dt);
    }

    fn reset(&mut self) {
        self.state = Self::initial_state(&self.params);
    }

    fn describe() -> NodeDescriptor {
        NodeDescriptor {
            type_name: "Quadcopter",
            inputs: &[
                InputPort {
                    name: "motor_1",
                    signal_type: SignalType::Scalar,
                    kind: InputKind::One,
                    feedthrough: false,
                },
                InputPort {
                    name: "motor_2",
                    signal_type: SignalType::Scalar,
                    kind: InputKind::One,
                    feedthrough: false,
                },
                InputPort {
                    name: "motor_3",
                    signal_type: SignalType::Scalar,
                    kind: InputKind::One,
                    feedthrough: false,
                },
                InputPort {
                    name: "motor_4",
                    signal_type: SignalType::Scalar,
                    kind: InputKind::One,
                    feedthrough: false,
                },
            ],
            outputs: &[
                OutputPort {
                    name: "position",
                    signal_type: SignalType::Vec3,
                },
                OutputPort {
                    name: "velocity",
                    signal_type: SignalType::Vec3,
                },
                OutputPort {
                    name: "attitude",
                    signal_type: SignalType::Quaternion,
                },
                OutputPort {
                    name: "body_rates",
                    signal_type: SignalType::Vec3,
                },
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nodes::mixer::{Mixer, MixerParams};

    /// Starts away from the origin, with a different value on every axis.
    fn quadcopter() -> Quadcopter {
        Quadcopter::new(QuadcopterParams {
            initial_position: Vec3 {
                x: 1.0,
                y: -2.0,
                z: 3.0,
            },
            ..Default::default()
        })
    }

    fn outputs_of(quadcopter: &Quadcopter) -> [Signal; 4] {
        let commands = [Signal::Scalar(0.0); 4];
        let ctx = StepContext {
            step_index: 0,
            dt: 0.001,
        };
        let mut outputs = [Signal::Scalar(0.0); 4];
        quadcopter.compute_outputs(
            &Inputs::new(&commands, &[0, 1, 2, 3, 4]),
            &ctx,
            &mut Outputs::new(&mut outputs),
        );
        outputs
    }

    #[test]
    fn port_constants_match_descriptor() {
        let d = Quadcopter::describe();

        assert_eq!(d.inputs.len(), 4);
        assert_eq!(d.outputs.len(), 4);

        assert_eq!(d.inputs[Quadcopter::IN_MOTOR_1].name, "motor_1");
        assert_eq!(d.inputs[Quadcopter::IN_MOTOR_2].name, "motor_2");
        assert_eq!(d.inputs[Quadcopter::IN_MOTOR_3].name, "motor_3");
        assert_eq!(d.inputs[Quadcopter::IN_MOTOR_4].name, "motor_4");
        assert_eq!(d.outputs[Quadcopter::OUT_POSITION].name, "position");
        assert_eq!(d.outputs[Quadcopter::OUT_VELOCITY].name, "velocity");
        assert_eq!(d.outputs[Quadcopter::OUT_ATTITUDE].name, "attitude");
        assert_eq!(d.outputs[Quadcopter::OUT_BODY_RATES].name, "body_rates");
    }

    #[test]
    fn no_input_is_feedthrough() {
        let d = Quadcopter::describe();

        assert!(d.inputs.iter().all(|port| !port.feedthrough));
    }

    /// The declared types have to match what the node really writes.
    #[test]
    fn outputs_have_the_right_signal_types() {
        let declared = Quadcopter::describe()
            .outputs
            .iter()
            .map(|port| port.signal_type);
        let written = outputs_of(&quadcopter()).map(|signal| signal.signal_type());

        assert!(declared.eq(written));
    }

    #[test]
    fn starts_level_and_at_rest_at_the_initial_position() {
        let quadcopter = quadcopter();
        let outputs = outputs_of(&quadcopter);

        assert_eq!(
            outputs[Quadcopter::OUT_POSITION],
            Signal::Vec3(quadcopter.params.initial_position)
        );
        assert_eq!(outputs[Quadcopter::OUT_VELOCITY], Signal::Vec3(Vec3::ZERO));
        assert_eq!(
            outputs[Quadcopter::OUT_ATTITUDE],
            Signal::Quaternion(Quaternion::IDENTITY)
        );
        assert_eq!(
            outputs[Quadcopter::OUT_BODY_RATES],
            Signal::Vec3(Vec3::ZERO)
        );
    }

    #[test]
    fn rotors_start_with_enough_thrust_to_hover() {
        let Quadcopter { params, state } = quadcopter();

        let thrust: f64 = state
            .rotor_speeds
            .iter()
            .map(|speed| params.thrust_coefficient * speed * speed)
            .sum();

        assert!((thrust - params.mass * GRAVITY).abs() < 1e-9, "{thrust}");
    }

    #[test]
    fn too_heavy_to_hover_starts_at_the_maximum_speed() {
        let quadcopter = Quadcopter::new(QuadcopterParams {
            mass: 100.0,
            ..Default::default()
        });

        assert_eq!(quadcopter.state.rotor_speeds, [1000.0; 4]);
    }

    #[test]
    fn reset_returns_to_the_initial_state() {
        let mut quadcopter = quadcopter();
        let start = outputs_of(&quadcopter);
        let start_speeds = quadcopter.state.rotor_speeds;

        let moved = Vec3 {
            x: 4.0,
            y: 5.0,
            z: 6.0,
        };
        quadcopter.state = QuadcopterState {
            position: moved,
            velocity: moved,
            attitude: Quaternion::IDENTITY.integrate_body_rates(moved, 0.1),
            body_rates: moved,
            rotor_speeds: [0.0; 4],
        };
        let changed = outputs_of(&quadcopter);
        assert!(start.iter().zip(&changed).all(|(a, b)| a != b));

        quadcopter.reset();

        assert_eq!(outputs_of(&quadcopter), start);
        assert_eq!(quadcopter.state.rotor_speeds, start_speeds);
    }

    fn run(quadcopter: &mut Quadcopter, commands: [f64; 4], steps: u64, dt: f64) {
        let commands = commands.map(Signal::Scalar);
        for step_index in 0..steps {
            quadcopter.update(
                &Inputs::new(&commands, &[0, 1, 2, 3, 4]),
                &StepContext { step_index, dt },
            );
        }
    }

    fn assert_close(actual: Vec3, expected: Vec3, tolerance: f64) {
        assert!(
            (actual - expected).length() < tolerance,
            "expected {expected:?}, got {actual:?}"
        );
    }

    #[test]
    fn rotors_follow_their_commands_without_passing_them() {
        let mut quadcopter = quadcopter();
        let mut previous = quadcopter.state.rotor_speeds[0];

        for _ in 0..1000 {
            run(&mut quadcopter, [700.0; 4], 1, 0.001);
            let speed = quadcopter.state.rotor_speeds[0];
            assert!(speed >= previous && speed <= 700.0, "{speed}");
            previous = speed;
        }

        assert!((previous - 700.0).abs() < 1e-3, "{previous}");
    }

    #[test]
    fn rotors_cover_most_of_a_step_after_one_lag() {
        let mut quadcopter = quadcopter();
        quadcopter.state.rotor_speeds = [0.0; 4];

        run(&mut quadcopter, [700.0; 4], 500, 0.0001);

        let expected = 700.0 * (1.0 - (-1.0_f64).exp());
        let speed = quadcopter.state.rotor_speeds[0];
        assert!((speed - expected).abs() < 1.0, "{speed}");
    }

    #[test]
    fn commands_are_limited_to_possible_speeds() {
        let mut quadcopter = quadcopter();
        run(
            &mut quadcopter,
            [5000.0, -5000.0, 5000.0, -5000.0],
            5000,
            0.001,
        );

        for (speed, expected) in quadcopter
            .state
            .rotor_speeds
            .iter()
            .zip([1000.0, 0.0, 1000.0, 0.0])
        {
            assert!((speed - expected).abs() < 1e-6, "{speed}");
        }
    }

    #[test]
    fn hover_speed_stays_in_place() {
        let mut quadcopter = quadcopter();
        let start = quadcopter.state.position;
        let commands = quadcopter.state.rotor_speeds;

        run(&mut quadcopter, commands, 10_000, 0.001);

        assert_close(quadcopter.state.position, start, 1e-9);
        assert_eq!(quadcopter.state.attitude, Quaternion::IDENTITY);
    }

    #[test]
    fn stopped_rotors_give_free_fall() {
        // The integration is off by g·t·dt/2, so the tolerance shrinks with dt.
        for (steps, dt) in [(100, 0.01), (1000, 0.001), (10_000, 0.0001)] {
            let mut quadcopter = quadcopter();
            quadcopter.state.rotor_speeds = [0.0; 4];
            let mut expected = quadcopter.state.position;
            expected.z -= 0.5 * GRAVITY;

            run(&mut quadcopter, [0.0; 4], steps, dt);

            assert_close(
                quadcopter.state.position,
                expected,
                0.5 * GRAVITY * dt + 1e-9,
            );
        }
    }

    #[test]
    fn faster_motor_pairs_turn_the_right_way() {
        let hover = quadcopter().state.rotor_speeds[0];
        let fast = hover + 10.0;
        let slow = hover - 10.0;
        let cases = [
            ("roll right", [fast, fast, slow, slow], [1.0, 0.0, 0.0]),
            ("nose down", [slow, fast, fast, slow], [0.0, 1.0, 0.0]),
            ("turn left", [fast, slow, fast, slow], [0.0, 0.0, 1.0]),
        ];

        for (name, commands, signs) in cases {
            let mut quadcopter = quadcopter();
            run(&mut quadcopter, commands, 10, 0.001);
            let rates = quadcopter.state.body_rates;

            for (rate, sign) in [rates.x, rates.y, rates.z].into_iter().zip(signs) {
                if sign == 0.0 {
                    assert!(rate.abs() < 1e-12, "{name} {rates:?}");
                } else {
                    assert!(rate * sign > 1e-6, "{name} {rates:?}");
                }
            }
        }
    }

    #[test]
    fn rolling_right_drifts_right() {
        let mut quadcopter = quadcopter();
        let hover = quadcopter.state.rotor_speeds[0];
        quadcopter.state.attitude = Quaternion::IDENTITY.integrate_body_rates(
            Vec3 {
                x: 0.3,
                y: 0.0,
                z: 0.0,
            },
            1.0,
        );

        run(&mut quadcopter, [hover; 4], 1000, 0.001);

        // Level thrust g split by the tilt angle.
        let expected = Vec3 {
            x: 0.0,
            y: -GRAVITY * 0.3_f64.sin(),
            z: GRAVITY * (0.3_f64.cos() - 1.0),
        };
        assert_close(quadcopter.state.velocity, expected, 1e-9);
    }

    #[test]
    fn constant_yaw_torque_gives_the_expected_yaw_rate() {
        let mut quadcopter = quadcopter();
        let speeds = [600.0, 400.0, 600.0, 400.0];
        quadcopter.state.rotor_speeds = speeds;

        run(&mut quadcopter, speeds, 1000, 0.001);

        let torque = 2.0 * 1.5e-7 * (600.0_f64.powi(2) - 400.0_f64.powi(2));
        let expected = Vec3 {
            x: 0.0,
            y: 0.0,
            z: torque / 0.02,
        };
        assert_close(quadcopter.state.body_rates, expected, 1e-9);
    }

    #[test]
    fn roll_torque_uses_the_diagonal_arm() {
        let mut quadcopter = quadcopter();
        quadcopter.state.rotor_speeds = [600.0, 600.0, 400.0, 400.0];

        let (thrust, torque) = quadcopter.thrust_and_torque();

        // 3.6 N on each left rotor and 1.6 N on each right one, 0.2 / √2 m off the axis.
        let expected = Vec3 {
            x: 4.0 * 0.2 / 2.0_f64.sqrt(),
            y: 0.0,
            z: 0.0,
        };
        assert!((thrust - 10.4).abs() < 1e-9, "{thrust}");
        assert_close(torque, expected, 1e-9);
    }

    /// The mixer has its own table of signs, so this keeps the two in step.
    #[test]
    fn mixer_commands_give_the_wanted_thrust_and_torque() {
        let wanted = [9.81, 0.1, -0.2, 0.02];
        let ctx = StepContext {
            step_index: 0,
            dt: 0.001,
        };
        let mut speeds = [Signal::Scalar(0.0); 4];
        Mixer::new(MixerParams::default()).compute_outputs(
            &Inputs::new(&wanted.map(Signal::Scalar), &[0, 1, 2, 3, 4]),
            &ctx,
            &mut Outputs::new(&mut speeds),
        );
        let mut quadcopter = quadcopter();
        quadcopter.state.rotor_speeds = speeds.map(|speed| speed.scalar());

        let (thrust, torque) = quadcopter.thrust_and_torque();

        assert!((thrust - wanted[0]).abs() < 1e-9, "{thrust}");
        let expected = Vec3 {
            x: wanted[1],
            y: wanted[2],
            z: wanted[3],
        };
        assert_close(torque, expected, 1e-9);
    }

    #[test]
    fn free_rotation_keeps_the_angular_momentum() {
        let momentum = |quadcopter: &Quadcopter| {
            let state = &quadcopter.state;
            state
                .attitude
                .rotate_vec(quadcopter.params.inertia.component_mul(state.body_rates))
        };
        let mut quadcopter = quadcopter();
        quadcopter.state.rotor_speeds = [0.0; 4];
        quadcopter.state.body_rates = Vec3 {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        };
        let start = momentum(&quadcopter);

        run(&mut quadcopter, [0.0; 4], 10_000, 0.0001);

        assert_close(momentum(&quadcopter), start, 1e-3 * start.length());
    }
}
