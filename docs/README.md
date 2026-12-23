# fei-loop Knowledge Base

The `docs/` directory is the project's knowledge base. It records what fei-loop is meant to be,
what has been decided, and why.

## Layout

| Path | Contents |
|---|---|
| [`product/vision.md`](product/vision.md) | Product vision: purpose, user, identity, goals, non-goals, quality goals |
| [`product/milestone-1.md`](product/milestone-1.md) | Scope, requirements and acceptance demo for the first milestone |
| [`product/milestone-2.md`](product/milestone-2.md) | Scope, requirements and acceptance demo for the quadcopter milestone |
| [`product/roadmap.md`](product/roadmap.md) | Later milestones and long-term ambitions |
| [`product/glossary.md`](product/glossary.md) | Shared vocabulary (control, simulation and graph terms) |
| [`adr/`](adr/README.md) | Architecture Decision Records |

## Status vocabulary

Every document and every decision carries one of these statuses:

| Status | Meaning |
|---|---|
| **Proposed** | Drafted and under discussion. Not binding yet. |
| **Accepted** | Approved by the author. Work should follow it. |
| **Implemented** | Accepted, and verified to exist in the code. |
| **Deprecated** | No longer valid. Kept for history; links to its replacement if any. |

## Rules

- Never describe a feature, decision or implementation as existing unless it has been verified.
- A document becomes **Accepted** only after the author explicitly approves it.
- Keep documentation aligned with the actual implementation. When code and docs disagree,
  fix one of them, and record why if the change is significant.
