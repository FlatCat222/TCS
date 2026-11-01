# Engine + The Cursed Sea (TCS): Claude Code Handoff

**This document replaces `CURSED_SEA_HANDOFF.md`.** The project is now two things:

1. **A reusable, commercial-grade game engine** (working name: `engine`, placeholder, easy to rename) written in Rust.
2. **The Cursed Sea (TCS)**, the first game built on it.

Place the TCS design document at `docs/tcs/GDD.md`. Where this file and the GDD disagree about *technology or rendering*, this file wins. Where they disagree about *TCS game design*, the GDD wins.

The developer (Wayne) works as a co-designer. Propose, explain tradeoffs briefly, and ask before large architectural changes. Do not silently expand scope.

---

## 1. Goals and Priorities

**Primary goal:** an engine that runs TCS well and is good enough to ship other commercial games on later. Nobody else will use it, but it must be sturdy, structured, and expandable.

**Capability targets (designed for, built only when a game needs them):**
- Large, streamed worlds and Godot-scale projects, in a simpler form
- Super-optimized small programs (tiny footprint, fast startup, low-end hardware)
- Multiple renderers, **swappable live** while the game runs
- An in-game **explorer** (scene hierarchy, component inspector, asset browser) for inspecting and editing live scenes

**Rule 1: Build only what a client game needs now, but design the boundaries for what comes later.** TCS is the first client. Do not build features speculatively.

**Rule 2: Don't let the engine become TCS-shaped.** Maintain a small second project (`games/testbed`) that uses the engine without any TCS code. It is built late in Phase 1 (see section 9) and kept compiling from then on.

**Rule 3: Use external libraries wherever they save real time.** Prefer mature, maintained, permissively licensed crates. Write your own only where integration demands it (the ECS and the render boundary).

---

## 2. Hard Constraints

- **Language:** Rust, stable toolchain, edition 2021 or newer.
- **Native applications.** No Electron, no webview, no browser runtime. (A WebAssembly target is not a goal.)
- **No existing game engine as a dependency** (no Bevy, Godot, Unity, Fyrox, etc.). Libraries for windowing, math, GPU access, UI, audio, and physics are fine.
- **Licenses:** permissive only (MIT, Apache-2.0, BSD, ISC, zlib, Unicode, CC0). **No GPL, LGPL, or AGPL.** MPL-2.0 requires asking first. Enforce with `cargo-deny` in CI.
- **Commercial-grade process:** automated tests, CI on Windows, Linux, and macOS, a versioned asset format, crash logging, and profiling hooks from Phase 0.
- **Low-end hardware matters.** The default retro render path must run on the `wgpu` OpenGL backend (roughly OpenGL 3.3 / GLES3 level). That means staying inside wgpu's downlevel limits (no compute shaders and no storage buffers in the default retro path).

---

## 3. Dependency Choices (initial; record any change in `DECISIONS.md`)

| Purpose | Choice | Notes |
|---|---|---|
| Windowing and events | `winit` | |
| GPU access | `wgpu` | Vulkan, Metal, DX12, and OpenGL backends, shaders in WGSL |
| Math | `glam` | Re-exported from the core crate |
| Debug UI / inspector | `egui` (+ `egui-wgpu`, `egui-winit`) | Basis of the explorer |
| Gamepad | `gilrs` | |
| Parallelism | `rayon` first | Wrap behind a small job interface so it can be replaced |
| Serialization | `serde` + `ron` (human-readable) and `postcard` or `bincode` (packed) | **Chosen:** `postcard` for the packed asset format (D-032) |
| Logging and profiling | `tracing`, plus Tracy integration (`tracing-tracy`) | Hooks in Phase 0 |
| Errors | `thiserror` for libraries, `anyhow` in binaries | |
| Audio | `kira`, behind a thin trait | **Built in Phase 2** (D-074): only kira's `cpal` output; sounds are decoded by `lewton` (Ogg Vorbis), `claxon` (FLAC), and our own WAV reader. kira's `triple_buffer` is the one approved MPL-2.0 exception |
| Physics (later) | `rapier` | Deferred until a system needs dynamic bodies or shapes other than boxes (D-072); capsule-vs-box collision in ship space covers everything so far |
| Steam (much later) | `steamworks` | |
| Reflection | **Decided in the Phase 0 spike:** `bevy_reflect` 0.19, used standalone (D-025, D-027; `docs/spikes/reflection.md`). `glam` is pinned to the version it supports. | Reflection powers the explorer, serialization, and later scripting |
| Plain-data GPU uploads | `bytemuck` | Added in Phase 1 (D-033) |
| Blocking on GPU setup | `pollster` | Added in Phase 1; wgpu device creation is async |
| Showing frames without a GPU | `softbuffer` | Added in Phase 2 for the software renderer (D-072); X11 and Wayland loaded at runtime |

