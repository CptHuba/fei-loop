# ADR 0002: Node Interface

**Status:** Accepted
**Date:** 2026-12-19

## Problem

Every node type (Source, PID, Plant, Noise, Low-pass, Sum, Delay, Viewer) must be usable by
four different clients:

| Client | Needs |
|---|---|
| Validator | Ports, types, feedthrough: before anything runs (FR2, FR5, ADR 0001) |
| Engine | Compute outputs, advance state, reset (FR6, ADR 0001) |
| Editor | Ports to draw, parameters to edit, live tuning (FR1, FR6.3) |
| File load/save | Recreate a node exactly (FR8) |

The interface must enforce ADR 0001 (pure output phase, all mutation in the update phase), keep
nodes independent of graph wiring, and support later copy/paste and undo/redo (quality goal 4).

## Decision

### 1. Nodes own the math; the engine owns the wiring

A node never fetches its own inputs and never stores its outputs anywhere. The engine collects
input values from the current step's signal table, passes them in, and writes the returned
outputs back into the table. A node knows nothing about connections or other nodes.

### 2. Operations

| Operation | Receiver | Called by | Contract |
|---|---|---|---|
| `describe` | none (type-level) | validator, editor, loader | Returns the declaration: input ports (name, signal type, required / optional + default / variadic, direct feedthrough), output ports (name, signal type), parameters (name, type, default, valid range, edit policy). Identical for every instance of a type. |
| `compute_outputs` | `&self` | engine, output phase | (state, parameters, inputs, step context) → outputs. Never mutates. Safe to call repeatedly; the engine calls it once per step. |
| `update` | `&mut self` | engine, update phase | Advances state by one step using this step's inputs and step context. The only place state changes during a run. |
| `reset` | `&mut self` | engine | Returns to the initial state derived from parameters (and seed). |
| `set_parameter` | `&mut self` → `Result` | engine, at a step boundary | Changes one parameter. Rejects unknown names and out-of-range values. |

**Step context** (read-only, provided by the engine): step index, simulation time *t*,
timestep *dt*. Needed e.g. by Source (time-dependent signals) and Plant (integration).

Stateless nodes need no `update`/`reset` logic; the trait provides no-op defaults.

### 3. Parameter edits

- The editor **requests** a parameter change; the engine **applies it between steps** (after an
  update phase, before the next output phase). A step never runs with mixed parameter values.
- Each parameter declares an **edit policy** in `describe`:
  - **Live:** applied at the next step boundary; state untouched (Kp, cutoff, noise std-dev).
    Parameters that only affect reset (Plant initial angle, Noise seed) are also live: the new
    value is stored and takes effect at the next reset.
  - **Requires reset:** the parameter changes the shape of the node's state (Delay length).
    Editing it is treated as a structural edit (FR6.4): the run pauses or resets.

### 4. Randomness

Noise keeps its next sample as **state**: drawn from its generator in `update` (and in `reset`
for the first step), only read in `compute_outputs`. No special mechanism; it follows ADR 0001.

### 5. Persistence

A node contributes only **its type and its parameter values** to a saved file. Connections
belong to the graph; positions belong to the editor layout (FR8.2). Shape:

```
graph:
  nodes:        [ { id, type, parameters } ... ]
  connections:  [ { from: (id, output port), to: (id, input port) } ... ]
layout:
  positions:    { id → (x, y) }
```

**Runtime state is not saved.** A file describes the model, not a moment in a run; every run
starts from `reset`. This also keeps node internals out of the file format.

### 6. Node identity

- **The graph model assigns node ids**, not the editor: the loader and headless tests create
  nodes too (quality goal 2).
- Ids come from a **monotonic counter** owned by the graph (`next_id`, only ever increasing).
- Properties: unique within a graph; stable for the node's lifetime (never derived from content,
  so parameter edits keep connections valid); **never reused** after deletion (no stale
  reference can silently point at a new node); deterministic (same edits → same ids).
- On load, `next_id` is set past the highest id in the file.
- Copy/paste (later) assigns fresh ids and remaps connections inside the pasted set.
- Represented as a newtype (e.g. `NodeId(u64)`) so ids cannot be mixed up with other integers.

### 7. Creation and loading

