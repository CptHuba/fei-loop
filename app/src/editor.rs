//! The node editor. snarl draws the graph, but the core `Document` is the only truth.
//!
//! User actions in snarl become `Edit`s instead of changing snarl's graph directly. They are
//! applied to the document, and snarl is then updated to match. Node positions are layout
//! that snarl owns, and they are copied into the document before every edit.

use std::collections::HashMap;
use std::time::Duration;

use eframe::egui;
use eframe::egui::emath::TSTransform;
use egui_snarl::ui::{
    BackgroundPattern, Grid, PinInfo, SnarlPin, SnarlStyle, SnarlViewer, SnarlWidget, WireLayer,
    WireStyle,
};
use egui_snarl::{InPin, InPinId, NodeId as SnarlId, OutPin, OutPinId, Snarl};

use fei_loop::document::{Document, Edit, NodeId, Position, Wire};
use fei_loop::nodes::NodeSpec;
use fei_loop::nodes::delay::DelayParams;
use fei_loop::nodes::low_pass::LowPassParams;
use fei_loop::nodes::mixer::MixerParams;
use fei_loop::nodes::noise::NoiseParams;
use fei_loop::nodes::pid::PidParams;
use fei_loop::nodes::plant::PlantParams;
use fei_loop::nodes::quadcopter::QuadcopterParams;
use fei_loop::nodes::source::SourceParams;
use fei_loop::nodes::viewer::ViewerParams;

use crate::theme;
use crate::views::dot;

/// The node types by group, in menu order.
pub const NODE_GROUPS: &[(&str, &[&str])] = &[
    ("Signals", &["Source", "Noise", "Split"]),
    ("Control", &["PID", "Sum", "Low-pass", "Delay", "Mixer"]),
    ("Vehicle", &["Plant", "Quadcopter"]),
    ("Observe", &["Viewer"]),
];

