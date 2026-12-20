//! The node editor. snarl draws the graph, but the core `Document` is the only truth.
//!
//! User actions in snarl become `Edit`s instead of changing snarl's graph directly. They are
//! applied to the document, and snarl is then updated to match. Node positions are layout
//! that snarl owns, and they are copied into the document before every edit.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

use eframe::egui;
use eframe::egui::emath::TSTransform;
use egui_snarl::ui::{
    PinInfo, SnarlPin, SnarlStyle, SnarlViewer, SnarlWidget, WireLayer, WireStyle,
};
use egui_snarl::{InPin, InPinId, NodeId as SnarlId, OutPin, OutPinId, Snarl};

use fei_loop::document::{Document, Edit, NodeId, Position, Wire};
use fei_loop::nodes::NodeSpec;
use fei_loop::nodes::delay::DelayParams;
use fei_loop::nodes::low_pass::LowPassParams;
use fei_loop::nodes::noise::NoiseParams;
use fei_loop::nodes::pid::PidParams;
use fei_loop::nodes::plant::PlantParams;
use fei_loop::nodes::source::SourceParams;
use fei_loop::nodes::viewer::ViewerParams;

/// What the user changed in one frame.
#[derive(Default)]
pub struct Changes {
    /// Nodes or wires were added or removed, so the graph must be rebuilt.
    pub structural: bool,
    /// Nodes whose parameters changed, with their new description.
    pub params: Vec<(NodeId, NodeSpec)>,
}

/// Zoom limits of the editor view.
const MIN_ZOOM: f32 = 0.2;
const MAX_ZOOM: f32 = 3.0;

pub struct Editor {
    document: Document,
    snarl: Snarl<NodeId>,
    /// Where each document node is in snarl, so applied edits can be mirrored there.
    snarl_ids: HashMap<NodeId, SnarlId>,
    /// A zoom factor asked for by a button, applied on the next frame.
    zoom_request: Option<f32>,
    pub wires: WireOptions,
}

/// How wires are drawn. Display only, it changes nothing in the graph.
#[derive(Clone, Copy)]
pub struct WireOptions {
    /// Horizontal and vertical segments with rounded corners, instead of curves.
    pub right_angles: bool,
    /// Drawn over the nodes, so a wire is never hidden behind one.
    pub above_nodes: bool,
}

