# Architecture

How the engine is actually built right now. The plan lives in `ENGINE_HANDOFF.md`; this file describes reality and is updated as each layer lands. Decisions and their reasons are in `DECISIONS.md`.

**Current phase:** Phase 0 (Foundations) complete as of 2026-10-05. Phase 1 (Vertical Slice) next.

---

## Workspace

One Cargo workspace at the repo root. Package names carry an `engine-` prefix (D-002).

| Folder | Package | Status | Purpose |
|---|---|---|---|
| `crates/core` | `engine-core` | Phase 0 done | Math re-exports, ids, handles, time, config, logging, profiling, errors |
| `crates/platform` | `engine-platform` | Phase 0 done | Window, input, gamepad, filesystem, event loop |
| `crates/ecs` | `engine-ecs` | Built (Phase 1) | Own ECS |
| `crates/scene` | `engine-scene` | Built (Phase 1) | Transform hierarchy, spatial structures |
| `crates/assets` | `engine-assets` | Built (Phase 1 minimum) | Typed handles, loaders, versioned formats (CPU only) |
| `crates/render-api` | `engine-render-api` | Built (Phase 1) | `RenderSnapshot`, `Renderer` trait, look definition |
| `crates/render-wgpu` | `engine-render-wgpu` | Retro and forward paths, live switching | wgpu renderer and render paths |
| `crates/presentation` | `engine-presentation` | Built (Phase 1) | Integer-scaled blit to the window |
| `crates/inspector` | `engine-inspector` | Empty until Phase 1 | egui explorer |
| `crates/app` | `engine-app` | Phase 0 done | Main loop, fixed timestep, renderer switching |
| `games/tcs/sim` | `tcs-sim` | Sim clock and sea states | Headless TCS simulation |
| `games/tcs/game` | `tcs-game` (bin `tcs`) | Opens the window, runs the loop | TCS executable |

## Dependency graph (current)

```
tcs-game        ──► engine-app, engine-platform, engine-core, tcs-sim
engine-app      ──► engine-platform, engine-core
engine-platform ──► engine-core   (+ winit, gilrs)
tcs-sim         ──► engine-core

engine-ecs, engine-assets, engine-render-api,
engine-presentation, engine-inspector ──► engine-core
engine-scene ──► engine-ecs, engine-core
engine-render-wgpu ──► engine-render-api, engine-core
```

Rules (checked in CI by `tools/check-deps.sh`, D-008):
- Dependencies flow downward only: games, then `engine-app`, then subsystems, then `engine-core`.
- No engine crate depends on a game crate.
- `engine-core`, `engine-ecs`, `engine-scene`, `engine-assets`, `engine-render-api`, and `tcs-sim` have no GPU, windowing, or platform dependencies.
- `tcs-sim` depends only on `engine-core` (and optionally `engine-ecs`).

## Coordinates

World positions are `f64`; render extraction converts them to camera-relative `f32` (D-004). Nothing implements this yet.

## Build and CI

- `cargo build --workspace`, `cargo test --workspace`
- CI (`.github/workflows/ci.yml`): fmt, clippy with warnings as errors, dependency rules, cargo-deny, build + test on Windows and Linux; macOS on `main` and manual dispatch (D-005).
- Dev profile optimizes dependencies only (D-010).

## engine-core

| Module | What it provides |
|---|---|
| `math` | Re-export of `glam` 0.32 (the one math library; version pinned by D-025) |
| `handle` | `Handle<T>`: a typed, generational, `Copy` id. `HandleAllocator<T>` issues and recycles them; stale handles are detectable. |
| `time` | `FixedTimestep`: accumulates real frame time, reports how many fixed sim ticks to run, gives the interpolation `alpha`, and changes rate live (`set_tick_rate`). `TickRateGovernor`: the automatic 60 to 30 Hz fallback and recovery (D-040, D-045). `TimestepConfig`: rates, mode (Auto, Normal, Fallback), max 8 ticks per frame, fallback thresholds. Pure arithmetic, no clock reads. |
| `waves` | The wave function (D-050): `WaveSet` of up to 4 sine waves, `height(x, z, t)`, and `gpu_params` for precision-safe GPU evaluation. Shared by the sim and the renderer. |
| `config` | `load_ron`, `load_ron_or_default`, `parse_ron`, `ConfigError` (D-015) |
| `log` | `log::init`: `tracing` subscriber to stderr plus `<app>.log`. `RUST_LOG` overrides the configured filter. |
| `profiling` | `profile_scope!` (a `tracing` span), `frame_mark()`. Tracy via the `tracy` feature (D-014). |
| `crash` | `install_panic_hook`: writes a crash log on any panic (D-017) |

