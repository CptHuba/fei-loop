# ADR 0006: Edit Operations and the Editor Model

**Status:** Proposed
**Date:** 2026-12-20

## Problem

The node editor (FR1) changes the graph while the simulation runs: adding and removing
nodes, wiring, and editing parameters (FR6: parameters live, structural edits pause and
rebuild). Two models exist side by side: snarl keeps its own graph for drawing (ADR 0004),
and the core needs a graph to validate and run. The author's earlier C++ project suffered
from keeping such models in sync. This is architecture question 3: how are edits expressed
so that validation, the live and structural edit rules, and later undo/redo all build on the
same mechanism (quality goal 3)?

Constraints already decided:

- `validate` consumes a `Graph`, and the engine is a compiled snapshot that cannot be edited
  in place (ADR 0003, ADR 0005).
- Node ids are graph-owned, monotonic and never reused (`NodeId(u64)`, ADR 0002).
- A saved file holds node types and parameters, connections, and layout separately; runtime
  state is not saved (ADR 0002).
- snarl lets the viewer intercept wiring: `SnarlViewer::connect`, `disconnect`,
  `drop_inputs` and `drop_outputs` default to changing snarl's graph and can be overridden.
  Adding and removing nodes happens in menus the app draws. Dragging a node changes its
  position inside snarl, with no callback (checked in egui-snarl 0.13.0 source).

## Decision

1. **A `Document` in the core is the single source of truth** for the graph's structure and
   parameters. It holds a **description** of each node (its type and parameters, no runtime
   state) under a `NodeId`, the connections between node ids and ports, and the counter for
   the next id.
2. **Every change to the document is an `Edit` value**: `AddNode`, `RemoveNode`, `Connect`,
   `Disconnect`, `SetParameter`. Applying an edit returns what undo would need, such as the
   removed node's description and wires.
3. **snarl is a view of the document**, never a second truth. Its node payload is the core
   `NodeId` (`Snarl<NodeId>`), so every drawn node knows the document node it shows. The
   viewer reads titles, pins and parameters from the document by id. User actions become
   `Edit`s; the default snarl mutations are overridden. After an edit is applied to the
   document, the app updates snarl to match.
4. **Node positions are layout owned by snarl** while editing. The document reads them when
   saving. `RemoveNode` carries the node's position at removal so that an undo can put it
   back. Moving a node is not an `Edit` in milestone 1.
5. **Building runs from the document.** A structural edit pauses the run; the document builds
   a fresh `Graph` (new nodes from their descriptions, ids mapped to positions), which goes
   through the validator to a new engine (ADR 0003, ADR 0005). Validation errors are mapped
   back from positions to `NodeId`s for the editor.
6. **Parameter edits** are applied to the document and, while running, also to the live node
   through `set_parameter` at a step boundary (ADR 0002), without a rebuild.
7. **The validator and engine keep working on positional `Graph`s.** Only the document knows
   `NodeId`s; the translation happens when building.

```
user in snarl ──proposes──▶ Edit ──apply──▶ Document (truth)
      ▲                                         │
      └──────── snarl updated to match ◀────────┤
                                                ├─ structural: build → validate → new engine
                                                └─ parameter: document, and live to the node
```

## Alternatives considered

### A: snarl's graph as the source of truth
No separate document, but the core would depend on a GUI crate's data structure, and nothing
could be validated, saved or tested without the GUI. Rejected (quality goal 2).

### B: Both models apply each edit independently
Symmetric, but nothing guarantees they stay identical: a difference in how either applies an
edit, or a change snarl makes by itself, lets them drift apart unnoticed. This is the C++
sync problem again. Rejected in favor of a one-way flow with one truth.

### C: The editor keeps a `Graph` of real nodes and clones it for validation
Reuses the existing type, but `AnyNode` carries runtime state, which a structural edit
discards anyway (FR6.4), and every node type would need `Clone`. A description is what
save/load needs too. Rejected.

### D: Refer to nodes by position instead of `NodeId`
Simpler now, but removing a node shifts every later position, breaking stored edits, undo
entries and snarl's references. Rejected; already decided in ADR 0002.

### E: Node moves as `Edit`s
Undoable moves and a document that always knows positions. But snarl changes positions
without a callback, so moves would have to be detected by comparing positions every frame.
Rejected for milestone 1; positions are layout, not meaning.

### F: Rebuild snarl from the document every frame
Simple and always consistent, but loses snarl's own UI state (positions, selection, open
nodes) each frame. Rejected; snarl is updated per applied edit instead.

## Consequences

- Positive: one truth, one way for changes to flow; the editor and core cannot disagree
  about structure.
- Positive: edits are plain values, so documents and edits are tested headless, and
  undo/redo (roadmap) needs only a history of applied edits and their inverses.
- Positive: the same document is what save/load writes (architecture question 5).
- Negative: a new layer: node descriptions (one per node type, mirroring its parameters),
  `Document`, `Edit`, and the id-to-position translation, plus mapping errors back.
- Negative: the app must override every snarl mutation hook; a missed one would let snarl
  change its graph on its own. Each override needs to be covered.
- Negative: moves are not undoable in milestone 1.
- Later: `set_parameter` and parameter descriptors (ADR 0002) are still to be built; until
  then `SetParameter` replaces a node's whole description and requires a rebuild.

## Verification

- Unit tests on `Document`: applying each `Edit` changes it as expected; ids are never
  reused after a removal; removing a node also removes its wires; applying an edit and then
  the returned inverse restores the document.
- Building a document gives a `Graph` the validator accepts, and validation errors come back
  with `NodeId`s.
- In the app, snarl's default mutation hooks are all overridden (review checklist), and
  snarl's nodes always match the document's after every edit.
