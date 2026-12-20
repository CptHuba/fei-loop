# Milestone 1: Live Node Editor on a Simple Plant

**Status:** Accepted
**Last updated:** 2026-12-20

## Goal

Build a controller for a simple single-axis plant in a visual node editor, run it live, tune it
while it runs, and see every signal. All of it rests on a graph engine that is headless,
deterministic and verified against an analytical solution.

The plant is deliberately simple: if a plot looks wrong, the cause is the editor or the engine,
not complicated physics. The 6-DOF quadcopter comes in [milestone 2](roadmap.md).

## Scope

### In scope

- Visual node editor: add, remove, move and connect nodes; edit parameters
- Graph validation with understandable error messages
- Live (real-time) execution of the graph
- Live parameter tuning
- The eight node types listed below
- Live signal plots (Viewer node)
- Simple 2D animated view of the plant
- Saving and loading graphs to a human-readable file
- Headless automated tests of the engine, including an analytical correctness check

### Out of scope (deferred, see [roadmap](roadmap.md))

- Undo/redo, copy/paste, themes (the design must not block them)
- Structural edits that apply while the simulation keeps running
- Estimator nodes: complementary, alpha-beta, Kalman
- Primitive nodes: Gain, Integrator, Derivative
- Batch (faster than real time) runs from the UI, CSV export
- Analysis tools: linearization, Bode plots, stability margins, auto-tuning
- 3D view, quadcopter, fixed-wing
- Compatibility between graph file format versions

## Functional requirements

### FR1: Node editor

- FR1.1 The user can add any of the M1 node types to a canvas, move them, and delete them.
- FR1.2 The user can connect an output port to an input port, and remove connections.
- FR1.3 The editor refuses connections between incompatible signal types.
- FR1.4 The user can view and edit a node's parameters.

### FR2: Node interface

Every node type declares:

