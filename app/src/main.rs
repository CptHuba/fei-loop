//! fei-loop desktop app: a node editor with live plots.
//!
//! The editor changes the core document. After every structural edit the document is built,
//! validated and run in a fresh engine. Every Viewer node gets one plot, with one line per
//! wire into it.

mod demo;
mod editor;

use std::time::{Duration, Instant};

use eframe::egui;
use egui_plot::{Legend, Line, Plot};

use fei_loop::document::{Build, Document, NodeIds};
use fei_loop::driver::LiveDriver;
use fei_loop::engine::Engine;
use fei_loop::graph::Graph;
use fei_loop::nodes::AnyNode;
use fei_loop::nodes::viewer::Viewer;
use fei_loop::signal::Signal;
use fei_loop::validator::{ValidationError, validate};

use editor::Editor;

const DT: f64 = 0.01;
/// History kept when the graph has no Viewer.
const DEFAULT_HISTORY_WINDOW: Duration = Duration::from_secs(10);

fn main() -> eframe::Result {
    eframe::run_native(
        "fei-loop",
        eframe::NativeOptions::default(),
        Box::new(|_cc| Ok(Box::new(FeiLoopApp::new()))),
    )
}

/// What one Viewer shows. Taken from the built graph before it goes to the validator.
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

/// The wires into `viewer`, in connection order.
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

/// A validation error in words, with node names taken from the document.
fn describe(error: &ValidationError, ids: &NodeIds, document: &Document) -> String {
    let name = |position: usize| {
        document
            .spec(ids.id_of(position))
            .map(|spec| spec.describe().type_name)
            .unwrap_or("?")
    };
    let input = |position: usize, input: usize| {
        document
            .spec(ids.id_of(position))
            .and_then(|spec| spec.describe().inputs.get(input).map(|port| port.name))
            .unwrap_or("?")
    };

    match error {
        ValidationError::UnconnectedInput { node, input: port } => {
            format!(
                "{} needs a wire into '{}'",
                name(*node),
                input(*node, *port)
            )
        }
        ValidationError::MultipleConnections {
            node, input: port, ..
        } => {
            format!(
                "{} '{}' takes only one wire",
                name(*node),
                input(*node, *port)
            )
        }
        ValidationError::AlgebraicLoop { nodes } => {
            let names: Vec<&str> = nodes.iter().map(|&n| name(n)).collect();
            format!(
                "algebraic loop through {}, add a Delay or Plant to break it",
                names.join(", ")
            )
        }
        ValidationError::DanglingReference { .. } => "a wire points at nothing".to_string(),
        ValidationError::TypeMismatch { .. } => "a wire joins different signal types".to_string(),
    }
}

/// The simulation of the current document, or why there is none.
enum Run {
    Running {
        // Boxed, so the Invalid variant doesn't carry a driver-sized hole.
        driver: Box<LiveDriver>,
        plots: Vec<ViewerPlot>,
    },
    /// The graph is invalid, so nothing runs until an edit makes it valid.
    Invalid(Vec<String>),
}

impl Run {
    /// Builds, validates and starts `document` from its initial state.
    fn start(document: &Document) -> Self {
        let Build { graph, ids } = document.build();
        let plots = viewer_plots(&graph);
        let history_window = plots
            .iter()
            .map(|plot| plot.window)
            .max()
            .unwrap_or(DEFAULT_HISTORY_WINDOW);

        match validate(graph) {
            Ok(verified) => Run::Running {
                driver: Box::new(LiveDriver::new(Engine::new(verified, DT), history_window)),
                plots,
            },
            Err((_, errors)) => Run::Invalid(
                errors
                    .iter()
                    .map(|error| describe(error, &ids, document))
                    .collect(),
            ),
        }
    }
}

struct FeiLoopApp {
    editor: Editor,
    run: Run,
    last_frame: Instant,
}

impl FeiLoopApp {
    fn new() -> Self {
        let editor = Editor::new(demo::closed_loop());
        let run = Run::start(editor.document());
        FeiLoopApp {
            editor,
            run,
            last_frame: Instant::now(),
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        let mut restart = false;
        ui.horizontal(|ui| match &mut self.run {
            Run::Running { driver, .. } => {
                let label = if driver.is_paused() {
                    "Resume"
                } else {
                    "Pause"
                };
                if ui.button(label).clicked() {
                    if driver.is_paused() {
                        driver.resume();
                    } else {
                        driver.pause();
                    }
                }
                restart = ui.button("Restart").clicked();
                ui.label(format!("t = {:.2} s", driver.time()));
                ui.label("Right-click the canvas to add nodes, a node to remove it.");
            }
            Run::Invalid(errors) => {
                ui.vertical(|ui| {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        "Not running, the graph is invalid",
                    );
                    for error in errors.iter() {
                        ui.label(format!("• {error}"));
                    }
                });
            }
        });
        if restart {
            self.run = Run::start(self.editor.document());
        }
    }

    fn plots(&self, ui: &mut egui::Ui) {
        let Run::Running { driver, plots } = &self.run else {
            // Keep the panel's space, otherwise it shrinks to nothing and stays small.
            ui.label("No plots while the graph is invalid.");
            ui.allocate_space(ui.available_size());
            return;
        };
        // Viewers share the height equally, stacked from top to bottom.
        let height = ui.available_height() / plots.len().max(1) as f32;
        for (index, plot) in plots.iter().enumerate() {
            let since = driver.time() - plot.window.as_secs_f64();
            let lines: Vec<Line> = plot
                .lines
                .iter()
                .map(|line| {
                    let points: Vec<[f64; 2]> = driver
                        .history_of(line.node, line.port)
                        .filter(|&(time, _)| time >= since)
                        .map(|(time, Signal::Scalar(value))| [time, value])
                        .collect();
                    Line::new(line.label.as_str(), points)
                })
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
    }
}

impl eframe::App for FeiLoopApp {
    // Stepping happens here rather than in ui, because eframe also calls logic while the
    // window is hidden, so the simulation keeps running when minimized.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let elapsed = now - self.last_frame;
        self.last_frame = now;

        if let Run::Running { driver, .. } = &mut self.run {
            driver.advance(elapsed);
            if !driver.is_paused() {
                ctx.request_repaint();
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("controls").show(ui, |ui| self.controls(ui));

        egui::Panel::bottom("plots")
            .resizable(true)
            .default_size(320.0)
            .min_size(120.0)
            .show(ui, |ui| self.plots(ui));

        egui::CentralPanel::default().show(ui, |ui| {
            // A structural edit starts the new graph from its initial state, or shows why it
            // can't run.
            if self.editor.show(ui) {
                self.run = Run::start(self.editor.document());
            }
        });
    }
}