**Own implementations (do not substitute a library):**
- **ECS.** Small and focused. Must integrate with reflection and the scene hierarchy. Data-oriented storage (archetype or sparse-set, whichever is simpler to get correct first). Do not over-optimize in Phase 1. Keep the public API small and stable so storage can be improved later.
- **The render boundary** (snapshot plus renderer trait, section 6).

---

## 4. Repository Layout

```
engine/                     (workspace root; rename later if desired)
├── Cargo.toml              (workspace)
├── deny.toml               (cargo-deny license and advisory config)
├── DECISIONS.md            (running log of decisions and assumptions)
├── docs/
│   ├── ARCHITECTURE.md     (kept current as layers are built)
│   └── tcs/GDD.md          (TCS design document)
├── config/                 (tunables, data files)
├── assets/                 (game assets such as sounds, with their credits)
├── crates/                 (the engine)
│   ├── core/               (math re-exports, ids, handles, time, config loading, logging, profiling, errors)
│   ├── platform/           (window, input, gamepad, filesystem, event loop)
│   ├── ecs/                (own ECS)
│   ├── scene/              (transform hierarchy, spatial structures; chunk streaming comes later)
│   ├── assets/             (handles, loaders, async loading, versioned formats; CPU-side only)
│   ├── render-api/         (RenderSnapshot, Renderer trait, palette and look definitions; NO GPU types)
│   ├── render-wgpu/        (wgpu implementation of Renderer; render paths live here)
│   ├── render-soft/        (CPU software renderer for the retro path; added in Phase 2)
│   ├── light-bake/         (bakes light at mesh corners ahead of time; added in Phase 3, D-108)
│   ├── presentation/       (gets a finished frame to the window; integer scaling; used by all renderers)
│   ├── audio/              (sounds, audio snapshot, output trait; no OS audio; added in Phase 2)
│   ├── audio-kira/         (the audio output on kira; added in Phase 2)
│   ├── inspector/          (egui-based explorer and debug tools)
│   └── app/                (main loop, fixed timestep, module registration, live renderer switching)
├── games/
│   ├── tcs/
│   │   ├── sim/            (headless simulation, NO platform or GPU deps)
│   │   └── game/           (executable that wires TCS into the engine)
│   └── testbed/            (small second client; added late in Phase 1)
└── tools/                  (later: headless voyage runner, asset tools; the light baker is the engine crate `light-bake`, D-108)
```

**Dependency rules (enforce in code review and, where practical, with tooling):**
- Dependencies flow strictly downward: `games` → `app` → subsystems → `core`.
- The engine never depends on any game.
- `render-api`, `ecs`, `scene`, `assets`, `core`, `render-soft`, `light-bake`, and `audio` have **no GPU, windowing, audio-device, or platform dependencies**.
- `games/tcs/sim` depends only on `core`, `ecs`, and `scene` (all headless; `scene` allowed by D-062). It must build and test headless.

Later (not now): `physics`, `animation`, `scripting`. Built in Phase 2: `render-soft` and `audio` (with `audio-kira`). In-game player-facing UI lives in `render-api` (`font`, `ui`) for now and can become its own crate when menus need more (D-077).

---

## 5. Engine Layers (what each is responsible for)

