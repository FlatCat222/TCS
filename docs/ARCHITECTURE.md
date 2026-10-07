# Architecture

How the engine is actually built right now. The plan lives in `ENGINE_HANDOFF.md`; this file describes reality and is updated as each layer lands. Decisions and their reasons are in `DECISIONS.md` (referenced as D-nnn).

**Current phase:** Phase 1 (Vertical Slice) is **complete** (2026-10-07, D-071); Phase 2 is next and not started. All 9 items are built: ECS and scene hierarchy, assets, the render boundary, presentation, the retro render path (meshes, water, sky, stars), a second render path with live switching, the inspector (scene tree, component editing, performance, memory, and game panels, render-path control, counting allocator), and the TCS greybox (sim ship motion, the walkable three-deck ship, the first-person controller, comfort, trip timing). Item 9, the testbed, is built (D-066), and sim state can be saved and restored (D-067). The feel test passed (D-070) and every budget is measured and met (D-071).

---

## Workspace

One Cargo workspace at the repo root. Engine package names carry an `engine-` prefix (D-002).

| Folder | Package | Status | Purpose |
|---|---|---|---|
| `crates/core` | `engine-core` | Built | Math, handles, time and tick-rate fallback, config, logging, profiling, crash log, the wave function |
| `crates/platform` | `engine-platform` | Built | Window, input, gamepad, filesystem locations, event loop |
| `crates/ecs` | `engine-ecs` | Built | Own ECS: sparse sets, tuple queries, resources, reflection |
| `crates/scene` | `engine-scene` | Built | Transform hierarchy, propagation, spatial-index hook |
| `crates/assets` | `engine-assets` | Built (Phase 1 minimum) | Typed asset store, compact meshes, procedural shapes, versioned format |
| `crates/render-api` | `engine-render-api` | Built | `RenderSnapshot`, `Renderer` trait, the look (palette, ramps, CPU reference algorithm), sky, water, upscale rules |
| `crates/render-wgpu` | `engine-render-wgpu` | Built: retro and forward paths | wgpu renderer |
| `crates/presentation` | `engine-presentation` | Built | GPU setup with fallbacks, window surface, palette and color blits |
| `crates/inspector` | `engine-inspector` | Built | egui explorer (developer builds only) |
| `crates/app` | `engine-app` | Built | Startup, main loop, fixed timestep and fallback, graphics, render-path switching |
| `games/tcs/sim` | `tcs-sim` | Clock, sea, ship motion and layout, player, trip timer | Headless TCS simulation |
| `games/tcs/game` | `tcs-game` (bin `tcs`) | The greybox: walk the ship | TCS executable |
| `games/testbed` | `testbed` | Built | Second project, no TCS code (D-066) |
| `tools/` | (scripts) | `check-deps.sh` | Dependency-rule check used by CI |

`games/testbed` (package `testbed`) is the second project on the engine, with no TCS code (D-066).

## Dependency graph

```
testbed             ──► engine-app, engine-assets, engine-core, engine-ecs, engine-platform,
                        engine-render-api, engine-scene (+ bevy_reflect); never tcs-*
tcs-game            ──► engine-app, engine-assets, engine-core, engine-ecs, engine-platform,
                        engine-render-api, engine-scene, tcs-sim (+ bevy_reflect)
engine-app          ──► engine-assets, engine-core, engine-ecs, engine-platform,
                        engine-presentation, engine-render-api, engine-render-wgpu
                        (+ engine-inspector behind the `inspector` feature)
engine-inspector    ──► engine-core, engine-ecs, engine-scene, engine-presentation,
                        engine-platform with `raw-events`
                        (+ egui, egui-winit, egui-wgpu, wgpu, bevy_reflect)
engine-render-wgpu  ──► engine-assets, engine-core, engine-presentation,
                        engine-render-api (+ wgpu, bytemuck)
engine-presentation ──► engine-core, engine-render-api (+ wgpu, pollster, bytemuck)
engine-platform     ──► engine-core (+ winit, gilrs)
engine-render-api   ──► engine-assets, engine-core, engine-ecs, engine-scene (+ bevy_reflect)
engine-scene        ──► engine-ecs, engine-core (+ bevy_reflect)
engine-ecs          ──► engine-core (+ bevy_reflect, serde, ron)
engine-assets       ──► engine-core (+ postcard, bytemuck, bevy_reflect)
tcs-sim             ──► engine-core, engine-ecs, engine-scene (+ bevy_reflect)
engine-core         ──► glam, serde, ron, tracing, bevy_reflect (+ tracing-tracy behind a feature)
```

