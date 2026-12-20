use std::time::Duration;

use crate::node::{
    InputKind, InputPort, Inputs, Node, NodeDescriptor, Outputs, ParamChange, StepContext,
};
use crate::signal::SignalType;
use serde::{Deserialize, Serialize};

/// Marks signals to be plotted. Every wire into `signals` becomes one line.
///
/// The Viewer computes and stores nothing. The live driver already records every output,
/// so a plot reads the wired outputs from there, showing the last `window` of time.
#[derive(Debug)]
pub struct Viewer {
    params: ViewerParams,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ViewerParams {
    /// How much of the most recent simulated time the plot shows. Saved as seconds.
    #[serde(with = "seconds")]
    pub window: Duration,
}

/// A `Duration` as a plain number of seconds in files, e.g. `window: 10.0`.
mod seconds {
    use std::time::Duration;

    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(duration: &Duration, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_f64(duration.as_secs_f64())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Duration, D::Error> {
        let seconds = f64::deserialize(deserializer)?;
        Duration::try_from_secs_f64(seconds).map_err(D::Error::custom)
    }
}

impl Viewer {
    // PORTS:
    pub const IN_SIGNALS: usize = 0;

    pub fn new(params: ViewerParams) -> Self {
        Viewer { params }
    }

    /// The window decides how much history the live driver keeps, so a change needs a
    /// restart.
    pub fn set_params(&mut self, params: ViewerParams) -> ParamChange {
        if params != self.params {
            return ParamChange::NeedsRestart;
        }
        ParamChange::Live
    }

    pub fn window(&self) -> Duration {
        self.params.window
    }
}

impl Node for Viewer {
    fn compute_outputs(&self, _inputs: &Inputs, _ctx: &StepContext, _outputs: &mut Outputs) {}

    fn describe() -> NodeDescriptor {
        NodeDescriptor {
            type_name: "Viewer",
            inputs: &[InputPort {
                name: "signals",
                signal_type: SignalType::Scalar,
                kind: InputKind::OneOrMore,
                // The Viewer has no outputs, so nothing in the same step can depend on its
                // inputs. A loop through a Viewer is impossible either way.
                feedthrough: false,
            }],
            outputs: &[],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{Connection, Graph};
    use crate::nodes::AnyNode;
    use crate::nodes::source::{Source, SourceParams};
    use crate::validator::{ValidationError, validate};

    fn viewer() -> Viewer {
        Viewer::new(ViewerParams {
            window: Duration::from_secs(5),
        })
    }

    #[test]
    fn descriptor_has_one_multi_wire_input_and_no_outputs() {
        let d = Viewer::describe();

        assert_eq!(d.inputs.len(), 1);
        assert_eq!(d.outputs.len(), 0);
        assert_eq!(d.inputs[Viewer::IN_SIGNALS].name, "signals");
        assert_eq!(d.inputs[Viewer::IN_SIGNALS].kind, InputKind::OneOrMore);
        assert!(!d.inputs[Viewer::IN_SIGNALS].feedthrough);
    }

    #[test]
    fn window_is_the_configured_one() {
        assert_eq!(viewer().window(), Duration::from_secs(5));
    }

    #[test]
    fn viewer_needs_at_least_one_wire() {
        let graph = Graph {
            nodes: vec![AnyNode::Viewer(viewer())],
            connections: vec![],
        };

        let errors = match validate(graph) {
            Ok(_) => panic!("a Viewer without wires must be rejected"),
            Err((_, errors)) => errors,
        };

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::UnconnectedInput {
                    node: 0,
                    input: Viewer::IN_SIGNALS
                }]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn viewer_accepts_several_wires() {
        let source = || AnyNode::Source(Source::new(SourceParams::Constant { value: 1.0 }));
        let wire = |from_node| Connection {
            from_node,
            from_output: Source::OUT_VALUE,
            to_node: 2,
            to_input: Viewer::IN_SIGNALS,
        };
        let graph = Graph {
            nodes: vec![source(), source(), AnyNode::Viewer(viewer())],
            connections: vec![wire(0), wire(1)],
        };

        assert!(validate(graph).is_ok());
    }
}
