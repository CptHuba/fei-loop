//! fei-loop desktop app. For now a single window with a live plot of one closed loop.

use std::time::{Duration, Instant};

use eframe::egui;
use egui_plot::{Legend, Line, Plot};

use fei_loop::driver::LiveDriver;
use fei_loop::engine::Engine;
use fei_loop::graph::{Connection, Graph};
use fei_loop::nodes::AnyNode;
use fei_loop::nodes::pid::{Pid, PidParams};
use fei_loop::nodes::plant::{Plant, PlantParams};
use fei_loop::nodes::source::{Source, SourceParams};
use fei_loop::signal::Signal;
use fei_loop::validator;

const DT: f64 = 0.01;
const HISTORY_WINDOW: Duration = Duration::from_secs(10);

// Node positions in the demo graph.
const SOURCE: usize = 0;
const PID: usize = 1;
const PLANT: usize = 2;

fn main() -> eframe::Result {
    eframe::run_native(
        "fei-loop",
        eframe::NativeOptions::default(),
        Box::new(|_cc| Ok(Box::new(FeiLoopApp::new()))),
    )
}

/// Setpoint steps to 1 rad after 1 s, a PID holds the Plant's angle on it.
fn closed_loop_engine() -> Engine {
    let wire = |from_node, from_output, to_node, to_input| Connection {
        from_node,
        from_output,
        to_node,
        to_input,
    };

    let graph = Graph {
        nodes: vec![
            AnyNode::Source(Source::new(SourceParams::Step {
                offset: 0.0,
                amplitude: 1.0,
                step_time: 1.0,
            })),
            AnyNode::Pid(Pid::new(PidParams {
                kp: 8.0,
                ki: 2.0,
                kd: 4.0,
                output_limits: None,
            })),
            AnyNode::Plant(Plant::new(PlantParams {
                inertia: 1.0,
                damping: 1.0,
                initial_angle: 0.0,
                initial_rate: 0.0,
            })),
        ],
        connections: vec![
            wire(SOURCE, Source::OUT_VALUE, PID, Pid::IN_SETPOINT),
            wire(PLANT, Plant::OUT_ANGLE, PID, Pid::IN_MEASUREMENT),
            wire(PID, Pid::OUT_COMMAND, PLANT, Plant::IN_ACTUATOR),
        ],
    };

    let verified = validator::validate(graph).expect("the demo graph is valid");
    Engine::new(verified, DT)
}

struct FeiLoopApp {
    driver: LiveDriver,
    last_frame: Instant,
}

impl FeiLoopApp {
    fn new() -> Self {
        FeiLoopApp {
            driver: LiveDriver::new(closed_loop_engine(), HISTORY_WINDOW),
            last_frame: Instant::now(),
        }
    }

    /// One plot line for output `port` of `node`.
    fn line(&self, name: &str, node: usize, port: usize) -> Line<'static> {
        let points: Vec<[f64; 2]> = self
            .driver
            .history_of(node, port)
            .map(|(time, Signal::Scalar(value))| [time, value])
            .collect();
        Line::new(name, points)
    }
}

impl eframe::App for FeiLoopApp {
    // Stepping happens here rather than in ui, because eframe also calls logic while the
    // window is hidden, so the simulation keeps running when minimized.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        self.driver.advance(now - self.last_frame);
        self.last_frame = now;

        if !self.driver.is_paused() {
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("controls").show(ui, |ui| {
            ui.horizontal(|ui| {
                let label = if self.driver.is_paused() {
                    "Resume"
                } else {
                    "Pause"
                };
                if ui.button(label).clicked() {
                    if self.driver.is_paused() {
                        self.driver.resume();
                    } else {
                        self.driver.pause();
                    }
                }
                if ui.button("Restart").clicked() {
                    self.driver.replace_engine(closed_loop_engine());
                }
                ui.label(format!("t = {:.2} s", self.driver.time()));
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            let setpoint = self.line("setpoint", SOURCE, Source::OUT_VALUE);
            let angle = self.line("angle", PLANT, Plant::OUT_ANGLE);
            let command = self.line("command", PID, Pid::OUT_COMMAND);

            Plot::new("signals")
                .legend(Legend::default())
                .x_axis_label("time [s]")
                .show(ui, |plot| {
                    plot.line(setpoint);
                    plot.line(angle);
                    plot.line(command);
                });
        });
    }
}
