//! Parameter fields shown inside a node in the editor.

use std::time::Duration;

use eframe::egui;

use fei_loop::document::NodeId;
use fei_loop::math::Vec3;
use fei_loop::nodes::NodeSpec;
use fei_loop::nodes::mixer::MixerParams;
use fei_loop::nodes::pid::OutputLimits;
use fei_loop::nodes::quadcopter::QuadcopterParams;
use fei_loop::nodes::source::SourceParams;

/// Draws editable fields for `spec` and changes it in place. Returns true if anything
/// changed, so the caller turns it into an edit. `id` keeps the widgets of different
/// nodes apart.
pub fn edit(ui: &mut egui::Ui, id: NodeId, spec: &mut NodeSpec) -> bool {
    let mut changed = false;
    egui::Grid::new(("params", id))
        .num_columns(2)
        .show(ui, |ui| {
            changed = match spec {
                NodeSpec::Source(params) => source(ui, id, params),
                NodeSpec::Pid(params) => {
                    let mut changed = number(ui, "Kp", &mut params.kp, 0.05);
                    changed |= number(ui, "Ki", &mut params.ki, 0.05);
                    changed |= number(ui, "Kd", &mut params.kd, 0.05);
                    changed | limits(ui, &mut params.output_limits)
                }
                NodeSpec::Plant(params) => {
                    let mut changed = positive(ui, "inertia", &mut params.inertia);
                    changed |= at_least_zero(ui, "damping", &mut params.damping);
                    changed |= number(ui, "initial angle", &mut params.initial_angle, 0.01);
                    changed | number(ui, "initial rate", &mut params.initial_rate, 0.01)
                }
                NodeSpec::Quadcopter(params) => quadcopter(ui, params),
                NodeSpec::Mixer(params) => mixer(ui, params),
                NodeSpec::LowPass(params) => {
                    at_least_zero(ui, "time constant [s]", &mut params.time_constant)
                }
                NodeSpec::Noise(params) => {
                    let changed = at_least_zero(ui, "std dev", &mut params.std_dev);
                    ui.label("seed");
                    changed | ui.add(egui::DragValue::new(&mut params.seed)).changed()
                }
                NodeSpec::Delay(params) => {
                    ui.label("steps");
                    let changed = ui
                        .add(egui::DragValue::new(&mut params.steps).range(1..=1000))
                        .changed();
                    ui.end_row();
                    changed | number(ui, "initial", &mut params.initial, 0.01)
                }
                NodeSpec::Viewer(params) => {
                    let mut seconds = params.window.as_secs_f64();
                    ui.label("window [s]");
                    let changed = ui
                        .add(egui::DragValue::new(&mut seconds).range(1.0..=120.0))
                        .changed();
                    params.window = Duration::from_secs_f64(seconds);
                    changed
                }
                NodeSpec::Sum | NodeSpec::Split => false,
            };
        });
    changed
}

/// Whether a node type has any parameters to show.
pub fn has_params(spec: &NodeSpec) -> bool {
    !matches!(spec, NodeSpec::Sum | NodeSpec::Split)
}

fn number(ui: &mut egui::Ui, label: &str, value: &mut f64, speed: f64) -> bool {
    ui.label(label);
    let changed = ui.add(egui::DragValue::new(value).speed(speed)).changed();
    ui.end_row();
    changed
}

fn at_least_zero(ui: &mut egui::Ui, label: &str, value: &mut f64) -> bool {
    ui.label(label);
    let changed = ui
        .add(
            egui::DragValue::new(value)
                .speed(0.01)
                .range(0.0..=f64::MAX),
        )
        .changed();
    ui.end_row();
    changed
}

/// Strictly positive, e.g. an inertia, which the Plant divides by.
fn positive(ui: &mut egui::Ui, label: &str, value: &mut f64) -> bool {
    ui.label(label);
    let changed = ui
        .add(
            egui::DragValue::new(value)
                .speed(0.01)
                .range(0.001..=f64::MAX),
        )
        .changed();
    ui.end_row();
    changed
}

/// A positive number that can be far below 0.001, shown like 1e-5.
fn coefficient(ui: &mut egui::Ui, label: &str, value: &mut f64) -> bool {
    ui.label(label);
    let speed = *value * 0.01;
    let changed = ui
        .add(
            egui::DragValue::new(value)
                .speed(speed)
                .range(1e-12..=f64::MAX)
                .custom_formatter(|value, _| format!("{value:e}"))
                .custom_parser(|text| text.trim().parse().ok()),
        )
        .changed();
    ui.end_row();
    changed
}

/// Three numbers side by side.
fn vector(ui: &mut egui::Ui, label: &str, value: &mut Vec3, speed: f64, min: f64) -> bool {
    ui.label(label);
    let mut changed = false;
    ui.horizontal(|ui| {
        for component in [&mut value.x, &mut value.y, &mut value.z] {
            let field = egui::DragValue::new(component)
                .speed(speed)
                .range(min..=f64::MAX);
            changed |= ui.add(field).changed();
        }
    });
    ui.end_row();
    changed
}