Rules (checked in CI by `tools/check-deps.sh`, D-008):
- Dependencies flow downward only: games, then `engine-app`, then subsystems, then `engine-core`.
- No engine crate depends on a game crate, and the testbed depends on no TCS crate.
- `engine-core`, `engine-ecs`, `engine-scene`, `engine-assets`, `engine-render-api`, and `tcs-sim` have no GPU, windowing, or platform dependencies.
- `tcs-sim` depends only on `engine-core`, `engine-ecs`, and `engine-scene` (D-062).

## Frame flow

`engine-app` each frame:
1. Advance `FixedTimestep` by the real elapsed time; run `Game::tick(dt)` that many times (60 Hz, falling back to 30 Hz live, D-040).
2. `snapshot.clear()`, then `Game::extract(alpha, &mut snapshot)`: the game describes the frame as plain data.
3. `renderer.render(&snapshot, game.meshes())`.
4. `presenter.present(renderer.frame(), overlay)`: the overlay is the inspector when it is open, drawn on top at window resolution.

Graphics are created when the window exists. Without any usable GPU the sim keeps running unrendered. **F2** cycles render paths live; **F1** opens the inspector (developer builds).

## Coordinates

World positions are `f64` (`engine-scene` `Transform`, camera `world_position`). Everything handed to the GPU is camera-relative `f32`: `GlobalTransform::relative_matrix(camera_pos)` for meshes, and the water origin and wave phases are folded in `f64` on the CPU (D-004, D-050).

---

## engine-core

| Module | What it provides |
|---|---|
| `math` | Re-export of `glam` 0.32 (version pinned to match `bevy_reflect`, D-025) |
| `handle` | `Handle<T>` (typed, generational, `Copy`; reflects as an opaque value, D-057) and `HandleAllocator<T>` (its state saves and restores as `AllocatorState`, D-067) |
| `time` | `FixedTimestep` (accumulator, interpolation `alpha`, live `set_tick_rate`); `TickRateGovernor` (automatic 60/30 Hz fallback; ignores single stalls, D-045, D-055); `TimestepConfig` (rates, mode Auto/Normal/Fallback, thresholds) |
| `waves` | The wave function (D-050): `WaveSet` of up to 4 directional sine waves, `height(x, z, t)`, `gpu_params` for precision-safe GPU evaluation. Shared by the sim and both render paths. |
| `config` | `load_ron`, `load_ron_or_default`, `parse_ron` (tolerates a UTF-8 byte-order mark), `ConfigError` (D-015) |
| `log` | `log::init`: `tracing` to stderr and `<app>.log`; `RUST_LOG` overrides; the filter applies to log output only, so Tracy sees every zone |
| `profiling` | `profile_scope!`, `frame_mark()`; Tracy through the `tracy` feature (D-014) |
| `crash` | `install_panic_hook`: writes a crash log on any panic (D-017) |
| `memory` | `Category` (budget categories plus tools), `scope` guards, `snapshot`, budgets; `CountingAllocator` behind `alloc-stats` (D-059) |

Error conventions (top of `crates/core/src/lib.rs`): `thiserror` enums in libraries, `anyhow` in binaries, panics only for bugs.

## engine-platform

The only engine crate that uses `winit` (0.30) and `gilrs` directly.
- `run(title, &WindowConfig, impl PlatformApp)` owns the event loop, translates OS events to `InputEvent`s, polls gamepads, and calls `PlatformApp::frame` per redraw (frame cap `frame_limit_hz`, D-021).
- `Platform` gives callbacks the input state, window size, title, `exit()`, and `window_target()` (a `WindowTarget` for GPU surface creation; no `winit` types leak upward).
- `InputState`: held keys, mouse and gamepad buttons, gamepad axes, per-frame mouse and wheel deltas (D-023). Focus loss releases all keys.
- `paths::user_data_dir`, `paths::find_config_dir` (D-020).
- `memory::process_memory`: working set and committed memory as the OS reports them (D-059).
- `raw-events` feature (developer tools only): `PlatformApp::raw_window_event` sees every raw window event first and can consume it (consumed presses never become `InputEvent`s; releases always do), `Platform::raw_window`, and a `winit` re-export (D-058).

## engine-ecs

