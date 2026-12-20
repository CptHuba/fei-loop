//! The editor's document, the single source of truth for a graph's structure.
//!
//! Nodes are kept as descriptions under stable ids, and every change is an `Edit` value.
//! Applying an edit returns its inverse, which is what undo needs. Building turns the
//! document into a positional `Graph` with fresh nodes for the validator and engine.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::graph::{Connection, Graph};
use crate::nodes::NodeSpec;

/// Stable identity of a node in a document. Ids are handed out by the document in increasing
/// order and never given to a different node, even after a removal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NodeId(u64);

/// Where a node is drawn in the editor. Layout only, it has no effect on the simulation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub x: f32,
    pub y: f32,
}

/// A connection between nodes, referring to them by id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wire {
    pub from: NodeId,
    pub from_output: usize,
    pub to: NodeId,
    pub to_input: usize,
}

/// One change to a document.
#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    AddNode {
        id: NodeId,
        spec: NodeSpec,
        position: Position,
    },
    /// Removes a node and every wire attached to it.
    RemoveNode {
        id: NodeId,
    },
    /// Puts a removed node back, with its wires at their old places. The inverse of
    /// `RemoveNode`.
    RestoreNode {
        id: NodeId,
        spec: NodeSpec,
        position: Position,
        /// The removed wires with their former index in the wire list, ascending.
        wires: Vec<(usize, Wire)>,
    },
    Connect(Wire),
    Disconnect(Wire),
    /// Replaces a node's parameters. The node type must stay the same.
    SetParameters {
        id: NodeId,
        spec: NodeSpec,
    },
}

/// Why an edit could not be applied. The document is unchanged when this is returned.
#[derive(Debug, Clone, PartialEq)]
pub enum EditError {
    UnknownNode(NodeId),
    NodeExists(NodeId),
    /// The wire names a port the node type doesn't have.
    NoSuchPort(Wire),
    WireExists(Wire),
    NoSuchWire(Wire),
    /// `SetParameters` with a different node type.
    TypeChanged(NodeId),
}

#[derive(Debug, Clone, PartialEq)]
struct DocumentNode {
    spec: NodeSpec,
    position: Position,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Document {
    /// Ordered by id, so building always gives the same node positions.
    nodes: BTreeMap<NodeId, DocumentNode>,
    wires: Vec<Wire>,
    next_id: u64,
}

impl Document {
    pub fn new() -> Self {
        Self::default()
    }

    /// A new id that no node in this document has had before.
    pub fn allocate_id(&mut self) -> NodeId {
        let id = NodeId(self.next_id);
        self.next_id += 1;
        id
    }

    /// Applies `edit` and returns the edit that undoes it.
    pub fn apply(&mut self, edit: Edit) -> Result<Edit, EditError> {
        match edit {
            Edit::AddNode { id, spec, position } => {
                self.insert_node(id, spec, position)?;
                Ok(Edit::RemoveNode { id })
            }
            Edit::RemoveNode { id } => self.remove_node(id),
            Edit::RestoreNode {
                id,
                spec,
                position,
                wires,
            } => {
                self.insert_node(id, spec, position)?;
                // Ascending indices, so each insert lands where the wire used to be.
                for (index, wire) in wires {
                    self.wires.insert(index.min(self.wires.len()), wire);
                }
                Ok(Edit::RemoveNode { id })
            }
            Edit::Connect(wire) => {
                self.check_wire(wire)?;
                if self.wires.contains(&wire) {
                    return Err(EditError::WireExists(wire));
                }
                self.wires.push(wire);
                Ok(Edit::Disconnect(wire))
            }
            Edit::Disconnect(wire) => {
                let index = self
                    .wires
                    .iter()
                    .position(|w| *w == wire)
                    .ok_or(EditError::NoSuchWire(wire))?;
                self.wires.remove(index);
                Ok(Edit::Connect(wire))
            }
            Edit::SetParameters { id, spec } => {
                let node = self.nodes.get_mut(&id).ok_or(EditError::UnknownNode(id))?;
                if std::mem::discriminant(&node.spec) != std::mem::discriminant(&spec) {
                    return Err(EditError::TypeChanged(id));
                }
                let old = std::mem::replace(&mut node.spec, spec);
                Ok(Edit::SetParameters { id, spec: old })
            }
        }
    }

    pub fn spec(&self, id: NodeId) -> Option<&NodeSpec> {
        self.nodes.get(&id).map(|node| &node.spec)
    }

    pub fn position(&self, id: NodeId) -> Option<Position> {
        self.nodes.get(&id).map(|node| node.position)
    }

    /// Records where the editor currently draws a node. Layout only, so this is not an edit.
    pub fn set_position(&mut self, id: NodeId, position: Position) {
        if let Some(node) = self.nodes.get_mut(&id) {
            node.position = position;
        }
    }

    /// All node ids, ascending.
    pub fn node_ids(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.nodes.keys().copied()
    }

    pub fn wires(&self) -> &[Wire] {
        &self.wires
    }

