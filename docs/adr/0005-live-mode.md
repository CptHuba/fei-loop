# ADR 0005: Live Mode

**Status:** Accepted
**Date:** 2026-12-20

## Problem

In milestone 1 the simulation always runs live ([FR6](../product/milestone-1.md)): the
engine steps in real time while the GUI shows plots and accepts edits. The engine uses a
fixed step (`dt = 0.01 s`, so 100 steps per second); egui redraws at about 60 frames per
second, and only when something changes. This is architecture question 4: how do the running
simulation and the GUI share state?

What has to flow between them:

| Direction | What |
|---|---|
| Simulation → GUI | the values of **every** step (plot history), status (running, paused, simulated time) |
| GUI → simulation | parameter edits, run / pause / reset, a new engine after structural edits |

Plots need every step, not only the latest value: sampling once per frame would drop about 40
of every 100 samples, which misrepresents noisy signals (demo step 5).

The product docs already require the engine to be wall-clock agnostic and driven from outside
(vision: "live = real-time driver, tests = headless driver").

## Decision

1. **The GUI thread owns the simulation.** No second thread in milestone 1. Edits and
   commands are plain method calls; nothing is shared between threads.
2. **A `LiveDriver` type in the library** owns the `Engine` and turns elapsed wall-clock
   time into steps. It knows nothing about egui and takes elapsed time as an argument
   (never reads a clock itself), so it is testable headless.
3. **Accumulator.** Each call adds the elapsed time to an accumulator and runs `step()`
   while the accumulator holds at least one `dt`, subtracting `dt` each time. The leftover
   carries over to the next frame.
4. **Step cap.** At most a fixed number of steps per call (about 0.1 s of simulated time).
   Time beyond the cap is dropped, so after a stall the simulation briefly runs slower than
   real time instead of trying to catch up and stalling further ("spiral of death").
5. **History of every step.** After each step the driver records the signal table into a
   bounded buffer (a time window, oldest samples dropped). Which signals are plotted is
   chosen later by Viewer nodes; recording the whole table keeps the driver independent of
   that choice. Size is small in milestone 1 (tens of signals × 100 Hz × a window of
   seconds).
6. **Pause and run.** While paused, elapsed time is ignored and the accumulator is cleared, so
   resuming does not jump ahead.
7. **Repaint.** While running, the GUI asks egui for continuous repaints, so frames keep
   driving the simulation.
8. **Structural edits** pause, rebuild through the validator (ADR 0003), and hand the driver
   a new engine. The new engine starts from initial state (FR6.4).

Determinism is unaffected: wall-clock time only decides *when* steps run, never what a step
computes. The same graph gives the same signal sequence, live or headless.

## Alternatives considered

### A: Separate simulation thread
Fully decoupled from frame rate and robust against slow GUI frames. But the engine, the
history and edits must cross threads: channels or shared buffers that deliver every sample,
consistent snapshots, and moving a new engine onto the thread after structural edits. The
milestone 1 simulation takes microseconds per step, so it buys little now. Rejected for
milestone 1; `LiveDriver` is designed so it can move onto a thread later with only the
communication around it changing.

### B: Step exactly once per frame
Simplest, but simulated time then depends on frame rate (60 fps means 0.6× real time) and
varies with load. Rejected.

### C: Read only the latest values each frame
No history buffer, but it drops samples between frames and misrepresents fast or noisy
signals. Rejected.

### D: Let the driver read the clock itself
Slightly less code at the call site, but tests would depend on real time. Rejected: elapsed
time is passed in.

## Consequences

- Positive: no synchronization in milestone 1; edits apply between frames, which is a step
  boundary as ADR 0002 requires for parameter edits.
- Positive: `LiveDriver` is plain library code with headless tests (feed fake elapsed time,
  check step counts, carry-over, cap and history).
- Positive: the same engine and recording serve both live and headless runs.
- Negative: the simulation stops when the window is minimized or not drawing. Acceptable for
  milestone 1; documented for users.
- Negative: a slow GUI frame delays steps (bounded by the cap). Matters only if steps become
  expensive (milestone 2); then alternative A is revisited.
- Later: `Engine` needs a `reset` (all nodes and the step index) for the reset command.
- Later: `Engine::new` should reject `dt <= 0`.

## Verification

- Unit tests for `LiveDriver`: elapsed time below `dt` runs no step and carries over;
  `n · dt` runs `n` steps; the cap limits steps and drops the excess; pause ignores time and
  clears the accumulator; the history holds one entry per step and drops the oldest beyond
  its window.
- A headless run and a live run of the same graph record the same signal sequence.