- **Input ports:** each declares how many connections it takes: *one* (exactly one),
  *one or more* (e.g. Viewer), or *zero or more* (e.g. Sum's `minus`). Inputs that need a
  connection must be connected: everything flowing into a node is a visible wire, and the
  engine never substitutes hidden values. A port with zero wires reads as an empty
  collection, never as an invented value (see ADR 0002, amendment 2026-12-20).
- **Output ports.**
- **Direct feedthrough per input:** whether the node's outputs in a step depend on that
  input's value in the same step.
- **Parameters:** user-set values that change only when edited. Every parameter always has a
  valid value (its default until edited), so a new node can run as soon as its inputs are
  connected. A feature that can be switched off is a parameter whose type includes "off"
  (e.g. PID output limits: none by default).

The editor and the validator both rely on this declaration.

### FR3: Signals

- FR3.1 Ports and wires are **typed**.
- FR3.2 M1 implements the typing mechanism and only the types it uses: `Scalar`.
  `Vec3` and `Quaternion` are added in milestone 2, when a node produces them.

### FR4: Node set

| Node | Inputs | Outputs | Parameters | Purpose |
|---|---|---|---|---|
| **Source** | none | `value` | mode (constant / step / sine), amplitude, offset, step time, frequency | Produces setpoints and test signals |
| **PID** | `setpoint` (one), `measurement` (one) | `command`, `error` | Kp, Ki, Kd, output limits (default: none) | Closed-loop control |
| **Plant** | `actuator` (one) | `angle`, `rate` | inertia, damping, initial state | Single-axis rotational vehicle: torque in, motion out |
| **Noise** | `signal` (one) | `signal` | standard deviation, seed | Simulates a messy sensor |
| **Low-pass** | `signal` (one) | `signal` | cutoff / time constant | Smooths a signal |
| **Sum** | `plus` (one or more), `minus` (zero or more) | `sum` | none | Adds the `plus` wires and subtracts the `minus` wires, e.g. injecting a disturbance |
| **Delay** | `signal` (one) | `signal` | delay in steps (≥ 1), initial value | Outputs its input from earlier steps; breaks algebraic loops, models sampling delay |
| **Viewer** | `signals` (one or more) | none | time window | Plots signals live; each line is named after its source (e.g. `Plant.angle`) |

Exact port names, units and parameter ranges are refined during design; the roles above are
the requirement.

Direct feedthrough of the M1 nodes (FR2):

| Node | Direct feedthrough | Stateful |
|---|---|---|
| Source | n/a (no inputs) | yes (time-dependent modes) |
| PID | yes, all inputs | yes (integral, previous error) |
| Plant | **no** | yes |
| Noise | yes | yes (random generator) |
| Low-pass | yes | yes |
| Sum | yes | no |
| Delay | **no** | yes |
| Viewer | n/a (no outputs) | no (the live driver records the history) |

### FR5: Validation

- FR5.1 A graph runs only if it is valid: every input is connected (variadic: at least
  once), all connections are type-compatible, and the execution order is well defined.
- FR5.2 A feedback loop is valid if it passes through at least one input without direct
  feedthrough (e.g. a Plant or Delay). A loop in which every node has direct feedthrough is
  an **algebraic loop** and makes the graph invalid.
- FR5.2a The validity rule depends only on what each node declares about itself, never on
  specific node types.
- FR5.3 An invalid graph shows *why* it is invalid, pointing at the offending node or port.

### FR6: Live execution

- FR6.1 The user starts, pauses and resets the simulation.
- FR6.2 While running, simulation time advances in step with real time.
- FR6.3 **Parameter edits** apply immediately, without a restart.
- FR6.4 **Structural edits** (adding or removing nodes, rewiring) pause or reset the
  simulation. It can resume once the graph is valid again.

### FR7: Observation

- FR7.1 Viewer nodes plot their input signals live over a scrolling time window. Line
  names come from the wired output, so there is no per-wire label list to keep in sync with
  the wiring (the same reason Sum has `plus` and `minus` ports instead of a sign list).
- FR7.2 A 2D view animates the plant (e.g. a bar rotating to the plant's angle).
- FR7.3 Views only **read** simulation state; they never change it.

### FR8: Persistence

- FR8.1 The user saves a graph (nodes, connections, parameter values, editor layout) to a
  human-readable file, and loads it back.
- FR8.2 Graph meaning (nodes, connections, parameters) and editor layout (node positions) are
  kept distinguishable, so a headless test can load a graph without any UI.

## Non-functional requirements

- **NFR1: Headless core.** The graph model and engine can be built, run and tested without a
  window or GUI dependency.
- **NFR2: Determinism.** Same graph + parameters + seeds → identical output, every run.
- **NFR3: Time-agnostic engine.** The engine advances in fixed steps when asked and never
  reads the wall clock. Real-time pacing belongs to a separate driver.
- **NFR4: Platform.** Works on Linux. Builds for Windows (best-effort, manual spot-check).
- **NFR5: Quality bar.** `cargo fmt`, `cargo clippy` and `cargo test` pass.

## Acceptance demo (definition of done)

Milestone 1 is complete when all nine steps work:

1. **Build.** Open fei-loop. Add Source (step 0 → 10° at t = 1 s), PID, Plant and Viewer. Wire
   setpoint → PID, PID command → Plant, Plant angle → PID measurement, and setpoint + angle → Viewer.
2. **Validate.** Disconnect the PID's measurement. fei-loop explains why the graph is invalid
   and refuses to run it.
3. **Run live.** Reconnect and press Run. The 2D view tilts toward 10°; the Viewer plots
   setpoint vs. angle in real time.
4. **Tune live.** Change Kp, Ki and Kd while running. The response changes immediately,
   without a restart.
5. **Messy vs. clean.** Insert Noise after the plant angle and Low-pass before the PID.
   Rewiring pauses the run; it resumes once valid. The Viewer shows true, noisy and filtered
   angle together.
6. **Disturb.** Use Sum to add a disturbance to the actuator command; the PID rejects it.
7. **Persist.** Save, quit, reopen, load. Graph, wiring and parameter values are identical.
8. **Prove correctness (automated, headless).**
   - The plant driven open-loop by constant torque τ, from rest, matches θ(t) = ½·(τ/I)·t²
     within a stated tolerance (with damping set to zero).
   - Running the same graph with the same noise seed twice gives identical output.
9. **Windows (best-effort).** The project builds for a Windows target.

## Questions for the architecture phase

Product requirements that raise design questions. Each is a candidate ADR. Status as of
2026-12-20 is noted per question.

1. **Feedback cycles.** With the plant inside the graph, control loops are cycles. How is
   execution order defined? *Decided in [ADR 0001](../adr/0001-execution-order-and-feedback-loops.md).*
2. **Signal typing.** How are port types represented and checked, so that `Vec3` and
   `Quaternion` can be added in M2 without reworking the engine? *Answered by
   [ADR 0002](../adr/0002-node-interface.md) and the code: a `Signal` enum, a `SignalType`
   per port in the descriptor. The type check is deferred to M2
   ([ADR 0003](../adr/0003-graph-validation.md) amendment).*
3. **Edit operations.** How are graph edits expressed so that validation, live/structural edit
   rules, and later undo/redo all build on the same mechanism? *Decided in
   [ADR 0006](../adr/0006-edit-operations.md).*
4. **Live mode.** How do the running simulation and the editor share state (same thread vs.
   separate threads, message passing vs. shared data)? *Decided in
   [ADR 0005](../adr/0005-live-mode.md).*
5. **Graph files.** How are graph meaning and editor layout separated in the saved format?
   *Partly decided in ADR 0002 (what is saved, refusing a whole file on any error). File
   format and serialization library open; needed before save/load.*
6. **Vehicle boundary.** Where exactly is the edge between the Plant node and vehicle physics,
   so the M2 quadcopter fits without changing the engine? *Deferred to M2; the Plant node
   is sufficient for M1.*
7. **Crate/module structure.** Which parts are separate modules or crates, and in which
   direction do dependencies point? *Answered by the code: a library crate (`fei_loop`) with
   modules `signal`, `node`, `nodes`, `graph`, `validator`, `engine`, dependencies pointing
   one way (engine → validator → graph → nodes → node, signal). The binary, still a
   placeholder, is a separate crate and can only use the library's public API.*
8. **GUI technology.** Which GUI/rendering stack, given Linux + Windows and live plotting?
   *Decided in [ADR 0004](../adr/0004-gui-technology.md).*
