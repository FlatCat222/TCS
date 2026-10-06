# The Cursed Sea (TCS) and its Engine

A first-person strategy and survival game about operating a strangely modern wooden cargo ship across a cursed sea, built on a custom Rust game engine created alongside it.

> **Status:** Pre-production. The design is set, and the engine and greybox are being built. Nothing here is playable yet.

---

## What This Repository Contains

This repository holds two things:

1. **The engine:** a reusable, native game engine written in Rust, with no dependency on any existing game engine. It is built only as far as its client games need, but structured so it can support other games later.
2. **The Cursed Sea (TCS):** the first game built on the engine. You are a lone crew member on a night voyage, keeping the boiler healthy, the cargo safe, and the skeletons off the deck, and making sure Jerry the fire dragon never sees you.

For the player-facing description of the game, see [`ABOUT.md`](ABOUT.md).

---

## Documentation

| Document | Purpose |
|---|---|
| [`ABOUT.md`](ABOUT.md) | What the game is, written for players |
| [`docs/tcs/GDD.md`](docs/tcs/GDD.md) | Game design document for TCS (the source of truth for game design) |
| [`ENGINE_HANDOFF.md`](ENGINE_HANDOFF.md) | Engine architecture, phases, budgets, and working rules (the source of truth for technology) |
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | Living description of the engine as it is actually built |
| [`DECISIONS.md`](DECISIONS.md) | Running log of technical decisions and assumptions |

If the design document and the engine handoff disagree about game design, the design document wins. If they disagree about technology, the handoff wins.

---

## Goals

- **A real, reusable engine.** Good enough for commercial use, structured in layers with strict one-way dependencies.
- **Runs on a lot of hardware.** The reference target is Intel UHD 630-class integrated graphics, with a CPU software renderer planned as a fallback for machines where the GPU path can't run.
- **Swappable renderers.** Both the renderer implementation and the render path (the look) can be switched live while the game runs.
- **An explorer.** An in-game inspector with a scene tree, component inspector, and performance and memory panels.
- **Build only what the games need.** TCS is the first client, and a small second test project keeps the engine from becoming TCS-shaped.

---

## Technology at a Glance

- **Language:** Rust (stable)
- **Windowing and input:** `winit`, `gilrs` for gamepads
- **Graphics:** `wgpu` (Vulkan, Metal, DX12, OpenGL), shaders in WGSL
- **Math:** `glam`
- **Developer tools:** `egui` for the inspector, `tracing` with Tracy for profiling
- **Own implementations:** the ECS and the render boundary
- **Planned:** `kira` for audio, `rapier` for physics, `steamworks` for Steam

The full dependency list, the reasoning behind it, and the license policy are in [`ENGINE_HANDOFF.md`](ENGINE_HANDOFF.md).

---

## Repository Layout

```
engine/
├── Cargo.toml              Workspace root
├── deny.toml               License and advisory rules (cargo-deny)
├── DECISIONS.md            Decision log
├── docs/                   Architecture notes and the TCS design document
├── config/                 Tunable values and data files
├── crates/                 The engine
│   ├── core/               Math, handles, time, config, logging, profiling, errors
│   ├── platform/           Window, input, gamepad, filesystem, event loop
│   ├── ecs/                Entity component system
│   ├── scene/              Transform hierarchy and spatial structures
│   ├── assets/             Handles, loaders, async loading, versioned formats
│   ├── render-api/         Render snapshot and renderer interface (no GPU types)
│   ├── render-wgpu/        GPU renderer and render paths
│   ├── presentation/       Gets finished frames to the window
│   ├── inspector/          The in-game explorer
│   └── app/                Main loop, fixed timestep, live renderer switching
├── games/
│   ├── tcs/
│   │   ├── sim/            Headless simulation (no platform or GPU code)
│   │   └── game/           The TCS executable
│   └── testbed/            Small second project that uses the engine without TCS code
└── tools/                  Headless voyage runner, light baker, asset tools (later)
```

### Dependency rules

- Dependencies flow strictly downward: games, then `app`, then subsystems, then `core`.
- The engine never depends on any game.
- `core`, `ecs`, `scene`, `assets`, and `render-api` have no GPU, windowing, or platform dependencies.
- `games/tcs/sim` depends only on `core` (and optionally `ecs`), and must build and test headless.

---

## Getting Started

### Requirements

- A current stable Rust toolchain (install with [rustup](https://rustup.rs))
- A graphics driver with Vulkan, Metal, DX12, or OpenGL 3.3-level support
- On Linux, the usual windowing development packages for your distribution (X11 or Wayland)

### Build and test

```sh
cargo build --workspace
cargo test --workspace
```

### Run

```sh
cargo run -p tcs-game                    # The Cursed Sea
cargo run -p tcs-game --features tracy   # with Tracy profiling (viewer 0.14.1)
```

Settings live in `config/`. Logs and crash logs are written to `%LOCALAPPDATA%\TCS\` on Windows, `~/Library/Application Support/TCS/` on macOS, and `~/.local/share/TCS/` on Linux.

### Checks used in CI

```sh
cargo fmt --check
cargo clippy --workspace -- -D warnings
cargo test --workspace
cargo deny check
```

---

## Development Phases

| Phase | Focus | Status |
|---|---|---|
| 0 | Foundations: workspace, window, input, fixed-timestep loop, logging and profiling, CI | Done (2026-10-05) |
| 1 | Vertical slice: ECS, assets, render boundary, retro render path, a second render path, inspector, the TCS greybox ship, and the testbed | Next |
| 2 | CPU software renderer, audio, physics upgrade as needed | Planned |
| 3 | TCS systems: boiler, cargo, skeletons, VHS cameras, Jerry, baked lighting, audio, endless deliveries | Planned |

Phase 1 exists to answer four feel questions about the game before more is built:

1. Does the low-resolution palette and dither look read as intentional?
2. Does walking a tilting ship feel good and comfortable?
3. Does visual shimmer on moving edges bother the player?
4. What walk and run speeds feel right across three decks?

---

## Performance and Memory Targets

These are starting targets, to be measured in Phase 1.

| Target | Budget |
|---|---|
| GPU time per frame, retro path on UHD 630 | 4 ms or less |
| TCS game-owned memory (release build) | 64 MB or less |
| Process total, GPU path | 250 MB or less |
| Process total, software renderer path | 100 MB or less |

Details and the full breakdown are in section 13 of [`ENGINE_HANDOFF.md`](ENGINE_HANDOFF.md).

---

## Project Principles

- **The retro look is a deliberate choice, not a limitation.** It follows consistent rules and never breaks them by accident.
- **Strategy comes first.** The game is about decisions, not constant scares.
- **Simulation is separate from rendering.** Whole voyages can be tested without drawing a pixel.
- **Every feel-related number is a config value,** not a hard-coded constant.
- **Permissive licenses only** for dependencies (MIT, Apache-2.0, BSD, ISC, zlib, Unicode, CC0). No GPL, LGPL, or AGPL.

---

## License

To be decided. Until a license is added, all rights are reserved.
