pub mod plant;
pub mod source;

use crate::node::{Node, NodeDescriptor, StepContext};
use crate::signal::Signal;

/// A wrapper around all node types, to conveniently store in contiguous memory
#[derive(Debug)]
pub enum AnyNode {
    Plant(plant::Plant),
    Source(source::Source),
}

impl AnyNode {
    pub fn compute_outputs(&self, inputs: &[Signal], ctx: &StepContext, outputs: &mut [Signal]) {
        match self {
            AnyNode::Plant(node) => node.compute_outputs(inputs, ctx, outputs),
            AnyNode::Source(node) => node.compute_outputs(inputs, ctx, outputs),
        }
    }

    pub fn update(&mut self, inputs: &[Signal], ctx: &StepContext) {
        match self {
            AnyNode::Plant(node) => node.update(inputs, ctx),
            AnyNode::Source(node) => node.update(inputs, ctx),
        }
    }

    pub fn reset(&mut self) {
        match self {
            AnyNode::Plant(node) => node.reset(),
            AnyNode::Source(node) => node.reset(),
        }
    }

    pub fn describe(&self) -> NodeDescriptor {
        match self {
            AnyNode::Plant(_) => plant::Plant::describe(),
            AnyNode::Source(_) => source::Source::describe(),
        }
    }
}