1. **Core:** math, IDs and typed handles, time, config loading, logging, profiling hooks, error types, a thin job interface.
2. **Platform:** window, input mapping (keyboard, mouse, gamepad), filesystem access, the event loop.
3. **World:** the ECS plus a transform hierarchy. Design so spatial partitioning and chunk streaming can be added without changing the public API (see section 8).
4. **Assets:** typed handles, loaders, async loading, a **versioned** on-disk format, and CPU-side representations independent of any renderer.
5. **Rendering:** the `render-api` boundary plus renderer implementations (section 6).
6. **Subsystems (later):** audio, physics, in-game UI, animation, scripting.
7. **Inspector / explorer:** built on the engine itself using reflection and egui.
8. **Games:** sit on top.

---

## 6. Rendering Architecture (the most important boundary)

There are **two separate swap points**:
- **Renderer implementation:** the thing that turns a frame description into pixels (wgpu GPU renderer now, CPU software renderer later).
- **Render path:** the *look* a renderer produces (the retro low-res path, a plain forward path, others later).

### The rule
**The renderer never owns or mutates game state.** Each frame:
1. The game/engine extracts a lightweight **`RenderSnapshot`** (cameras, draw items referencing asset handles, lights, sea/water parameters, billboards, UI draw data, and so on). It is plain data containing **no GPU types**.
2. The active **`Renderer`** consumes the snapshot and produces a frame.
3. **Presentation** (a separate small crate) shows the finished frame in the window. It is shared by all renderers.

### Live swapping
- Switching render path or renderer at runtime must work without restarting. On a switch, GPU resources are rebuilt from the CPU-side asset handles.
- Each render path declares its passes via a small **render graph** so paths stay modular.
- **Phase 1 must prove swapping** with at least two real render paths (see section 9).

### Shared look definition (critical for the future software renderer)
The retro look must be defined as **data plus a specified algorithm** in `render-api`, not buried in a shader:
- the palette (a limited color depth, D-100) and per-material color ramps per light color,
- the banding rules for distance fog and light falloff,
- the ordered (Bayer) dither pattern and strength,
- the integer-upscale rules.

The wgpu retro path implements it in WGSL. A future software renderer implements it on the CPU. A test should be able to render a fixed scene on both and compare. Write **golden-image tests** for the wgpu path from the start so a future second implementation has something to match.

### Planned future renderer: CPU software rasterizer (`render-soft`)
Highly preferred, not a top priority. **Not built in Phase 0 or Phase 1**, but the boundaries above must make it purely additive. Scope when built: the retro path only (flat-shaded vertex-colored meshes, billboards, banded fog, the water mesh), tile-based and parallelized over the job interface, SIMD where useful. At the default internal resolution of 320x180 this is realistic.

---

## 7. Visual Style for TCS (a deliberate choice, not a limitation)

**Reference look: early Doom plus Vampire Survivors.** Aesthetic only. The game is first-person 3D with real, continuous decks.

Treat violations of these as bugs:
1. **One internal resolution:** default 320x180, rendered offscreen, upscaled by **integer scale with nearest-neighbor** (letterbox otherwise). Configurable, **capped at 640x360** so the look is never lost. The one exception below 320x180 is a last-resort **low-detail fallback at exactly 160x90** for very weak hardware (section 15), with the same palette, banding, dither, and integer scaling.
2. **One fixed, limited color depth** (D-100, replacing "one fixed palette of about 32 colors"): a color cube of a few levels per channel plus hand-picked shades, at most 256 colors, all in `look.ron`. Materials have base colors; light comes in a few fixed colors (tints), and each material gets a light-to-dark ramp per tint, snapped to the palette. Final color is always a palette color. The depth is part of the look, never a graphics setting.
3. **Banded lighting and fog** with **ordered dithering** at band edges. No smooth gradients.
4. **Low-poly, flat-shaded meshes.** Roughly 500 triangles maximum per skeleton. Models may be fairly detailed since low resolution creates the style.
5. **One pixel density for all art and UI.** UI is drawn into the same low-res framebuffer (or a deliberately lower one) with a bitmap pixel font. Crisp high-res UI over low-res art is a bug. (The egui **inspector/debug overlay is exempt**, since it is developer tooling and drawn at native resolution on top.)
6. **Deliberate flaws only.** Chunky keyframed animation is style. Accidental shimmer or aliasing is a bug.
7. **No PS1-style vertex wobble or affine texture warping.**

