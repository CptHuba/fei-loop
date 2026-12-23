use serde::{Deserialize, Serialize};

pub mod delay;
pub mod low_pass;
pub mod mixer;
pub mod noise;
pub mod pid;
pub mod plant;
pub mod quadcopter;
pub mod source;
pub mod split;
pub mod sum;
pub mod viewer;

use crate::node::{Inputs, Node, NodeDescriptor, Outputs, ParamChange, StepContext};

/// A node's description, meaning its type and parameters without any runtime state.
///
/// This is what the editor's document stores and what a file will save. Building turns it
/// into a fresh `AnyNode` in its initial state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NodeSpec {
    Delay(delay::DelayParams),
    LowPass(low_pass::LowPassParams),
    Mixer(mixer::MixerParams),
    Noise(noise::NoiseParams),
    Pid(pid::PidParams),
    Plant(plant::PlantParams),
    Quadcopter(quadcopter::QuadcopterParams),
    Source(source::SourceParams),
    Sum,
    Viewer(viewer::ViewerParams),
    Split,
}

impl NodeSpec {
    /// A new node in its initial state.
    pub fn build(&self) -> AnyNode {
        match self {
            NodeSpec::Delay(params) => AnyNode::Delay(delay::Delay::new(params.clone())),
            NodeSpec::LowPass(params) => AnyNode::LowPass(low_pass::LowPass::new(params.clone())),
            NodeSpec::Mixer(params) => AnyNode::Mixer(mixer::Mixer::new(params.clone())),
            NodeSpec::Noise(params) => AnyNode::Noise(noise::Noise::new(params.clone())),
            NodeSpec::Pid(params) => AnyNode::Pid(pid::Pid::new(params.clone())),
            NodeSpec::Plant(params) => AnyNode::Plant(plant::Plant::new(params.clone())),
            NodeSpec::Quadcopter(params) => {
                AnyNode::Quadcopter(quadcopter::Quadcopter::new(params.clone()))
            }
            NodeSpec::Source(params) => AnyNode::Source(source::Source::new(params.clone())),
            NodeSpec::Sum => AnyNode::Sum(sum::Sum::new()),
            NodeSpec::Viewer(params) => AnyNode::Viewer(viewer::Viewer::new(params.clone())),
            NodeSpec::Split => AnyNode::Split(split::Split::new()),
        }
    }

    /// The node type's ports, without building a node.
    pub fn describe(&self) -> NodeDescriptor {
        match self {
            NodeSpec::Delay(_) => delay::Delay::describe(),
            NodeSpec::LowPass(_) => low_pass::LowPass::describe(),
            NodeSpec::Mixer(_) => mixer::Mixer::describe(),
            NodeSpec::Noise(_) => noise::Noise::describe(),
            NodeSpec::Pid(_) => pid::Pid::describe(),
            NodeSpec::Plant(_) => plant::Plant::describe(),
            NodeSpec::Quadcopter(_) => quadcopter::Quadcopter::describe(),
            NodeSpec::Source(_) => source::Source::describe(),
            NodeSpec::Sum => sum::Sum::describe(),
            NodeSpec::Viewer(_) => viewer::Viewer::describe(),
            NodeSpec::Split => split::Split::describe(),
        }
    }
}

/// A wrapper around all node types, to conveniently store in contiguous memory
#[derive(Debug)]
pub enum AnyNode {
    Delay(delay::Delay),
    LowPass(low_pass::LowPass),
    Mixer(mixer::Mixer),
    Noise(noise::Noise),
    Pid(pid::Pid),
    Plant(plant::Plant),
    Quadcopter(quadcopter::Quadcopter),
    Source(source::Source),
    Sum(sum::Sum),
    Viewer(viewer::Viewer),
    Split(split::Split),
}

impl AnyNode {
    pub fn compute_outputs(&self, inputs: &Inputs, ctx: &StepContext, outputs: &mut Outputs) {
        match self {
            AnyNode::Delay(node) => node.compute_outputs(inputs, ctx, outputs),
            AnyNode::LowPass(node) => node.compute_outputs(inputs, ctx, outputs),
            AnyNode::Mixer(node) => node.compute_outputs(inputs, ctx, outputs),
            AnyNode::Noise(node) => node.compute_outputs(inputs, ctx, outputs),
            AnyNode::Pid(node) => node.compute_outputs(inputs, ctx, outputs),
            AnyNode::Plant(node) => node.compute_outputs(inputs, ctx, outputs),
            AnyNode::Quadcopter(node) => node.compute_outputs(inputs, ctx, outputs),
            AnyNode::Source(node) => node.compute_outputs(inputs, ctx, outputs),
            AnyNode::Sum(node) => node.compute_outputs(inputs, ctx, outputs),
            AnyNode::Viewer(node) => node.compute_outputs(inputs, ctx, outputs),
            AnyNode::Split(node) => node.compute_outputs(inputs, ctx, outputs),
        }
    }

