//! fei-loop desktop app: a node editor with live plots.
//!
//! The editor changes the core document. After every structural edit the document is built,
//! validated and run in a fresh engine. Every Viewer node gets one plot, with one line per
//! wire into it.

mod demo;
mod editor;
mod params;

use std::time::{Duration, Instant};

use eframe::egui;
use egui_plot::{Legend, Line, Plot};

use fei_loop::document::{Build, Document, NodeIds};
use fei_loop::driver::LiveDriver;
use fei_loop::engine::Engine;
use fei_loop::file;
use fei_loop::graph::Graph;
use fei_loop::node::ParamChange;
use fei_loop::nodes::AnyNode;
use fei_loop::nodes::plant::Plant;
use fei_loop::nodes::viewer::Viewer;
use fei_loop::signal::Signal;
use fei_loop::validator::{ValidationError, validate};

use editor::{Changes, Editor};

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
        /// Positions of the Plants, for the 2D view.
        plants: Vec<usize>,
        /// Maps document ids to engine positions, for live parameter changes.
        ids: NodeIds,
    },
    /// The graph is invalid, so nothing runs until an edit makes it valid.
    Invalid(Vec<String>),
}

impl Run {
    /// Builds, validates and starts `document` from its initial state.
    fn start(document: &Document) -> Self {
        let Build { graph, ids } = document.build();
        let plots = viewer_plots(&graph);
        let plants = graph
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| matches!(node, AnyNode::Plant(_)))
            .map(|(index, _)| index)
            .collect();
        let history_window = plots
            .iter()
            .map(|plot| plot.window)
            .max()
            .unwrap_or(DEFAULT_HISTORY_WINDOW);

        match validate(graph) {
            Ok(verified) => Run::Running {
                driver: Box::new(LiveDriver::new(Engine::new(verified, DT), history_window)),
                plots,
                plants,
                ids,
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

/// The node menu's groups, in order. Every name is a node type the editor knows.
const NODE_GROUPS: &[(&str, &[&str])] = &[
    ("Signals", &["Source", "Noise"]),
    ("Control", &["PID", "Sum", "Low-pass", "Delay"]),
    ("Vehicle", &["Plant"]),
    ("Observe", &["Viewer"]),
];

/// Which Viewer the plot panel shows.
#[derive(Clone, Copy, PartialEq)]
enum View {
    All,
    One(usize),
}

struct FeiLoopApp {
    editor: Editor,
    run: Run,
    view: View,
    /// Where Save and Load read and write, typed by the user.
    path: String,
    /// The outcome of the last Save or Load, shown below the buttons.
    file_status: Option<String>,
    last_frame: Instant,
}

impl FeiLoopApp {
    fn new() -> Self {
        // Every node type must appear in the menu exactly once.
        debug_assert_eq!(
            {
                let mut grouped: Vec<&str> = NODE_GROUPS
                    .iter()
                    .flat_map(|(_, names)| names.iter().copied())
                    .collect();
                grouped.sort_unstable();
                grouped
            },
            {
                let mut known = editor::node_names();
                known.sort_unstable();
                known
            },
            "NODE_GROUPS and the editor's node types differ"
        );
        let editor = Editor::new(demo::closed_loop());
        let run = Run::start(editor.document());
        FeiLoopApp {
            editor,
            run,
            view: View::All,
            path: "graph.fei.ron".to_string(),
            file_status: None,
            last_frame: Instant::now(),
        }
    }

    fn restart(&mut self) {
        self.run = Run::start(self.editor.document());
    }

    /// Structural edits rebuild. Parameter edits go live into the running engine, unless a
    /// node asks for a restart.
    fn handle(&mut self, changes: Changes) {
        let mut restart = changes.structural;
        for (id, spec) in &changes.params {
            match &mut self.run {
                Run::Running { driver, ids, .. } => match ids.position_of(*id) {
                    Some(position) => {
                        restart |= driver.set_params(position, spec) == ParamChange::NeedsRestart;
                    }
                    None => restart = true,
                },
                // Nothing runs, so rebuilding just refreshes the errors.
                Run::Invalid(_) => restart = true,
            }
        }
        if restart {
            self.restart();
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
                if let Some(time) = driver.diverged_at() {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        format!(
                            "The simulation diverged at t = {time:.2} s (a value became infinite). \
                             Change the gains or parameters, then Restart."
                        ),
                    );
                }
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
            self.restart();
        }
    }

    /// The node menu on the left: node types by group, zoom, and the graph file.
    fn side_menu(&mut self, ui: &mut egui::Ui) {
        let mut added = None;
        ui.heading("Nodes");
        for (group, names) in NODE_GROUPS {
            ui.label(egui::RichText::new(*group).small().weak());
            for name in *names {
                if ui
                    .add_sized([ui.available_width(), 0.0], egui::Button::new(*name))
                    .clicked()
                {
                    added = Some(*name);
                }
            }
            ui.add_space(4.0);
        }
        if let Some(name) = added {
            let changes = self.editor.add_node(name);
            self.handle(changes);
        }

        ui.separator();
        ui.heading("View");
        ui.horizontal(|ui| {
            if ui.button("Zoom in").clicked() {
                self.editor.zoom(1.25);
            }
            if ui.button("Zoom out").clicked() {
                self.editor.zoom(0.8);
            }
        });
        ui.checkbox(&mut self.editor.wires.right_angles, "Right-angle wires");
        ui.checkbox(&mut self.editor.wires.above_nodes, "Wires above nodes");
        ui.label(
            egui::RichText::new(
                "Ctrl + wheel zooms at the pointer. Drag the background to pan. Right-click a \
                 node to remove it, drag between pins to wire.",
            )
            .small()
            .weak(),
        );

        ui.separator();
        ui.heading("File");
        ui.text_edit_singleline(&mut self.path);
        ui.horizontal(|ui| {
            if ui.button("Save").clicked() {
                self.file_status = Some(self.save());
            }
            if ui.button("Load").clicked() {
                self.file_status = Some(self.load());
            }
        });
        if let Some(status) = &self.file_status {
            ui.label(egui::RichText::new(status).small());
        }
    }

    fn save(&self) -> String {
        match std::fs::write(&self.path, file::save(self.editor.document())) {
            Ok(()) => format!("Saved to {}", self.path),
            Err(error) => format!("Could not save, {error}"),
        }
    }

    /// Replaces the graph with the file's, or leaves everything as it was on any error.
    fn load(&mut self) -> String {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) => return format!("Could not read the file, {error}"),
        };
        match file::load(&text) {
            Ok(document) => {
                self.editor = Editor::new(document);
                self.restart();
                format!("Loaded {}", self.path)
            }
            Err(error) => format!("Not loaded, {error}"),
        }
    }