impl Editor {
    /// An editor showing `document`, with snarl built from it once.
    pub fn new(document: Document) -> Self {
        let mut editor = Editor {
            document: Document::new(),
            snarl: Snarl::new(),
            snarl_ids: HashMap::new(),
            zoom_request: None,
            wires: WireOptions {
                right_angles: true,
                above_nodes: true,
            },
        };
        // Replaying the document through edits keeps one way of filling snarl.
        for id in document.node_ids() {
            let spec = document.spec(id).expect("listed id").clone();
            let position = document.position(id).expect("listed id");
            editor.apply(Edit::AddNode { id, spec, position });
        }
        for &wire in document.wires() {
            editor.apply(Edit::Connect(wire));
        }
        editor
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    /// Zooms the view by `factor` around its center on the next frame. Ctrl and the mouse
    /// wheel zoom around the pointer as well.
    pub fn zoom(&mut self, factor: f32) {
        self.zoom_request = Some(factor);
    }

    /// Adds a node of the type named `name` (as in the add menu), placed below the others.
    pub fn add_node(&mut self, name: &str) -> Changes {
        let lowest = self
            .document
            .node_ids()
            .filter_map(|id| self.document.position(id))
            .map(|position| position.y)
            .fold(0.0_f32, f32::max);
        let id = self.document.allocate_id();
        let edit = Edit::AddNode {
            id,
            spec: default_spec(name),
            position: Position {
                x: 0.0,
                y: lowest + 120.0,
            },
        };
        Changes {
            structural: self.apply(edit),
            params: Vec::new(),
        }
    }

    /// Draws the editor and applies what the user did this frame.
    pub fn show(&mut self, ui: &mut egui::Ui) -> Changes {
        let mut edits = Vec::new();
        let mut viewer = EditorViewer {
            document: &mut self.document,
            edits: &mut edits,
            zoom: self
                .zoom_request
                .take()
                .map(|factor| (factor, ui.max_rect().center())),
        };
        SnarlWidget::new()
            .id_salt("editor")
            .style(style(self.wires))
            .show(&mut self.snarl, &mut viewer, ui);

        self.copy_positions_to_document();

        let mut changes = Changes::default();
        for edit in edits {
            let params = match &edit {
                Edit::SetParameters { id, spec } => Some((*id, spec.clone())),
                _ => None,
            };
            if self.apply(edit) {
                match params {
                    Some(change) => changes.params.push(change),
                    None => changes.structural = true,
                }
            }
        }
        changes
    }

    /// Applies `edit` to the document, and on success mirrors it into snarl. Returns whether
    /// it was applied. A rejected edit (e.g. a duplicate wire) changes neither.
    fn apply(&mut self, edit: Edit) -> bool {
        if self.document.apply(edit.clone()).is_err() {
            return false;
        }
        match edit {
            Edit::AddNode { id, position, .. } | Edit::RestoreNode { id, position, .. } => {
                let snarl_id = self
                    .snarl
                    .insert_node(egui::pos2(position.x, position.y), id);
                self.snarl_ids.insert(id, snarl_id);
            }
            Edit::RemoveNode { id } => {
                if let Some(snarl_id) = self.snarl_ids.remove(&id) {
                    self.snarl.remove_node(snarl_id); // also drops its wires in snarl
                }
            }
            Edit::Connect(wire) => {
                let (from, to) = self.pins(wire);
                self.snarl.connect(from, to);
            }
            Edit::Disconnect(wire) => {
                let (from, to) = self.pins(wire);
                self.snarl.disconnect(from, to);
            }
            Edit::SetParameters { .. } => {}
        }
        true
    }

    fn pins(&self, wire: Wire) -> (OutPinId, InPinId) {
        (
            OutPinId {
                node: self.snarl_ids[&wire.from],
                output: wire.from_output,
            },
            InPinId {
                node: self.snarl_ids[&wire.to],
                input: wire.to_input,
            },
        )
    }

    /// Positions belong to snarl while editing. Copying them keeps the document current, so
    /// a removal records where the node was.
    fn copy_positions_to_document(&mut self) {
        for node in self.snarl.nodes_info() {
            let position = Position {
                x: node.pos.x,
                y: node.pos.y,
            };
            self.document.set_position(node.value, position);
        }
    }
}

/// Thick wires, shaped and layered as chosen, so they can be followed across the canvas.
fn style(wires: WireOptions) -> SnarlStyle {
    SnarlStyle {
        wire_width: Some(3.0),
        wire_layer: Some(if wires.above_nodes {
            WireLayer::AboveNodes
        } else {
            WireLayer::BehindNodes
        }),
        wire_style: Some(if wires.right_angles {
            WireStyle::AxisAligned {
                corner_radius: 10.0,
            }
        } else {
            WireStyle::Bezier5
        }),
        pin_size: Some(10.0),
        min_scale: Some(MIN_ZOOM),
        max_scale: Some(MAX_ZOOM),
        ..SnarlStyle::new()
    }
}

/// Distinct colors for outputs. Each output and every wire leaving it share one, and an
/// input pin takes the color of the wire into it, so the two ends of a wire match.
const WIRE_COLORS: [egui::Color32; 8] = [
    egui::Color32::from_rgb(230, 159, 0),
    egui::Color32::from_rgb(86, 180, 233),
    egui::Color32::from_rgb(0, 158, 115),
    egui::Color32::from_rgb(240, 228, 66),
    egui::Color32::from_rgb(213, 94, 0),
    egui::Color32::from_rgb(204, 121, 167),
    egui::Color32::from_rgb(120, 200, 255),
    egui::Color32::from_rgb(170, 220, 120),
];

/// The color of output `output` of `node`, the same every frame and every run.
fn wire_color(node: NodeId, output: usize) -> egui::Color32 {
    let mut hasher = DefaultHasher::new();
    (node, output).hash(&mut hasher);
    WIRE_COLORS[(hasher.finish() % WIRE_COLORS.len() as u64) as usize]
}

/// Answers snarl's questions from the document and records user actions as edits.
struct EditorViewer<'a> {
    document: &'a mut Document,
    edits: &'a mut Vec<Edit>,
    /// A requested zoom factor and the screen point to zoom around.
    zoom: Option<(f32, egui::Pos2)>,
}