    pub fn update(&mut self, inputs: &Inputs, ctx: &StepContext) {
        match self {
            AnyNode::Delay(node) => node.update(inputs, ctx),
            AnyNode::LowPass(node) => node.update(inputs, ctx),
            AnyNode::Mixer(node) => node.update(inputs, ctx),
            AnyNode::Noise(node) => node.update(inputs, ctx),
            AnyNode::Pid(node) => node.update(inputs, ctx),
            AnyNode::Plant(node) => node.update(inputs, ctx),
            AnyNode::Quadcopter(node) => node.update(inputs, ctx),
            AnyNode::Source(node) => node.update(inputs, ctx),
            AnyNode::Sum(node) => node.update(inputs, ctx),
            AnyNode::Viewer(node) => node.update(inputs, ctx),
            AnyNode::Split(node) => node.update(inputs, ctx),
        }
    }

    pub fn reset(&mut self) {
        match self {
            AnyNode::Delay(node) => node.reset(),
            AnyNode::LowPass(node) => node.reset(),
            AnyNode::Mixer(node) => node.reset(),
            AnyNode::Noise(node) => node.reset(),
            AnyNode::Pid(node) => node.reset(),
            AnyNode::Plant(node) => node.reset(),
            AnyNode::Quadcopter(node) => node.reset(),
            AnyNode::Source(node) => node.reset(),
            AnyNode::Sum(node) => node.reset(),
            AnyNode::Viewer(node) => node.reset(),
            AnyNode::Split(node) => node.reset(),
        }
    }

    /// Applies `spec`'s parameters between steps. A spec of a different node type changes
    /// nothing and needs a restart.
    pub fn set_params(&mut self, spec: &NodeSpec) -> ParamChange {
        match (self, spec) {
            (AnyNode::Delay(node), NodeSpec::Delay(p)) => node.set_params(p.clone()),
            (AnyNode::LowPass(node), NodeSpec::LowPass(p)) => node.set_params(p.clone()),
            (AnyNode::Mixer(node), NodeSpec::Mixer(p)) => node.set_params(p.clone()),
            (AnyNode::Noise(node), NodeSpec::Noise(p)) => node.set_params(p.clone()),
            (AnyNode::Pid(node), NodeSpec::Pid(p)) => node.set_params(p.clone()),
            (AnyNode::Plant(node), NodeSpec::Plant(p)) => node.set_params(p.clone()),
            (AnyNode::Quadcopter(node), NodeSpec::Quadcopter(p)) => node.set_params(p.clone()),
            (AnyNode::Source(node), NodeSpec::Source(p)) => node.set_params(p.clone()),
            (AnyNode::Sum(_), NodeSpec::Sum) => ParamChange::Live,
            (AnyNode::Viewer(node), NodeSpec::Viewer(p)) => node.set_params(p.clone()),
            (AnyNode::Split(_), NodeSpec::Split) => ParamChange::Live,
            _ => ParamChange::NeedsRestart,
        }
    }

    pub fn describe(&self) -> NodeDescriptor {
        match self {
            AnyNode::Delay(_) => delay::Delay::describe(),
            AnyNode::LowPass(_) => low_pass::LowPass::describe(),
            AnyNode::Mixer(_) => mixer::Mixer::describe(),
            AnyNode::Noise(_) => noise::Noise::describe(),
            AnyNode::Pid(_) => pid::Pid::describe(),
            AnyNode::Plant(_) => plant::Plant::describe(),
            AnyNode::Quadcopter(_) => quadcopter::Quadcopter::describe(),
            AnyNode::Source(_) => source::Source::describe(),
            AnyNode::Sum(_) => sum::Sum::describe(),
            AnyNode::Viewer(_) => viewer::Viewer::describe(),
            AnyNode::Split(_) => split::Split::describe(),
        }
    }
}

/// Test helpers shared by the node modules.
#[cfg(test)]
pub(crate) mod testing {
    use crate::node::{Inputs, Node, Outputs, StepContext};
    use crate::signal::Signal;

    /// Runs a node with one input port and one output port over `inputs`, one step per value,
    /// with both phases. Returns the output of every step.
    pub fn run_single_port<N: Node>(node: &mut N, inputs: &[f64], dt: f64) -> Vec<f64> {
        inputs
            .iter()
            .enumerate()
            .map(|(step_index, &value)| {
                let values = [Signal::Scalar(value)];
                let inputs = Inputs::new(&values, &[0, 1]);
                let ctx = StepContext {
                    step_index: step_index as u64,
                    dt,
                };
                let mut outputs = [Signal::Scalar(0.0)];
                node.compute_outputs(&inputs, &ctx, &mut Outputs::new(&mut outputs));
                node.update(&inputs, &ctx);
                outputs[0].scalar()
            })
            .collect()
    }
}