    /// A positional graph with fresh nodes, for the validator. Node positions follow id order,
    /// and connection `i` is wire `i`, so validation errors map back through `Build`.
    pub fn build(&self) -> Build {
        let ids: Vec<NodeId> = self.node_ids().collect();
        let position_of = |id: NodeId| ids.binary_search(&id).expect("wires only join nodes");

        let graph = Graph {
            nodes: self.nodes.values().map(|node| node.spec.build()).collect(),
            connections: self
                .wires
                .iter()
                .map(|wire| Connection {
                    from_node: position_of(wire.from),
                    from_output: wire.from_output,
                    to_node: position_of(wire.to),
                    to_input: wire.to_input,
                })
                .collect(),
        };
        Build {
            graph,
            ids: NodeIds(ids),
        }
    }

    fn insert_node(
        &mut self,
        id: NodeId,
        spec: NodeSpec,
        position: Position,
    ) -> Result<(), EditError> {
        if self.nodes.contains_key(&id) {
            return Err(EditError::NodeExists(id));
        }
        self.nodes.insert(id, DocumentNode { spec, position });
        // Keep handing out ids above every id ever seen.
        self.next_id = self.next_id.max(id.0 + 1);
        Ok(())
    }

    fn remove_node(&mut self, id: NodeId) -> Result<Edit, EditError> {
        let node = self.nodes.remove(&id).ok_or(EditError::UnknownNode(id))?;

        let mut removed = Vec::new();
        let mut kept = Vec::with_capacity(self.wires.len());
        for (index, wire) in self.wires.drain(..).enumerate() {
            if wire.from == id || wire.to == id {
                removed.push((index, wire));
            } else {
                kept.push(wire);
            }
        }
        self.wires = kept;

        Ok(Edit::RestoreNode {
            id,
            spec: node.spec,
            position: node.position,
            wires: removed,
        })
    }

    /// Both ends must be existing nodes with those ports.
    fn check_wire(&self, wire: Wire) -> Result<(), EditError> {
        let source = self
            .spec(wire.from)
            .ok_or(EditError::UnknownNode(wire.from))?;
        let target = self.spec(wire.to).ok_or(EditError::UnknownNode(wire.to))?;
        if wire.from_output >= source.describe().outputs.len()
            || wire.to_input >= target.describe().inputs.len()
        {
            return Err(EditError::NoSuchPort(wire));
        }
        Ok(())
    }
}

/// A document built into a positional graph, with the ids behind each position.
///
/// The two are separate fields so the graph can be moved into the validator while the ids
/// stay available to map its errors back.
pub struct Build {
    pub graph: Graph,
    pub ids: NodeIds,
}

/// The id of the node at each position of a built graph.
#[derive(Debug, Clone)]
pub struct NodeIds(Vec<NodeId>);

impl NodeIds {
    /// The id of the node at `position` in the graph, e.g. for a validation error.
    pub fn id_of(&self, position: usize) -> NodeId {
        self.0[position]
    }

