use crate::node::{
    InputKind, InputPort, Inputs, Node, NodeDescriptor, OutputPort, Outputs, ParamChange,
    StepContext,
};
use crate::signal::{Signal, SignalType};
use serde::{Deserialize, Serialize};

/// PID controller
///
/// - I term: backward Euler, so the current error is integrated in the same step.
/// - D term: on the measurement, not the error, so setpoint steps cause no derivative kick.
///   Zero on the first step, since there is no previous measurement yet.
/// - Anti-windup: conditional integration. While the command is beyond a limit and the
///   integral term pushes further into it, the integral is not advanced.
#[derive(Debug)]
pub struct Pid {
    params: PidParams,
    state: PidState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PidParams {
    pub kp: f64,
    pub ki: f64,
    pub kd: f64,
    /// Command limits
    pub output_limits: Option<OutputLimits>,
}

/// Command limits with `min <= max`. Fields are private so that order is guaranteed:
/// `f64::clamp` panics on `min > max` or NaN.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "UncheckedLimits")]
pub struct OutputLimits {
    min: f64,
    max: f64,
}

/// Returned when limits are not ordered (`min > max`) or one of them is NaN.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InvalidLimits {
    pub min: f64,
    pub max: f64,
}

/// Limits as written in a file, before the ordering is checked.
#[derive(Deserialize)]
struct UncheckedLimits {
    min: f64,
    max: f64,
}

impl TryFrom<UncheckedLimits> for OutputLimits {
    type Error = InvalidLimits;

    /// Loading goes through the same check as `OutputLimits::new`, so a file can't bypass it.
    fn try_from(limits: UncheckedLimits) -> Result<Self, Self::Error> {
        OutputLimits::new(limits.min, limits.max)
    }
}

impl std::fmt::Display for InvalidLimits {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "output limits must have min <= max, got {} and {}",
            self.min, self.max
        )
    }
}

impl OutputLimits {
    pub fn new(min: f64, max: f64) -> Result<Self, InvalidLimits> {
        if min.is_nan() || max.is_nan() || min > max {
            return Err(InvalidLimits { min, max });
        }
        Ok(OutputLimits { min, max })
    }

    pub fn min(&self) -> f64 {
        self.min
    }

    pub fn max(&self) -> f64 {
        self.max
    }
}

#[derive(Debug)]
struct PidState {
    integral: f64,
    previous_measurement: Option<f64>,
}

impl Pid {
    // PORTS:
    pub const IN_SETPOINT: usize = 0;
    pub const IN_MEASUREMENT: usize = 1;
    pub const OUT_COMMAND: usize = 0;
    pub const OUT_ERROR: usize = 1;

    pub fn new(params: PidParams) -> Self {
        Pid {
            params,
            state: Self::initial_state(),
        }
    }

    /// All parameters apply live. The integral and previous measurement are kept, so a gain
    /// change doesn't restart the controller.
    pub fn set_params(&mut self, params: PidParams) -> ParamChange {
        self.params = params;
        ParamChange::Live
    }

    fn initial_state() -> PidState {
        PidState {
            integral: 0.0,
            previous_measurement: None,
        }
    }

    /// Computes one step without changing anything. The output phase uses the command and
    /// error; the update phase stores the next integral. Both call this with the same inputs,
    /// so the stored integral is exactly the one the command was based on.
    fn evaluate(&self, setpoint: f64, measurement: f64, dt: f64) -> Evaluation {
        let PidParams { kp, ki, kd, .. } = self.params;
        let error = setpoint - measurement;
        let candidate_integral = self.state.integral + error * dt;

        let derivative = match self.state.previous_measurement {
            Some(previous) => -(measurement - previous) / dt,
            None => 0.0,
        };

        let unclamped = kp * error + ki * candidate_integral + kd * derivative;

        let Some(limits) = self.params.output_limits else {
            return Evaluation {
                command: unclamped,
                error,
                next_integral: candidate_integral,
            };
        };

        // The integral term pushes in the direction of ki * error. Freeze the integral while
        // that pushes the command further beyond the limit it is already past.
        let push = ki * error;
        let winding_up =
            (unclamped > limits.max && push > 0.0) || (unclamped < limits.min && push < 0.0);

        Evaluation {
            command: unclamped.clamp(limits.min, limits.max),
            error,
            next_integral: if winding_up {
                self.state.integral
            } else {
                candidate_integral
            },
        }
    }
}

/// Result of one `evaluate` call.
struct Evaluation {
    command: f64,
    error: f64,
    next_integral: f64,
}

impl Node for Pid {
    fn compute_outputs(&self, inputs: &Inputs, ctx: &StepContext, outputs: &mut Outputs) {
        let Signal::Scalar(setpoint) = inputs.one(Self::IN_SETPOINT);
        let Signal::Scalar(measurement) = inputs.one(Self::IN_MEASUREMENT);

        let evaluation = self.evaluate(setpoint, measurement, ctx.dt);

        outputs.set(Self::OUT_COMMAND, Signal::Scalar(evaluation.command));
        outputs.set(Self::OUT_ERROR, Signal::Scalar(evaluation.error));
    }