fn quadcopter(ui: &mut egui::Ui, params: &mut QuadcopterParams) -> bool {
    let mut changed = positive(ui, "mass [kg]", &mut params.mass);
    changed |= at_least_zero(ui, "arm length [m]", &mut params.arm_length);
    changed |= vector(ui, "inertia [kg·m²]", &mut params.inertia, 0.001, 0.0001);
    changed |= coefficient(ui, "thrust coeff.", &mut params.thrust_coefficient);
    changed |= coefficient(ui, "torque coeff.", &mut params.torque_coefficient);
    changed |= at_least_zero(ui, "max speed [rad/s]", &mut params.max_rotor_speed);
    changed |= at_least_zero(ui, "motor lag [s]", &mut params.motor_lag);
    changed
        | vector(
            ui,
            "start [m]",
            &mut params.initial_position,
            0.05,
            f64::MIN,
        )
}

fn mixer(ui: &mut egui::Ui, params: &mut MixerParams) -> bool {
    let mut changed = positive(ui, "arm length [m]", &mut params.arm_length);
    changed |= coefficient(ui, "thrust coeff.", &mut params.thrust_coefficient);
    changed |= coefficient(ui, "torque coeff.", &mut params.torque_coefficient);
    changed | at_least_zero(ui, "max speed [rad/s]", &mut params.max_rotor_speed)
}

fn source(ui: &mut egui::Ui, id: NodeId, params: &mut SourceParams) -> bool {
    let mut changed = mode(ui, id, params);
    match params {
        SourceParams::Constant { value } => {
            changed |= number(ui, "value", value, 0.01);
        }
        SourceParams::Step {
            offset,
            amplitude,
            step_time,
        } => {
            changed |= number(ui, "offset", offset, 0.01);
            changed |= number(ui, "amplitude", amplitude, 0.01);
            changed |= at_least_zero(ui, "step time [s]", step_time);
        }
        SourceParams::Sine {
            offset,
            amplitude,
            frequency_hz,
        } => {
            changed |= number(ui, "offset", offset, 0.01);
            changed |= number(ui, "amplitude", amplitude, 0.01);
            changed |= at_least_zero(ui, "frequency [Hz]", frequency_hz);
        }
    }
    changed
}

/// Switching the mode keeps offset and amplitude where both modes have them.
fn mode(ui: &mut egui::Ui, id: NodeId, params: &mut SourceParams) -> bool {
    let (offset, amplitude) = match *params {
        SourceParams::Constant { value } => (value, 1.0),
        SourceParams::Step {
            offset, amplitude, ..
        }
        | SourceParams::Sine {
            offset, amplitude, ..
        } => (offset, amplitude),
    };
    let current = match params {
        SourceParams::Constant { .. } => "constant",
        SourceParams::Step { .. } => "step",
        SourceParams::Sine { .. } => "sine",
    };

    let mut chosen = current;
    ui.label("mode");
    egui::ComboBox::from_id_salt(("source mode", id))
        .selected_text(current)
        .show_ui(ui, |ui| {
            for name in ["constant", "step", "sine"] {
                ui.selectable_value(&mut chosen, name, name);
            }
        });
    ui.end_row();

    if chosen == current {
        return false;
    }
    *params = match chosen {
        "constant" => SourceParams::Constant { value: offset },
        "step" => SourceParams::Step {
            offset,
            amplitude,
            step_time: 1.0,
        },
        _ => SourceParams::Sine {
            offset,
            amplitude,
            frequency_hz: 0.5,
        },
    };
    true
}

/// A checkbox to turn limits on, then min and max. Invalid limits (min above max) are kept
/// out by the field ranges, and `OutputLimits::new` rejects them anyway.
fn limits(ui: &mut egui::Ui, limits: &mut Option<OutputLimits>) -> bool {
    let mut enabled = limits.is_some();
    ui.label("limits");
    let toggled = ui.checkbox(&mut enabled, "").changed();
    ui.end_row();

    if toggled {
        *limits = enabled.then(|| OutputLimits::new(-1.0, 1.0).expect("ordered"));
        return true;
    }
    let Some(current) = *limits else {
        return false;
    };

    let (mut min, mut max) = (current.min(), current.max());
    ui.label("  min");
    let mut changed = ui
        .add(
            egui::DragValue::new(&mut min)
                .speed(0.05)
                .range(f64::MIN..=max),
        )
        .changed();
    ui.end_row();
    ui.label("  max");
    changed |= ui
        .add(
            egui::DragValue::new(&mut max)
                .speed(0.05)
                .range(min..=f64::MAX),
        )
        .changed();
    ui.end_row();

    if changed && let Ok(new) = OutputLimits::new(min, max) {
        *limits = Some(new);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::default_specs;
    use fei_loop::document::Document;

    #[test]
    fn showing_the_fields_changes_nothing() {
        let id = Document::new().allocate_id();
        for (name, spec) in default_specs() {
            let mut shown = spec.clone();
            let mut changed = false;
            let mut output = egui::Context::default().run_ui(egui::RawInput::default(), |ui| {
                changed |= edit(ui, id, &mut shown);
            });

            output.textures_delta.clear();
            assert!(!changed, "{name}");
            assert_eq!(shown, spec, "{name}");
        }
    }
}