**Settings philosophy:** offer many graphics options for stronger hardware (live lights, shadows, more particles, higher internal resolution up to the cap), but higher tiers **never break the style rules above**. Defaults must run well on weak hardware.

---

## 8. Designing for Large Worlds (design now, build later)

Do not build full streaming in Phase 1. Do make these choices in Phase 0 and record them in `DECISIONS.md`:
- **World-position precision:** use a scheme that supports large worlds (for example, chunk coordinates plus f32 local offsets, or f64 world positions). TCS needs very little, but the choice must not be f32-global by accident.
- **Spatial structure hook:** the scene crate exposes a place to plug in spatial partitioning (grid or BVH) later without changing how games query entities.
- **Async asset loading** is in the asset system's design from the start, even if Phase 1 loads synchronously.
- **Staged loading.** Loading into play happens in priority stages (for TCS: the ship first, then details, then enemies), so the player is out at sea quickly and the rest streams in behind. See section 13 for the load-time target.
- **Level-of-detail** fields exist on mesh assets, even if unused.

---

## 9. Phases

### Phase 0: Foundations
**Status:** complete (2026-10-05).

Deliver:
- Cargo workspace with the crate skeletons from section 4 (empty crates are fine where noted).
- `core`: logging via `tracing`, profiling hooks (Tracy), time, config loading (RON), error conventions, typed handles.
- `platform`: window via `winit`, keyboard, mouse, and gamepad input, an event loop.
- `app`: **fixed-timestep loop (60 Hz sim) with render interpolation**.
- Reflection spike, with the decision recorded.
- **CI** (GitHub Actions unless the repo is elsewhere): `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and a build on Windows, Linux, and macOS. `cargo-deny` for licenses and advisories.
- A panic hook that writes a crash log file.
- `DECISIONS.md` and a first `ARCHITECTURE.md`.

**Acceptance:** a window opens and closes cleanly, input events are logged, the fixed-timestep loop runs with measurable timing, a Tracy zone is visible, and CI is green on all three platforms.

### Phase 1: Vertical Slice (the old greybox, now on the engine)
**Status:** complete (2026-10-07; every acceptance item met, DECISIONS.md D-071).

Deliver, in roughly this order:
1. **ECS and scene hierarchy** (minimum needed): entities, components, queries, transform hierarchy.
2. **Assets (minimum):** typed handles, procedural mesh generation (boxes, grids), RON-loaded configs, versioned format stub.
3. **`render-api`:** `RenderSnapshot`, `Renderer` trait, the shared look definition (palette, banding, dither).
4. **`presentation`:** integer-scale blit and letterboxing, independent of any renderer.
5. **`render-wgpu` retro path:** low-res offscreen target, flat-shaded vertex-colored meshes, banded distance fog, palette and Bayer-dither post-pass, water mesh driven by the shared wave function, sky and horizon. Stay within downlevel limits.
6. **A second render path** (plain full-resolution forward path with simple lighting) so **live path switching is proven**, not just designed.
7. **Inspector (egui):** scene tree, component inspector via reflection, performance overlay (FPS, frame time, entity counts, memory by category), and a control to switch render path live.
8. **TCS greybox** (see section 10).
9. **`games/testbed`:** a tiny second project with no TCS code (for example, a few moving objects in a different scene, using the plain forward path) to confirm the engine is not TCS-shaped.

**Acceptance:**
- TCS greybox answers the four feel questions in section 10.
- Render path switches live from the inspector without restarting, with no state loss.
- `render-api`, `ecs`, `scene`, `assets`, `core`, and `games/tcs/sim` build with **no GPU or platform dependencies**, and `tcs/sim` tests pass headless.
- Steady 60 fps on modest hardware at default settings, with the retro path on the OpenGL backend.
- The performance and memory budgets in section 13 are **measured and reported** (counting allocator plus inspector memory panel), with any misses recorded in `DECISIONS.md`.
- Golden-image tests exist for the retro path.
- The testbed builds and runs on the same engine crates with no TCS dependencies.
- The sim behaves the same at 30 and 60 ticks per second (a test runs the same scenario at both), and the live fallback between them works (section 15).
- Player movement goes through player commands, with the sim as the only writer of game state (section 16).
- No smooth gradients or high-res game UI appear in the retro path output.

### Later phases (context only; do not build yet)
- **Phase 2:** `render-soft` (CPU software rasterizer for the retro path), audio, collision/physics upgrade (`rapier`) as TCS needs. **Status:** complete (2026-10-08, D-075). `render-soft` (D-073) and audio (D-074) are built; `rapier` is deferred until a system needs it.
- **Phase 3:** TCS systems milestones (see section 11), baked lighting, VHS camera feeds. **Status:** in progress. The systems core (M2) is closed (the night clock and pacing are designed in GDD 0.7, sections 5.3 and 5.4). Built: the night clock and bell, voyage progress (the clock follows the ship), the director, boiler problems, COMPASS™ calibration, cargo lashings, working on things with interaction prompts, the in-game UI with a pixel font, and the delivery report on arrival with sailing again (D-076 to D-078). The headless voyage runner and the Pi Zero targets are deferred until hardware is available (D-079). Now on the skeleton and weapons milestone: the skeleton, the weapons, health, and pacing (interim ~40% quiet with skeletons alone) are built, and the milestone closed 2026-10-12 (D-079 to D-082). The VHS camera milestone (M4 here, milestone 3 in the GDD) closed 2026-10-14 (D-083 to D-091): the camera station and battery, four auto-panning cameras, the fullscreen feed held at 12 pictures a second, the engine's VHS look in palette space (render-api `vhs`, matched exactly by the retro GPU path), damage and repair, and synthesized placeholder sounds. Jerry (M5, split into 4a and 4b in GDD 1.0, D-093): 4a closed 2026-11-01 (D-104): his rules, the ship's lights and switch, his figure and glow, his sounds, and the pacing check (D-094 to D-098); the look moved to a limited color depth with colored light, rewriting section 5 rule 2 (D-100), the night is darker (D-101), his glow lights up the sky and fog (D-102), centered on him, and he passes by instead of circling (D-103). Baked lighting (M6) is under way, designed in D-105: light baked at mesh corners on ~0.75 m cells for every setting (live lights only for the fire in 4b, since live light without shadows would see more in the dark). Built: the lights and switches as data (D-106), the ship's surfaces in cells (D-107), the baker `engine-light-bake` and the shipped bake (D-108), and baked light drawn by both renderers, with the render boundary carrying baked light on the mesh and its channels in the snapshot (D-109), and creatures and props lit from a grid of baked light through the existing per-draw light (D-110), and a lantern at every lamp (D-111), and water dripping off skeletons (D-112). Next: playing it and closing the milestone, then the fire (4b) (D-099). Real storms come with the weather work, the skeletons' dripping water with baked lighting (M6), and tougher skeletons with endless deliveries (M8) (D-082).
- **Later:** richer editor (beyond the inspector), scripting, asset pipeline tools, chunk streaming, Steam integration.

---

## 10. TCS Greybox Spec (Phase 1 game content)

**Goal:** answer four questions and nothing else.
1. Does the low-res palette/dither look read as intentional?
2. Does walking a tilting ship feel good and comfortable?
3. Does pixel shimmer on rotating interior edges bother the developer?
4. What walk and run speeds feel right across three decks?

**Build exactly this:**
- **Greybox ship:** about 3 decks of boxes, corridors, a few rooms (stand-ins for bridge, boiler room, cargo hold), and **ladders or stairs** between decks. Real geometry, no fading between floors.
- **Ocean:** coarse displaced grid, flat shaded, banded fog, plus sky and horizon. On clear nights the sea stays visible out to an open horizon (GDD 18.1), so the ocean must reach the horizon cheaply (for example coarser rings farther out). Fog distance is part of each sea state. No land anywhere.
- **First-person controller:** mouse look, WASD, run, gamepad support, capsule collision against box colliders **in ship-local space**. Input becomes player commands that the sim applies (section 16); the controller never reads devices from inside the sim.
- **Sway:** the shared wave function (below), with ship pitch, roll, and heave from 4-point sampling. The camera and player inherit a *reduced* portion of the tilt. Roll nudges the player sideways, large waves can cause a small stumble.
- **Comfort slider (0 to 100%)** scaling camera tilt, bob, and stumble.
- **Sea state hotkeys:** Calm, Moderate, Storm.
- **Debug overlay:** FPS, walk and run speed (live-adjustable), sea state, and a **traversal timer** between two marked points (for example bridge to boiler room) to tune speed against target seconds.

**Wave function (core mechanic):** a sum of 3 to 4 sine or Gerstner waves, each with amplitude, wavelength, direction, and speed. A sea state is a named parameter set. The **same function** is evaluated in `tcs/sim` (CPU) and in the water vertex shader, with **one canonical parameter source** feeding both. Add tests with golden values, and a render test confirming the visible water matches the sim's surface. The ship samples height at bow, stern, port, and starboard, with damping so it does not snap to the surface.

**Tunables** live in `config/*.ron`, with **hot reload** if practical (built instead: live editing of the tunables in the inspector, D-068): walk, run, and acceleration speeds, ladder speed, ship dimensions and deck height, sea state parameters, camera tilt inheritance, bob, comfort scale, internal resolution, palette path, dither strength, voyage length (default 14 to 18 minutes, used later by the sim clock).

**Out of scope for the greybox:** skeletons, Jerry, boiler, cargo, weather events, VHS cameras, audio, weapons, player-facing UI, save/load, Steam, touch controls.

---

## 11. TCS Later Milestones (context only)

These numbers are this file's own. The GDD (section 22.4), CLAUDE.md, and DECISIONS.md number the milestones from the systems core as 1: M2 here is milestone 1 there, M3 is 2, M4 (cameras) is 3, M5 (Jerry) is 4 (4a and 4b), M6 (lighting) is 5, M7 (audio) is 6, and M8 (endless deliveries) is 7.

- **M2:** `sim` systems: night clock, boiler (one problem type), cargo tracking, plus a headless voyage runner in `tools`. The runner is also the Raspberry Pi Zero stress test (section 13).
- **M3:** one skeleton (about 500 tris, chunky keyframed animation, climbs the hull with droplet particles), one weapon, limited ammo.
- **M4:** VHS-style camera feed (low resolution, low fps, static; threat silhouettes always readable).
- **M5:** Jerry encounter (orange glow visible in fog, lights-off response), split into 4a (Jerry and the lights) and 4b (fire and the extinguisher) in GDD 1.0 (D-093).
- **M6:** baked lighting (per-light vertex data mixed by on/off state) and a light-probe grid for creatures, with optional live lighting on high-end settings. **Decided in D-105:** every setting bakes; live lights come only with the fire, added on top; whether a high setting gets anything more is decided later.
- **M7:** audio (real recorded-style sound, creaking, steam, distant thuds).
- **M8:** endless deliveries (difficulty from routes, ship age, and enemies; retry on failure; no economy or upgrades, per GDD 0.3), intro and arrival video playback, Steam integration.
- **Weather and sky (with the milestones above, GDD 0.5 and 0.6):** sea state and visibility (fog) vary independently: a calm night can be foggy. Occasional meteor showers on clear nights: when they happen comes from the sim's seeded weather, and the retro path draws the streaks in the existing stars pass at essentially no cost. **Clouds:** blocky like Minecraft's, but with depth, thicker in the middle and thinning to the edges (GDD 18.1). In the retro path they are low-poly box meshes in palette ramps, built from a seeded grid (more layers toward each cloud's middle), drifting, lit faintly by the stars (there is no moon, GDD 1.0), and occluding the stars and meteors. Heavier and lower in storms, and a distant storm shows as a cloud wall with heavy LOD (GDD 10). Hatch covers come later too (GDD 6.6).

---

## 12. Working Agreements for Claude Code

- Keep the dependency rules in section 4 intact at all times. Never let GPU or platform types leak into `render-api`, `ecs`, `scene`, `assets`, `core`, or `tcs/sim`.
- Keep the repository buildable and runnable at the end of every commit. Small commits.
- Write tests for the ECS, wave function, ship motion, asset loading, and golden-image rendering.
- Prefer clarity over cleverness. This is a one-developer project.
- Every feel-related number is a config value with a sensible default, never a hard-coded constant.
- Do not introduce a dependency that behaves like an engine or scene framework without asking. Check each new dependency's license against `deny.toml`.
- Avoid `unsafe` unless there is a clear reason, and document it where used.
- When something here is ambiguous, choose the simplest reasonable default, record it in `DECISIONS.md`, and keep going rather than blocking.
- Keep `ARCHITECTURE.md` current as layers are built.

---

## 13. Performance and Memory Budgets

These are **starting targets based on estimates, not measurements.** Phase 1 measures them. If reality disagrees, update the budget in `DECISIONS.md` with the reason. Do not quietly ignore a miss.

### Reference hardware
- **GPU path:** Intel UHD 630 integrated graphics, 8 GB RAM.
- **Software path (Phase 2):** an older dual-core CPU with no usable GPU, 4 GB RAM class.
- **Minimum system RAM target:** 2 GB.

### Stress target: Raspberry Pi Zero (2015)
Single-core 1 GHz ARMv6 (ARM1176, no NEON), 512 MB RAM, slow microSD storage, VideoCore IV GPU (OpenGL ES 2.0 only). It stands in for heavily thermal-throttled devices such as phones. "Runs" here means:
- **Headless simulation at a steady tick rate.** The TCS sim (through the headless voyage runner, M2) holds a steady tick rate (30 Hz at minimum, see section 15) for a whole voyage with no dropped time. No rendering is required on this device. (The wgpu GPU path cannot run on it, since wgpu's GL backend needs OpenGL ES 3.0. A future `render-soft` could, but it is not part of this target.)
- **Fits in memory** alongside the operating system.
- **Loads in about 10 seconds:** from the end of the intro video to being out at sea, on this device's storage, using staged loading (section 8). This shapes the asset format: few large reads (a packed archive) rather than many small files, and compact data.

Concrete numbers for these targets are recorded in `DECISIONS.md` and refined when the voyage runner exists.

### Frame budgets (retro path, 320x180, 60 fps = 16.6 ms per frame)
- GPU time: **4 ms or less** on the UHD 630.
- Main-thread CPU time per frame: **8 ms or less**.
- Sim tick: **1 ms or less**.
- Software renderer (Phase 2): **10 ms or less** on the reference CPU, using available threads.

### Memory budgets
Track two separate numbers, because GPU drivers add memory the game does not control:
- **Game-owned memory:** everything our code allocates. Fully measurable and fully our responsibility.
- **Process working set:** the total the OS reports, including driver and runtime overhead.

| Target | Budget |
|---|---|
| Engine alone, empty scene (game-owned) | 16 MB or less |
| TCS release build (game-owned) | **64 MB or less** |
| Process working set, GPU retro path on UHD 630 | 250 MB or less (driver-dominated) |
| Process working set, software renderer path | 100 MB or less |

**TCS game-owned breakdown (target):**

| Category | Budget |
|---|---|
| Meshes and baked light data | 8 MB |
| Textures, palette, bitmap font | 4 MB |
| Audio (decoded short sounds; music and long ambience streamed) | 24 MB |
| Render targets and CPU frame buffers | 8 MB |
| Sim, ECS, scene, config | 4 MB |
| Slack | 16 MB |

The egui inspector is excluded from release builds (feature flag) and does not count against these budgets.

### Rules that keep memory low
- Use **compact vertex formats**: quantized positions, packed vertex colors, packed normals.
- **Share mesh and animation data** between instances (every skeleton uses the same mesh).
- **Stream long audio** from disk. Decode only short sounds, in mono, at the lowest sample rate that still sounds right.
- **Load only what the current voyage needs** and unload on scene change. Asset handles must support unloading.
- **No per-frame heap allocations** in the sim or render extraction. Use reusable buffers or arenas.

### Measurement requirements
- A **counting global allocator** (enabled in debug and profiling builds) with per-category counters (meshes, textures, audio, render targets, sim, other).
- The inspector shows the category counters live.
- Record process working set at key moments (startup, in a voyage, after switching render path) in the Phase 1 report.

---

## 14. Defaults Assumed (change freely)

- Engine working name: `engine` (placeholder).
- CI on GitHub Actions.
- Sim rate 60 Hz; default internal resolution 320x180; palette is a placeholder 32 colors to be art-directed later (since D-100, a limited color depth: a 6-level color cube plus those 32 shades, with light in a few colors).
- Gamepad supported from Phase 1; touch controls deferred.
- Reflection library chosen by a short spike in Phase 0.
- Rayon behind a small job interface, replaceable later.
- Bridge to boiler room targeted at roughly 8 seconds of walking, tuned by feel. **Outcome:** the greybox pace (walk 3 m/s, about 16 s for that trip) felt right and was kept (D-068).

---

## 15. Low-End Fallbacks, Tick Rate, and Developer Tools

Players will run TCS on hardware it was never designed for, the way people run Doom on anything. The engine degrades gracefully instead of refusing to start.

### Tick rate
- The sim runs at a fixed rate of **60 Hz, falling back to 30 Hz live** on devices that can't keep up. No system may behave differently at 30 vs 60: all rates, speeds, timers, and tunables are **in seconds**, never in ticks, and systems use the tick's `dt`.
- **Switching is automatic, with an override.** The app drops to 30 Hz after sustained lost time and returns to 60 Hz when there is clear headroom. A setting can lock the rate to 60 or 30. In multiplayer the host's rate applies to everyone (section 16).
- Switching never resets state; render interpolation keeps motion smooth at either rate.
- Tests run the same scenarios at 30 and 60 Hz and check the results agree within a tolerance.

### Fallback chain
At startup the engine picks the best option that works, logs what it chose, and never crashes for lack of a hardware feature:
1. GPU through Vulkan, DX12, or Metal.
2. GPU through OpenGL (ES 3.0 level).
3. The CPU software renderer (`render-soft`, Phase 2), for devices with no usable GPU.
4. Reduced settings on top of any of these: 30 Hz ticks, shorter view distance, coarser ocean, fewer effects, mono or no audio, and as a last resort the **160x90 low-detail** internal resolution (section 7).

A **safe-mode** launch option starts at the bottom of the chain (software renderer once it exists, lowest settings) so a player can always get in and then raise settings.

### Memory fallbacks
Rust aborts the process when an allocation fails; there is no recovering afterwards. Memory safety is therefore proactive:
- **Asset tiers.** Every asset is either **essential** (the game cannot run without it: ship collision, the sea, core sounds) or **evictable** (details, distant storm meshes, extra sound variations). Under memory pressure, evictable assets are dropped and reloaded on demand; the asset store's `reserve`/`fill` states already allow an asset to go back to loading.
- **A memory budget.** The engine tracks its own memory (the counting allocator in developer builds, per-asset sizes always) against a budget, and evicts before reaching it.
- **Refuse to launch, clearly.** At startup, if available memory cannot hold the essential tier plus a safety margin, the game shows a plain message saying how much it needs, instead of starting and crashing later.

### Developer tools
Developer tools cost essentially nothing in normal play, or are compiled out:
- The inspector, the counting allocator, and Tracy are behind cargo features, off in release builds.
- Normal-play logging is quiet (warnings, errors, and once-per-second summaries at most). Per-event logging such as input tracing is a developer setting, off by default.

---

## 16. Multiplayer-Ready Architecture

Multiplayer is not planned for TCS, but the architecture allows it from the start, because retrofitting it is far more expensive than building for it. The model is **host-authoritative**: one machine (a player's game, or a headless dedicated server built from the voyage runner) runs the real simulation; others would send commands and receive state. **Single-player is a host with nobody connected.**

Rules from Phase 1 on (no networking code is written yet). **Status:** all in place in Phase 1, including state snapshots and players joining and leaving by command (D-062, D-064, D-067):
- **Commands, not direct writes.** Player input becomes plain-data `PlayerCommand`s (move, look, interact, ...), tagged with a player id and tick. The sim applies commands during its tick and is the **only writer** of game state.
- **Players are ordinary entities** with a player id. There is no global "the player".
- **Seeded randomness.** All sim randomness comes from RNG state stored in the sim and seeded by the host.
- **Serializable state.** Sim state can be snapshotted and restored (reflection and serde make this cheap), which also serves save files, replays, and tests.
- **The host sets the tick rate** (section 15). Clients would interpolate between received states, exactly like render interpolation.
- Presentation-only state (camera smoothing, head bob, comfort effects) stays outside the sim, per client.