Error conventions are documented at the top of `crates/core/src/lib.rs`: `thiserror` enums in libraries, `anyhow` in binaries, panics only for bugs.

## engine-platform

The only engine crate that talks to `winit` (0.30) and `gilrs` directly.

- `run(title, &WindowConfig, impl PlatformApp)` owns the event loop. It creates the window on `resumed`, translates OS events into `InputEvent`s, polls gamepads once per loop iteration, and calls `PlatformApp::frame` on each redraw. Frames are capped by `frame_limit_hz` until a vsync'd renderer exists (D-021).
- `PlatformApp` callbacks: `started`, `input_event`, `frame`, `resized`, `close_requested` (default: exit), `exiting`. Each gets a `Platform` view (input state, window size, title, `exit()`).
- `InputState` tracks held keys, mouse buttons, and gamepad buttons and axes, plus per-frame mouse and wheel deltas. Focus loss releases all keys so none stick (D-023 covers per-frame deltas).
- `paths::user_data_dir`, `paths::find_config_dir` (D-020).

## engine-app

- `run(AppInfo, make_game)` does startup in order: find the config and data folders, load `config/app.ron` (`AppConfig`: log, window, timestep), start logging, install the crash hook, build the game, and run the platform loop.
- The main loop (each frame): advance `FixedTimestep` by real elapsed time, call `Game::tick(dt)` that many times, call `Game::render(alpha)`, mark the Tracy frame. The `TickRateGovernor` sees each frame's tick cost and switches the rate when needed. Tracy zones: `frame`, `sim_tick`, `render`.
- `TimingStats` logs fps, frame time (average and max), ticks per second, tick cost (average and max), and dropped time once per second under the `timing` log target.
- Input events are logged under the `input` target (`debug`; mouse motion at `trace`), off by default; enable with `RUST_LOG=info,input=debug`.

## Running

```sh
cargo run -p tcs-game                    # TCS (Phase 0: an empty window and the sim clock)
cargo run -p tcs-game --features tracy   # same, streaming zones to the Tracy viewer
```