Own ECS (D-028). `World` holds generational entities, one `SparseSet<T>` column per component type behind a `RefCell`, resources by type, and a `bevy_reflect` `TypeRegistry` filled on each component type's first insert. A component is any `Reflect` type (crates that define components depend on `bevy_reflect` directly, D-027).

Queries: `world.query::<(&mut A, &B)>().iter()` yields `(Entity, items)`, driven by the smallest column; `query_filtered::<D, (With<C>, Without<E>)>()`. Conflicting borrows panic with the type's name. The `&mut` fetch is the crate's only `unsafe` (D-029); CI runs the ECS tests under Miri.

Inspector hooks: `world.components(e)` and `world.component_reflect_mut(e, type_path)`.

Snapshots (D-067): `world.snapshot()` / `world.restore(&snapshot)` save and restore every entity (ids preserved, via the allocator state) and component (reflection, RON text). Restoring finds types by name through `ReflectEcsComponent`, registered with each component type (`world.register_component::<T>()` up front). Resources are not included.

## engine-scene

`Transform` (local, `f64` translation) and `GlobalTransform` (world, written by `TransformPropagation::run` once per tick, no allocation after warm-up); `Parent` / `Children` changed via `set_parent`, `remove_parent`, `despawn_recursive` (cycle-safe); `SpatialIndex` trait with a `LinearIndex` (D-030). `Name` labels entities for the inspector. `PreviousGlobalTransform` (updated by `record_previous_transforms` at the start of a tick) and `GlobalTransform::interpolate_from` let rendering blend between the last two ticks (D-057).

## engine-assets

CPU-side data only.
- `Assets<T>`: typed generational handles, `remove` unloads, async-ready `reserve` → `fill` / `fail` with `LoadState` (D-031).
- `mesh`: `Mesh` (derives `TypePath` so `Handle<Mesh>` reflects); 16-byte `Vertex` (quantized `u16` position, `i8` normal, ramp index, D-033, D-034), `u16` indices, bounds, unused `lods`. `MeshBuilder` (with `add_box`, D-063), `cuboid`, `grid`, and `water_grid` (fine near the center, coarser out to the horizon, D-051).
- `format`: versioned container (`ENGA` header + `postcard` body, D-032).

## engine-render-api

The render boundary. Plain data, no GPU types.
- `look`: `LookConfig` (`config/look.ron`) validated into `Look` (palette, ramps up to 30 colors, Bayer table, dither strength, fog bands). The per-pixel algorithm (D-034) as CPU reference functions: `light_level`, `fog_factor`, `Look::lit_color`, `Look::shade`. GPU shaders must match them. `LookConfig::fallback()` is a grey look used when the file is missing.
- `snapshot`: `RenderSnapshot` (camera, camera-relative draws, lighting, fog, clear color, optional `Water`, optional `Sky`), reused per frame.
- `water`: `Water` (center, waves, time, ramp, and an optional `DryBox` where no sea is drawn, such as inside a hull, D-069) and `WaterGrid` settings.
- `sky`: `Sky`, `Stars`, `sky_light`, and the seeded `generate_stars` (D-053).
- `upscale`: integer viewport and the 640x360 cap (D-035).
- `extract`: `MeshInstance`, `Hidden`, and `extract_meshes`: draw items for a world's meshes, interpolated (D-066).
- `renderer`: the `Renderer` trait: named paths with live `set_path`, `set_look`, `set_internal_resolution`, `set_output_size`, `render`.
- Preview the look without a GPU: `cargo run -p engine-render-api --example look_preview -- out.bmp`.

## engine-presentation

- `Gpu`: device setup. `Gpu::with_surface` tries backends one at a time in a per-platform order (Windows: DX12, Vulkan, OpenGL) with a **driver crash guard** that blocklists a backend whose driver crashed the process (D-046). Devices use WebGL2-class downlevel limits and favor memory over speed (D-049). `Gpu::headless()` for tests; `ENGINE_GPU_BACKEND` picks the first backend.
- `Presenter`: the window surface (non-sRGB preferred, vsync configurable, recovers from lost surfaces). Shows a `Frame`: `Indexed` (palette lookup, integer nearest-neighbor upscale, black letterbox) or `Color` (1:1) (D-047, D-054). An optional `Overlay` is drawn on top at window resolution after the blit (the inspector, D-058).
- `readback::read_texture` for golden-image tests. Example `gpu_probe` reports which backends work on a machine.

## engine-render-wgpu

`WgpuRenderer` implements `Renderer`. Only the active path exists; `set_path` builds the new one from CPU-side data and drops the old one. GPU mesh copies (`MeshCache`, uploaded on first use, freed when unloaded) are shared (D-054).