- **Editor:** creates a node from its type with the defaults from `describe`.
- **Loader:** creates a node from its type name and saved parameters, then validates against
  `describe`. Any error (unknown type, unknown parameter, out-of-range value, connection to a
  nonexistent port) **refuses the whole file** with a precise message (type/parameter name,
  node id). Never a partial load.

### 8. Representation in Rust: trait + enum (hybrid)

- A **`Node` trait** defines the operations above: the interface contract, checked by the
  compiler at every `impl`.
- Each node type is a **struct in its own module** implementing the trait.
- An **enum** with one variant per node type is the closed list of node types. It is used for
  storage, serialization (type names derived, e.g. via `serde`), cloning and the editor's
  node menu. Its methods forward to the wrapped struct.

## Amendments

### 2026-12-19: No optional inputs in milestone 1
Input ports are *required* (one connection) or *variadic* (one or more connections);
the *optional with default* kind is removed, together with the PID `feedforward` input that
was its only user. Reasons: everything flowing into a node stays a visible wire, the engine
never substitutes hidden values, and no acceptance-demo step needed it. Optional inputs can
return when a real port needs them. Parameters are unchanged: they always have a valid value;
features that can be off use a parameter type that includes "off" (e.g. `Option`).

### 2026-12-20: Input kinds by cardinality
**Status:** Accepted

The Sum node needs a sign per input. Storing signs as a parameter list couples a parameter
to the wiring: the list must stay as long as the number of wires, which the node does not
control. Instead Sum gets two ports, `plus` and `minus`, and the sign is the port a wire goes
into. An adding-only Sum has no wires on `minus`, which the 2026-12-19 amendment forbids.

Decision: input kinds are named by how many connections they take:

| Kind | Connections | Example |
|---|---|---|
| `One` | exactly 1 | Plant `actuator`, PID `measurement` |
| `OneOrMore` | 1 or more | Sum `plus`, Viewer `signals` |
| `ZeroOrMore` | 0 or more | Sum `minus` |

`One` replaces `Required`, `OneOrMore` replaces `Variadic`.

This keeps the reason for the 2026-12-19 amendment intact: the engine never substitutes a
hidden value. An unconnected *single* input would need a default value; a *collection* of
inputs with zero wires does not, because the empty case has a natural meaning (an empty sum
is 0). Nothing is invented for a missing wire.

Anticipated, not implemented: `ZeroOrOne` (an optional single input, e.g. a PID
feedforward or a reset input). No milestone 1 port needs it. If added, the node receives the
absence explicitly (no value for that port) and decides its meaning itself, such as "no
feedforward term"; the engine still never substitutes a value. Adding it is a new enum
variant: exhaustive `match`es make the compiler point at every place that must handle it.
A `{ min, max }` representation was rejected: it admits combinations nothing handles and
loses that exhaustiveness check.

Follow-ups once accepted: `InputKind` in `src/node.rs`; ADR 0003 check rules (see its
amendment); milestone-1 FR2 and the Sum row in FR4 (`plus`, `minus`, no parameters); the
glossary entry for Port.

### 2026-12-20: Inputs and Outputs view types (Proposed)
**Status:** Proposed

`compute_outputs` and `update` receive inputs as a flat `&[Signal]` with one value per
port. With `OneOrMore` and `ZeroOrMore` ports, one port can carry several values, so a
position no longer identifies a port: given `[5, 3, 2]`, Sum cannot tell which values came in
on `plus` and which on `minus`. Only the engine knows the grouping, because only it sees the
connections.

Decision:

