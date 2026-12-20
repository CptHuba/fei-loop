pub mod pid;
pub mod plant;
pub mod source;
pub mod sum;
pub mod viewer;

use crate::node::{Inputs, Node, NodeDescriptor, Outputs, StepContext};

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
