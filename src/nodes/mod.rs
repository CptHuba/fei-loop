pub mod pid;
pub mod plant;
pub mod source;
pub mod sum;
pub mod viewer;

use crate::node::{Inputs, Node, NodeDescriptor, Outputs, StepContext};

/// A node's description, meaning its type and parameters without any runtime state.
///
/// This is what the editor's document stores and what a file will save. Building turns it
/// into a fresh `AnyNode` in its initial state.
#[derive(Debug, Clone, PartialEq)]
pub enum NodeSpec {
    Pid(pid::PidParams),
    Plant(plant::PlantParams),
    Source(source::SourceParams),
    Sum,
    Viewer(viewer::ViewerParams),
}

impl NodeSpec {
    /// A new node in its initial state.
    pub fn build(&self) -> AnyNode {
        match self {
            NodeSpec::Pid(params) => AnyNode::Pid(pid::Pid::new(params.clone())),
            NodeSpec::Plant(params) => AnyNode::Plant(plant::Plant::new(params.clone())),
            NodeSpec::Source(params) => AnyNode::Source(source::Source::new(params.clone())),
            NodeSpec::Sum => AnyNode::Sum(sum::Sum::new()),
            NodeSpec::Viewer(params) => AnyNode::Viewer(viewer::Viewer::new(params.clone())),
        }
    }

    /// The node type's ports, without building a node.
    pub fn describe(&self) -> NodeDescriptor {
        match self {
            NodeSpec::Pid(_) => pid::Pid::describe(),
            NodeSpec::Plant(_) => plant::Plant::describe(),
            NodeSpec::Source(_) => source::Source::describe(),
            NodeSpec::Sum => sum::Sum::describe(),
            NodeSpec::Viewer(_) => viewer::Viewer::describe(),
        }
    }
}

/// A wrapper around all node types, to conveniently store in contiguous memory
#[derive(Debug)]
pub enum AnyNode {
    Pid(pid::Pid),
    Plant(plant::Plant),
    Source(source::Source),
    Sum(sum::Sum),
    Viewer(viewer::Viewer),
}

impl AnyNode {
    pub fn compute_outputs(&self, inputs: &Inputs, ctx: &StepContext, outputs: &mut Outputs) {
        match self {
            AnyNode::Pid(node) => node.compute_outputs(inputs, ctx, outputs),
            AnyNode::Plant(node) => node.compute_outputs(inputs, ctx, outputs),
            AnyNode::Source(node) => node.compute_outputs(inputs, ctx, outputs),
            AnyNode::Sum(node) => node.compute_outputs(inputs, ctx, outputs),
            AnyNode::Viewer(node) => node.compute_outputs(inputs, ctx, outputs),
        }
    }

    pub fn update(&mut self, inputs: &Inputs, ctx: &StepContext) {
        match self {
            AnyNode::Pid(node) => node.update(inputs, ctx),
            AnyNode::Plant(node) => node.update(inputs, ctx),
            AnyNode::Source(node) => node.update(inputs, ctx),
            AnyNode::Sum(node) => node.update(inputs, ctx),
            AnyNode::Viewer(node) => node.update(inputs, ctx),
        }
    }

    pub fn reset(&mut self) {
        match self {
            AnyNode::Pid(node) => node.reset(),
            AnyNode::Plant(node) => node.reset(),
            AnyNode::Source(node) => node.reset(),
            AnyNode::Sum(node) => node.reset(),
            AnyNode::Viewer(node) => node.reset(),
        }
    }

    pub fn describe(&self) -> NodeDescriptor {
        match self {
            AnyNode::Pid(_) => pid::Pid::describe(),
            AnyNode::Plant(_) => plant::Plant::describe(),
            AnyNode::Source(_) => source::Source::describe(),
            AnyNode::Sum(_) => sum::Sum::describe(),
            AnyNode::Viewer(_) => viewer::Viewer::describe(),
        }
    }
}
