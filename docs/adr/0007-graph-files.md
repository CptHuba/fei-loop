# ADR 0007: Graph Files

**Status:** Proposed
**Date:** 2026-12-20

## Problem

Milestone 1 saves and loads graphs to a human-readable file (FR, acceptance demo step 7).
This is architecture question 5: how are graph meaning and editor layout kept apart in the
saved format? It also brings the first dependency into the core library.

Already decided (ADR 0002, ADR 0006):

- A file holds each node's type and parameters, the connections, and the layout; runtime
  state is not saved.
- Loading refuses the whole file on any error.
- The editor's `Document` is the single source of truth, with stable `NodeId`s, node
  descriptions (`NodeSpec`) and wires; positions are layout.
- No file format versioning in milestone 1 (roadmap).

## Decision

1. **serde** (derive) in the core library, for `NodeId`, `Wire`, `Position`, `NodeSpec` and
   the parameter types. The core stays free of GUI dependencies.
2. **RON** as the file format (`.fei.ron`). It is human-readable, allows comments, and writes
   Rust enums naturally, e.g. `Source(Step(offset: 0.0, amplitude: 1.0, step_time: 1.0))`.
3. **Meaning and layout in separate sections** of one file:

   ```ron
   (
       nodes: [ (id: 0, spec: Source(Step(offset: 0.0, amplitude: 1.0, step_time: 1.0))) ],
       wires: [ (from: 0, from_output: 0, to: 1, to_input: 0) ],
       layout: { 0: (x: 0.0, y: 0.0) },
   )
   ```

   Two files with the same `nodes` and `wires` describe the same graph, whatever the layout.
4. **Loading replays the file through `Document::apply`**: each node becomes an `AddNode`
   and each wire a `Connect`. The document's own checks (ids unique, wires between existing
   nodes and ports, no duplicate wires) therefore apply to files too. Any failed edit
   refuses the whole file and leaves the current document untouched.
5. **Invalid graphs can be saved and loaded.** A file holds work in progress; validity is
   the validator's job after loading, as after any edit.
6. **Ids are kept.** A loaded document continues its id counter above the highest id in the
   file.
7. **The app** gets a path field with Save and Load buttons. Positions are copied from the
   editor into the document before saving. No file dialog in milestone 1 (that would be
   another dependency).

## Alternatives considered

### A: JSON (serde_json)
Universal and well supported, but no comments, noisier for nested enums, and less pleasant
to edit by hand. Rejected in favor of RON.

### B: TOML
Popular for configuration, but nested enums (a node type with a parameter mode) and lists of
tables read poorly. Rejected.

### C: A hand-written format without dependencies
No new crate, but a parser and writer to build and test, with its own bugs, for something
serde does reliably. Rejected.

### D: A binary format (e.g. bincode)
Compact and fast, but not human-readable, which the requirement asks for. Rejected.

### E: Save the positional `Graph` instead of the document
Loses `NodeId`s and layout, and would need the validator's positional layout to stay stable
across versions. Rejected; the document is what the editor works with.

## Consequences

- Positive: files are readable and diffable, and reuse the document's checks, so a broken
  file cannot produce an inconsistent document.
- Positive: meaning and layout stay apart, so later layout-only changes (e.g. node colors)
  don't touch graph semantics.
- Negative: the core gains its first dependencies (serde, ron), with their build time and
  their changes to follow.
- Negative: parameter structs become a file format. Renaming a field breaks old files, and
  there is no versioning yet (roadmap: graph file format versioning).
- Negative: no file dialog; paths are typed.

## Verification

- Round trip: saving a document and loading it gives an equal document, including ids,
  parameters, wires and layout.
- A file with a wire to a missing node, a duplicate id, or malformed RON is refused, and the
  current document is unchanged.
- A saved invalid graph loads and reports the same validation errors.
- In the app, saving, changing the graph and loading brings the saved graph back.