**"retro"** (default, `retro.rs`): renders a palette-indexed frame at the internal resolution (320x180 default). Draw order: sky gradient, stars, meshes, water.
- Shaders: `look.wgsl` (frame data, Bayer, `shade_lit` = GPU twin of `Look::shade`, `shade`) is joined with `mesh.wgsl`, `waves.wgsl` + `water.wgsl`, or `sky.wgsl`.
- Water (D-051): the grid displaced by the shared wave function, flat-shaded per facet, distant wave height faded. Pixels inside the snapshot's dry box are skipped (both paths, D-069).
- Sky and stars (D-053): elevation drives the sky ramp; haze is banded dither; single-pixel stars twinkle by stepping along the `stars` ramp.

**"forward"** (`forward.rs`): full window resolution, smooth lighting, fog, and sky gradient, each ramp's brightest color as albedo. Same meshes and sea (`waves.wgsl`); no stars.

Shared pieces in `common.rs`: depth target, per-draw uniforms with dynamic offsets (no per-frame allocation), mesh pipeline.

Tests (run on DX12 and OpenGL locally; WARP and llvmpipe in CI): CPU parity on a facing plane (exact), sky parity (6 of 57,600 pixels differ at band edges), golden cube scene (`tests/golden/`, `UPDATE_GOLDEN=1` to rewrite), rendered water vs. the sim's surface (6.7 mm), stars, mesh cache lifecycle, live path switch round trip (pixel-identical).

## engine-app