- **`Inputs<'a>`**: a read-only view the engine builds for one node. Internally a flat slice
  of values plus the start index of each port, with the total at the end (the same layout as
  the engine's `output_offsets`). Methods:
  - `port(i) -> &[Signal]`: all values on port `i`, in connection order.
  - `one(i) -> Signal`: the value of a `One` port. Validation guarantees exactly one value.
- **`Outputs<'a>`**: a write view over the node's output region. Method `set(i, Signal)`.
- The trait becomes `compute_outputs(&self, &Inputs, &StepContext, &mut Outputs)` and
  `update(&mut self, &Inputs, &StepContext)`.
- Nodes never see the layout behind either type.

Example: Sum with `plus` wires 5 and 3 and a `minus` wire 2 gets values `[5, 3, 2]` and port
starts `[0, 2, 3]`; `port(PLUS)` is `[5, 3]`, `port(MINUS)` is `[2]`.

Alternatives:

- *Flat `&[Signal]`* (current): cannot express several values per port. Rejected.
- *`&[&[Signal]]`* (a slice per port): simple, but the engine builds a list of slices per
  node every step, and every node sees the nested layout. Rejected in favor of a view type.
- *Keep `&mut [Signal]` for outputs:* each output port always has exactly one value, so a
  slice suffices. Rejected for symmetry with `Inputs` and to leave room for checked writes:
  `set` can verify the signal type against the descriptor (useful once `Vec3` and
  `Quaternion` exist in milestone 2).

Consequences:

- Both types borrow the engine's buffers, so they carry a lifetime parameter.
- Every node's `compute_outputs` and `update` change signature (mechanical for Plant and
  Source).
- The engine keeps, per node, the signal indices of every wire grouped by port, and builds
  `Inputs` from them. ADR 0003's "several input slots per port" consequence is resolved here.

## Alternatives considered

### A: Enum only, no trait
Same closed list and derive benefits. But the interface exists only by convention across
structs: no single contract, no default methods, no generic test helpers over any node, and no
place for a future `dyn` escape hatch. Saves about a dozen lines. Rejected.

### B: Trait objects + registry (`Box<dyn Node>`, name → constructor map)
Open set of node types; each node fully self-contained. Considered for possible third-party
plugins. Rejected because:
- Plugins and other users are **non-goals** in the vision, and Rust has no stable ABI, so
  trait objects alone do not deliver plugins.
- Forgotten registration or a mistyped name is a runtime error instead of a compile error.
- `Box<dyn Node>` cannot simply derive serialization or `Clone`; `dyn` requires an
  object-safe trait, which rules out `Clone`. This works against copy/paste and undo/redo.

### Single `evaluate(mode)` operation for read and write
Flag argument doing two jobs; must take `&mut self` always, losing the compiler-enforced
purity of the output phase. Rejected.

### Counter-based random noise (sample = hash(seed, step index))
Pure and valid, but needs a specialized mixing function. Rejected in favor of keeping the next
sample as ordinary state, which needs no new concept.

### Content hashes or random UUIDs as node ids
Content hashes collide for identical nodes and change when parameters change, breaking
connections. Random UUIDs are unique but non-deterministic, so ids, ordering and test output
differ between runs. Both rejected in favor of a graph-owned counter.

### Saving runtime state; storing connections on nodes
Runtime state would couple the file format to node internals and conflate model with run
snapshot. Connections on nodes would duplicate each wire at both ends and couple nodes to
wiring. Both rejected.

## Consequences

- Positive: ADR 0001's rules are enforced by types: `compute_outputs(&self)` cannot mutate.
- Positive: adding a node type is guided by the compiler (missing enum cases fail to build).
- Positive: nodes are testable in isolation, without building a graph.
- Positive: serialization, cloning (copy/paste, undo snapshots) and debug output can be derived.
- Negative: a forwarding `match` in the enum, updated for every new node type (mechanical;
  can be reduced with a macro later).
- Negative: node types cannot be added without changing the core enum. Acceptable while the
  set is closed; an `External(Box<dyn …>)` variant could add openness later if ever needed.
- Open: exact Rust signatures (how inputs/outputs/parameters are represented) are left to
  implementation design.

## Verification

- Test per node type: `compute_outputs` called twice gives identical results (ADR 0001).
- Test per node type: `describe` matches the milestone-1 node and feedthrough tables.
- Test: `set_parameter` rejects unknown names and out-of-range values.
- Test: changing a live parameter between steps does not alter state; a requires-reset
  parameter triggers pause/reset.
- Test: save → load round-trip reproduces graph, parameters and layout; loading never needs UI.
- Test: a file with an unknown node type fails to load with an error naming type and node id.
- Test: deleting a node and adding a new one never reuses the deleted id; loading a file
  continues ids past the highest saved id.
- Test: Noise with the same seed produces the same sequence after reset.