    fn plots(&mut self, ui: &mut egui::Ui) {
        let Run::Running { driver, plots, .. } = &self.run else {
            // Keep the panel's space, otherwise it shrinks to nothing and stays small.
            ui.label("No plots while the graph is invalid.");
            ui.allocate_space(ui.available_size());
            return;
        };
        if plots.is_empty() {
            ui.label("Add a Viewer and wire signals into it to plot them.");
            ui.allocate_space(ui.available_size());
            return;
        }

        if let View::One(index) = self.view
            && index >= plots.len()
        {
            self.view = View::All;
        }
        if plots.len() > 1 {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.view, View::All, "All");
                for index in 0..plots.len() {
                    ui.selectable_value(
                        &mut self.view,
                        View::One(index),
                        format!("Viewer {}", index + 1),
                    );
                }
            });
        }

        let shown: Vec<usize> = match self.view {
            View::All => (0..plots.len()).collect(),
            View::One(index) => vec![index],
        };
        // The shown Viewers share the height equally, stacked from top to bottom.
        let height = ui.available_height() / shown.len() as f32;
        for index in shown {
            let plot = &plots[index];
            let since = driver.time() - plot.window.as_secs_f64();
            let lines: Vec<Line> = plot
                .lines
                .iter()
                .map(|line| {
                    let points: Vec<[f64; 2]> = driver
                        .history_of(line.node, line.port)
                        .filter(|&(time, _)| time >= since)
                        .map(|(time, Signal::Scalar(value))| [time, value])
                        // egui refuses non-finite points, so never hand it one.
                        .filter(|point| point.iter().all(|v| v.is_finite()))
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

    /// Each Plant as a beam rotating by its angle around a pivot. An observer only.
    fn plant_view(&self, ui: &mut egui::Ui) {
        ui.heading("Plant view");
        let Run::Running { driver, plants, .. } = &self.run else {
            ui.label("Not running.");
            return;
        };
        if plants.is_empty() {
            ui.label("No Plant in the graph.");
            return;
        }

        let size = egui::vec2(ui.available_width(), 160.0);
        for (number, &plant) in plants.iter().enumerate() {
            let angle = driver
                .history_of(plant, Plant::OUT_ANGLE)
                .last()
                .map(|(_, Signal::Scalar(angle))| angle)
                .filter(|angle| angle.is_finite())
                .unwrap_or(0.0);
            ui.label(format!("Plant {}: {:.1}°", number + 1, angle.to_degrees()));

            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let painter = ui.painter_at(rect);
            let visuals = ui.visuals();
            let center = rect.center();
            let length = rect.width().min(rect.height()) * 0.45;
            // Screen y points down, so a positive angle turns counterclockwise.
            let tip = egui::vec2(angle.cos() as f32, -(angle.sin() as f32)) * length;

            painter.line_segment(
                [
                    center - egui::vec2(length, 0.0),
                    center + egui::vec2(length, 0.0),
                ],
                egui::Stroke::new(1.0, visuals.weak_text_color()),
            );
            painter.line_segment(
                [center - tip, center + tip],
                egui::Stroke::new(4.0, visuals.selection.bg_fill),
            );
            painter.circle_filled(center, 5.0, visuals.text_color());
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

        egui::Panel::left("node menu")
            .resizable(true)
            .default_size(170.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.side_menu(ui));
            });

        // At most 70 % of the height, so the editor can't be pushed out of view.
        let max_plot_height = ui.available_height() * 0.7;
        egui::Panel::bottom("plots")
            .resizable(true)
            .default_size(320.0)
            .min_size(120.0)
            .max_size(max_plot_height)
            .show(ui, |ui| self.plots(ui));

        egui::Panel::right("plant view")
            .resizable(true)
            .default_size(220.0)
            .show(ui, |ui| self.plant_view(ui));

        egui::CentralPanel::default().show(ui, |ui| {
            let changes = self.editor.show(ui);
            self.handle(changes);
        });
    }
}