impl EditorViewer<'_> {
    fn spec(&self, id: NodeId) -> &NodeSpec {
        self.document
            .spec(id)
            .expect("snarl only shows document nodes")
    }

    fn wire(&self, from: OutPinId, to: InPinId, snarl: &Snarl<NodeId>) -> Wire {
        Wire {
            from: snarl[from.node],
            from_output: from.output,
            to: snarl[to.node],
            to_input: to.input,
        }
    }
}

impl SnarlViewer<NodeId> for EditorViewer<'_> {
    fn title(&mut self, node: &NodeId) -> String {
        self.spec(*node).describe().type_name.to_string()
    }

    fn inputs(&mut self, node: &NodeId) -> usize {
        self.spec(*node).describe().inputs.len()
    }

    fn outputs(&mut self, node: &NodeId) -> usize {
        self.spec(*node).describe().outputs.len()
    }

    fn show_input(
        &mut self,
        pin: &InPin,
        ui: &mut egui::Ui,
        snarl: &mut Snarl<NodeId>,
    ) -> impl SnarlPin + 'static {
        let port = &self.spec(snarl[pin.id.node]).describe().inputs[pin.id.input];
        ui.label(port.name);
        match pin.remotes.first() {
            Some(remote) => {
                let color = wire_color(snarl[remote.node], remote.output);
                PinInfo::circle().with_fill(color).with_wire_color(color)
            }
            None => PinInfo::circle().with_fill(ui.visuals().weak_text_color()),
        }
    }

    fn show_output(
        &mut self,
        pin: &OutPin,
        ui: &mut egui::Ui,
        snarl: &mut Snarl<NodeId>,
    ) -> impl SnarlPin + 'static {
        let port = &self.spec(snarl[pin.id.node]).describe().outputs[pin.id.output];
        ui.label(port.name);
        let color = wire_color(snarl[pin.id.node], pin.id.output);
        PinInfo::circle().with_fill(color).with_wire_color(color)
    }

    /// Applies a zoom button press, scaling around the view's center within the limits.
    fn current_transform(&mut self, to_global: &mut TSTransform, _snarl: &mut Snarl<NodeId>) {
        let Some((factor, center)) = self.zoom.take() else {
            return;
        };
        let target = (to_global.scaling * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let factor = target / to_global.scaling;
        *to_global = TSTransform::from_translation(center.to_vec2())
            * TSTransform::from_scaling(factor)
            * TSTransform::from_translation(-center.to_vec2())
            * *to_global;
    }

    fn has_body(&mut self, node: &NodeId) -> bool {
        crate::params::has_params(self.spec(*node))
    }

    fn show_body(
        &mut self,
        node: SnarlId,
        _inputs: &[InPin],
        _outputs: &[OutPin],
        ui: &mut egui::Ui,
        snarl: &mut Snarl<NodeId>,
    ) {
        let id = snarl[node];
        let mut spec = self.spec(id).clone();
        if crate::params::edit(ui, id, &mut spec) {
            self.edits.push(Edit::SetParameters { id, spec });
        }
    }

    // Every hook that would change snarl's wires is overridden to record an edit instead.

    fn connect(&mut self, from: &OutPin, to: &InPin, snarl: &mut Snarl<NodeId>) {
        let wire = self.wire(from.id, to.id, snarl);
        self.edits.push(Edit::Connect(wire));
    }

    fn disconnect(&mut self, from: &OutPin, to: &InPin, snarl: &mut Snarl<NodeId>) {
        let wire = self.wire(from.id, to.id, snarl);
        self.edits.push(Edit::Disconnect(wire));
    }

    fn drop_outputs(&mut self, pin: &OutPin, snarl: &mut Snarl<NodeId>) {
        for &remote in &pin.remotes {
            let wire = self.wire(pin.id, remote, snarl);
            self.edits.push(Edit::Disconnect(wire));
        }
    }

    fn drop_inputs(&mut self, pin: &InPin, snarl: &mut Snarl<NodeId>) {
        for &remote in &pin.remotes {
            let wire = self.wire(remote, pin.id, snarl);
            self.edits.push(Edit::Disconnect(wire));
        }
    }

    fn has_graph_menu(&mut self, _pos: egui::Pos2, _snarl: &mut Snarl<NodeId>) -> bool {
        true
    }

    fn show_graph_menu(&mut self, pos: egui::Pos2, ui: &mut egui::Ui, _snarl: &mut Snarl<NodeId>) {
        ui.label("Add node");
        for (name, spec) in default_specs() {
            if ui.button(name).clicked() {
                let id = self.document.allocate_id();
                let position = Position { x: pos.x, y: pos.y };
                self.edits.push(Edit::AddNode { id, spec, position });
                ui.close();
            }
        }
    }

    fn has_node_menu(&mut self, _node: &NodeId) -> bool {
        true
    }

    fn show_node_menu(
        &mut self,
        node: SnarlId,
        _inputs: &[InPin],
        _outputs: &[OutPin],
        ui: &mut egui::Ui,
        snarl: &mut Snarl<NodeId>,
    ) {
        if ui.button("Remove").clicked() {
            self.edits.push(Edit::RemoveNode { id: snarl[node] });
            ui.close();
        }
    }
}

