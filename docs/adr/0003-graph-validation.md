# ADR 0003: Graph Validation

**Status:** Accepted
**Date:** 2026-12-19

## Problem

The engine assumes a valid graph: every input connected, all node and port references in
range, matching signal types, no algebraic loops (ADR 0001). Nothing enforces this today.
`Engine::new` accepts any nodes and connections. An unconnected input silently reads
`signals[0]`, a reference to a missing node panics, and an out-of-range output port can
silently read another node's output. The execution order is a placeholder (`0..n`).

Requirements involved:

- [FR5.1](../product/milestone-1.md#fr5-validation): a graph runs only if it is valid.
- FR5.2 / FR5.2a: algebraic loops are invalid; the rule depends only on what nodes declare.
- FR5.3: an invalid graph shows *why*, pointing at the offending node or port.
- FR6: the editor revalidates after structural edits and resumes once valid.
- NFR2: deterministic execution order (ADR 0001, decision 4).

The questions: what does validation return, how does the engine know a graph was validated,
what does an error contain, and how are the order and the loops computed?

## Decision

### 1. Validation is a pure function of the whole graph

The validator takes the nodes and connections and returns a result. It has no state, no I/O,
and does not depend on which edit just happened: after every structural edit, the whole graph
is validated again. It does not know about the editor or the engine.

### 2. Success returns a proof type: `VerifiedGraph`

```rust
pub fn validate(nodes: Vec<AnyNode>, connections: Vec<Connection>)
    -> Result<VerifiedGraph, (Vec<AnyNode>, Vec<ValidationError>)>;
```

(Exact signature, including how nodes are handed back on failure, is settled during
implementation.)

- `VerifiedGraph` holds the nodes, the connections and the execution order, together.
  They belong together: an order is only correct for the graph it was computed from.
- Its fields are private, and it can only be constructed inside the validator module.
- `Engine::new` takes a `VerifiedGraph` (plus `dt`) instead of raw nodes and connections.

So an engine cannot be built from an unvalidated graph: the compiler enforces it, not a flag
or a convention ("parse, don't validate"). The guarantee is "this came out of the validator";
the validator's own correctness is covered by tests (see Verification).

### 3. Failure returns all errors, as structured data

Errors are an enum. Each variant carries exactly the data its case needs, as indices and
`SignalType` values, never display strings. The editor turns them into highlights and text,
looking up port names in the node descriptors.

```rust
pub enum ValidationError {
    /// A connection refers to a node or port that does not exist.
    DanglingReference { connection: usize },
    /// An input port has no connection.
    UnconnectedInput { node: usize, input: usize },
    /// A `Required` input has more than one connection.
    MultipleConnections { node: usize, input: usize, connections: Vec<usize> },
    /// A connection joins ports of different signal types.
    TypeMismatch { connection: usize, got: SignalType, expected: SignalType },
    /// Nodes connected in a cycle with direct feedthrough on every input along it.
    AlgebraicLoop { nodes: Vec<usize> },
}
```

Nodes and connections are referred to by their position in the input vectors. When the graph
model introduces `NodeId` (ADR 0002), errors will refer to node ids instead.

### 4. All checks run; only uninterpretable connections are skipped

Validation reports every error it finds in one pass. To avoid cascades (one mistake reported
as several errors):

- A **dangling** connection is reported and then left out of all later checks, since it
  cannot be interpreted.
- An input counts as **connected** if any connection targets it, including a dangling one.
  So a dangling wire gives one error, not also `UnconnectedInput`.
- Connections with other problems (type mismatch, part of a multiple connection) are still
  real edges with real endpoints. They take part in the loop check. Extra edges can only
  reveal loops, never hide one.
- `Variadic` inputs accept one or more connections; only zero is an error.

### 5. Order with Kahn's algorithm, loops with Tarjan's algorithm

- **Kahn's algorithm** on the feedthrough dependency graph (ADR 0001, decision 2) computes
  the execution order. Among nodes that are ready, the smallest position goes first, which is
  the deterministic tie-break ADR 0001 asks for.
- If Kahn's algorithm leaves nodes unprocessed, there is at least one algebraic loop. Those
  leftovers include nodes *downstream* of a loop, which are not part of it. **Tarjan's
  algorithm** runs on the leftover nodes to find the strongly connected components. Each
  component with more than one node, or a single node with a feedthrough edge to itself, is
  reported as one `AlgebraicLoop`.

The common path (a valid graph) stays simple; the more complex algorithm only runs to report
an error.

## Amendments

### 2026-12-20: Checks for input kinds by cardinality
**Status:** Accepted

Follows the ADR 0002 amendment of the same date (`One`, `OneOrMore`, `ZeroOrMore`).
Decision 4 becomes:

- `UnconnectedInput`: a `One` or `OneOrMore` input with zero connections. A `ZeroOrMore`
  input is never unconnected.
- `MultipleConnections`: a `One` input with more than one connection.
- A connection whose destination port exists counts as a wire into that port for both
  checks, even if its source is dangling. Rule behind it: report an error only if it would
  still be true after the other errors are fixed. A dangling wire as the only wire into an
  input gives just `DanglingReference`; a dangling wire next to a valid one into a `One`
  input gives `DanglingReference` and `MultipleConnections`.
- Error order: all `DanglingReference` errors first (in connection order), then port errors
  by node index, then input index. Connection lists inside `MultipleConnections` ascend.

### 2026-12-20: Type check deferred to milestone 2
**Status:** Accepted

Milestone 1 has a single signal type (`Scalar`), so no graph can contain a type mismatch and
no test can exercise the check. Writing it now would add unverified code; a test-only signal
type would put test scaffolding into production types. The check (slice 4) is implemented
in milestone 2, together with `Vec3` and `Quaternion` and real nodes that produce them.
`TypeMismatch` stays in the error enum as specified.

## Alternatives considered

### A: A validity flag checked before running
The caller validates and sets a flag; the engine refuses to run when it is false. Rejected:
every caller must remember to check, and nothing stops `Engine::new` being called on an
unvalidated graph. The proof type moves this check to compile time.

### B: Return only the execution order on success
Rejected: anyone can build a `Vec<usize>`, so it proves nothing, and the order can be paired
with a different graph than the one it was computed for.

### C: Stop at the first error
Simpler, but in the editor the user fixes one problem only to find the next. Rejected in
favor of reporting all errors.

### D: Run checks in stages, stopping after a failing stage
Structure, then wiring, then loops; later stages only run if earlier ones pass. Simpler than
skipping individual connections, but reports fewer errors per pass. Rejected in favor of
skipping only uninterpretable connections.

### E: Error messages as strings, or errors carrying port names
Rejected: strings lose information (the editor cannot map them back to a wire), make tests
brittle, and tie the validator to presentation. Names are derived from descriptors when
displaying.

### F: Errors identify a link by its two nodes
Rejected: two wires can join the same pair of nodes (e.g. Plant angle and rate into one
Sum). A connection index identifies a link exactly.

### G: Tarjan's algorithm alone
One algorithm gives both SCCs and (reversed) a topological order. Rejected for the order:
its tie-breaking depends on where each depth-first search starts, which is harder to read
and to match against ADR 0001 than Kahn's "smallest ready first".

### H: Incremental validation per edit command
Validate only what an edit touched. Rejected for now: needs edit history and state that can
drift out of sync. Whole-graph validation of milestone 1 graphs is cheap. Can be revisited if
measurements ever show a need.

## Consequences

- Positive: an engine on an invalid graph is unrepresentable; `Engine::new`'s "expects a
  valid graph" assumption and the `0..n` placeholder go away.
- Positive: the editor gets precise, structured errors it can highlight (FR5.3).
- Positive: the validator is a pure, discrete function with a precise specification. It is
  easy to test, and a good first target for formal verification later (roadmap: Aeneas).
  Keep it in plain safe Rust: `Vec`s, indices, loops, enums.
- Negative: tests and callers can no longer build an engine directly; they must go through
  the validator. Existing engine tests change accordingly.
- Negative: two graph algorithms to maintain instead of one.
- Negative: skipping individual connections needs care to avoid cascading errors; the rules
  in decision 4 must be tested.
- Later: `Variadic` inputs need several input slots per port in the engine (today
  `input_sources` has exactly one slot per port).
- Later: errors switch from positions to `NodeId` when the graph model exists.

## Verification

- `VerifiedGraph` has private fields and no public constructor; `Engine::new` takes it.
- Unit tests per error variant, each with the smallest graph that triggers it.
- Tests for the cascade rules: a dangling wire into an input gives exactly one error; a type
  mismatch inside a loop still reports the loop.
- A test helper that checks an order is valid: for every feedthrough connection
  `from → to`, `from` comes before `to`. Run on the validator's output for chains, diamonds,
  feedback through a Delay or Plant, and disconnected parts. Optionally as a
  `debug_assert!` at the end of validation.
- A loop test where a node downstream of the loop is not reported as part of it.
- Determinism: the same graph always yields the same order and the same errors.
