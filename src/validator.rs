use crate::graph::{Connection, Graph};
use crate::node::InputKind;
use crate::signal::SignalType;

use std::collections::BTreeSet;

pub struct VerifiedGraph {
    /// Execution order (nodes) for the engine
    order: Vec<usize>,
    /// Graph that was passed to the validator (moved through)
    graph: Graph,
}

impl VerifiedGraph {
    /// Hands the graph and its execution order to the engine. Consumes the proof.
    pub(crate) fn into_parts(self) -> (Graph, Vec<usize>) {
        (self.graph, self.order)
    }
}

#[derive(Debug)]
pub enum ValidationError {
    /// A connection refers to a node or port that does not exist.
    DanglingReference { connection: usize },
    /// An input port has no connection.
    UnconnectedInput { node: usize, input: usize },
    /// A `Required` input has more than one connection.
    MultipleConnections {
        node: usize,
        input: usize,
        connections: Vec<usize>,
    },
    /// A connection joins ports of different signal types.
    TypeMismatch {
        connection: usize,
        from_node: usize,
        from_output: usize,
        to_node: usize,
        to_input: usize,
        got: SignalType,
        expected: SignalType,
    },
    /// Nodes connected in a cycle with direct feedthrough on every input along it.
    AlgebraicLoop { nodes: Vec<usize> },
}

pub fn validate(graph: Graph) -> Result<VerifiedGraph, (Graph, Vec<ValidationError>)> {
    let mut errors: Vec<ValidationError> = Vec::new();

    // One entry per connection.
    let dangling: Vec<bool> = graph
        .connections
        .iter()
        .map(|connection| is_dangling(&graph, connection))
        .collect();

    for (index, &is_dangling) in dangling.iter().enumerate() {
        if is_dangling {
            errors.push(ValidationError::DanglingReference { connection: index });
        }
    }

    check_input_wire_counts(&graph, &mut errors);
    check_signal_types(&graph, &mut errors);

    let order = match kahn_topological_sort(&graph) {
        Ok(order) => Some(order),
        Err(leftovers) => {
            for nodes in find_algebraic_loops(&graph, &leftovers) {
                errors.push(ValidationError::AlgebraicLoop { nodes });
            }
            None
        }
    };

    match order {
        Some(order) if errors.is_empty() => Ok(VerifiedGraph { order, graph }),
        _ => Err((graph, errors)),
    }
}

/// Checks every input port's wire count against its kind.
///
/// A wire counts towards its destination port whenever that port exists, even if the wire's
/// source is dangling. An error is only reported if it would remain after the other errors
/// are fixed. Errors are appended in node order, then input order.
fn check_input_wire_counts(graph: &Graph, errors: &mut Vec<ValidationError>) {
    // For each node and input port: the indices of the connections into it, ascending.
    let mut wires: Vec<Vec<Vec<usize>>> = graph
        .nodes
        .iter()
        .map(|node| vec![Vec::new(); node.describe().inputs.len()])
        .collect();

    for (index, connection) in graph.connections.iter().enumerate() {
        if destination_exists(graph, connection) {
            wires[connection.to_node][connection.to_input].push(index);
        }
    }

    for (node, ports) in wires.into_iter().enumerate() {
        let descriptor = graph.nodes[node].describe();
        for (input, connections) in ports.into_iter().enumerate() {
            // Exhaustive on purpose, a new InputKind must decide its rule here.
            let error = match descriptor.inputs[input].kind {
                InputKind::One => match connections.len() {
                    0 => Some(ValidationError::UnconnectedInput { node, input }),
                    1 => None,
                    _ => Some(ValidationError::MultipleConnections {
                        node,
                        input,
                        connections,
                    }),
                },
                InputKind::OneOrMore if connections.is_empty() => {
                    Some(ValidationError::UnconnectedInput { node, input })
                }
                InputKind::OneOrMore => None,
                InputKind::ZeroOrMore => None,
            };
            errors.extend(error);
        }
    }
}

