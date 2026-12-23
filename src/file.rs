//! Saving and loading documents as human-readable RON text.
//!
//! A file has three sections. `nodes` and `wires` are the graph's meaning, `layout` is where
//! the editor draws each node. Loading replays the file as edits, so the document's own
//! checks apply to files too, and any problem refuses the whole file.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::document::{Document, Edit, EditError, NodeId, Position, Wire};
use crate::nodes::NodeSpec;

#[derive(Serialize, Deserialize)]
struct GraphFile {
    nodes: Vec<FileNode>,
    wires: Vec<Wire>,
    layout: BTreeMap<NodeId, Position>,
}

#[derive(Serialize, Deserialize)]
struct FileNode {
    id: NodeId,
    spec: NodeSpec,
}

/// Why a file was refused. Nothing is loaded in that case.
#[derive(Debug, Clone, PartialEq)]
pub enum LoadError {
    /// Not valid RON, or values that don't fit, e.g. output limits with min above max.
    Syntax(String),
    /// The content is inconsistent, e.g. a wire to a node the file doesn't have.
    Edit(EditError),
    /// A layout entry for a node that isn't in the file.
    UnknownLayoutNode(NodeId),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Syntax(message) => write!(f, "not a valid graph file, {message}"),
            LoadError::Edit(error) => write!(f, "inconsistent graph file, {error:?}"),
            LoadError::UnknownLayoutNode(id) => {
                write!(
                    f,
                    "the layout names node {id:?}, which the file doesn't have"
                )
            }
        }
    }
}

/// The document as RON text.
pub fn save(document: &Document) -> String {
    let file = GraphFile {
        nodes: document
            .node_ids()
            .map(|id| FileNode {
                id,
                spec: document.spec(id).expect("listed id").clone(),
            })
            .collect(),
        wires: document.wires().to_vec(),
        layout: document
            .node_ids()
            .map(|id| (id, document.position(id).expect("listed id")))
            .collect(),
    };
    let config = ron::ser::PrettyConfig::new();
    ron::ser::to_string_pretty(&file, config).expect("documents always serialize")
}

