# Architecture Decision Records

An ADR records one significant architectural decision: the problem, the decision, the
alternatives, and the consequences.

## Process

1. Copy [`0000-template.md`](0000-template.md) to `NNNN-short-title.md` (next free number).
2. Fill it in with status **Proposed**.
3. Discuss. Agents may draft ADRs, but only the author moves one to **Accepted**.
4. When the decision is in the code and verified, mark it **Implemented**.
5. Decisions are not edited away. A replaced decision becomes **Deprecated** and links to the
   ADR that supersedes it.

## When to write one

Write an ADR when a decision is hard to reverse, affects several modules, or picks between
reasonable alternatives: module/crate boundaries, dependency direction, core data structures,
threading model, major dependencies, file formats.

Candidate topics are listed in
[milestone-1.md → Questions for the architecture phase](../product/milestone-1.md#questions-for-the-architecture-phase).

## Index

| ADR | Title | Status |
|---|---|---|
| [0001](0001-execution-order-and-feedback-loops.md) | Execution order and feedback loops | Accepted |
| [0002](0002-node-interface.md) | Node interface | Accepted |
| [0003](0003-graph-validation.md) | Graph validation | Accepted |
| [0004](0004-gui-technology.md) | GUI technology | Accepted |
| [0005](0005-live-mode.md) | Live mode | Accepted |
| [0006](0006-edit-operations.md) | Edit operations and the editor model | Accepted |
| [0007](0007-graph-files.md) | Graph files | Accepted |
| [0008](0008-vehicle-boundary.md) | Vehicle boundary | Accepted |
