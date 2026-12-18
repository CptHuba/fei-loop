# ADR 0001: Execution Order and Feedback Loops

**Status:** Proposed
**Date:** 2026-12-19

## Problem

The Plant is a node inside the graph ([milestone-1 FR4](../product/milestone-1.md#fr4-node-set)),
so every control loop is a cycle: PID → Plant → PID. Each simulation step must compute every
node's outputs in some order, and a cycle seems to have no first node.

Requirements involved:

- FR5.1/FR5.2: loops through a node without direct feedthrough are valid; algebraic loops are not.
- FR5.2a: the rule must not depend on specific node types (supports quality goal 1, replaceable
  vehicles).
- NFR2: execution must be deterministic.

## Decision

1. **Each node type declares direct feedthrough per input**, as part of its interface (FR2).
2. **Validation builds a dependency graph** with an edge from producer to consumer for every
   connection whose consuming input *has* direct feedthrough. Connections into inputs without
   feedthrough are left out.
3. **That dependency graph must be acyclic.** A topological sort gives the execution order.
   If a cycle remains, it is an algebraic loop: validation fails and reports the nodes in it.
4. **Ties are broken deterministically** (e.g. by stable node id), so the same graph always
   yields the same order.
5. **Each simulation step has two phases:**
   - **Output phase:** visit nodes in execution order; each computes its outputs from its
     current state and its current inputs. Nodes without feedthrough answer from state alone.
   - **Update phase:** every stateful node advances its state by one timestep, using the input
     values from the output phase.
6. **The output phase never mutates node state.** Outputs are a pure function of
   (state, inputs): computing them twice in one step gives identical results. All state
   changes (integrals, previous values, filter memory) happen in the update phase.

Guiding principle: **semantically equivalent models must produce identical results.** Adding
a node that does not change a signal's meaning (or wiring the same graph in a different order)
must not change the simulation output.

Observers (Viewer, 2D view) read values after the output phase and never write.

## Alternatives considered

### A: Type-based rule ("a loop must contain a vehicle node")
Simple to explain, but the validator must know about specific node types. Couples validation
to vehicles and breaks as soon as other loop-breaking nodes exist (Delay). Rejected.

### B: Implicit one-step delay on every connection
Every graph is valid, and order no longer matters. But it adds a hidden delay to every signal,
so a chain of N nodes lags N steps and dynamics depend on how much wiring there is. Two
semantically equivalent graphs (e.g. with and without a pass-through node) give different
outputs, and results stop matching analytical solutions. Rejected.

### C: Implicit delay only on loop-closing ("back") edges
Accepts any graph. But which edge counts as "back" depends on traversal order, so behavior
changes with wiring order, and the user never sees where the delay was inserted. Rejected in
favor of an explicit Delay node.

### D: Solve algebraic loops numerically (as Simulink can)
Most general. Requires an iterative solver, convergence handling and much harder debugging.
Far beyond M1 needs. Rejected.

## Consequences

- Positive: validation is generic. Adding a node type (or a quadcopter plant) only requires
  declaring its feedthrough correctly.
- Positive: errors are precise. An algebraic loop is reported with the nodes involved, and the
  fix is explicit (insert a Delay).
- Positive: no hidden delays; simulated dynamics match the model.
- Negative: a wrong feedthrough declaration silently produces a wrong order or a false error.
  Each node type needs a test that pins its declaration.
- Negative: structural edits require re-validation and a new execution order (consistent with
  FR6.4: structural edits pause or reset).
- Negative: nodes whose output involves randomness (Noise) cannot advance a random generator
  while computing outputs; they need a pure formulation. To be resolved in the node-interface
  design.
- Later: subgraphs or composite nodes will need their feedthrough derived from their contents.

## Verification

- Test: PID → Plant → PID loop validates, with Plant ordered as a dependency-free start.
- Test: PID.command → Sum → PID.feedforward fails validation as an algebraic loop and names
  PID and Sum.
- Test: the same loop with a Delay inserted validates.
- Test: the execution order for a given graph is identical across runs.
- Test: computing a node's outputs twice in the same step yields identical values.
- Test: inserting a pass-through node (e.g. Sum with one + input) leaves results unchanged.
- Test: each node type's feedthrough declaration matches the table in milestone-1.md.