- `run(AppInfo, make_game)`: find the game's config folder (`AppInfo::config_dir`, D-066) and the data folder, load `config/app.ron` (`AppConfig`: log, window, timestep, render, including the starting render path), start logging, install the crash hook, load the look, build the game, run the loop.
- `Game` trait: `tick(dt, input)`, `extract(alpha, &mut RenderSnapshot)`, `meshes()`, `input_event(event)`, `worlds()` (named worlds for the inspector), `debug_lines()` (readouts for the inspector's Game window), `wants_cursor_capture()` and `cursor_captured()` (mouse look; the app captures the mouse while the inspector is closed and the window has focus, Escape releases it, a click captures it again).
- `TimingStats` logs fps, frame time, ticks per second, and tick cost once per second (`timing` target). Input events log under `input` at `debug`, off by default.
- Render-path switches and opening the inspector restart the frame clock, so the stall isn't counted as game time (D-055, D-058).
- `inspector` feature: owns the `Inspector`, forwards raw window events to it, feeds it timing and render info and the game's `World`, applies its requests (render path), and toggles it with **F1**.

## engine-inspector

Developer tool, compiled only with the app's `inspector` feature (`tcs-game`'s default `dev-tools`; shipping builds use `--no-default-features`, D-056). egui 0.36 drawn at native resolution, with the embedded ProggyClean font (MIT; egui's own fonts are not on our license list, D-058).
- **Performance** window: fps, frame and tick times, sim rate, dropped time, entity count, a frame-time graph, the GPU, and the render-path selector.
- **Game** window: the game's own readouts from `Game::debug_lines` (D-065).
- **Memory** window: game-owned memory by category (now, peak, budget, allocations per second), the game-owned total against 64 MiB, and the process working set against 250 MB (D-059).
- **Scene** window: the entity tree (`Parent`/`Children`, labeled by `Name`) and the selected entity's components, edited through reflection (`edit.rs`). Hierarchy and derived transforms are read-only. Edits write straight into the `World` (a developer-only exception to the sim being the only writer, D-056).
- `Inspector` implements presentation's `Overlay`; texture changes are applied (or explicitly cleared) before being dropped, as epaint requires.

## TCS (current state)

- `tcs-sim`: the sim clock, sea states (`config/sea_states.ron`: Calm, Moderate, Storm, with fog distances, sky haze, and star visibility), and the ship (`config/ship.ron`). The sim owns its state in an ECS `World` and is the only writer: input arrives as plain-data `Command`s (now `SetSeaState`), applied at the start of the next tick. The ship entity carries `ShipMotion` (heave, pitch, roll and their rates) and its tunables `ShipMotionConfig`, eased each tick toward the sea sampled at bow, stern, port, and starboard (D-062), plus `ShipGeometry` (the layout's solids and ladders, for collision). Markers (bridge, boiler room, cargo hold) are named child entities of the ship (D-063). The player is a child of the ship (ship-space `Transform`) with `Player`, `PlayerInput`, `PlayerState`, and `PlayerConfig`; `Command::Player` carries each tick's input, and `tcs_sim::player::step` walks, climbs, collides (capsule vs. boxes), drifts on the tilted deck, and stumbles (seeded `SimRng`), scaled by the player's comfort (`Command::SetPlayerComfort`) (D-064). Each player's `TraversalTimer` times walks between markers in sim seconds (D-065). Players join and leave with `Command::AddPlayer` and `RemovePlayer` (the host is player 0). `Sim::snapshot` / `restore` save the whole state (`SimSnapshot`: clock, sea state, RNG, world) and a restored sim continues exactly (D-067).
- `tcs-game`: the client. The presentation scene (`look_test.rs`, `config/look_test.ron`; the name is historical) is its own `World` ("scene" in the inspector): the visual ship (a `MeshInstance` per layout solid and ladder, as children of a root that copies the sim ship's pose each tick; the hull's `dry_area` keeps the sea out of the ship, D-069), the player's body box (`Hidden` in first person), the overview camera (`Lens`), and the live `ViewConfig` ("view"). Meshes are drawn with the engine's `extract_meshes`, interpolated between ticks. `controls.rs` turns devices into look angles and `PlayerCommand`s (`config/view.ron`); the camera is the player's eyes, following `camera_tilt` × comfort of the ship's tilt, with head bob (`Bob`). Keys: **1**/**2**/**3** sea state, **[**/**]** comfort, **F3** overview camera; the mouse is captured while playing (Escape releases it, a click captures again) (D-064, D-065).

## Config files

| File | Contents |
|---|---|
| `config/app.ron` | Logging, window, timestep and tick-rate fallback, render settings (GPU backend, vsync, internal resolution, look file, water grid) |
| `config/look.ron` | Palette, ramps, dither, fog bands |
| `config/sea_states.ron` | Sea states: waves, fog, sky haze, star visibility; the initial state |
| `config/ship.ron` | The ship: motion (position, heading, sample spacing, response times, tilt scale) and the greybox layout (solids, ladders, markers) |
| `config/player.ron` | The player: speeds, acceleration, ladders, capsule size, step height, tilt drift, stumbles, spawn marker |
| `config/view.ron` | Looking and seeing: mouse and gamepad sensitivity, deadzone, eye height, FOV, camera tilt, comfort, head bob |
| `config/look_test.ron` | The presentation scene: overview camera, moonlight, sky gradient, stars (the name is historical) |

## Build, test, and CI

- `run.cmd` (Windows) builds and starts TCS: `run`, `run debug`, `run ship`, or the testbed with `run testbed` (D-060, D-066).
- `cargo build --workspace`, `cargo test --workspace`; `ENGINE_GPU_BACKEND=gl cargo test --workspace` runs GPU tests on OpenGL.
- CI (`.github/workflows/ci.yml`) on every PR: fmt, clippy (also with all features, and the shipping build without developer tools), dependency rules, cargo-deny, build and test on Windows (GPU tests on WARP) and Linux (Mesa llvmpipe), Miri on the ECS and the counting allocator, and a `tcs-sim` build for the Raspberry Pi Zero (`arm-unknown-linux-gnueabihf`). macOS runs on `main` and manual dispatch (D-005).
- Dev profile optimizes dependencies only (D-010).

## Measured so far (Intel UHD 630, 8 GB, release build)

| What | Result |
|---|---|
| Greybox, retro path | 60 fps, 60 ticks/s (DX12 and OpenGL), also with the inspector open |
| GPU time per frame (DX12, 1280x720) | retro about 1.9 ms (scene 0.6 to 0.7 ms, upscale blit about 1.2 ms); forward about 3.6 ms; budget 4 ms (D-071) |
| Main-thread CPU time per frame | about 2.7 ms (DX12), 3.5 ms (OpenGL); budget 8 ms (D-071) |
| Process working set | DX12 145 MB at startup, 164 MB after a render-path switch; OpenGL 83 MB, 93 MB after a switch (budget 250 MB, D-049, D-059) |
| Game-owned memory | 1.2 MB (budget 64 MB; engine-alone target 16 MB) |
| Sim tick cost | about 0.1 ms in a debug build with the ship, player, and collision (budget 1 ms) |
| Per-frame allocations | sim and extraction: none (tested); renderer: about 170 per frame inside wgpu (D-059) |