/// The color that marks a node type, the same for its whole group.
pub fn type_color(name: &str) -> egui::Color32 {
    match NODE_GROUPS
        .iter()
        .position(|(_, names)| names.contains(&name))
    {
        Some(0) => theme::SIGNALS[0],
        Some(1) => theme::SIGNALS[1],
        Some(2) => theme::SIGNALS[2],
        _ => theme::SIGNALS[4],
    }
}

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
    /// Whether to frame the whole graph as soon as the node sizes have settled.
    fit_request: bool,
    /// The bounds of all nodes one frame ago. New nodes take a few frames to find their size.
    last_bounds: Option<egui::Rect>,
    /// Where snarl drew each node last, in graph coordinates.
    node_rects: HashMap<NodeId, egui::Rect>,
    /// From graph coordinates to the screen, as of the last frame.
    to_global: TSTransform,
    /// The middle of the view on screen, as of the last frame.
    view_center: egui::Pos2,
    colors: SignalColors,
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
            fit_request: true,
            last_bounds: None,
            node_rects: HashMap::new(),
            to_global: TSTransform::IDENTITY,
            view_center: egui::Pos2::ZERO,
            colors: SignalColors::default(),
            wires: WireOptions {
                right_angles: true,
                above_nodes: false,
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

    /// Moves and zooms the view on the next frame, so that every node is visible.
    pub fn fit(&mut self) {
        self.fit_request = true;
    }

    /// The current zoom, where 1 is the natural size.
    pub fn scale(&self) -> f32 {
        self.to_global.scaling
    }

    /// The color shared by the wires of an output and its line in a plot.
    pub fn signal_color(&self, node: NodeId, output: usize) -> egui::Color32 {
        self.colors.get(node, output)
    }

    /// Adds a node of the type named `name` (as in the add menu) in the middle of the view.
    pub fn add_node(&mut self, name: &str) -> Changes {
        let center = self.to_global.inverse() * self.view_center;
        let mut position = Position {
            x: center.x - 80.0,
            y: center.y - 50.0,
        };
        // Step aside while another node starts at the same place, so none is hidden.
        while self
            .document
            .node_ids()
            .filter_map(|id| self.document.position(id))
            .any(|other| (other.x - position.x).abs() < 20.0 && (other.y - position.y).abs() < 20.0)
        {
            position.x += 30.0;
            position.y += 30.0;
        }
        let id = self.document.allocate_id();
        let edit = Edit::AddNode {
            id,
            spec: default_spec(name),
            position,
        };
        Changes {
            structural: self.apply(edit),
            params: Vec::new(),
        }
    }

    /// Draws the editor and applies what the user did this frame.
    pub fn show(&mut self, ui: &mut egui::Ui) -> Changes {
        let mut edits = Vec::new();
        let view = ui.available_rect_before_wrap();
        self.view_center = view.center();
        let all_drawn = self
            .document
            .node_ids()
            .all(|id| self.node_rects.contains_key(&id));
        let bounds = self
            .node_rects
            .values()
            .copied()
            .reduce(|all, rect| all.union(rect));
        let settled = all_drawn && bounds == self.last_bounds;
        self.last_bounds = bounds;
        let fit = if self.fit_request && settled {
            self.fit_request = false;
            bounds.map(|bounds| fitting_transform(bounds, view))
        } else {
            None
        };
        let mut viewer = EditorViewer {
            document: &mut self.document,
            edits: &mut edits,
            colors: &self.colors,
            node_rects: &mut self.node_rects,
            to_global: &mut self.to_global,
            fit,
            zoom: self
                .zoom_request
                .take()
                .map(|factor| (factor, view.center())),
        };
        SnarlWidget::new()
            .id_salt("editor")
            .style(style(self.wires))
            .show(&mut self.snarl, &mut viewer, ui);
        if self.fit_request {
            ui.ctx().request_repaint();
        }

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
                if let Some(spec) = self.document.spec(id) {
                    self.colors.assign(id, spec.describe().outputs.len());
                }
            }
            Edit::RemoveNode { id } => {
                self.colors.release(id);
                self.node_rects.remove(&id);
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

/// The transform that centers `bounds` in `view`. Small graphs keep their natural size.
fn fitting_transform(bounds: egui::Rect, view: egui::Rect) -> TSTransform {
    let room = view.shrink(24.0).size() / bounds.size();
    let scale = room.min_elem().clamp(MIN_ZOOM, 1.0);
    TSTransform::new(
        view.center().to_vec2() - bounds.center().to_vec2() * scale,
        scale,
    )
}

/// The type name of a node. Viewers and Plants are numbered once there are several, in the
/// order the plots and the plant view number them.
pub fn display_name(document: &Document, node: NodeId) -> String {
    let Some(spec) = document.spec(node) else {
        return "?".to_string();
    };
    let name = spec.describe().type_name;
    if !matches!(spec, NodeSpec::Viewer(_) | NodeSpec::Plant(_)) {
        return name.to_string();
    }
    let mut same = document.node_ids().filter(|&id| {
        document
            .spec(id)
            .is_some_and(|other| other.describe().type_name == name)
    });
    let number = same.position(|id| id == node).map_or(0, |index| index + 1);
    // The search stopped at this node, so any left over come after it.
    if number > 1 || same.next().is_some() {
        format!("{name} {number}")
    } else {
        name.to_string()
    }
}

/// The wires, shaped and layered as chosen, so they can be followed across the canvas.
fn style(wires: WireOptions) -> SnarlStyle {
    SnarlStyle {
        wire_width: Some(2.5),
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
        pin_stroke: Some(egui::Stroke::new(1.5, theme::CANVAS)),
        bg_frame: Some(egui::Frame::new().fill(theme::CANVAS)),
        bg_pattern: Some(BackgroundPattern::Grid(Grid::new(
            egui::vec2(40.0, 40.0),
            0.0,
        ))),
        bg_pattern_stroke: Some(egui::Stroke::new(1.0, theme::GRID)),
        node_frame: Some(
            egui::Frame::new()
                .fill(theme::SURFACE)
                .stroke(egui::Stroke::new(1.0, theme::BORDER))
                .corner_radius(8)
                .inner_margin(8),
        ),
        collapsible: Some(false),
        min_scale: Some(MIN_ZOOM),
        max_scale: Some(MAX_ZOOM),
        ..SnarlStyle::new()
    }
}

/// Which color each output has. Every wire leaving an output, its pins and its plot line
/// share one. A color stays with its output until the node is removed.
#[derive(Default)]
struct SignalColors {
    /// Indices into the palette, one per output of the node.
    assigned: HashMap<NodeId, Vec<usize>>,
}

impl SignalColors {
    /// Gives each output the least used color, so colors only repeat once all are taken.
    fn assign(&mut self, node: NodeId, outputs: usize) {
        self.release(node);
        let mut uses = [0; theme::SIGNALS.len()];
        for &color in self.assigned.values().flatten() {
            uses[color] += 1;
        }
        let colors = (0..outputs)
            .map(|_| {
                let color = (0..uses.len()).min_by_key(|&c| uses[c]).unwrap_or(0);
                uses[color] += 1;
                color
            })
            .collect();
        self.assigned.insert(node, colors);
    }

    fn release(&mut self, node: NodeId) {
        self.assigned.remove(&node);
    }

    fn get(&self, node: NodeId, output: usize) -> egui::Color32 {
        self.assigned
            .get(&node)
            .and_then(|colors| colors.get(output))
            .map_or(theme::TEXT_WEAK, |&color| theme::SIGNALS[color])
    }
}

/// Answers snarl's questions from the document and records user actions as edits.
struct EditorViewer<'a> {
    document: &'a mut Document,
    edits: &'a mut Vec<Edit>,
    colors: &'a SignalColors,
    node_rects: &'a mut HashMap<NodeId, egui::Rect>,
    to_global: &'a mut TSTransform,
    /// A transform that replaces the current one.
    fit: Option<TSTransform>,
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
        display_name(self.document, *node)
    }

    fn show_header(
        &mut self,
        node: SnarlId,
        _inputs: &[InPin],
        _outputs: &[OutPin],
        ui: &mut egui::Ui,
        snarl: &mut Snarl<NodeId>,
    ) {
        let id = snarl[node];
        dot(ui, type_color(self.spec(id).describe().type_name));
        ui.add(egui::Label::new(egui::RichText::new(self.title(&id)).strong()).selectable(false));
    }

    fn header_frame(
        &mut self,
        default: egui::Frame,
        node: SnarlId,
        _inputs: &[InPin],
        _outputs: &[OutPin],
        snarl: &Snarl<NodeId>,
    ) -> egui::Frame {
        let color = type_color(self.spec(snarl[node]).describe().type_name);
        default.fill(theme::SURFACE.lerp_to_gamma(color, 0.18))
    }

    fn final_node_rect(
        &mut self,
        node: SnarlId,
        rect: egui::Rect,
        _ui: &mut egui::Ui,
        snarl: &mut Snarl<NodeId>,
    ) {
        self.node_rects.insert(snarl[node], rect);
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
        // snarl blends the colors of a wire's two ends. An input with several wires has no
        // single color, so a neutral one keeps the hue of each wire.
        let color = match pin.remotes.as_slice() {
            [] => return PinInfo::circle().with_fill(theme::TEXT_WEAK),
            [remote] => self.colors.get(snarl[remote.node], remote.output),
            _ => theme::TEXT,
        };
        PinInfo::circle().with_fill(color).with_wire_color(color)
    }

    fn show_output(
        &mut self,
        pin: &OutPin,
        ui: &mut egui::Ui,
        snarl: &mut Snarl<NodeId>,
    ) -> impl SnarlPin + 'static {
        let port = &self.spec(snarl[pin.id.node]).describe().outputs[pin.id.output];
        ui.label(port.name);
        let color = self.colors.get(snarl[pin.id.node], pin.id.output);
        PinInfo::circle().with_fill(color).with_wire_color(color)
    }

    /// Applies a requested fit or zoom. Zooming scales around the view's center within the
    /// limits.
    fn current_transform(&mut self, to_global: &mut TSTransform, _snarl: &mut Snarl<NodeId>) {
        if let Some(fit) = self.fit.take() {
            *to_global = fit;
        }
        if let Some((factor, center)) = self.zoom.take() {
            let target = (to_global.scaling * factor).clamp(MIN_ZOOM, MAX_ZOOM);
            let factor = target / to_global.scaling;
            *to_global = TSTransform::from_translation(center.to_vec2())
                * TSTransform::from_scaling(factor)
                * TSTransform::from_translation(-center.to_vec2())
                * *to_global;
        }
        *self.to_global = *to_global;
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
        for (group, names) in NODE_GROUPS {
            ui.label(theme::caption(group));
            for name in *names {
                if ui.button(*name).clicked() {
                    let id = self.document.allocate_id();
                    let spec = default_spec(name);
                    let position = Position { x: pos.x, y: pos.y };
                    self.edits.push(Edit::AddNode { id, spec, position });
                    ui.close();
                }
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

/// Every node type with its starting parameters.
pub fn default_specs() -> Vec<(&'static str, NodeSpec)> {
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
        (
            "Quadcopter",
            NodeSpec::Quadcopter(QuadcopterParams::default()),
        ),
        ("Mixer", NodeSpec::Mixer(MixerParams::default())),
        ("Sum", NodeSpec::Sum),
        ("Split", NodeSpec::Split),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_node_type_is_in_the_menu_once() {
        let mut grouped: Vec<&str> = NODE_GROUPS
            .iter()
            .flat_map(|(_, names)| names.iter().copied())
            .collect();
        let mut known: Vec<&str> = default_specs().into_iter().map(|(name, _)| name).collect();
        grouped.sort_unstable();
        known.sort_unstable();
        assert_eq!(grouped, known);
    }

    #[test]
    fn fitting_shows_all_of_a_large_graph_and_does_not_enlarge_a_small_one() {
        let rect = |x, y, w, h| egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
        let view = rect(160.0, 70.0, 1000.0, 500.0);

        let large = rect(-400.0, -100.0, 2000.0, 700.0);
        assert!(view.contains_rect(fitting_transform(large, view) * large));

        let small = rect(5000.0, 0.0, 100.0, 100.0);
        let fit = fitting_transform(small, view);
        assert_eq!(fit.scaling, 1.0);
        assert!(view.contains_rect(fit * small));
    }

    #[test]
    fn colors_are_distinct_until_all_are_used_and_stay_with_their_output() {
        let mut document = Document::new();
        let ids: Vec<NodeId> = (0..4).map(|_| document.allocate_id()).collect();
        let mut colors = SignalColors::default();
        for &id in &ids {
            colors.assign(id, 2);
        }
        let mut seen: Vec<usize> = colors.assigned.values().flatten().copied().collect();
        seen.sort_unstable();
        assert_eq!(seen, (0..theme::SIGNALS.len()).collect::<Vec<_>>());

        let kept = colors.get(ids[3], 1);
        let freed = colors.get(ids[0], 0);
        colors.release(ids[0]);
        assert_eq!(colors.get(ids[3], 1), kept);
        let new = document.allocate_id();
        colors.assign(new, 1);
        assert_eq!(colors.get(new, 0), freed);
    }
}