/// Checks that every wire joins an output and an input of the same signal type.
///
/// Dangling wires are skipped, since a missing port has no type and the wire already has its
/// own error. Errors are appended in connection order.
fn check_signal_types(graph: &Graph, errors: &mut Vec<ValidationError>) {
    for (index, connection) in graph.connections.iter().enumerate() {
        if is_dangling(graph, connection) {
            continue;
        }
        let from_node = &graph.nodes[connection.from_node];
        let to_node = &graph.nodes[connection.to_node];
        let got = from_node.describe().outputs[connection.from_output].signal_type;
        let expected = to_node.describe().inputs[connection.to_input].signal_type;
        if got != expected {
            errors.push(ValidationError::TypeMismatch {
                connection: index,
                from_node: connection.from_node,
                from_output: connection.from_output,
                to_node: connection.to_node,
                to_input: connection.to_input,
                got,
                expected,
            });
        }
    }
}

/// True if either end of `connection` refers to a node or port that does not exist.
fn is_dangling(graph: &Graph, connection: &Connection) -> bool {
    !(source_exists(graph, connection) && destination_exists(graph, connection))
}

fn source_exists(graph: &Graph, connection: &Connection) -> bool {
    graph
        .nodes
        .get(connection.from_node)
        .is_some_and(|node| connection.from_output < node.describe().outputs.len())
}

fn destination_exists(graph: &Graph, connection: &Connection) -> bool {
    graph
        .nodes
        .get(connection.to_node)
        .is_some_and(|node| connection.to_input < node.describe().inputs.len())
}

/// Execution order with Kahn's algorithm (ADR 0001, ADR 0003 decision 5).
///
/// Only wires into feedthrough inputs are dependencies; dangling wires are skipped. Among
/// the nodes that are ready, the smallest index always goes first, so the order is
/// deterministic. Returns the order, or the nodes that could not be ordered.
fn kahn_topological_sort(graph: &Graph) -> Result<Vec<usize>, Vec<usize>> {
    let node_count = graph.nodes.len();
    let mut consumers = vec![Vec::new(); node_count];
    let mut indegree = vec![0; node_count];

    for connection in &graph.connections {
        if is_dangling(graph, connection) {
            continue;
        }
        let input = &graph.nodes[connection.to_node].describe().inputs[connection.to_input];
        if input.feedthrough {
            consumers[connection.from_node].push(connection.to_node);
            indegree[connection.to_node] += 1;
        }
    }

    // A sorted set, so pop_first always yields the smallest ready node.
    // VecDeque takes nodes in the order they became ready, so a node
    // unlocked later with a smaller index would wait behind larger ones. Both orders are
    // correct, but only this one is the specified, predictable order.
    let mut ready: BTreeSet<usize> = (0..node_count)
        .filter(|&node| indegree[node] == 0)
        .collect();
    let mut order = Vec::with_capacity(node_count);

    while let Some(node) = ready.pop_first() {
        order.push(node);
        for &consumer in &consumers[node] {
            indegree[consumer] -= 1;
            if indegree[consumer] == 0 {
                ready.insert(consumer);
            }
        }
    }

    if order.len() == node_count {
        Ok(order)
    } else {
        // Nodes never unlocked are on a feedthrough cycle or downstream of one.
        Err((0..node_count).filter(|&node| indegree[node] > 0).collect())
    }
}

