//! Parameter fields shown inside a node in the editor.

use std::time::Duration;

use eframe::egui;

use fei_loop::document::NodeId;
use fei_loop::nodes::NodeSpec;
use fei_loop::nodes::pid::OutputLimits;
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