/// The node types the add menu and toolbar offer, in display order.
pub fn node_names() -> Vec<&'static str> {
    default_specs().into_iter().map(|(name, _)| name).collect()
}

/// The nodes the add menu offers, with starting parameters.
fn default_specs() -> Vec<(&'static str, NodeSpec)> {
    vec![
        (
            "Source",
            NodeSpec::Source(SourceParams::Step {
                offset: 0.0,
                amplitude: 1.0,
                step_time: 1.0,
            }),
        ),
        (
            "PID",
            NodeSpec::Pid(PidParams {
                kp: 8.0,
                ki: 2.0,
                kd: 4.0,
                output_limits: None,
            }),
        ),
        (
            "Plant",
            NodeSpec::Plant(PlantParams {
                inertia: 1.0,
                damping: 1.0,
                initial_angle: 0.0,
                initial_rate: 0.0,
            }),
        ),
        ("Sum", NodeSpec::Sum),
        (
            "Noise",
            NodeSpec::Noise(NoiseParams {
                std_dev: 0.05,
                seed: 1,
            }),
        ),
        (
            "Low-pass",
            NodeSpec::LowPass(LowPassParams { time_constant: 0.1 }),
        ),
        (
            "Delay",
            NodeSpec::Delay(DelayParams {
                steps: 1,
                initial: 0.0,
            }),
        ),
        (
            "Viewer",
            NodeSpec::Viewer(ViewerParams {
                window: Duration::from_secs(10),
            }),
        ),
    ]
}

/// A starting spec by its menu name, for building the demo document.
pub fn default_spec(name: &str) -> NodeSpec {
    default_specs()
        .into_iter()
        .find(|(n, _)| *n == name)
        .map(|(_, spec)| spec)
        .expect("known node name")
}
