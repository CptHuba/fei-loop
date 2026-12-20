//! fei-loop desktop app. For now a single window with live plots of one closed loop.
//! Every Viewer node in the graph gets one plot, with one line per wire into it.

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
use fei_loop::nodes::viewer::{Viewer, ViewerParams};
use fei_loop::signal::Signal;
use fei_loop::validator;

const DT: f64 = 0.01;
/// History kept when the graph has no Viewer.
const DEFAULT_HISTORY_WINDOW: Duration = Duration::from_secs(10);

// Node positions in the demo graph.
const SOURCE: usize = 0;
const PID: usize = 1;
const PLANT: usize = 2;
const VIEWER: usize = 3;

fn main() -> eframe::Result {
    eframe::run_native(
        "fei-loop",
        eframe::NativeOptions::default(),
        Box::new(|_cc| Ok(Box::new(FeiLoopApp::new()))),
    )
}

/// Setpoint steps to 1 rad after 1 s, a PID holds the Plant's angle on it, and a Viewer
/// shows setpoint, angle and command.
fn closed_loop_graph() -> Graph {
    let wire = |from_node, from_output, to_node, to_input| Connection {
        from_node,
        from_output,
        to_node,
        to_input,
    };

    Graph {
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
            AnyNode::Viewer(Viewer::new(ViewerParams {
                window: Duration::from_secs(10),
            })),
        ],
        connections: vec![
            wire(SOURCE, Source::OUT_VALUE, PID, Pid::IN_SETPOINT),
            wire(PLANT, Plant::OUT_ANGLE, PID, Pid::IN_MEASUREMENT),
            wire(PID, Pid::OUT_COMMAND, PLANT, Plant::IN_ACTUATOR),
            wire(SOURCE, Source::OUT_VALUE, VIEWER, Viewer::IN_SIGNALS),
            wire(PLANT, Plant::OUT_ANGLE, VIEWER, Viewer::IN_SIGNALS),
            wire(PID, Pid::OUT_COMMAND, VIEWER, Viewer::IN_SIGNALS),
        ],
    }
}

/// What one Viewer shows. Taken from the graph before it is handed to the validator.
struct ViewerPlot {
    window: Duration,
    lines: Vec<PlotLine>,
}

/// One wire into a Viewer, which is one line in its plot.
struct PlotLine {
    /// Named after where the wire comes from, e.g. "Plant.angle".
    label: String,
    node: usize,
    port: usize,
}

fn viewer_plots(graph: &Graph) -> Vec<ViewerPlot> {
    graph
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| match node {
            AnyNode::Viewer(viewer) => Some(ViewerPlot {
                window: viewer.window(),
                lines: lines_into(graph, index),
            }),
            _ => None,
        })
        .collect()
}

/// The wires into `viewer`, in connection order. Wires from missing nodes or ports are
/// skipped, since the validator reports them anyway.
fn lines_into(graph: &Graph, viewer: usize) -> Vec<PlotLine> {
    graph
        .connections
        .iter()
        .filter(|c| c.to_node == viewer && c.to_input == Viewer::IN_SIGNALS)
        .filter_map(|c| {
            let source = graph.nodes.get(c.from_node)?.describe();
            let output = source.outputs.get(c.from_output)?;
            Some(PlotLine {
                label: format!("{}.{}", source.type_name, output.name),
                node: c.from_node,
                port: c.from_output,
            })
        })
        .collect()
}

/// Builds the driver for `graph`, keeping enough history for its widest Viewer.
fn start(graph: Graph) -> (LiveDriver, Vec<ViewerPlot>) {
    let plots = viewer_plots(&graph);
    let history_window = plots
        .iter()
        .map(|plot| plot.window)
        .max()
        .unwrap_or(DEFAULT_HISTORY_WINDOW);

    let verified = validator::validate(graph).expect("the demo graph is valid");
    let driver = LiveDriver::new(Engine::new(verified, DT), history_window);
    (driver, plots)
}

struct FeiLoopApp {
    driver: LiveDriver,
    plots: Vec<ViewerPlot>,
    last_frame: Instant,
}

impl FeiLoopApp {
    fn new() -> Self {
        let (driver, plots) = start(closed_loop_graph());
        FeiLoopApp {
            driver,
            plots,
            last_frame: Instant::now(),
        }
    }

    fn restart(&mut self) {
        let (driver, plots) = start(closed_loop_graph());
        self.driver = driver;
        self.plots = plots;
    }

    /// The points of one line, limited to the last `window` of simulated time.
    fn points(&self, line: &PlotLine, window: Duration) -> Vec<[f64; 2]> {
        let since = self.driver.time() - window.as_secs_f64();
        self.driver
            .history_of(line.node, line.port)
            .filter(|&(time, _)| time >= since)
            .map(|(time, Signal::Scalar(value))| [time, value])
            .collect()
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
                    self.restart();
                }
                ui.label(format!("t = {:.2} s", self.driver.time()));
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            // Viewers share the height equally, stacked from top to bottom.
            let count = self.plots.len().max(1) as f32;
            let height = ui.available_height() / count;

            for (index, plot) in self.plots.iter().enumerate() {
                let lines: Vec<Line> = plot
                    .lines
                    .iter()
                    .map(|line| Line::new(line.label.as_str(), self.points(line, plot.window)))
                    .collect();

                Plot::new(("viewer", index))
                    .height(height)
                    .legend(Legend::default())
                    .x_axis_label("time [s]")
                    .show(ui, |plot_ui| {
                        for line in lines {
                            plot_ui.line(line);
                        }
                    });
            }
        });
    }
}
