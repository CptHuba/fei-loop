# Product Vision

**Status:** Accepted
**Last updated:** 2026-12-19

## What fei-loop is

fei-loop is a desktop **signal-flow workbench for designing and tuning flight controllers**.
Controllers and signal processing are built as **node graphs**. A simulated vehicle flies
under that control, and every signal in the loop can be seen: the setpoint, the vehicle's true
state, what the sensors measure, what the filters make of it, and what the controller commands.

The core loop of the product:

```
 setpoint ──▶ controller ──▶ actuators ──▶ vehicle physics ──┐
                 ▲                                           │
                 └──── filters / estimation ◀── sensors ◀────┘
                         (every signal observable)
```

## Why it exists

fei-loop is first a **learning project**. Its author builds it to get better at:

- designing software systems, separating concerns and defining module responsibilities
- making and documenting architectural decisions
- writing idiomatic, well-tested Rust
- understanding flight control: PID tuning, filtering, rigid-body dynamics, quaternions

A design choice that teaches something and keeps the system clear is worth more than one that
adds features quickly.

## Primary user

For the next 6–12 months, the **only intended user is the author**. This is deliberate:

- No onboarding, tutorials or end-user documentation are required.
- Generality matters only where it is cheap or clearly needed by a known next step.
- "Done" means working, understandable and tested, not polished.

## Goals

1. **Build and tune controllers visually.** Create a controller as a graph of nodes, run it
   against a simulated vehicle, and adjust parameters while it runs.
2. **Make every signal visible.** Compare setpoint vs. response, and true vs. measured vs.
   filtered values, side by side.
3. **Grow toward a real quadcopter.** Move from a simple, verifiable plant to a full 6-DOF
   quadcopter with quaternion attitude.
4. **Be trustworthy.** Simulation results can be checked against analytical solutions and
   are reproducible.

## Non-goals

- Being a general-purpose tool for other users (for now).
- Matching professional tools (Simulink, X-Plane, Gazebo) in scope or fidelity.
- Running or testing real flight-controller firmware (SITL/HIL).
- Being a game or a pilot-training flight simulator.
- Supporting every platform equally (see [Platform](#platform)).

## Vehicle path

| Stage | Vehicle | Purpose |
|---|---|---|
| Milestone 1 | Simple single-axis plant | Prove the editor, graph engine and live view on physics that can be checked by hand |
| Milestone 2 | Quadcopter: full 6-DOF rigid body, quaternion attitude | The real target vehicle |
| Future ambition | Fixed-wing aircraft | Not a requirement; see quality goal 1 |

## Quality goals

These shape the architecture. *How* to achieve them is decided later, in ADRs.

1. **Vehicles are replaceable.** Adding a new vehicle type must not require rewriting the
   controller nodes, the graph engine or the observation tools. Vehicle-specific behavior
   (state + actuator commands → forces and moments) stays behind a clear boundary. This is a
   *boundary*, not a speculative generic abstraction designed before a second vehicle exists.
2. **The core runs without UI.** The graph model and its execution work with no window. The
   editor is one client of the core; tests are another.
3. **Deterministic simulation.** The same graph, parameters and random seed always produce the
   same output. The engine advances in fixed steps and never reads the wall clock.
4. **Room to grow the editor.** The design must not block later additions such as undo/redo,
   copy/paste and themes, even though none of them is in milestone 1.

## Platform

- **Linux:** primary platform. Must work.
- **Windows:** secondary. Should build and run; best-effort, spot-checked manually.
- Technology choices (GUI, graphics) must support both, so Windows never needs a rewrite.

## Related documents

- [Milestone 1](milestone-1.md)
- [Roadmap](roadmap.md)
- [Glossary](glossary.md)
