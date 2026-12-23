# Milestone 2: Quadcopter

**Status:** Accepted
**Last updated:** 2026-12-23

## Goal

Fly a simulated 6-DOF quadcopter with a controller built in the node editor. It holds an
attitude and hovers at a chosen altitude, and a 3D view shows it flying.

Adding it must not change how the engine works, which tests quality goal 1 of the
[vision](vision.md). The vehicle boundary is decided in
[ADR 0008](../adr/0008-vehicle-boundary.md).

## Scope

### In scope

- `Vec3` and `Quaternion` signals, and the signal type check in the validator
- Quadcopter node: rigid body, quaternion attitude, gravity, rotors with motor lag
- Motor mixer node
- Nodes that convert between signal types, as far as the demo graph needs them
- Cascaded attitude control (attitude → rate) and altitude control, built from PID nodes
- 3D view of the quadcopter above a ground grid
- Headless tests of the physics against analytical results

### Out of scope (deferred, see [roadmap](roadmap.md))

- Horizontal position control: the quadcopter drifts sideways after it has tilted
- Sensors and estimators: the controllers read the true motion (milestone 3)
- Wind
- Ground contact and ground effect: the grid is only drawn, so the demo starts in the air
- Raising thrust with tilt: the altitude PID corrects the error by itself

## Functional requirements

### FR1: Signals and validation

- FR1.1 Ports can carry `Scalar`, `Vec3` or `Quaternion`.
- FR1.2 A wire between different signal types makes the graph invalid. The error names both
  ports and both types.
- FR1.3 Viewer plots `Scalar` signals only. Other types are converted by a node first.

### FR2: Nodes

| Node | Inputs | Outputs | Main parameters |
|---|---|---|---|
| **Quadcopter** | four motor commands | position, velocity, attitude, body rates | mass, inertia, arm length, thrust and torque coefficients, motor lag, maximum rotor speed, initial state |
| **Mixer** | thrust; roll, pitch and yaw torque | four motor commands | arm length, thrust and torque coefficients, maximum rotor speed |
| **Split** | one `Vec3` | x, y, z | none |

- FR2.1 Motor commands are rotor speeds, and never leave the range from zero to the maximum
  rotor speed. The Mixer limits its outputs, so saturation shows on the plots.
- FR2.2 The Quadcopter also limits the commands it receives, whichever node sent them.
- FR2.3 The demo graph also needs to turn roll, pitch and yaw setpoints plus a `Quaternion`
  attitude into an attitude error per axis, and to plot attitude as angles. Which nodes do
  this is an open question.
- FR2.4 **Combine** (three scalars to a `Vec3`) is added only if the demo graph needs it.

### FR3: 3D view

- FR3.1 The view shows the quadcopter's position and attitude above a ground grid. Its front
  is recognizable.
- FR3.2 The view keeps the quadcopter visible while it drifts.
- FR3.3 The view only reads recorded signals (ADR 0008).

### FR4: Existing features

- FR4.1 Live tuning, saving, loading and plotting work for the new nodes too.
- FR4.2 Graph files from milestone 1 still load, and the single-axis Plant still works.

## Non-functional requirements

NFR1 to NFR5 of [milestone 1](milestone-1.md#non-functional-requirements) still apply.

## Acceptance demo (definition of done)

Milestone 2 is complete when all nine steps work:

1. **Build.** Build the graph in the editor, or load it from a file. Wire a `Vec3` output into
   a `Scalar` input: fei-loop explains the type mismatch and refuses to run. Remove the wire
   and the graph is valid again.
2. **Climb.** Start at 1 m with an altitude setpoint of 2 m. The quadcopter climbs and holds
   2 m.
3. **Tilt.** Step the roll setpoint to 20°. The quadcopter tilts, settles, and drifts sideways
   in the 3D view.
4. **Recover altitude.** During the tilt, altitude dips and then returns to 2 m.
5. **Level out.** Set roll back to 0°. The quadcopter levels out and keeps coasting.
6. **Turn.** Step the yaw setpoint by 90°. The quadcopter turns while roll, pitch and altitude
   stay close to their setpoints.
7. **Saturate.** Demand more than the motors can deliver. The plots show a motor command at
   its limit.
8. **Prove correctness (automated, headless).** Within a stated tolerance:
   - with rotors stopped, the quadcopter falls as z(t) = z₀ − ½·g·t²
   - at the exact hover rotor speed it stays in place
   - a constant pure yaw torque gives the expected yaw rate and no roll or pitch
   - running the same graph twice gives identical output
9. **Replaceable vehicle.** The Quadcopter and its nodes needed no change to `src/engine.rs`.

### Provisional targets

Starting guesses, to be confirmed or changed once the physics runs:

| Step | Target |
|---|---|
| Climb (2) | Within 5 cm of the setpoint in under 4 s |
| Tilt (3) | Within 1° of the setpoint in under 1 s, with less than 10% overshoot |

## Open questions

1. **Attitude error.** How is it computed from the setpoint and the attitude, and which nodes
   handle quaternions and angles?
2. **Integration.** Which method advances the rigid body, and how does the quaternion stay
   normalized?
3. **Motor layout.** How are the motors numbered, and which way does each one spin?
   *Answered 2026-12-23:* an X layout, numbered counterclockwise as seen from above.

   | Motor | Position | Spin (from above) | Roll | Pitch | Yaw |
   |---|---|---|---|---|---|
   | 1 | front left (+x, +y) | clockwise | + | − | + |
   | 2 | back left (−x, +y) | counterclockwise | + | + | − |
   | 3 | back right (−x, −y) | clockwise | − | + | + |
   | 4 | front right (+x, −y) | counterclockwise | − | − | − |

   The signs show the torque on the frame when that motor speeds up. Positive roll lowers
   the right side, positive pitch lowers the nose, and positive yaw turns left.
4. **3D rendering.** Which technology draws the view? A new dependency needs an ADR.
   *Answered 2026-12-23:* egui draws it as projected lines in a second window, so no new
   dependency is needed.
5. **Vehicle values.** Which real quadcopter do the default parameters resemble?
   *Answered 2026-12-23:* none in particular. The values are plausible for a calm 1 kg
   quadcopter, not measured from a real one.

   | Parameter | Default |
   |---|---|
   | Mass | 1 kg |
   | Arm length | 0.2 m |
   | Inertia (x, y, z) | 0.01, 0.01, 0.02 kg·m² |
   | Thrust coefficient | 1e-5 N/(rad/s)² |
   | Torque coefficient | 1.5e-7 N·m/(rad/s)² |
   | Maximum rotor speed | 1000 rad/s |
   | Motor lag (time constant) | 0.05 s |

   Each motor hovers at √(m·g / 4k), about 495 rad/s. Full thrust is about four times the
   weight.

## Proposed order of work

1. `Vec3`, `Quaternion`, the new signal types and the type check
2. Quadcopter physics with its headless tests
3. Mixer and Split, then the rate loop
4. Attitude loop, then altitude loop
5. 3D view
6. Acceptance demo