Logs: `%LOCALAPPDATA%\TCS\logs\TCS.log` on Windows (see D-020 for other OSes). Crash logs: `...\TCS\crashes\`.

## Reflection

Chosen: `bevy_reflect` 0.19 (D-025, spike in `docs/spikes/reflection.md`). Not yet a dependency: it is added to `engine-core` and re-exported as `engine_core::reflect` when the Phase 1 ECS and inspector need it.

## engine-ecs

Own ECS (D-028). `World` holds:
- **Entities:** generational `Entity` ids from `HandleAllocator`. Despawn removes every component; stale ids fail every lookup.
- **Columns:** one `SparseSet<T>` per component type behind a `RefCell`. `sparse[entity.index]` gives a dense slot; `entities` and `data` are packed, and removal swap-removes.
- **Resources:** one value per type behind a `RefCell`.
- **Type registry:** a `bevy_reflect::TypeRegistry`, filled automatically on a component type's first insert.

A component is any `Reflect` type. Queries: `world.query::<(&mut A, &B)>().iter()` yields `(Entity, (&mut A, &B))`, driven by the smallest column; `query_filtered::<D, (With<C>, Without<E>)>()`. Conflicting borrows panic with the type's name. The `&mut` fetch is the crate's only `unsafe` (D-029), checked with Miri in CI.

Inspector hooks: `world.components(e)` (reflected values with type paths) and `world.component_reflect_mut(e, type_path)`.

## engine-scene

- `Transform` (local; `f64` translation), `GlobalTransform` (world; written by propagation), `insert_transform` adds both.
- `Parent` / `Children`, changed via `set_parent`, `remove_parent`, `despawn_recursive` (cycle-safe).
- `TransformPropagation::run(&world)`: depth-first from roots, once per sim tick, no allocation after warm-up.
- `GlobalTransform::relative_matrix(camera_pos)` gives the camera-relative `f32` matrix for rendering (D-004).
- `SpatialIndex` trait plus `LinearIndex`. A grid or BVH replaces it later without changing callers.
- Decisions: D-030.

## engine-assets

CPU-side asset data only (no GPU types).
- `Assets<T>`: typed generational handles; `insert`, `get`, `remove` (unload), and async-ready `reserve` → `fill` / `fail` with `LoadState` (D-031).
- `mesh`: 16-byte `Vertex` (quantized `u16` position, `i8` normal, RGBA8 color), `u16` indices, `Aabb` bounds, unused `lods` (D-033). `MeshBuilder` (flat triangles and quads), `cuboid`, and `grid` (shared vertices, for the ocean).
- `format`: versioned container, an 8-byte header plus `postcard` body (D-032). `write_mesh` / `read_mesh`.

## engine-render-api

The render boundary. Plain data only.
- `look`: `LookConfig` (from `config/look.ron`) is validated into `Look`: palette, named ramps (brightest first, optional `emissive`), Bayer table, dither strength, fog bands. The per-pixel algorithm (D-034) lives here as CPU reference functions: `light_level`, `fog_factor`, `Look::lit_color`, `Look::shade`. GPU shaders must match them.
- `upscale`: `integer_viewport(frame, window)` and `clamp_internal_resolution` (cap 640x360) (D-035).
- `snapshot`: `RenderSnapshot` (camera, camera-relative `DrawItem`s, `Lighting`, `Fog`, clear color), reused per frame.
- `renderer`: the `Renderer` trait (named paths with live switching, look, internal resolution, `render`).
- Preview the look without a GPU: `cargo run -p engine-render-api --example look_preview -- out.bmp`.

## engine-presentation

- `Gpu`: device setup. `Gpu::with_surface(window, settings, guard_dir)` walks the backend chain (D-046) with the driver crash guard; `Gpu::headless()` for tests (real adapter, then software fallback; `ENGINE_GPU_BACKEND` picks the first backend). Devices use WebGL2-class downlevel limits.
- `Presenter`: the window surface (non-sRGB preferred, vsync configurable, resizes, recovers from lost or outdated surfaces) plus a `Blitter`.
- `Blitter`: palette-indexed `R8Uint` frame to color target: palette lookup, integer nearest-neighbor scale, centered black letterbox (D-047). Works on the window or an offscreen texture (used by tests).
- `readback::read_texture` for golden-image tests.
- Example `gpu_probe` prints which backends work on a machine.

## engine-render-wgpu

**Paths** (D-054): "retro" (default) and "forward" (full resolution, smooth light and fog). Only the active path exists; `set_path` rebuilds from CPU-side data and drops the old one; mesh uploads are shared. `frame()` returns a presentation `Frame` (`Indexed` or `Color`). F2 in the app cycles paths live.

**Water** (`water.rs`, `water.wgsl`, D-051): a grid fine near the camera and coarser to the horizon, displaced by the shared wave function (D-050), flat-shaded per facet from screen-space derivatives. All retro shaders share `look.wgsl`.

**Sky** (`sky.rs`, `sky.wgsl`, D-053): a banded gradient pass drawn first (elevation drives the sky ramp through `shade_lit`), haze as banded dither, and seeded single-pixel stars that twinkle by stepping along the `stars` ramp. Draw order: sky, stars, meshes, water.

`WgpuRenderer` implements `Renderer`. It owns the palette-indexed frame at the internal resolution (clamped to 640x360) and a `MeshCache` (GPU copies of CPU meshes, uploaded on first use, freed when unloaded).

The **retro path** (`retro.rs`, `retro.wgsl`, D-048) draws ramp meshes with depth and back-face culling. The fragment shader is the look algorithm step for step (light level, dithered ramp step, banded fog) and outputs palette indices. Tests: CPU parity on a facing plane (exact on DX12 and GL), a golden cube scene (`tests/golden/`, `UPDATE_GOLDEN=1` to rewrite), mesh cache lifecycle. Water and sky come next.

## Frame flow

`engine-app` each frame: run sim ticks, then `snapshot.clear()`, `game.extract(alpha, &mut snapshot)`, `renderer.render(&snapshot, game.meshes())`, `presenter.present(renderer.frame())`. Graphics are created when the window exists; without any usable GPU the sim keeps running unrendered.
