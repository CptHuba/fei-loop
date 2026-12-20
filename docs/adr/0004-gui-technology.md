# ADR 0004: GUI Technology

**Status:** Accepted
**Date:** 2026-12-20

## Problem

Milestone 1 needs a desktop GUI: a node editor ([FR1](../product/milestone-1.md)), live
signal plots (Viewer), a simple 2D plant view, and parameter editing while the simulation
runs. It must work on Linux and build on Windows (NFR, platforms). This is architecture
question 8 in milestone-1.md.

Forces:

- **Live data.** Plots and the 2D view change every frame while the simulation runs.
- **Node editor.** Drawing nodes, pins and wires by hand is a large amount of work and was
  the most frustrating part of the author's earlier C++ project (Dear ImGui with
  imgui-node-editor); window docking there was also unreliable.
- **Headless core.** The core library must run without any GUI (quality goal 2).
- **Dependencies.** No dependency is added without discussion; the GUI adds the first ones.
- **Author's background.** Experience with Dear ImGui (immediate mode) in C++, none with
  Rust GUI libraries.

## Decision

1. **egui with eframe** as the GUI framework: an immediate-mode GUI written in Rust. Each
   frame describes the whole UI from current data, which suits live values and matches the
   author's ImGui experience.
2. **egui-snarl** for the node editor. It draws node frames, pins and wires; fei-loop
   implements its `SnarlViewer` trait, driven by the node descriptors (ports, names, kinds).
3. **egui_plot** for the live signal plots.
4. **No docking in milestone 1.** A fixed layout from egui's built-in panels (side, bottom,
   central). No extra crate.
5. **The GUI lives only in the binary crate** (`src/main.rs` and its modules). The library
   `fei_loop` does not depend on egui; the binary uses only its public API.
6. **Versions** are pinned to one egui release that all three crates support. As checked on
   crates.io on 2026-12-20:

   | Crate | Version | Requires |
   |---|---|---|
   | `eframe`, `egui` | 0.37 | Rust 1.95 |
   | `egui-snarl` | 0.13 | egui ^0.37 |
   | `egui_plot` | 0.38 | egui ^0.37 |

   All are MIT OR Apache-2.0, the same as fei-loop.

## Alternatives considered

### A: imgui-rs (Rust bindings to Dear ImGui)
Familiar API. But it binds a C++ library, which complicates the Windows build, and the node
editor would need further bindings to imgui-node-editor or imnodes. It also repeats the
setup whose node rendering and docking were the pain points. Rejected.

### B: Retained-mode frameworks (iced, Slint)
Widgets are long-lived objects updated through messages or bindings. Well suited to forms
and stable layouts, but live plots and a canvas-heavy node editor fit immediate mode more
naturally, and the author would learn a new UI model alongside Rust. Rejected for
milestone 1.

### C: egui with a hand-written node editor
Full control over the editor and no extra dependency, but it is exactly the work that was
most frustrating before, and it is not the learning focus of milestone 1. Rejected; can be
revisited if snarl's model becomes a constraint.

### D: Docking with egui_dock
Flexible layouts, but adds a crate (MIT only), another version to keep in step, and the kind
of complexity that was unreliable before. Milestone 1 has a fixed set of views. Rejected for
now; can be added later without changing the core.

## Consequences

- Positive: the node editor gets pins, wires and node layout from snarl; fei-loop only
  describes nodes and handles edits.
- Positive: immediate mode redraws from current data each frame, so live plots and the 2D
  view need no separate update mechanism.
- Positive: the core stays GUI-free; `cargo test` on the library does not build egui.
- Negative: **version lock-step.** egui crates must share one egui version, and egui-snarl
  sets the pace (currently one egui release behind). Upgrading egui waits for a snarl
  release.
- Negative: **two graph models.** snarl keeps its own graph (`Snarl<T>`: nodes, positions,
  wires) next to the core `Graph`. The editor must keep them consistent. How edits flow
  between them is architecture question 3 (edit operations), decided in a later ADR before
  the editor is built.
- Negative: the first external dependencies; build times and CI times grow, and the Windows
  CI job now builds a GPU-backed GUI.
- Open: how the simulation and the GUI share state while running (architecture question 4)
  is a separate ADR, needed before the first live plot.

## Implementation notes

- 2026-12-20: The binary is its own crate in a Cargo workspace (`app/`, package
  `fei-loop-app`). A binary inside the library's package would share its dependencies, so
  `cargo test` on the core would have built egui. The core library is the workspace's
  default member; CI builds the app explicitly with `--workspace`.

## Verification

- `app/Cargo.toml` lists exactly the crates and versions above.
- The library compiles and its tests run without egui (no `egui` import under `src/` outside
  the binary's modules).
- A first window opens on Linux; CI builds it on Windows.