    /// The position of node `id` in the graph.
    pub fn position_of(&self, id: NodeId) -> Option<usize> {
        self.0.binary_search(&id).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nodes::plant::{Plant, PlantParams};
    use crate::nodes::source::{Source, SourceParams};
    use crate::validator::{ValidationError, validate};

    const AT: Position = Position { x: 0.0, y: 0.0 };

    fn source_spec() -> NodeSpec {
        NodeSpec::Source(SourceParams::Constant { value: 1.0 })
    }

    fn plant_spec() -> NodeSpec {
        NodeSpec::Plant(PlantParams {
            inertia: 1.0,
            damping: 0.5,
            initial_angle: 0.0,
            initial_rate: 0.0,
        })
    }

    fn add(doc: &mut Document, spec: NodeSpec) -> NodeId {
        let id = doc.allocate_id();
        doc.apply(Edit::AddNode {
            id,
            spec,
            position: AT,
        })
        .expect("add node");
        id
    }

    fn wire(from: NodeId, to: NodeId) -> Wire {
        Wire {
            from,
            from_output: Source::OUT_VALUE,
            to,
            to_input: Plant::IN_ACTUATOR,
        }
    }

    /// A Source wired into a Plant.
    fn source_to_plant() -> (Document, NodeId, NodeId) {
        let mut doc = Document::new();
        let source = add(&mut doc, source_spec());
        let plant = add(&mut doc, plant_spec());
        doc.apply(Edit::Connect(wire(source, plant)))
            .expect("connect");
        (doc, source, plant)
    }

    /// Applies `edit`, then its inverse, and checks the document is back where it started.
    fn assert_undoes(mut doc: Document, edit: Edit) {
        let before = doc.clone();
        let inverse = doc.apply(edit).expect("edit applies");
        assert_ne!(doc, before, "the edit should change something");

        doc.apply(inverse).expect("inverse applies");
        assert_eq!(doc, before);
    }

    // ---- Ids ----

    #[test]
    fn ids_are_not_reused_after_a_removal() {
        let mut doc = Document::new();
        let first = add(&mut doc, source_spec());
        doc.apply(Edit::RemoveNode { id: first }).expect("remove");

        let second = add(&mut doc, source_spec());

        assert_ne!(first, second);
    }

    #[test]
    fn adding_an_existing_id_is_rejected() {
        let (mut doc, source, _) = source_to_plant();

        let result = doc.apply(Edit::AddNode {
            id: source,
            spec: source_spec(),
            position: AT,
        });

        assert_eq!(result, Err(EditError::NodeExists(source)));
    }

    // ---- Edits and their inverses ----

    #[test]
    fn removing_a_node_removes_its_wires() {
        let (mut doc, _, plant) = source_to_plant();

        doc.apply(Edit::RemoveNode { id: plant }).expect("remove");

        assert!(doc.wires().is_empty());
        assert_eq!(doc.spec(plant), None);
    }

    #[test]
    fn add_node_is_undone_by_its_inverse() {
        let (mut doc, _, _) = source_to_plant();
        let id = doc.allocate_id();

        assert_undoes(
            doc,
            Edit::AddNode {
                id,
                spec: source_spec(),
                position: AT,
            },
        );
    }

    #[test]
    fn remove_node_is_undone_with_its_wires_in_place() {
        // Restoring a node must put its wires back at their old indices, so connection
        // indices (and validation errors) stay the same.
        let mut doc = Document::new();
        let a = add(&mut doc, source_spec());
        let b = add(&mut doc, source_spec());
        let plant = add(&mut doc, plant_spec());
        let other_plant = add(&mut doc, plant_spec());
        doc.apply(Edit::Connect(wire(a, plant))).unwrap();
        doc.apply(Edit::Connect(wire(b, other_plant))).unwrap();
        doc.apply(Edit::Connect(wire(a, other_plant))).unwrap();

        assert_undoes(doc, Edit::RemoveNode { id: b });
    }

    #[test]
    fn connect_and_disconnect_undo_each_other() {
        let (doc, source, plant) = source_to_plant();

        assert_undoes(doc.clone(), Edit::Disconnect(wire(source, plant)));

        let mut unwired = doc;
        unwired
            .apply(Edit::Disconnect(wire(source, plant)))
            .unwrap();
        assert_undoes(unwired, Edit::Connect(wire(source, plant)));
    }

    #[test]
    fn set_parameters_is_undone_by_its_inverse() {
        let (doc, source, _) = source_to_plant();

        assert_undoes(
            doc,
            Edit::SetParameters {
                id: source,
                spec: NodeSpec::Source(SourceParams::Constant { value: 2.0 }),
            },
        );
    }

    // ---- Rejected edits leave the document unchanged ----

    #[test]
    fn rejected_edits_change_nothing() {
        let (doc, source, plant) = source_to_plant();
        let unknown = NodeId(99);

        let cases = [
            (
                Edit::RemoveNode { id: unknown },
                EditError::UnknownNode(unknown),
            ),
            (
                Edit::Connect(wire(source, unknown)),
                EditError::UnknownNode(unknown),
            ),
            (
                Edit::Connect(wire(source, plant)),
                EditError::WireExists(wire(source, plant)),
            ),
            (
                Edit::Disconnect(wire(plant, source)),
                EditError::NoSuchWire(wire(plant, source)),
            ),
            (
                Edit::SetParameters {
                    id: source,
                    spec: plant_spec(),
                },
                EditError::TypeChanged(source),
            ),
        ];

        for (edit, expected) in cases {
            let mut copy = doc.clone();
            assert_eq!(copy.apply(edit), Err(expected));
            assert_eq!(copy, doc);
        }
    }

    #[test]
    fn wire_to_a_missing_port_is_rejected() {
        let (mut doc, source, plant) = source_to_plant();
        let bad = Wire {
            from: source,
            from_output: Source::OUT_VALUE,
            to: plant,
            to_input: 1, // Plant has a single input
        };

        assert_eq!(
            doc.apply(Edit::Connect(bad)),
            Err(EditError::NoSuchPort(bad))
        );
    }

    // ---- Building ----

    #[test]
    fn built_graph_is_accepted_by_the_validator() {
        let (doc, _, _) = source_to_plant();

        assert!(validate(doc.build().graph).is_ok());
    }

    #[test]
    fn validation_errors_map_back_to_ids() {
        // After removing the Source, the unwired Plant sits at position 0 but keeps its id.
        let (mut doc, source, plant) = source_to_plant();
        doc.apply(Edit::RemoveNode { id: source }).unwrap();

        let Build { graph, ids } = doc.build();
        assert_eq!(ids.position_of(plant), Some(0));
        let errors = match validate(graph) {
            Ok(_) => panic!("an unwired Plant must be rejected"),
            Err((_, errors)) => errors,
        };

        let [ValidationError::UnconnectedInput { node, .. }] = errors.as_slice() else {
            panic!("{errors:?}");
        };
        assert_eq!(ids.id_of(*node), plant);
    }
}
