# ✈️ fei-loop

[![CI](https://github.com/CptHuba/fei-loop/actions/workflows/ci.yml/badge.svg)](https://github.com/CptHuba/fei-loop/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)
[![Rust edition 2024](https://img.shields.io/badge/rust-edition%202024-orange?logo=rust)](https://doc.rust-lang.org/edition-guide/rust-2024/)
[![Release: v0.1.0](https://img.shields.io/badge/release-v0.1.0-green)](#progress)
[![Status: early development](https://img.shields.io/badge/status-early%20development-yellow)](#progress)
[![Claude](https://img.shields.io/badge/AI%20assisted-Claude-D97757)](https://claude.ai/)

**A signal-flow workbench for designing and tuning flight controllers, written in Rust.**

*fei* (飞, fēi) means *to fly*. The *loop* is the feedback loop at the heart of every flight
controller: sense → control → actuate → sense again.

> **Status: early development, v0.1.0.** Milestone 1 is complete: a live node editor drives
> a simulated single-axis plant, with live plots and a 2D view. Milestone 2, a quadcopter, is
> in progress. See [Progress](#progress).

## What it is

In fei-loop, controllers are built as **node graphs**. You wire a setpoint, a PID controller,
filters and a simulated vehicle together, run the graph live, tune parameters while it
runs, and see every signal: the setpoint, what the vehicle really does, what its sensors
report, and what the filters make of it.

```
 setpoint ──▶ controller ──▶ actuators ──▶ vehicle physics ──┐
                 ▲                                           │
                 └──── filters / estimation ◀── sensors ◀────┘
                         (every signal observable)
```

## Why it exists

fei-loop is a **learning project**. I'm building it to get better at:

- designing software systems: separation of concerns, module responsibilities, dependency
  direction
- making and documenting architectural decisions
- writing idiomatic, well-tested Rust
- flight control: PID tuning, filtering, rigid-body dynamics, quaternions

So the priorities are clarity, correctness and learning over feature count. Results are
checked against analytical solutions, and the simulation is deterministic.

## Roadmap

| Milestone | Focus |
|---|---|
| **1: Live node editor** (done, v0.1.0) | Node editor, graph engine and live plots on a simple single-axis plant that can be verified by hand |
| **2: Quadcopter** (current) | Full 6-DOF rigid-body quadcopter that holds an attitude and an altitude, with a 3D view |
| **3: Sensors and estimation** | Realistic IMU models; complementary and Kalman filters |

Later ideas (fixed-wing aircraft, analysis tools, auto-tuning, …) are listed in
[docs/product/roadmap.md](docs/product/roadmap.md). They are ambitions, not commitments.

## Progress

### Milestone 2: Quadcopter (in progress)

[Scope and acceptance demo](docs/product/milestone-2.md)

**Design**
- [x] Milestone 2 scope and acceptance demo
- [x] [ADR 0008](docs/adr/0008-vehicle-boundary.md): vehicle boundary

**Core (headless)**
- [x] `Vec3` and `Quaternion` math types
- [x] `Vec3` and `Quaternion` signals, checked by the validator
- [x] Split node (`Vec3` to three scalars)
- [x] Quadcopter node, verified against analytical solutions
- [x] Mixer node
- [ ] Attitude error and attitude angles, computed from quaternions

**Application**
- [x] Type mismatch messages that name both ports and both types
- [x] 3D view of the quadcopter, in a window of its own

**Flying**
- [ ] Rate and attitude control loops
- [ ] Altitude hold
- [ ] Acceptance demo passes

### Milestone 1: Live node editor (done)

Tagged `v0.1.0`. All nine steps of the
[acceptance demo](docs/product/milestone-1.md#acceptance-demo-definition-of-done) pass.

**Design**
- [x] Product vision and milestone 1 scope
- [x] [ADR 0001](docs/adr/0001-execution-order-and-feedback-loops.md): execution order and feedback loops
- [x] [ADR 0002](docs/adr/0002-node-interface.md): node interface
- [x] [ADR 0003](docs/adr/0003-graph-validation.md): graph validation
- [x] [ADR 0004](docs/adr/0004-gui-technology.md): GUI technology
- [x] [ADR 0005](docs/adr/0005-live-mode.md): live mode
- [x] [ADR 0006](docs/adr/0006-edit-operations.md): edit operations and the editor model
- [x] [ADR 0007](docs/adr/0007-graph-files.md): graph files

**Core (headless)**
- [x] Signal types, step context and `Node` trait with port descriptors
- [x] Plant node (single-axis rotation), verified against analytical solutions
- [x] Source node (constant, step, sine)
- [x] Sum node (plus and minus ports)
- [x] PID node (anti-windup, derivative on measurement)
- [x] Viewer node (plots come from the graph)
- [x] Noise, Low-pass and Delay nodes
- [x] Graph model: a document with stable node ids, changed through edit values
- [x] Validator: connections, wire counts, execution order, algebraic loops
- [x] Engine: two-phase stepping in topological order
- [x] Parameters: live edits, each node decides what applies live and what needs a restart
  (fields are written per node type; no generic parameter descriptors yet)
- [x] Save and load graphs (RON files with nodes, wires and layout)

**Application**
- [x] Live real-time driver
- [x] Node editor: node menu, zoom, colored wires, remove, wire, and edit parameters live
- [x] First live plot (setpoint, angle and command of a fixed closed loop)
- [x] Live signal plots from Viewer nodes, all at once or one Viewer at a time
- [x] 2D plant view
- [x] File menu with new, open, save and save as, and a prompt before losing changes

**Platforms**
- [x] Linux
- [x] Windows (best-effort, core and app built and tested in CI)

## Building

Requires a recent stable Rust toolchain (edition 2024).

```sh
cargo run -p fei-loop-app       # start the app (node editor with live plots)
cargo build                     # build the core library
cargo test                      # run the core tests (no GUI is built)
cargo fmt --all --check         # check formatting
cargo clippy --workspace --all-targets -- -D warnings   # lints, core and app
```

The GUI lives in its own crate (`app/`), so the core library and its tests never build egui.

CI runs these checks on every push and pull request.

## Documentation

The [`docs/`](docs/README.md) directory is the project's knowledge base:

- [Product vision](docs/product/vision.md): purpose, goals, non-goals, quality goals
- [Milestone 1](docs/product/milestone-1.md) and [Milestone 2](docs/product/milestone-2.md):
  requirements and acceptance demos
- [Roadmap](docs/product/roadmap.md): milestones and later ambitions
- [Glossary](docs/product/glossary.md): control and simulation vocabulary
- [Architecture Decision Records](docs/adr/README.md): what was decided, why, and what was rejected

## How this project is built

fei-loop is developed with an AI mentor (Claude) as a guidance tool, not as a code
generator.

Design decisions are mine, made through discussion with an AI mentor that challenges
assumptions, proposes alternatives and explains trade-offs. I write the code; the AI reviews
it, drafts documentation from our decisions, and writes tests on explicit request.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.