/// A document from RON text. A node without a layout entry is placed at the origin.
pub fn load(text: &str) -> Result<Document, LoadError> {
    let file: GraphFile = ron::from_str(text).map_err(|e| LoadError::Syntax(e.to_string()))?;

    if let Some(&id) = file
        .layout
        .keys()
        .find(|id| !file.nodes.iter().any(|node| node.id == **id))
    {
        return Err(LoadError::UnknownLayoutNode(id));
    }

    let mut document = Document::new();
    for node in file.nodes {
        let position = file
            .layout
            .get(&node.id)
            .copied()
            .unwrap_or(Position { x: 0.0, y: 0.0 });
        let edit = Edit::AddNode {
            id: node.id,
            spec: node.spec,
            position,
        };
        document.apply(edit).map_err(LoadError::Edit)?;
    }
    for wire in file.wires {
        document
            .apply(Edit::Connect(wire))
            .map_err(LoadError::Edit)?;
    }
    Ok(document)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Build;
    use crate::nodes::pid::{OutputLimits, PidParams};
    use crate::nodes::plant::PlantParams;
    use crate::nodes::quadcopter::QuadcopterParams;
    use crate::nodes::source::SourceParams;
    use crate::nodes::viewer::ViewerParams;
    use crate::validator::validate;
    use std::time::Duration;

    fn add(doc: &mut Document, spec: NodeSpec, x: f32) -> NodeId {
        let id = doc.allocate_id();
        doc.apply(Edit::AddNode {
            id,
            spec,
            position: Position { x, y: 2.0 * x },
        })
        .expect("add");
        id
    }

    /// A document using every kind of value a file must carry: enums with fields, an
    /// optional struct with an invariant, and a duration.
    fn sample() -> Document {
        let mut doc = Document::new();
        let source = add(
            &mut doc,
            NodeSpec::Source(SourceParams::Sine {
                offset: 0.5,
                amplitude: 2.0,
                frequency_hz: 0.25,
            }),
            10.0,
        );
        let pid = add(
            &mut doc,
            NodeSpec::Pid(PidParams {
                kp: 8.0,
                ki: 0.0,
                kd: 3.5,
                output_limits: Some(OutputLimits::new(-5.0, 5.0).unwrap()),
            }),
            20.0,
        );
        let viewer = add(
            &mut doc,
            NodeSpec::Viewer(ViewerParams {
                window: Duration::from_millis(7500),
            }),
            30.0,
        );
        add(
            &mut doc,
            NodeSpec::Quadcopter(QuadcopterParams::default()),
            40.0,
        );
        for (from, to, to_input) in [(source, pid, 0), (pid, viewer, 0)] {
            let wire = Wire {
                from,
                from_output: 0,
                to,
                to_input,
            };
            doc.apply(Edit::Connect(wire)).expect("connect");
        }
        doc
    }

    #[test]
    fn saving_and_loading_gives_the_same_document() {
        let doc = sample();

        let loaded = load(&save(&doc)).expect("own files load");

        assert_eq!(loaded, doc);
    }

    #[test]
    fn file_is_readable_text() {
        let text = save(&sample());

        assert!(text.contains("kd: 3.5"), "{text}");
        assert!(text.contains("window: 7.5"), "{text}");
        assert!(text.contains("layout"), "{text}");
    }

    #[test]
    fn loaded_document_hands_out_new_ids_above_the_file() {
        let mut loaded = load(&save(&sample())).unwrap();

        let id = loaded.allocate_id();

        assert!(loaded.node_ids().all(|existing| existing < id));
    }

    #[test]
    fn malformed_text_is_refused() {
        assert!(matches!(load("(nodes: ["), Err(LoadError::Syntax(_))));
    }

    #[test]
    fn unordered_limits_in_a_file_are_refused() {
        let text = save(&sample()).replace("min: -5.0", "min: 9.0");

        assert!(matches!(load(&text), Err(LoadError::Syntax(_))), "{text}");
    }

    #[test]
    fn wire_to_a_missing_node_is_refused() {
        let text =
            "(nodes: [], wires: [(from: 0, from_output: 0, to: 1, to_input: 0)], layout: {})";

        assert!(matches!(
            load(text),
            Err(LoadError::Edit(EditError::UnknownNode(_)))
        ));
    }

    #[test]
    fn duplicate_node_ids_are_refused() {
        let text = "(nodes: [(id: 0, spec: Sum), (id: 0, spec: Sum)], wires: [], layout: {})";

        assert!(matches!(
            load(text),
            Err(LoadError::Edit(EditError::NodeExists(_)))
        ));
    }

    #[test]
    fn layout_for_an_unknown_node_is_refused() {
        let text = "(nodes: [(id: 0, spec: Sum)], wires: [], layout: {5: (x: 0.0, y: 0.0)})";

        assert!(matches!(load(text), Err(LoadError::UnknownLayoutNode(_))));
    }

    #[test]
    fn an_invalid_graph_can_be_saved_and_loaded() {
        // A Plant without a wire is work in progress: the file keeps it, the validator still
        // reports it after loading.
        let mut doc = Document::new();
        add(
            &mut doc,
            NodeSpec::Plant(PlantParams {
                inertia: 1.0,
                damping: 1.0,
                initial_angle: 0.0,
                initial_rate: 0.0,
            }),
            0.0,
        );

        let loaded = load(&save(&doc)).expect("invalid graphs still load");
        let Build { graph, .. } = loaded.build();

        let errors = match validate(graph) {
            Ok(_) => panic!("the unwired Plant must still be rejected"),
            Err((_, errors)) => errors,
        };
        assert_eq!(errors.len(), 1);
    }
}