    fn update(&mut self, inputs: &Inputs, ctx: &StepContext) {
        let Signal::Scalar(setpoint) = inputs.one(Self::IN_SETPOINT);
        let Signal::Scalar(measurement) = inputs.one(Self::IN_MEASUREMENT);

        // Same pure computation as the output phase, so the integral stored here is exactly
        // the one the command was based on.
        let evaluation = self.evaluate(setpoint, measurement, ctx.dt);

        self.state.integral = evaluation.next_integral;
        self.state.previous_measurement = Some(measurement);
    }

    fn reset(&mut self) {
        self.state = Self::initial_state();
    }

    fn describe() -> NodeDescriptor {
        NodeDescriptor {
            type_name: "PID",
            inputs: &[
                InputPort {
                    name: "setpoint",
                    signal_type: SignalType::Scalar,
                    kind: InputKind::One,
                    feedthrough: true,
                },
                InputPort {
                    name: "measurement",
                    signal_type: SignalType::Scalar,
                    kind: InputKind::One,
                    feedthrough: true,
                },
            ],
            outputs: &[
                OutputPort {
                    name: "command",
                    signal_type: SignalType::Scalar,
                },
                OutputPort {
                    name: "error",
                    signal_type: SignalType::Scalar,
                },
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 0.1;

    fn pid(kp: f64, ki: f64, kd: f64) -> Pid {
        Pid::new(PidParams {
            kp,
            ki,
            kd,
            output_limits: None,
        })
    }

    fn limited(kp: f64, ki: f64, kd: f64, min: f64, max: f64) -> Pid {
        Pid::new(PidParams {
            kp,
            ki,
            kd,
            output_limits: Some(OutputLimits::new(min, max).expect("test limits are ordered")),
        })
    }

    /// One full engine step for the PID alone: output phase, then update phase, with the
    /// same inputs (ADR 0001). Returns (command, error) from the output phase.
    fn step(pid: &mut Pid, step_index: u64, setpoint: f64, measurement: f64) -> (f64, f64) {
        let values = [Signal::Scalar(setpoint), Signal::Scalar(measurement)];
        let inputs = Inputs::new(&values, &[0, 1, 2]);
        let ctx = StepContext { step_index, dt: DT };

        let mut outputs = [Signal::Scalar(0.0); 2];
        pid.compute_outputs(&inputs, &ctx, &mut Outputs::new(&mut outputs));
        pid.update(&inputs, &ctx);

        let Signal::Scalar(command) = outputs[Pid::OUT_COMMAND];
        let Signal::Scalar(error) = outputs[Pid::OUT_ERROR];
        (command, error)
    }

    fn assert_close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-12,
            "actual = {actual}, expected = {expected}"
        );
    }

    #[test]
    fn port_constants_match_descriptor() {
        let d = Pid::describe();

        assert_eq!(d.inputs.len(), 2);
        assert_eq!(d.outputs.len(), 2);
        assert_eq!(d.inputs[Pid::IN_SETPOINT].name, "setpoint");
        assert_eq!(d.inputs[Pid::IN_MEASUREMENT].name, "measurement");
        assert_eq!(d.outputs[Pid::OUT_COMMAND].name, "command");
        assert_eq!(d.outputs[Pid::OUT_ERROR].name, "error");
    }

    #[test]
    fn both_inputs_take_one_wire() {
        let d = Pid::describe();

        assert_eq!(d.inputs[Pid::IN_SETPOINT].kind, InputKind::One);
        assert_eq!(d.inputs[Pid::IN_MEASUREMENT].kind, InputKind::One);
    }

    #[test]
    fn all_inputs_are_feedthrough() {
        // The P term uses the current error, so both inputs affect the output in the same
        // step. A wrong declaration breaks ordering and loop detection silently.
        let d = Pid::describe();

        assert!(d.inputs[Pid::IN_SETPOINT].feedthrough);
        assert!(d.inputs[Pid::IN_MEASUREMENT].feedthrough);
    }

    #[test]
    fn error_output_is_setpoint_minus_measurement() {
        let (_, error) = step(&mut pid(0.0, 0.0, 0.0), 0, 1.0, 0.25);

        assert_close(error, 0.75);
    }

    #[test]
    fn proportional_term_scales_the_error() {
        let (command, _) = step(&mut pid(2.0, 0.0, 0.0), 0, 1.0, 0.25);

        assert_close(command, 1.5);
    }

    #[test]
    fn integral_includes_the_current_error() {
        // Backward Euler: the first step already integrates its own error.
        // Error 1, dt 0.1: command 0.1, then 0.2, then 0.3.
        let mut pid = pid(0.0, 1.0, 0.0);

        assert_close(step(&mut pid, 0, 1.0, 0.0).0, 0.1);
        assert_close(step(&mut pid, 1, 1.0, 0.0).0, 0.2);
        assert_close(step(&mut pid, 2, 1.0, 0.0).0, 0.3);
    }

    #[test]
    fn derivative_is_zero_on_the_first_step() {
        // There is no previous measurement yet, so no derivative, even though the
        // measurement starts away from 0.
        let (command, _) = step(&mut pid(0.0, 0.0, 1.0), 0, 0.0, 0.3);

        assert_close(command, 0.0);
    }

    #[test]
    fn derivative_opposes_a_rising_measurement() {
        // Measurement 0.3 then 0.5 over dt 0.1: D = -kd * (0.5 - 0.3) / 0.1 = -2.
        let mut pid = pid(0.0, 0.0, 1.0);
        step(&mut pid, 0, 0.0, 0.3);

        let (command, _) = step(&mut pid, 1, 0.0, 0.5);

        assert_close(command, -2.0);
    }

    #[test]
    fn setpoint_step_gives_no_derivative_kick() {
        // Only the setpoint jumps; the measurement is constant, so the D term stays 0.
        let mut pid = pid(0.0, 0.0, 1.0);
        step(&mut pid, 0, 0.0, 0.0);

        let (command, _) = step(&mut pid, 1, 1.0, 0.0);

        assert_close(command, 0.0);
    }

    #[test]
    fn reset_clears_integral_and_previous_measurement() {
        // Build up an integral and a previous measurement (last one seen: 4).
        let mut pid = pid(0.0, 1.0, 1.0);
        for k in 0..5 {
            step(&mut pid, k, 1.0, k as f64);
        }

        pid.reset();

        // Behaves like a fresh PID. the integral restarts from 0 (0 + 1 * 0.1), and D is 0
        // because there is no previous measurement, even though 7 is far from the old 4.
        let (command, _) = step(&mut pid, 5, 8.0, 7.0);
        assert_close(command, 0.1);
    }

    #[test]
    fn command_is_clamped_to_the_limits() {
        assert_close(
            step(&mut limited(10.0, 0.0, 0.0, -1.0, 1.0), 0, 1.0, 0.0).0,
            1.0,
        );
        assert_close(
            step(&mut limited(10.0, 0.0, 0.0, -1.0, 1.0), 0, -1.0, 0.0).0,
            -1.0,
        );
    }

    #[test]
    fn integral_stops_growing_while_saturated() {
        // ki 1, error 1, dt 0.1. The integral reaches 0.5 = max after 5 steps. Without
        // anti-windup it would keep growing to 2.0 over 20 steps, and one step of error -1
        // would leave the command stuck at the limit. With conditional integration it stays
        // at 0.5, so the first reversed step already leaves the limit: 0.5 - 0.1 = 0.4.
        let mut pid = limited(0.0, 1.0, 0.0, -0.5, 0.5);
        for k in 0..20 {
            step(&mut pid, k, 1.0, 0.0);
        }

        let (command, _) = step(&mut pid, 20, -1.0, 0.0);

        assert_close(command, 0.4);
    }

    #[test]
    fn anti_windup_also_works_with_negative_integral_gain() {
        // Same as above, mirrored. ki -1 with error -1 pushes the command up (ki * error > 0).
        // The integral term saturates after 5 steps and must freeze there, so one step of
        // error +1 brings the command to -1 * (-0.5 + 0.1) = 0.4 instead of staying at 0.5.
        let mut pid = limited(0.0, -1.0, 0.0, -0.5, 0.5);
        for k in 0..20 {
            step(&mut pid, k, -1.0, 0.0);
        }

        let (command, _) = step(&mut pid, 20, 1.0, 0.0);

        assert_close(command, 0.4);
    }

    #[test]
    fn limits_must_be_ordered() {
        assert!(OutputLimits::new(-1.0, 1.0).is_ok());
        assert!(OutputLimits::new(0.5, 0.5).is_ok());
        assert!(OutputLimits::new(1.0, -1.0).is_err());
        assert!(OutputLimits::new(f64::NAN, 1.0).is_err());
    }

    // ---- Live parameter changes ----

    #[test]
    fn gain_change_keeps_the_integral() {
        // After 3 steps of error 1 the integral is 0.3. Doubling ki live continues from it:
        // the next command is 2 * (0.3 + 0.1) = 0.8, not a restart from 0.
        let mut pid = pid(0.0, 1.0, 0.0);
        for k in 0..3 {
            step(&mut pid, k, 1.0, 0.0);
        }

        let change = pid.set_params(PidParams {
            kp: 0.0,
            ki: 2.0,
            kd: 0.0,
            output_limits: None,
        });

        assert_eq!(change, ParamChange::Live);
        assert_close(step(&mut pid, 3, 1.0, 0.0).0, 0.8);
    }
}