/// Narrows Kahn's leftover nodes down to the actual algebraic loops.
///
/// A strongly connected component is a loop if it has more than one node, or is a single node
/// wired into its own feedthrough input. Leftovers that are only downstream of a loop form no
/// loop and are not reported. Nodes within a loop are sorted, and loops are ordered by their
/// smallest node.
fn find_algebraic_loops(graph: &Graph, leftovers: &[usize]) -> Vec<Vec<usize>> {
    let node_count = graph.nodes.len();
    let mut is_leftover = vec![false; node_count];
    for &node in leftovers {
        is_leftover[node] = true;
    }

    // Feedthrough edges between leftover nodes only, plus which nodes feed themselves.
    let mut consumers = vec![Vec::new(); node_count];
    let mut feeds_itself = vec![false; node_count];
    for connection in &graph.connections {
        if is_dangling(graph, connection) {
            continue;
        }
        let (from, to) = (connection.from_node, connection.to_node);
        let input = &graph.nodes[to].describe().inputs[connection.to_input];
        if input.feedthrough && is_leftover[from] && is_leftover[to] {
            consumers[from].push(to);
            if from == to {
                feeds_itself[from] = true;
            }
        }
    }

    let mut tarjan = Tarjan::new(&consumers);
    for &node in leftovers {
        if tarjan.index[node].is_none() {
            tarjan.visit(node);
        }
    }

    let mut loops: Vec<Vec<usize>> = tarjan
        .components
        .into_iter()
        .filter(|component| component.len() > 1 || feeds_itself[component[0]])
        .map(|mut component| {
            component.sort_unstable();
            component
        })
        .collect();
    loops.sort_unstable_by_key(|component| component[0]);
    loops
}

/// State of Tarjan's strongly connected components algorithm.
///
/// Each node gets a visit `index`. `lowlink` is the smallest index reachable from the node
/// through nodes still on the `stack`. When a node's lowlink equals its own index, it is the
/// root of a component: everything above it on the stack belongs to that component.
struct Tarjan<'a> {
    consumers: &'a [Vec<usize>],
    index: Vec<Option<usize>>,
    lowlink: Vec<usize>,
    on_stack: Vec<bool>,
    stack: Vec<usize>,
    next_index: usize,
    components: Vec<Vec<usize>>,
}

impl<'a> Tarjan<'a> {
    fn new(consumers: &'a [Vec<usize>]) -> Self {
        let node_count = consumers.len();
        Tarjan {
            consumers,
            index: vec![None; node_count],
            lowlink: vec![0; node_count],
            on_stack: vec![false; node_count],
            stack: Vec::new(),
            next_index: 0,
            components: Vec::new(),
        }
    }

