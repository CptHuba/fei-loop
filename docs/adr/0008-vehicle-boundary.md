# ADR 0008: Vehicle Boundary

**Status:** Accepted
**Date:** 2026-12-23

## Problem

Milestone 2 adds a quadcopter, the second vehicle after the 1-DOF Plant. This is architecture
question 6: what belongs inside a vehicle, and how do the graph and the views see it?

Quality goal 1 in [vision.md](../product/vision.md) applies: vehicles are replaceable, but
the boundary must not be a speculative abstraction. Today the plant view depends directly on
the `Plant` node.

## Decision

1. **The quadcopter is an ordinary node.** There is no `Vehicle` trait.
2. **Its inputs are four commanded rotor speeds**, one `Scalar` port per motor.
3. **Its outputs are its true motion:** position, velocity and body rates as `Vec3`, and
   attitude as `Quaternion`, one port each.
4. **Its state** is position, velocity, attitude, body rates and the four actual rotor
   speeds. Rotor speeds lag behind their commands, so they must be stored.
5. **No input has direct feedthrough.** All outputs come from state alone, so control loops
   through the quadcopter are valid without a Delay (ADR 0001).
6. **The motor mixer is a separate node.** It turns thrust and body torques into the four
   motor commands. It models flight controller software, not the airframe.
7. **Sensors are separate nodes** (milestone 3). They take the true motion over wires and
   output measurements. An acceleration output is added to the quadcopter when the IMU
   needs it. It can also be computed from state, so point 5 still holds.
8. **There is no world object.** Gravity is a shared constant in the core. Influences that
   vary, such as wind, are nodes wired into the vehicle. Effects that depend only on the
   vehicle's own state, such as ground effect, belong inside the vehicle.
9. **Views read the pose from recorded output signals**, as the plots do, and never from
   inside the node. The app recognizes a vehicle by its node type.
10. **Controllers stay scalar.** Split and Combine nodes convert between a `Vec3` and three
    `Scalar` signals, so each axis has its own PID and gains.
11. **Axes are right-handed with z up:** x forward, y left, z up. Altitude is positive.

## Alternatives considered

### A: Mixer inside the vehicle
Fewer nodes, and the geometry is entered once. But it hides motor saturation and the loss of
control authority it causes, and mixes controller software with physics.

### B: Vehicle with built-in sensors
Closer to a physical drone. But it hides the difference between true and measured state,
which milestone 3 is about, and prevents flying on perfect signals first.

### C: One "vehicle state" signal
A single wire, but every consumer then depends on the vehicle's state layout, and single
quantities can't be plotted or wired without a node to unpack them.

### D: A `Vehicle` trait
Useful if several vehicles share behavior beyond `Node`. With only one 6-DOF vehicle, its
contents would be a guess.

### E: A world object that vehicles and sensors query
Suits several vehicles, terrain or obstacles. For now it would be a hidden connection between
nodes that can't be seen or plotted.

### F: A `Vec3` PID
One node per control loop and fewer wires. But it duplicates the scalar PID, needs gains per
axis anyway (yaw behaves differently from roll and pitch), and hides the per-axis signals.

### G: z down (x forward, y right)
The aerospace convention, used by PX4 and most flight dynamics texts. But altitude is
negative, which makes plots harder to read.

## Consequences

- Positive: a new vehicle needs no engine changes, and every influence on it is visible.
- Positive: the same controller can run on true or measured signals by rewiring.
- Negative: the mixer and the quadcopter hold the same geometry separately, and the values
  can disagree.
- Negative: graphs have more nodes and wires, with one PID per axis in each loop.
- Negative: equations copied from aerospace texts need their signs converted to z up.
- Later: terrain, obstacles or several vehicles would reopen the world object question.

## Open questions

- Motor numbering and spin directions.
- How the attitude error is computed from two quaternions, and in which node.
- The integration method and how the quaternion stays normalized.

## Verification

- Test: no quadcopter input is declared as feedthrough.
- Test: a loop of quadcopter, controller and mixer validates without a Delay.
- Tests: free fall, hover at the exact rotor speed, and pure yaw torque match analytical
  results.
- Review: adding the quadcopter changes nothing in `src/engine.rs`.
- Review: the 3D view reads the pose only from recorded signals.
