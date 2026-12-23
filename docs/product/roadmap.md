# Roadmap

**Status:** Accepted
**Last updated:** 2026-12-23

Everything beyond milestone 1 is an **ambition, not a commitment**. Order and content will be
revisited after each milestone, based on what was learned.

## Releases

Each completed milestone is tagged as a release: milestone 1 is `v0.1.0`, milestone 2 is
`v0.2.0`, and so on. A milestone is complete when its acceptance demo passes. No pre-release
tags; fixes after a release are patch versions (`v0.1.1`). Versions stay `0.x` while the
project is in early development.

## Milestone 1: Live node editor on a simple plant (done, v0.1.0)

See [milestone-1.md](milestone-1.md). Completed 2026-12-21; all nine acceptance demo steps pass.

## Milestone 2: Quadcopter (accepted)

See [milestone-2.md](milestone-2.md) for the scope and acceptance demo.

- Full 6-DOF rigid-body quadcopter with quaternion attitude
- `Vec3` and `Quaternion` signal types, and the validator's type check (ADR 0003, deferred
  from milestone 1)
- Motor mixing: from body torques and thrust to four motor commands
- Cascaded control: rate → attitude, plus altitude hold
- 3D view of the vehicle
- Validates quality goal 1: the quadcopter plugs in without engine changes

## Milestone 3: Sensors and estimation (proposed)

- Realistic sensor models (IMU: gyroscope and accelerometer with noise, bias, delay)
- Estimator nodes: complementary filter, alpha-beta filter, Kalman / extended Kalman filter
- Comparing true vs. measured vs. estimated attitude

## Later ambitions (unordered)

- Editor conveniences: undo/redo, copy/paste, themes
- Wire routing that avoids nodes (orthogonal paths around node rectangles); snarl only
  draws curves or right-angle wires between pins, so this needs custom wire drawing
- Optional inputs with default values (e.g. PID feedforward), if a real port needs them
- Structural edits applied while the simulation keeps running
- Primitive nodes (Gain, Integrator, Derivative), to build a PID by hand and compare
- PID: switchable derivative source (error or measurement), to compare derivative kick
- Batch runs faster than real time, step-response metrics (overshoot, settling time)
- Exporting recorded signals (CSV)
- Analysis tools: linearization, Bode plots, stability margins
- Automatic tuning
- Graph file format versioning
- Horizontal position control for the quadcopter
- Raising thrust with tilt, so altitude does not dip
- Wind, ground contact and ground effect
- Fixed-wing aircraft
- Formal verification with Aeneas (Rust → Lean/Rocq models), starting with the validator:
  the execution order respects every feedthrough edge, and a graph is rejected if and only
  if it contains a feedthrough cycle. This needs the validator to stay a pure function over
  plain data.