    /// Depth-first visit of `node`.
    fn visit(&mut self, node: usize) {
        self.index[node] = Some(self.next_index);
        self.lowlink[node] = self.next_index;
        self.next_index += 1;
        self.stack.push(node);
        self.on_stack[node] = true;

        // Copy the slice reference out of self, so self can be borrowed mutably in the loop.
        let consumers = self.consumers;
        for &next in &consumers[node] {
            match self.index[next] {
                None => {
                    self.visit(next);
                    self.lowlink[node] = self.lowlink[node].min(self.lowlink[next]);
                }
                Some(next_index) if self.on_stack[next] => {
                    self.lowlink[node] = self.lowlink[node].min(next_index);
                }
                Some(_) => {}
            }
        }

        if Some(self.lowlink[node]) == self.index[node] {
            let mut component = Vec::new();
            loop {
                let member = self.stack.pop().expect("root is still on the stack");
                self.on_stack[member] = false;
                component.push(member);
                if member == node {
                    break;
                }
            }
            self.components.push(component);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nodes::AnyNode;
    use crate::nodes::plant::{Plant, PlantParams};
    use crate::nodes::source::{Source, SourceParams};
    use crate::nodes::split::Split;
    use crate::nodes::sum::Sum;

    /// A Source node (any mode). It has 0 inputs and 1 output.
    fn source() -> AnyNode {
        AnyNode::Source(Source::new(SourceParams::Constant { value: 1.0 }))
    }

    /// A Plant node (any params). It has 1 input (actuator) and 2 outputs (angle, rate).
    fn plant() -> AnyNode {
        AnyNode::Plant(Plant::new(PlantParams {
            inertia: 2.0,
            damping: 1.0,
            initial_angle: 45.0,
            initial_rate: 1.0,
        }))
    }

    /// A Sum node. Inputs: plus (OneOrMore), minus (ZeroOrMore). One output.
    fn sum() -> AnyNode {
        AnyNode::Sum(Sum::new())
    }

    /// A Split node. It has 1 Vec3 input (signal) and 3 scalar outputs (x, y, z).
    fn split() -> AnyNode {
        AnyNode::Split(Split::new())
    }

    /// Shorthand for building a Connection, so each test reads as one line per wire.
    fn connection(
        from_node: usize,
        from_output: usize,
        to_node: usize,
        to_input: usize,
    ) -> Connection {
        Connection {
            from_node,
            from_output,
            to_node,
            to_input,
        }
    }

    /// Validates `graph`, expects it to be rejected, and returns only the errors.
    fn errors_of(graph: Graph) -> Vec<ValidationError> {
        match validate(graph) {
            Ok(_) => panic!("Graph accepted but expected rejected"),
            Err((_, errors)) => errors,
        }
    }

    #[test]
    fn valid_graph_is_accepted() {
        let nodes = vec![source(), plant()];
        let connections = vec![connection(0, Source::OUT_VALUE, 1, Plant::IN_ACTUATOR)];

        let graph = Graph { nodes, connections };

        let res = validate(graph);

        assert!(res.is_ok(), "Valid graph was rejected");
    }

    /// Graph of Source (node 0) and Plant (node 1) with the given connections.
    fn source_and_plant(connections: Vec<Connection>) -> Graph {
        Graph {
            nodes: vec![source(), plant()],
            connections,
        }
    }

    #[test]
    fn non_existing_node_errors_dangling_reference() {
        // Nodes are 0 and 1, so 2 is the first that doesn't exist.
        let graph = source_and_plant(vec![connection(2, 0, 1, Plant::IN_ACTUATOR)]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::DanglingReference { connection: 0 }]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn non_existing_destination_node_is_rejected() {
        // Same check on the other end of the wire, there is no node 9. The first wire keeps
        // the actuator connected, so only the dangling error is expected.
        let graph = source_and_plant(vec![
            connection(0, Source::OUT_VALUE, 1, Plant::IN_ACTUATOR),
            connection(0, Source::OUT_VALUE, 9, 0),
        ]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::DanglingReference { connection: 1 }]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn out_of_range_output_port_is_rejected() {
        // Source has one output, so 1 is the first index out of range.
        let graph = source_and_plant(vec![connection(0, 1, 1, Plant::IN_ACTUATOR)]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::DanglingReference { connection: 0 }]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn out_of_range_input_port_is_rejected() {
        // Plant has one input, so 1 is the first index out of range. Plant has 2 outputs:
        // comparing against the output count by mistake would accept this. The first wire
        // keeps the actuator connected.
        let graph = source_and_plant(vec![
            connection(0, Source::OUT_VALUE, 1, Plant::IN_ACTUATOR),
            connection(0, Source::OUT_VALUE, 1, 1),
        ]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::DanglingReference { connection: 1 }]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn every_dangling_connection_is_reported() {
        // One valid wire first, then two dangling ones. Both must be reported, the valid
        // one must not.
        let graph = source_and_plant(vec![
            connection(0, Source::OUT_VALUE, 1, Plant::IN_ACTUATOR),
            connection(0, Source::OUT_VALUE, 2, 0),
            connection(0, Source::OUT_VALUE, 1, 1),
        ]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [
                    ValidationError::DanglingReference { connection: 1 },
                    ValidationError::DanglingReference { connection: 2 },
                ]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn connection_dangling_at_both_ends_gives_one_error() {
        // The editor highlights one wire, so it gets one error, not one per end. The first
        // wire keeps the actuator connected.
        let graph = source_and_plant(vec![
            connection(0, Source::OUT_VALUE, 1, Plant::IN_ACTUATOR),
            connection(2, 0, 3, 0),
        ]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::DanglingReference { connection: 1 }]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn unconnected_one_input_is_rejected() {
        let graph = source_and_plant(vec![]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::UnconnectedInput {
                    node: 1,
                    input: Plant::IN_ACTUATOR
                }]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn two_wires_into_one_input_are_rejected() {
        // Two sources (0, 1) both drive the Plant (2).
        let graph = Graph {
            nodes: vec![source(), source(), plant()],
            connections: vec![
                connection(0, Source::OUT_VALUE, 2, Plant::IN_ACTUATOR),
                connection(1, Source::OUT_VALUE, 2, Plant::IN_ACTUATOR),
            ],
        };

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::MultipleConnections { node: 2, input: Plant::IN_ACTUATOR, connections }]
                    if connections == &[0, 1]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn sum_with_empty_minus_and_several_plus_wires_is_accepted() {
        // plus is OneOrMore (two wires is fine), minus is ZeroOrMore (none is fine).
        let graph = Graph {
            nodes: vec![source(), source(), sum()],
            connections: vec![
                connection(0, Source::OUT_VALUE, 2, Sum::IN_PLUS),
                connection(1, Source::OUT_VALUE, 2, Sum::IN_PLUS),
            ],
        };

        assert!(validate(graph).is_ok(), "Valid Sum graph was rejected");
    }

    #[test]
    fn sum_with_empty_plus_is_rejected() {
        let graph = Graph {
            nodes: vec![source(), sum()],
            connections: vec![connection(0, Source::OUT_VALUE, 1, Sum::IN_MINUS)],
        };

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::UnconnectedInput {
                    node: 1,
                    input: Sum::IN_PLUS
                }]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn dangling_wire_as_only_wire_gives_only_dangling_error() {
        // The wire's source is missing but its destination exists, so the input counts as
        // connected. Fixing the source fixes everything. No UnconnectedInput.
        let graph = source_and_plant(vec![connection(2, 0, 1, Plant::IN_ACTUATOR)]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::DanglingReference { connection: 0 }]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn wire_with_missing_destination_does_not_connect_anything() {
        // The wire points at node 2, which doesn't exist, so it counts towards no port and
        // the Plant's actuator is still unconnected.
        let graph = source_and_plant(vec![connection(0, Source::OUT_VALUE, 2, 0)]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [
                    ValidationError::DanglingReference { connection: 0 },
                    ValidationError::UnconnectedInput {
                        node: 1,
                        input: Plant::IN_ACTUATOR
                    },
                ]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn dangling_wire_next_to_valid_one_also_gives_multiple_connections() {
        // Fixing the dangling source would still leave two wires on a One input, so both
        // errors are real. Dangling errors come first.
        let graph = source_and_plant(vec![
            connection(0, Source::OUT_VALUE, 1, Plant::IN_ACTUATOR),
            connection(2, 0, 1, Plant::IN_ACTUATOR),
        ]);

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [
                    ValidationError::DanglingReference { connection: 1 },
                    ValidationError::MultipleConnections { node: 1, input: Plant::IN_ACTUATOR, connections },
                ] if connections == &[0, 1]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn port_errors_are_ordered_by_node() {
        // Plant 1 has no wire, Plant 2 has two. Port errors follow node order, and the
        // connection list ascends.
        let graph = Graph {
            nodes: vec![source(), plant(), plant()],
            connections: vec![
                connection(0, Source::OUT_VALUE, 2, Plant::IN_ACTUATOR),
                connection(0, Source::OUT_VALUE, 2, Plant::IN_ACTUATOR),
            ],
        };

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [
                    ValidationError::UnconnectedInput { node: 1, input: Plant::IN_ACTUATOR },
                    ValidationError::MultipleConnections { node: 2, input: Plant::IN_ACTUATOR, connections },
                ] if connections == &[0, 1]
            ),
            "{errors:?}"
        );
    }

    /// Validates `graph`, expects it to be accepted, and returns the graph and its order.
    fn verified(graph: Graph) -> (Graph, Vec<usize>) {
        match validate(graph) {
            Ok(verified) => verified.into_parts(),
            Err((_, errors)) => panic!("Graph rejected but expected accepted: {errors:?}"),
        }
    }

    /// Checks that `order` is a valid execution order for `graph`,
    /// every node appears exactly once, and for every wire into a feedthrough input, the
    /// producer comes before the consumer.
    fn assert_valid_order(graph: &Graph, order: &[usize]) {
        let mut sorted = order.to_vec();
        sorted.sort_unstable();
        assert_eq!(
            sorted,
            (0..graph.nodes.len()).collect::<Vec<_>>(),
            "order {order:?} must contain every node exactly once"
        );

        let position = |node: usize| order.iter().position(|&n| n == node).unwrap();
        for (index, c) in graph.connections.iter().enumerate() {
            let feedthrough = graph.nodes[c.to_node].describe().inputs[c.to_input].feedthrough;
            if feedthrough {
                assert!(
                    position(c.from_node) < position(c.to_node),
                    "connection {index} ({} -> {}) is feedthrough, but order is {order:?}",
                    c.from_node,
                    c.to_node
                );
            }
        }
    }

    #[test]
    fn chain_runs_producer_first_even_with_reversed_indices() {
        // Source (2) -> Sum (1) -> Sum (0). Index order 0, 1, 2 would be wrong.
        let graph = Graph {
            nodes: vec![sum(), sum(), source()],
            connections: vec![
                connection(2, Source::OUT_VALUE, 1, Sum::IN_PLUS),
                connection(1, Sum::OUT_SUM, 0, Sum::IN_PLUS),
            ],
        };

        let (graph, order) = verified(graph);

        assert_valid_order(&graph, &order);
        assert_eq!(order, vec![2, 1, 0]);
    }

    #[test]
    fn diamond_runs_the_join_last() {
        // Source (3) feeds Sum 1 and Sum 2, which both feed Sum 0.
        let graph = Graph {
            nodes: vec![sum(), sum(), sum(), source()],
            connections: vec![
                connection(3, Source::OUT_VALUE, 1, Sum::IN_PLUS),
                connection(3, Source::OUT_VALUE, 2, Sum::IN_PLUS),
                connection(1, Sum::OUT_SUM, 0, Sum::IN_PLUS),
                connection(2, Sum::OUT_SUM, 0, Sum::IN_MINUS),
            ],
        };

        let (graph, order) = verified(graph);

        assert_valid_order(&graph, &order);
        assert_eq!(order, vec![3, 1, 2, 0]);
    }

    #[test]
    fn smallest_ready_node_goes_first() {
        // Sources 0 and 2 both feed Sum 1. Sum 1 is not ready until both have run, so the
        // order is 0, 2, 1: among ready nodes the smallest index wins, not index order.
        let graph = Graph {
            nodes: vec![source(), sum(), source()],
            connections: vec![
                connection(0, Source::OUT_VALUE, 1, Sum::IN_PLUS),
                connection(2, Source::OUT_VALUE, 1, Sum::IN_PLUS),
            ],
        };

        let (graph, order) = verified(graph);

        assert_valid_order(&graph, &order);
        assert_eq!(order, vec![0, 2, 1]);
    }

    #[test]
    fn newly_ready_node_with_smaller_index_goes_before_waiting_ones() {
        // Source 1 feeds Sum 0; Source 2 is independent. Ready at first: {1, 2}. After 1 runs,
        // Sum 0 becomes ready, so the ready set is {0, 2} and 0 goes next: [1, 0, 2].
        // A first-in-first-out queue would give [1, 2, 0] instead.
        let graph = Graph {
            nodes: vec![sum(), source(), source()],
            connections: vec![connection(1, Source::OUT_VALUE, 0, Sum::IN_PLUS)],
        };

        let (graph, order) = verified(graph);

        assert_valid_order(&graph, &order);
        assert_eq!(order, vec![1, 0, 2]);
    }

    #[test]
    fn feedback_loop_through_plant_is_valid() {
        // Error = setpoint - angle, fed back into the Plant:
        //   Source (0) -> Sum (1) plus, Plant (2) angle -> Sum (1) minus, Sum (1) -> Plant (2).
        // The Plant's input is not feedthrough, so the loop is not algebraic and the Plant can
        // run before the Sum.
        let graph = Graph {
            nodes: vec![source(), sum(), plant()],
            connections: vec![
                connection(0, Source::OUT_VALUE, 1, Sum::IN_PLUS),
                connection(2, Plant::OUT_ANGLE, 1, Sum::IN_MINUS),
                connection(1, Sum::OUT_SUM, 2, Plant::IN_ACTUATOR),
            ],
        };

        let (graph, order) = verified(graph);

        assert_valid_order(&graph, &order);
        assert_eq!(order, vec![0, 2, 1]);
    }

    #[test]
    fn same_graph_gives_same_order() {
        let build = || Graph {
            nodes: vec![sum(), source(), sum(), source()],
            connections: vec![
                connection(3, Source::OUT_VALUE, 2, Sum::IN_PLUS),
                connection(1, Source::OUT_VALUE, 0, Sum::IN_PLUS),
                connection(2, Sum::OUT_SUM, 0, Sum::IN_MINUS),
            ],
        };

        let (_, first) = verified(build());
        let (_, second) = verified(build());

        assert_eq!(first, second);
    }

    #[test]
    fn algebraic_loop_is_rejected() {
        // Sum 0 and Sum 1 feed each other through feedthrough inputs, with Source 2 on
        // Sum 0's minus. Slice 6 decides exactly which nodes the error lists.
        let graph = Graph {
            nodes: vec![sum(), sum(), source()],
            connections: vec![
                connection(1, Sum::OUT_SUM, 0, Sum::IN_PLUS),
                connection(0, Sum::OUT_SUM, 1, Sum::IN_PLUS),
                connection(2, Source::OUT_VALUE, 0, Sum::IN_MINUS),
            ],
        };

        let errors = errors_of(graph);

        assert!(
            matches!(errors.as_slice(), [ValidationError::AlgebraicLoop { .. }]),
            "{errors:?}"
        );
    }

    #[test]
    fn loop_is_reported_alongside_other_errors() {
        // Sums 0 and 1 form an algebraic loop; Plant 2 is unconnected. All checks run, so both
        // problems are reported, in check order.
        let graph = Graph {
            nodes: vec![sum(), sum(), plant()],
            connections: vec![
                connection(1, Sum::OUT_SUM, 0, Sum::IN_PLUS),
                connection(0, Sum::OUT_SUM, 1, Sum::IN_PLUS),
            ],
        };

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [
                    ValidationError::UnconnectedInput {
                        node: 2,
                        input: Plant::IN_ACTUATOR
                    },
                    ValidationError::AlgebraicLoop { .. },
                ]
            ),
            "{errors:?}"
        );
    }

    /// The node lists of all AlgebraicLoop errors, in reported order.
    fn loops_of(errors: &[ValidationError]) -> Vec<Vec<usize>> {
        errors
            .iter()
            .filter_map(|error| match error {
                ValidationError::AlgebraicLoop { nodes } => Some(nodes.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn node_downstream_of_a_loop_is_not_reported() {
        // Sums 0 and 1 form the loop. Sum 2 only reads from it: it can't be ordered either,
        // but it isn't part of the problem, and fixing the loop fixes it.
        let graph = Graph {
            nodes: vec![sum(), sum(), sum()],
            connections: vec![
                connection(1, Sum::OUT_SUM, 0, Sum::IN_PLUS),
                connection(0, Sum::OUT_SUM, 1, Sum::IN_PLUS),
                connection(1, Sum::OUT_SUM, 2, Sum::IN_PLUS),
            ],
        };

        let errors = errors_of(graph);

        assert_eq!(loops_of(&errors), vec![vec![0, 1]], "{errors:?}");
        assert_eq!(errors.len(), 1, "{errors:?}");
    }

    #[test]
    fn separate_loops_are_reported_separately_in_node_order() {
        // Loop {2, 3} is wired first, loop {0, 1} second, errors still come in node order.
        let graph = Graph {
            nodes: vec![sum(), sum(), sum(), sum()],
            connections: vec![
                connection(3, Sum::OUT_SUM, 2, Sum::IN_PLUS),
                connection(2, Sum::OUT_SUM, 3, Sum::IN_PLUS),
                connection(1, Sum::OUT_SUM, 0, Sum::IN_PLUS),
                connection(0, Sum::OUT_SUM, 1, Sum::IN_PLUS),
            ],
        };

        let errors = errors_of(graph);

        assert_eq!(
            loops_of(&errors),
            vec![vec![0, 1], vec![2, 3]],
            "{errors:?}"
        );
    }

    #[test]
    fn node_feeding_its_own_feedthrough_input_is_a_loop() {
        // sum = sum + ..., a loop of length one. Its component has size 1, so it needs the
        // explicit self-wire check.
        let graph = Graph {
            nodes: vec![sum()],
            connections: vec![connection(0, Sum::OUT_SUM, 0, Sum::IN_PLUS)],
        };

        let errors = errors_of(graph);

        assert_eq!(loops_of(&errors), vec![vec![0]], "{errors:?}");
    }

    #[test]
    fn loops_sharing_a_node_are_one_error() {
        // Loops {0, 1} and {1, 2} share Sum 1, so they are one tangle: one error, three nodes.
        let graph = Graph {
            nodes: vec![sum(), sum(), sum()],
            connections: vec![
                connection(1, Sum::OUT_SUM, 0, Sum::IN_PLUS),
                connection(0, Sum::OUT_SUM, 1, Sum::IN_PLUS),
                connection(2, Sum::OUT_SUM, 1, Sum::IN_PLUS),
                connection(1, Sum::OUT_SUM, 2, Sum::IN_PLUS),
            ],
        };

        let errors = errors_of(graph);

        assert_eq!(loops_of(&errors), vec![vec![0, 1, 2]], "{errors:?}");
    }

    #[test]
    fn wire_between_different_types_is_rejected() {
        let graph = Graph {
            nodes: vec![source(), split()],
            connections: vec![connection(0, Source::OUT_VALUE, 1, Split::IN_SIGNAL)],
        };

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::TypeMismatch {
                    connection: 0,
                    from_node: 0,
                    from_output: Source::OUT_VALUE,
                    to_node: 1,
                    to_input: Split::IN_SIGNAL,
                    got: SignalType::Scalar,
                    expected: SignalType::Vec3,
                }]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn dangling_wire_gives_no_type_error() {
        // The Source has no output 1. The Split's input still counts as connected, so the
        // dangling error is the only one.
        let graph = Graph {
            nodes: vec![source(), split()],
            connections: vec![connection(0, 1, 1, Split::IN_SIGNAL)],
        };

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [ValidationError::DanglingReference { connection: 0 }]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn type_mismatch_is_reported_alongside_a_loop() {
        // Sums 0 and 1 form an algebraic loop, and Source 2 is wired into Split 3.
        let graph = Graph {
            nodes: vec![sum(), sum(), source(), split()],
            connections: vec![
                connection(1, Sum::OUT_SUM, 0, Sum::IN_PLUS),
                connection(0, Sum::OUT_SUM, 1, Sum::IN_PLUS),
                connection(2, Source::OUT_VALUE, 3, Split::IN_SIGNAL),
            ],
        };

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [
                    ValidationError::TypeMismatch { connection: 2, .. },
                    ValidationError::AlgebraicLoop { .. },
                ]
            ),
            "{errors:?}"
        );
    }

    #[test]
    fn every_mismatched_wire_gets_its_own_error() {
        // Two wires of the wrong type into one input. Removing either wire still leaves a
        // mismatch, so each one is reported next to the wire count error.
        let graph = Graph {
            nodes: vec![source(), source(), split()],
            connections: vec![
                connection(0, Source::OUT_VALUE, 2, Split::IN_SIGNAL),
                connection(1, Source::OUT_VALUE, 2, Split::IN_SIGNAL),
            ],
        };

        let errors = errors_of(graph);

        assert!(
            matches!(
                errors.as_slice(),
                [
                    ValidationError::MultipleConnections {
                        node: 2,
                        input: Split::IN_SIGNAL,
                        ..
                    },
                    ValidationError::TypeMismatch { connection: 0, .. },
                    ValidationError::TypeMismatch { connection: 1, .. },
                ]
            ),
            "{errors:?}"
        );
    }
}
