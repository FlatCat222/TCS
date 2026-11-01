# Architecture

How the engine is actually built right now. The plan lives in `ENGINE_HANDOFF.md`; this file describes reality and is updated as each layer lands. Decisions and their reasons are in `DECISIONS.md` (referenced as D-nnn).

**Current phase:** Phase 3 (TCS systems), milestone 5, the lighting pass (designed in D-105). Built: the lights and switches as data (D-106), the ship's surfaces in cells (D-107), the light baker `engine-light-bake` and the shipped bake (D-108), and baked light drawn by both renderers with the ship's lamps placed (D-109). Next: creatures and props lit from a grid of baked light, the lantern fixtures, the skeletons' dripping water; then 4b, the fire (D-099). Milestone 4a (Jerry, no moon, the ship's lights; designed in GDD 1.0, D-093) closed 2026-11-01 (D-104): D-094 to D-098, a limited color depth with colored light (D-100), a darker night (D-101), Jerry's glow over the sky and fog (D-102), centered on him, and his pass by the ship instead of circling (D-103). Milestone 3, the VHS camera feed (D-083 to D-091), is closed (2026-10-14): the camera rules in the sim (D-084), the console, panel, and cameras in the world (D-085), the fullscreen feed (D-086), the VHS look (D-087), damage and repair (D-088), placeholder sounds (D-089), and a shorter battery after playing (D-090). Milestone 2, the skeleton and weapons (D-079 to D-082), is closed: the skeleton, the weapons, health, and pacing (interim ~40% quiet). Milestone 1, the systems core (D-076 to D-078), is closed: the night clock and bell, voyage progress, the director, boiler problems, COMPASS™ calibration, cargo lashings, interaction with prompts, the engine's in-game UI, and the delivery report with sailing again (D-078) are built; the headless voyage runner is deferred (no Pi Zero to test on). Phase 2 is **complete** (2026-10-08, D-075): the software renderer (D-073) and audio with placeholder ship sounds (D-074); the rapier physics upgrade is deferred. Phase 1 (Vertical Slice) is **complete** (2026-10-07, D-071). All 9 items are built: ECS and scene hierarchy, assets, the render boundary, presentation, the retro render path (meshes, water, sky, stars), a second render path with live switching, the inspector (scene tree, component editing, performance, memory, and game panels, render-path control, counting allocator), and the TCS greybox (sim ship motion, the walkable three-deck ship, the first-person controller, comfort, trip timing). Item 9, the testbed, is built (D-066), and sim state can be saved and restored (D-067). The feel test passed (D-070) and every budget is measured and met (D-071).

---

## Workspace

One Cargo workspace at the repo root. Engine package names carry an `engine-` prefix (D-002).

| Folder | Package | Status | Purpose |
|---|---|---|---|
| `crates/core` | `engine-core` | Built | Math, handles, time and tick-rate fallback, config, logging, profiling, crash log, the wave function, the job interface |
| `crates/platform` | `engine-platform` | Built | Window, input, gamepad (with button labels per pad style), filesystem locations, event loop |
| `crates/ecs` | `engine-ecs` | Built | Own ECS: sparse sets, tuple queries, resources, reflection |
| `crates/scene` | `engine-scene` | Built | Transform hierarchy, propagation, spatial-index hook |
| `crates/assets` | `engine-assets` | Built (Phase 1 minimum) | Typed asset store, compact meshes, procedural shapes, versioned format, baked light (D-108, D-109) |
| `crates/render-api` | `engine-render-api` | Built | `RenderSnapshot`, `Renderer` trait, the look (palette, ramps, CPU reference algorithm), sky, water, upscale rules, the pixel font and in-game UI, the cheap-video (VHS) effect (D-087), the horizon glow (D-102), baked light's channels and mixing (D-109) |
| `crates/render-wgpu` | `engine-render-wgpu` | Built: retro and forward paths (the retro path with the UI and VHS passes) | wgpu renderer |
| `crates/render-soft` | `engine-render-soft` | Built: retro path (D-073) | CPU software renderer, no GPU types |
| `crates/light-bake` | `engine-light-bake` | Built (D-108) | Bakes light at mesh corners ahead of time: point lights with shadows and the open sky, no GPU types |
| `crates/audio` | `engine-audio` | Built (D-074) | Sounds (decoded mono), Ogg, FLAC, and WAV decoding, the audio snapshot, the output trait; no OS audio |
| `crates/audio-kira` | `engine-audio-kira` | Built (D-074) | The audio output on kira (cpal) |
| `crates/presentation` | `engine-presentation` | Built | GPU setup with fallbacks, window surface, palette and color blits, CPU presentation without a GPU |
| `crates/inspector` | `engine-inspector` | Built | egui explorer (developer builds only) |
| `crates/app` | `engine-app` | Built | Startup, main loop, fixed timestep and fallback, graphics with GPU or CPU display, render-mode switching, safe mode |
| `games/tcs/sim` | `tcs-sim` | Clock, sea, ship motion and layout, player, trip timer, the voyage (clock, progress, director, COMPASS™, boiler, cargo, interacting), skeletons, weapons, health, the camera system, Jerry, the ship's lights and switches | Headless TCS simulation |
| `games/tcs/game` | `tcs-game` (bin `tcs`) | The greybox ship with its instruments, sounds, prompts, skeletons, weapons, and cameras, Jerry, and the ship's baked light | TCS executable |
| `games/testbed` | `testbed` | Built | Second project, no TCS code (D-066) |
| `tools/` | (scripts) | `check-deps.sh` | Dependency-rule check used by CI |

`games/testbed` (package `testbed`) is the second project on the engine, with no TCS code (D-066).

## Dependency graph

```
testbed             ──► engine-app, engine-assets, engine-core, engine-ecs, engine-platform,
                        engine-render-api, engine-scene (+ bevy_reflect); never tcs-*
tcs-game            ──► engine-app, engine-assets, engine-core, engine-ecs, engine-light-bake,
                        engine-platform, engine-render-api, engine-scene, engine-audio, tcs-sim (+ bevy_reflect;
                        engine-render-soft for a test only)
engine-app          ──► engine-assets, engine-core, engine-ecs, engine-platform,
                        engine-presentation, engine-render-api, engine-render-wgpu,
                        engine-render-soft, engine-audio, engine-audio-kira
                        (+ engine-inspector behind the `inspector` feature)
engine-inspector    ──► engine-core, engine-ecs, engine-scene, engine-presentation,
                        engine-platform with `raw-events`
                        (+ egui, egui-winit, egui-wgpu, wgpu, bevy_reflect)
engine-render-wgpu  ──► engine-assets, engine-core, engine-presentation,
                        engine-render-api (+ wgpu, bytemuck)
engine-render-soft   ──► engine-assets, engine-core (with `jobs`), engine-render-api
engine-light-bake   ──► engine-assets, engine-core (with `jobs`)
engine-audio-kira   ──► engine-assets, engine-audio, engine-core (+ kira with cpal)
engine-audio        ──► engine-assets, engine-core (+ lewton, claxon, bevy_reflect)
engine-presentation ──► engine-core, engine-render-api (+ wgpu, pollster, bytemuck,
                        softbuffer, raw-window-handle)
engine-platform     ──► engine-core (+ winit, gilrs)
engine-render-api   ──► engine-assets, engine-core, engine-ecs, engine-scene (+ bevy_reflect)
engine-scene        ──► engine-ecs, engine-core (+ bevy_reflect)
engine-ecs          ──► engine-core (+ bevy_reflect, serde, ron)
engine-assets       ──► engine-core (+ postcard, bytemuck, bevy_reflect)
tcs-sim             ──► engine-core, engine-ecs, engine-scene (+ bevy_reflect)
engine-core         ──► glam, serde, ron, tracing, bevy_reflect (+ tracing-tracy and
                        rayon behind features)
```

Rules (checked in CI by `tools/check-deps.sh`, D-008):
- Dependencies flow downward only: games, then `engine-app`, then subsystems, then `engine-core`.
- No engine crate depends on a game crate, and the testbed depends on no TCS crate.
- `engine-core`, `engine-ecs`, `engine-scene`, `engine-assets`, `engine-render-api`, `engine-render-soft`, `engine-light-bake`, `engine-audio`, and `tcs-sim` have no GPU, windowing, audio-device, or platform dependencies.
- `tcs-sim` depends only on `engine-core`, `engine-ecs`, and `engine-scene` (D-062).

## Frame flow

`engine-app` each frame:
1. Advance `FixedTimestep` by the real elapsed time; run `Game::tick(dt)` that many times (60 Hz, falling back to 30 Hz live, D-040).
2. `snapshot.clear()`, then `Game::extract(alpha, &mut snapshot)`: the game describes the frame as plain data.
3. `renderer.render(&snapshot, game.meshes())`.
4. Present the frame (`Graphics::present`): through the GPU blit, with the inspector drawn on top at window resolution when it is open, or through the CPU when there is no GPU (D-072).
5. Audio: clear the `AudioSnapshot`, call `Game::audio(&mut snapshot)`, and play it through the `AudioOutput` (kira, or silent) against `Game::sounds()` (D-074).

Graphics are created when the window exists (`graphics.rs`): the GPU when any backend works, otherwise the software renderer shown through the CPU; only if even that fails does the sim run unrendered. **F2** cycles render modes live (`retro`, `forward`, `soft` with a GPU); **F1** opens the inspector (developer builds, GPU only).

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
| `jobs` | The thin job interface: `for_each_mut`, `for_each_chunk_mut`, `thread_count`. On rayon with the `jobs` feature; in order on the calling thread without it, so `tcs-sim` stays thread-free (D-073) |

Error conventions (top of `crates/core/src/lib.rs`): `thiserror` enums in libraries, `anyhow` in binaries, panics only for bugs.

## engine-platform

The only engine crate that uses `winit` (0.30) and `gilrs` directly.
- `run(title, &WindowConfig, impl PlatformApp)` owns the event loop, translates OS events to `InputEvent`s, polls gamepads, and calls `PlatformApp::frame` per redraw (frame cap `frame_limit_hz`, D-021).
- `Platform` gives callbacks the input state, window size, title, `exit()`, and `window_target()` (a `WindowTarget` for GPU or CPU surface creation; no `winit` types leak upward).
- `InputState`: held keys, mouse and gamepad buttons, gamepad axes, per-frame mouse and wheel deltas (D-023). Focus loss releases all keys.
- `paths::user_data_dir`, `paths::find_config_dir`, and `paths::find_data_dir` (a game's assets folder, D-020, D-074).
- `memory::process_memory`: working set and committed memory as the OS reports them (D-059).
- `labels`: names for keys and pad buttons (for config bindings and prompts), `GamepadStyle` (Xbox, PlayStation, Nintendo, from the pad's USB vendor), and `InputDevice`; `InputState::last_device` follows the player's last deliberate input. `GamepadConnected` carries the pad's style; pads are announced once even if plugged in at startup (D-077).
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
- `mesh`: `Mesh` (derives `TypePath` so `Handle<Mesh>` reflects); 16-byte `Vertex`; `Mesh::light`, baked light per vertex, empty when not baked (`is_baked`; mesh files version 2, version 1 read as unbaked; D-109) (quantized `u16` position, `i8` normal, ramp index, D-033, D-034), `u16` indices, bounds, unused `lods`. `MeshBuilder` (with `add_box`, D-063, and `add_box_cells`, each face a grid of cells no bigger than a given size, D-107), `cuboid`, `grid`, and `water_grid` (fine near the center, coarser out to the horizon, D-051).
- `format`: versioned container (`ENGA` header + `postcard` body, D-032); meshes and light bakes (D-108).
- `light`: `LightBake` (D-108): per mesh, per vertex, a level per channel (`LIGHT_CHANNELS`, 8; 0 to 255), with a `key` that says what was baked; `stable_hash` (FNV-1a) for keys that stay the same across machines and Rust versions.

## engine-render-api

The render boundary. Plain data, no GPU types.
- `look`: `LookConfig` (`config/look.ron`) validated into `Look` (D-100). `look::baked_light` (D-109) is step 1 on a baked mesh, per pixel: the perspective-correct interpolated levels of every channel, each times its channel's scale, summed and clamped, with the tint of the channel giving the most; then `draw_light` as usual: the palette is a color cube (`levels`, the same per channel keeps greys grey) plus `extra_colors`, at most 256; light `tints` (0 is white); materials with a base color or a hand-made ramp (the sky, the stars). Every material gets a generated ramp per tint (`light_steps` colors from base times tint down to black, each snapped to the nearest palette color by `Look::nearest`, which weighs hue above brightness), stored as rows `material * tint_count + tint` (`Look::ramp`); emissive materials ignore the tint. Plus the Bayer table, dither strength, and fog bands. The per-pixel algorithm (D-034) as CPU reference functions: `light_level`, `draw_light` (a draw's own light adds to the scene's and wins the tint when stronger), `fog_factor`, `Look::lit_color`, `Look::shade`. GPU shaders must match them (`ramp_row` in `look.wgsl`; the frame uniform carries the tint count and the scene's tint, each draw's uniform its tint); the software renderer calls them directly. `LookConfig::fallback()` is a grey look used when the file is missing.
- `snapshot`: `RenderSnapshot` (camera, camera-relative draws, lighting, including `Lighting::channels`, each baked-light channel's scale and tint this frame (D-109), fog, clear color, optional `Water`, optional `Sky`, and the `UiLayer`), reused per frame. `copy_scene_from` copies another snapshot's scene (not its UI) into reused capacity, for holding a frame (D-086). `vhs` (an optional `Vhs`, reset by `clear`) asks for the cheap-video look over the scene and under the UI (D-087). `glow` (an optional `Glow`, part of the scene and copied by `copy_scene_from`) is a glow on the horizon (D-102).
- `vhs`: the cheap-video look (D-087): snow in given palette colors, a tracking band that shifts its rows, jittering rows, and color bleeding right on a checker, all from an integer hash and integer thresholds (`Vhs::params` turns shares into rows for the renderer's own height). `apply` is the reference; the software renderer calls it, and the retro GPU path matches it exactly.
- `water`: `Water` (center, waves, time, ramp, and an optional `DryBox` where no sea is drawn, such as inside a hull, D-069) and `WaterGrid` settings.
- `sky`: `Sky`, `Stars`, `sky_light`, and the seeded `generate_stars` (D-053).
- `glow`: a glow on the horizon (D-102): `Glow` (toward its center (D-103), strength, width and height in degrees, a hand-made ramp) is turned once a frame into a `GlowFrame` (the cosine of its width and sine of its height, so pixels need no trigonometry); `GlowFrame::factor` is strongest at its center (its bearing and elevation), and `glow::over` draws its banded, dithered colors over a base color. Both renderers draw it over the sky and in place of the fog color (meshes and the sea far off). The software renderer calls it; the retro GPU path mirrors it in `look.wgsl` (two more vec4s in the frame uniform). The forward path ignores it.
- `upscale`: integer viewport and the 640x360 cap (D-035).
- `font`: the built-in 5x7 uppercase pixel font (hand-made; ™ and the pad shapes □ ○ △ too), `text_width` (D-077).
- `ui`: `UiLayer` (in the snapshot: text with an optional shadow, filled boxes, each placed by an `Anchor` so layouts fit any internal resolution) and `draw`, the one UI rasterizer both renderers use; palette index 255 (`TRANSPARENT`) is reserved (D-077).
- `extract`: `MeshInstance`, `Hidden`, `DrawLight`, and `extract_meshes`: draw items for a world's meshes, interpolated (D-066), each with light added to the scene's (`DrawItem::light`, the light passed in or the entity's own `DrawLight`) and a fog scale (`DrawItem::fog`, 1 as usual, 0 glows through fog; D-095). Both renderers apply them the same way: the light after `look::light_level`'s clamp, the scale on the unbanded fog factor (on the GPU, a third vec4 in each draw's uniform).
- `renderer`: the `Renderer` trait: named paths with live `set_path`, `set_look`, `set_internal_resolution`, `set_output_size`, `render`.
- Preview the look without a GPU: `cargo run -p engine-render-api --example look_preview -- out.bmp`.

## engine-presentation

- `Gpu`: device setup. `Gpu::with_surface` tries backends one at a time in a per-platform order (Windows: DX12, Vulkan, OpenGL) with a **driver crash guard** that blocklists a backend whose driver crashed the process (D-046). Devices use WebGL2-class downlevel limits and favor memory over speed (D-049). `Gpu::headless()` for tests; `ENGINE_GPU_BACKEND` picks the first backend.
- `Presenter`: the window surface (non-sRGB preferred, vsync configurable, recovers from lost surfaces). Shows a `Frame`: `Indexed` (palette lookup, integer nearest-neighbor upscale, black letterbox), `Pixels` (a CPU palette-index frame, uploaded into a reused texture and then blitted like `Indexed`, D-072), or `Color` (1:1) (D-047, D-054). An optional `Overlay` is drawn on top at window resolution after the blit (the inspector, D-058).
- `SoftPresenter` (`soft.rs`): shows palette-index frames with no GPU, through `softbuffer`; `upscale_indexed` is the CPU twin of the palette blit (same integer-viewport rules, tested) (D-072).
- `readback::read_texture` for golden-image tests. Example `gpu_probe` reports which backends work on a machine.

## engine-render-wgpu

`WgpuRenderer` implements `Renderer`. Only the active path exists; `set_path` builds the new one from CPU-side data and drops the old one. GPU mesh copies (`MeshCache`, uploaded on first use, freed when unloaded) are shared (D-054).

**"retro"** (default, `retro.rs`): renders a palette-indexed frame at the internal resolution (320x180 default). Draw order: sky gradient, stars, meshes, water, then the UI.
- Shaders: `look.wgsl` (frame data, Bayer, `shade_lit` = GPU twin of `Look::shade`, `shade`) is joined with `mesh.wgsl`, `waves.wgsl` + `water.wgsl`, or `sky.wgsl`.
- Water (D-051): the grid displaced by the shared wave function, flat-shaded per facet, distant wave height faded. Pixels inside the snapshot's dry box are skipped (both paths, D-069).
- Sky and stars (D-053): elevation drives the sky ramp; haze is banded dither; single-pixel stars twinkle by stepping along the `stars` ramp.

**UI** (`ui.rs`, `ui.wgsl`, retro path only, D-077): render-api's `ui::draw` rasterizes the snapshot's UI on the CPU into a buffer where index 255 means "nothing", which is uploaded and drawn over the frame (discarding 255). UI pixels match the software renderer exactly.

**VHS** (`vhs.rs`, `vhs.wgsl`, retro path only, D-087): when the snapshot has a `Vhs`, the scene renders into the pass's own index texture instead of the frame, and a fullscreen pass writes every frame pixel from it with the same integer arithmetic as render-api's `vhs::apply` (no texture copies, so it runs on OpenGL); the UI goes on after. A GPU test matches the CPU reference on every pixel. The forward path, which draws no UI, skips it too.

**"forward"** (`forward.rs`): full window resolution, smooth lighting, fog, and sky gradient, each ramp's brightest color as albedo. Same meshes and sea (`waves.wgsl`); no stars.

Shared pieces in `common.rs`: depth target, per-draw uniforms with dynamic offsets (no per-frame allocation), mesh pipeline. Every mesh binds a second vertex buffer of baked light (two `Unorm8x4`, zeros when not baked; `MeshCache`), and a draw's uniform says whether its mesh is baked (D-109). The retro path's frame uniform carries the eight channels' scales and tints; `mesh.wgsl` passes a baked mesh's levels to the fragment, which mixes them with `baked_light` (`look.wgsl`) and shades through `shade_scene`.

Tests (run on DX12 and OpenGL locally; WARP and llvmpipe in CI): CPU parity on a facing plane (exact), sky parity (6 of 57,600 pixels differ at band edges), golden cube scene (`tests/golden/`, `UPDATE_GOLDEN=1` to rewrite), rendered water vs. the sim's surface (6.7 mm), stars, mesh cache lifecycle, live path switch round trip (pixel-identical).

## engine-render-soft

`SoftRenderer` implements `Renderer` on the CPU, with no GPU types (D-073). One path, **"retro"**: the same frame as the wgpu retro path, as row-major palette indices (`frame()`), at the internal resolution.
- `raster.rs`: clip-space clipping against all six planes (Sutherland-Hodgman), back-face culling, and filling pixel centers with the top-left rule; only NDC depth and `1 / w` are interpolated (both linear on screen), plus a baked triangle's levels over `w`, every channel, carried through clipping (`TriShade`, D-109).
- `shade.rs`: per-pixel shading through `Look::shade`, clamping ramp ids like the GPU's ramp table.
- `rays.rs`: the view ray per column and row, so the fog distance (and the dry-box test) come from `w` with no matrix work per pixel.
- `sky.rs`: the sky gradient (elevation from the view ray) and the projected, twinkling, haze-dithered stars.
- `water.rs`: the sea grid displaced exactly as `waves.wgsl` does (snapping, folded phases, fade), with facet normals; vertex displacement and triangle setup run in parallel batches.
- Frames are drawn in 8-row bands (each with its own color and depth rows) as parallel jobs, then copied into the frame. Buffers are reused, so frames don't allocate after warm-up.
- With a `Glow` in the snapshot (D-102), the sky and every fogged pixel get it through render-api's `glow::over`, the view ray turned into the world by the camera's rotation.
- After the bands, a snapshot's `Vhs` is applied with render-api's `vhs::apply` (D-087, a reused scratch copy of the frame), then the UI is drawn into the frame with render-api's `ui::draw` (D-077).
- Tests (no GPU needed): the CPU look reference (exact), the wgpu golden cube scene (14 of 57,600 pixels differ), the sea vs. the sim's surface (6.7 mm), the dry box, determinism; `tests/parity.rs` renders one full scene on both renderers (6 of 57,600 pixels differ on DX12, 7 on OpenGL; skips without a GPU), and a horizon glow over the sky and fogged sea (2 of 57,600 on both, D-102). `examples/soft_bench.rs` times a TCS-like scene with Jerry's glow at full strength, the costliest night (`RAYON_NUM_THREADS` limits threads).

## engine-light-bake

Bakes light at mesh corners ahead of time (D-105, D-108), on the CPU, with no GPU types. `bake(surfaces, lights, settings, key)` takes meshes placed in one space (`Surface`: a mesh and a matrix), point lights (`PointLight`: position, strength, reach, channel), and `BakeSettings` (sky on or off, sky rays, how far a sky ray must travel, the ray offset off a surface), and returns a `LightBake` with an entry per vertex of every surface.
- A point light adds `strength * (1 - distance / reach) * cos(angle)` to its channel at each corner it can see; the surfaces block it.
- The sky (channel 0) is the share of a fixed, cosine-weighted spread of rays from each corner that point upward and travel `sky_distance` without hitting anything.
- `bvh.rs`: the rays are tested against every surface's triangles through a bounding volume hierarchy (median splits, any-hit). The work is split per vertex over the job interface; the result is the same on every run.
- Tests: a lamp's falloff and facing, a deck's shadow, the sky open and covered, the same bake twice, the spread of sky rays, the tree against testing every triangle.

## engine-audio

Plain data, no OS audio (D-074).
- `Sound`: mono 16-bit samples and a sample rate. `Sound::load` decodes `.ogg` (`lewton`), `.flac` (`claxon`), or uncompressed `.wav` (read here), mixing stereo down to mono.
- `AudioSnapshot`: the sounds a frame starts (`SoundEvent`: sound handle, volume as an amplitude factor, playback rate), reused per frame.
- `AudioOutput`: the thin trait an output implements (`name`, `set_volume`, `play`). `SilentOutput` is the fallback; it counts what it was asked to play.

## engine-audio-kira

`KiraOutput` opens the default audio device through kira 0.12, using only its `cpal` feature (kira's own decoders would pull in the MPL-2.0 symphonia). It plays each snapshot, converting a sound to kira's stereo float frames the first time it plays and forgetting it once unloaded. Volumes become decibels. kira's `triple_buffer` dependency is the one MPL-2.0 exception in `deny.toml` (D-074).

## engine-app

- `run(AppInfo, make_game)`: find the game's config and assets folders (`AppInfo::config_dir`, `assets_dir`; D-066, D-074) and the data folder, load `config/app.ron` (`AppConfig`: log, window, timestep, render, including the renderer and starting render mode, and safe mode), apply `--safe-mode` if given, start logging, install the crash hook, load the look, build the game, open the audio output (silent if audio is off or no device works), run the loop.
- `graphics.rs` (D-072, D-073): the `Display` (GPU presenter or `SoftPresenter`), the active renderer (`WgpuRenderer` or `SoftRenderer`), and **render modes** (a renderer plus a path: `retro`, `forward`, `soft`). `render.renderer` is `Auto` (GPU, else software) or `Soft` (no GPU touched). Switching renderers builds the new one from CPU-side data and drops the old one. `--safe-mode`: software renderer, fallback tick rate, and the `safe_mode` settings (160x90, a coarse sea).
- `Game` trait: `tick(dt, input)`, `extract(alpha, &mut RenderSnapshot)`, `meshes()`, `audio(&mut AudioSnapshot)` and `sounds()` (D-074), `input_event(event)`, `worlds()` (named worlds for the inspector), `debug_lines()` (readouts for the inspector's Game window), `wants_cursor_capture()` and `cursor_captured()` (mouse look; the app captures the mouse while the inspector is closed and the window has focus, Escape releases it, a click captures it again).
- `TimingStats` logs fps, frame time, ticks per second, and tick cost once per second (`timing` target). Input events log under `input` at `debug`, off by default.
- Render-mode switches and opening the inspector restart the frame clock, so the stall isn't counted as game time (D-055, D-058).
- `inspector` feature: owns the `Inspector` (created only when frames go through a GPU, since it draws with one), forwards raw window events to it, feeds it timing and render info and the game's `World`, applies its requests (render mode), and toggles it with **F1**.

## engine-inspector

Developer tool, compiled only with the app's `inspector` feature (`tcs-game`'s default `dev-tools`; shipping builds use `--no-default-features`, D-056). egui 0.36 drawn at native resolution, with the embedded ProggyClean font (MIT; egui's own fonts are not on our license list, D-058).
- **Performance** window: fps, frame and tick times, sim rate, dropped time, entity count, a frame-time graph, the GPU, and the render-path selector.
- **Game** window: the game's own readouts from `Game::debug_lines` (D-065).
- **Memory** window: game-owned memory by category (now, peak, budget, allocations per second), the game-owned total against 64 MiB, and the process working set against 250 MB (D-059).
- **Scene** window: the entity tree (`Parent`/`Children`, labeled by `Name`) and the selected entity's components, edited through reflection (`edit.rs`). Hierarchy and derived transforms are read-only. Edits write straight into the `World` (a developer-only exception to the sim being the only writer, D-056).
- `Inspector` implements presentation's `Overlay`; texture changes are applied (or explicitly cleared) before being dropped, as epaint requires.

## TCS (current state)

- `tcs-sim`: the sim clock, sea states (`config/sea_states.ron`: Calm, Moderate, Storm, with fog distances, sky haze, and star visibility), and the ship (`config/ship.ron`). The sim owns its state in an ECS `World` and is the only writer: input arrives as plain-data `Command`s (`SetSeaState`, `Player`, `AddPlayer`, `RemovePlayer`, `SetPlayerComfort`, `SailAgain` after arrival, and the developer-only `StartBoilerProblem` and `SpawnSkeleton`), applied at the start of the next tick. The ship entity carries `ShipMotion` (heave, pitch, roll and their rates) and its tunables `ShipMotionConfig`, eased each tick toward the sea sampled at bow, stern, port, and starboard (D-062), plus `ShipGeometry` (the layout's solids and ladders, for collision). Markers (bridge, boiler room, cargo hold) are named child entities of the ship (D-063). The player is a child of the ship (ship-space `Transform`) with `Player`, `PlayerInput`, `PlayerState`, and `PlayerConfig`; `Command::Player` carries each tick's input, and `tcs_sim::player::step` walks, climbs, collides (capsule vs. boxes), drifts on the tilted deck, and stumbles (seeded `SimRng`), scaled by the player's comfort (`Command::SetPlayerComfort`) (D-064). Each player's `TraversalTimer` times walks between markers in sim seconds (D-065). Players join and leave with `Command::AddPlayer` and `RemovePlayer` (the host is player 0). `Sim::snapshot` / `restore` save the whole state (`SimSnapshot`: clock, sea state, RNG, world) and a restored sim continues exactly (D-067). **The voyage** (D-076, `config/voyage.ron`): a voyage entity (`Voyage`: the clock since dusk, progress, arrival, busy time, the director's boiler schedule), and children of the ship for the `Compass` (drifts off course, holding true for a random while after calibrating and at dusk), the `Boiler` (a problem drives pressure to the red line, then it vents and the ship slows), and each `Crate` (lashings loosen with the sea; loose crates can break when a roll turns; crates are solid). Progress per second is the course factor times the steam factor, never below `min_progress_rate`; the clock and phases follow progress, so dawn comes on arrival and a slow ship makes a longer night (D-077). `PlayerAction.facing` and `Sim::player_work` tell the client which job the player faces. Players hold `interact` (in `PlayerCommand`) while facing a job within reach; `PlayerAction` times it. `Sim::voyage_status` gives the client and tests a plain-data `VoyageStatus`. **Deliveries** (D-078): the voyage entity also carries `Delivery` (the number and its seed); each night (the boiler schedule and the COMPASS™ drift) comes from that seed. On arrival the night's systems stop, players can only look around, and the intact crates are counted (`Voyage::crates_delivered`); `Sim::delivery_report` gives a `DeliveryReport` (intact, total, required, `passed`). Each night (`night()` in `lib.rs`) is drawn from the delivery's seed: the boiler and skeleton schedules, the COMPASS™ drift and its hold at dusk, and each crate's lashing wear factor (D-081). `Command::SailAgain` starts over from dusk: the next delivery with a new seed after a pass, the same delivery and seed after a failure; systems, crates, and players reset, while the sea, ship motion, and comfort carry on. **Skeletons** (D-079, `config/skeletons.ron`): `tcs_sim::nav` holds the creatures' waypoint graph, hand-placed in `ship.ron` (`layout.nav`), with shortest routes (Dijkstra) over a few dozen points; tests check every point stands on a floor and every walking link is clear. The director draws skeleton arrival times per phase of the night from the delivery's seed (`Voyage::skeleton_times`), one at a random point in each even slot of the phase (D-081), and sends the next when it is due and fewer than `max_aboard` are about. Each `Skeleton` (a child of the ship; its `Transform` is its feet, turned to its `yaw`) climbs the hull, steps over the rail, wanders between main-deck points with pauses, then walks to a random intact crate and smashes it, and the next, until stopped (`tcs_sim::skeleton::step`). Skeletons count as busy time; they freeze in port and stay behind when sailing again. `Sim::skeletons` gives the client plain-data `SkeletonView`s. **Weapons** (D-079, `config/weapons.ron`): each player has `Arms` (the weapon in hand, each weapon's loaded shot, the pouch, a busy timer for reloading or raising, and counts of shots and hits); `PlayerCommand` carries `fire`, `reload`, and `switch`, and `holster`; the sim acts on presses. Hands start free each night (`Arms::drawn` false); the trigger or **F** draws, **Q** switches and draws, and work needs free hands (`PlayerWork::hands_free`; facing a job armed, the client asks the player to put the weapon away, D-080). `tcs_sim::weapons::aim_drift` gives the aim's drift from the deck's tilt and a slow wobble of the hands, scaled by comfort; `shoot` casts a ray from the eyes (with a random spread) that stops at the first ship box and fells the first standing skeleton in range (`SkeletonPhase::Felled`, gone after `felled_seconds`). The `AmmoLocker` on the bridge is solid and a job (`Job::TakeShot`) that fills the pouch from its stock; sailing again restocks it and resets everyone's arms. **Health** (D-079, `tcs_sim::health`): each player has `Health` (hits not yet healed, time since the last, blackout time left, totals). A skeleton busy on deck or below that comes within `attack_reach` of a player (same deck) stops to swing (`SkeletonPhase::Swinging`, turning to follow them through the wind-up); each wind-up is random (0.4 to 0.7 s, most likely 0.6, D-080); it lands (`SkeletonEvent::Hit`) only if they are still within `hit_reach` and in front, then the skeleton recovers and goes back to the cargo or wanders. It doesn't chase. At `hits_to_black_out` the player blacks out: their input is ignored and skeletons ignore them; they lie still where they fell (no sliding: `move_players` skips them) and come to after `blackout_seconds`, healed (D-080). Skeletons then leave them alone for `grace_seconds`. A hit heals after `heal_seconds` without another. **Cameras** (D-083, D-084, `config/cameras.ron`, `tcs_sim::cameras`): a camera station (a child of the ship) carries the `CameraSystem`: power (off, booting, on), the viewer, the battery charge, whether it ran flat, the selected camera, and the static timer after a flip. Holding interact at its console (`Job::StartCameras`, free hands) boots it for `boot_seconds`; then it shows a feed and the battery drains over `battery_seconds`. `PlayerCommand::camera_flip` flips on presses, each flip starting `flip_static_seconds` of heavy static; below `low_charge` static grows until the battery is empty, and then it shuts off and won't boot until it is back to `reboot_charge`. While off, the boiler charges it over `recharge_seconds` (at `boiler_fault_charge` with a problem, `boiler_vented_charge` while vented). The viewer stands still at the console, does no other work, and can't draw a weapon; moving (`step_away`), a hit, blacking out, leaving the game, or arriving powers it down. The cameras pan on their own as a pure function of sim time (`CameraConfig::pan`: rest, sweep with easing, rest, sweep back). **Damage** (D-088): `CameraSystem::damaged` is the electrics. A skeleton smashing the `ElectricalPanel` (its own entity in the cabin; skeletons done dawdling go for it with `panel_chance` while it works, standing at the `panel_nav_point`), the boiler venting (`vent_trips_electrics`), or `Command::DamageElectrics` (developer, **F6**) damages it: a viewer gets `Power::NoSignal` for `no_signal_seconds`, then it powers down; it won't boot or charge, and counts as busy, until repaired at the panel (`Job::RepairElectrics`, `repair_seconds`). `Sim::camera_feed` gives the viewer's client a plain-data `CameraFeed` (power, boot fraction, camera, its position and look, charge, flip and battery static). **Jerry** (D-093, `jerry.rs`, `config/jerry.ron`): one `Jerry` component on its own entity (no transform: a bearing and distance from the ship, ship space, at a fixed height). Each night's `Voyage::jerry_at` comes from a separate stream of the delivery seed (so the rest of the night is unchanged); `Command::SummonJerry` (developer, **F7**) starts a visit now. `Jerry::step` moves him (passing by in a straight line picked when he arrives, `pass_bearing`, `pass_distance`, and `side`, at `speed`; then attacking or leaving; D-103) and fills or drains a hidden suspicion by whether he sees the ship (more slowly for a dark ship seen on a close pass, `dark_suspicion_rise_seconds`, D-098): `lit_sight` with any switch whose lights show from outside on (`ShipLights`, a bit per switch, on the ship; `LightsConfig::seen`; D-105), with the lights below deck alone slowing his forgetting (`inside_lights_fall_seconds`), `dark_sight` with them off, capped by the sea state's fog; this tick's shots (collected in `run_arms`) reveal the ship for `shot_reveal_seconds`, and one aimed at him adds `shot_at_suspicion`. Full suspicion brings him in; the breath (`Sim::breath`) damages the electrics, loosens some lashings, throws the COMPASS off, and knocks out (`Health::knock_out`) anyone with nothing solid above their head. While he is about, no skeletons spawn (the schedule shifts with him) and the night counts as busy. `Sim::jerry` and `VoyageStatus` (`jerry`, `jerry_breaths`, `lights_on`) give the client his state.
- `tcs-game`: the client. The presentation scene (`look_test.rs`, `config/look_test.ron`; the name is historical) is its own `World` ("scene" in the inspector): the visual ship (a `MeshInstance` per layout solid and ladder, as children of a root that copies the sim ship's pose each tick; the hull's `dry_area` keeps the sea out of the ship, D-069), the player's body box (`Hidden` in first person), the overview camera (`Lens`), and the live `ViewConfig` ("view"). Meshes are drawn with the engine's `extract_meshes`, interpolated between ticks. `controls.rs` turns devices into look angles and `PlayerCommand`s (`config/view.ron`); the camera is the player's eyes, following `camera_tilt` × comfort of the ship's tilt, with head bob (`Bob`). Keys: **1**/**2**/**3** sea state, **[**/**]** comfort, **F3** overview camera; the mouse is captured while playing (Escape releases it, a click captures again) (D-064, D-065). `audio.rs` (`config/audio.ron`, D-074) derives sounds from sim state after each tick, with its own randomness: waves on the hull by sea state, creaks when roll or pitch turns around, footsteps per step length walked (blended between walk and run) and per ladder rung. Sounds load from `assets/sounds` (CC0 placeholders, `CREDITS.md`). `instruments.rs` (`config/instruments.ron`) draws the voyage in the world, with no HUD: the bridge clock's hands, the COMPASS™ binnacle and needle (with a warning lamp that blinks once the drift needs attention, D-081), the boiler's pressure gauge (glowing dials until the ship has lights), and the crates (two straps: one off as a warning once the lashing wears below `strap_half_below`, both off when loose; collapsed when broken, D-082). The ship audio adds the hourly bell, a boiler warning hiss that grows with the pressure, the vent, job sounds, and crate breaks. The inspector's Game window shows the clock, progress, lateness, quiet time, and each system. **E** (held) works on things. `prompt.rs` (`config/ui.ron`, `config/controls.ron`, D-077) draws "HOLD <button> TO <action>" when the player faces a job, naming the interact binding on the device used last, and a progress bar while it is held; working sounds repeat meanwhile. `report.rs` (D-078) shows the delivery report on arrival as a dark card standing in for the arrival video ("DELIVERY 2", "CRATES INTACT: 5 OF 8", "NEEDED: 6", the verdict); after `report_min_seconds`, a fresh press of interact sails again. The boiler warning is silent in port, and the reset plays no job sounds. `skeletons.rs` (`config/figures.ron`, D-079) draws a fixed pool of chunky bone figures (hidden when unused, so nothing spawns while playing), posed from `SkeletonView`s: legs and arms swing with the distance walked, arms reach overhead while climbing, both arms chop while smashing, and the head turns while standing about. The audio adds a splash as a skeleton comes up, drips while one climbs, and knocks while one smashes (placeholders from existing sounds). **F4** (developer builds) starts a boiler problem; **F5** sends a skeleton up the hull. `held.rs` (`config/held.ron`) draws the weapon in hand straight into the snapshot (camera-relative `DrawItem`s), pointing along the sim's exact aim (ship rotation, look, and drift), with recoil, a muzzle flash, and lowering while busy; a small emissive cross drawn 2 m along the aim (so it is right at any internal resolution); and the readout bottom-left ("FLINTLOCK - LOADED", "SHOT 5"). `WeaponBindings` (`config/controls.ron`): left mouse (only while the mouse is captured) or the right trigger fires, **R** or B reloads, **Q** or Y switches. Shot skeletons tip over and fall apart (or drop into the sea from the hull). The audio adds shots (`shot.wav`, synthesized for this project), hits, reloads, and switching. `hurt.rs` shows health without a number: a red border flashes on a hit, a thin one stays while one more would black the player out, and blacked out, a dark card ("YOU BLACKED OUT" over a countdown, "30 S") replaces the view. Skeletons wind up with both arms drawn back and chop down; the wind-up rattles and a hit thuds. `cameras.rs` (D-085) draws the camera console in the cabin under the quarterdeck (a desk whose screen glows while the system boots or shows a feed, and four charge lamps showing the battery even while off), the electrical panel on the starboard wall, and the four cameras (iron boxes turning as they pan, with a red lamp lit while the system is on; the deck camera on a post). The console is solid in the sim. At the console, `Feed` (D-086) replaces the first-person view: the scene from a little in front of the selected camera's lens, turned as it pans and riding the ship, refreshed `feed_fps` times a second (12) and held in between (`RenderSnapshot::copy_scene_from`, no allocation), or at once after a flip; over it, "CAM 2 - HOLD", a blinking REC light, the battery bar (red when low), and the controls bottom right ("LMB  NEXT CAMERA", "RMB  PREVIOUS CAMERA", "WASD  STEP AWAY", or the pad's bumpers and "L STICK"). While booting, a dark card reading "CAMERAS STARTING" over a bar. With the electrics just damaged, a dark "NO SIGNAL" card (D-088). The panel's warning lamp blinks in the fire ramp while they are damaged. The audio (`config/audio.ron` `cameras`, D-089) adds the boot (a relay clunk, hum, and a rising whine), static on each new picture, a hiss while watching that grows as the battery dies, a crackle at NO SIGNAL, a click when switching off, a buzz every 1.6 s while the electrics are damaged, and a clunk when repaired. `static.wav`, `cam_boot.wav`, and `buzz.wav` are synthesized by `examples/synth_sounds.rs` (deterministic; CC0). The hit border still shows. `CameraBindings` (`config/controls.ron`): the left and right mouse buttons (while the mouse is captured) or the pad's bumpers send `camera_flip`. **The ship's baked light** (`light.rs`, D-108): at startup the game reads `assets/light/ship.bake` and keeps it if its key (a hash of the layout's solids and lamps, the switch names, the cell size, the bake settings, and `BAKE_VERSION`) matches; otherwise it bakes the ship's surfaces (`LookTest::baked_surfaces`, every solid but the lanterns, in layout order) at startup and logs that it did (about 0.03 s in release, 0.24 s in a debug build). Channel 0 is the sky, channel `1 + i` is light switch `i`'s lamps. The inspector's Game window says which. The bake is drawn (D-109): `LookTest::set_light_bake` puts each surface's light on its mesh and gives it no `ship_light`; each frame `LookTest::channels` sets channel 0 to `sky_light` in starlight and channel `1 + i` to `lamp_light` in lamplight while switch `i` is on (`set_switches`, from `Sim::ship_lights`). Ladders are baked too. What isn't baked (instruments, crates, figures, the weapon in hand) still gets the flat `ship_light` while any switch is on, until the grid of baked light (step 5). **Jerry and the lights** (D-095, D-096): `LookTest::set_lights` follows `Sim::lights_on` each tick, adding `ship_light` to every mesh and swapping the layout's lantern solids to dark glass while the lights are out; `Instruments` draws each switch on its wall (`voyage.ron` `lights.switches`: position, facing) with its lever up or down. `jerry.rs` draws Jerry: a greybox dragon on a root of its own (`LookTest::add_root`, level, not riding the ship), placed at the ship plus `Jerry::position`, facing the way he goes or the ship once he has noticed it, wings beating. Its parts carry a `DrawLight` (no ship light; the fire parts `glow_fog`), and a glow box scaled with his distance never looks smaller than `glow_min_degrees`, so he shows on the horizon and through fog. While he is about he also lights up the sky around him (D-102, centered on him in D-103): `LookTest::set_horizon_glow`, and the scene puts a `Glow` toward him in the snapshot (from the camera, so the feeds see it too), full from `horizon_glow.full_distance` out and fading to `near_strength` as he comes close, faded in as he first shows and out as he goes (`jerry.ron` `horizon_glow`). Each switch (`LightSwitch { index }`) is a press job (`Job::LightsOff { switch }` and `LightsOn { switch }`, the prompt's words per switch in `ui.ron`, `hold_seconds` 0, done on a fresh press, allowed with a weapon out), and the prompt says PRESS for it.

## Config files

| File | Contents |
|---|---|
| `config/app.ron` | Logging, window, timestep and tick-rate fallback, render settings (renderer, GPU backend, vsync, internal resolution, look file, water grid, starting render mode), audio (on/off, volume), safe-mode settings |
| `config/look.ron` | Color levels and extra colors (the palette), light tints, materials (base color or hand-made ramp, emissive), light steps, dither, fog bands (D-100); the `glow` material for Jerry's glow (D-102) |
| `config/sea_states.ron` | Sea states: waves, fog, sky haze, star visibility; the initial state |
| `config/ship.ron` | The ship: motion (position, heading, sample spacing, response times, tilt scale) and the greybox layout (solids, ladders, markers, the creatures' nav graph, including the cabin for the electrical panel, D-088; the lamps: position, tint, strength, reach, and switch, for baking the light, D-105) |
| `config/player.ron` | The player: speeds, acceleration, ladders, capsule size, step height, tilt drift, stumbles, spawn marker; health (D-079): hits before blacking out, heal time, blackout time |
| `config/view.ron` | Looking and seeing: mouse and gamepad sensitivity, deadzone, eye height, FOV, camera tilt, comfort, head bob |
| `config/look_test.ron` | The presentation scene: overview camera, starlight (no moon, D-095), `ship_light` (added to every mesh draw while the ship's lights are on), sky gradient, stars, and `light_cell`, the size of the cells the ship's surfaces are split into (D-107), and `bake`: sky rays, sky distance, ray offset (D-108), and `sky_light` and `lamp_light`, how bright the sky and the lamps make baked surfaces (D-109) (the name is historical) |
| `config/audio.ron` | The ship's sounds: wave files, intervals, and volumes per sea state; creak thresholds; footstep volumes and ladder rung spacing; the voyage, skeleton, and weapon cues; the camera sounds (D-089); Jerry (D-097): `roar`, `attack_roar`, `wings` every `wings_every_seconds`, `breath`, and the distance falloff (`near_distance`, `far_distance`, `far_share`); the `light_switch` click |
| `config/voyage.ron` | The voyage (D-076): length, clock, phases, progress floor, reach for interacting; the COMPASS™, boiler, and cargo (positions, rates, job times, the COMPASS™'s hold after calibrating, each crate's wear spread, D-081); the light switches (position, facing, seen from outside; D-105) |
| `config/instruments.ron` | The bridge clock and boiler gauge as drawn: positions, sizes, dial ramp, needle gain |
| `config/skeletons.ron` | Skeletons (D-079): how many per phase of the night, most at once, where they climb, climb and walk speeds, dawdling, smashing, the swing (reach, cone, wind-up, recovery), the chance of going for the electrical panel (D-088) |
| `config/figures.ron` | How creature figures move (D-079): stride, swings, bob, climbing reach, chop, looking around |
| `config/weapons.ron` | Weapons (D-079): the flintlock and musket (range, spread, reload and raise times, aim drift), the pouch, the ammunition locker, the skeleton target size, how long shot skeletons take to fall apart |
| `config/held.ron` | The weapon in hand (D-079): placement, lowering, recoil, flash, crosshair |
| `config/ui.ron` | In-game UI (D-077, D-078): the prompt's wording, palette colors, progress-bar size and position; the delivery report's wording, card color, spacing, and delay; the weapon readout, health border, and blackout card; the camera feed's overlay and cards (D-086, D-088) |
| `config/feed.ron` | The camera feed's cheap-video look (D-087): snow colors and rate, and the normal, after-a-flip, and low-battery amounts of snow, jitter, bleed, and the tracking band; the snow cap |
| `config/controls.ron` | Bindings by name (D-077): interact, the weapons, and the camera console's pad buttons for the next and previous camera (D-086) |
| `config/cameras.ron` | The camera system (D-083 to D-090): the console's place and size, the electrical panel's place and size, start and boot times, battery and recharge times, reboot share, low-battery static, flip static, charging with boiler trouble, stepping away; each camera's name, position, look, pan, sweep and rest times, offset, field of view, and whether it stands on a post; damage and repair (NO SIGNAL time, repair time, whether a vent trips the electrics, the panel's nav point and lamp); the feed's picture rate and lens offset |
| `config/jerry.ron` | Jerry (D-093): how often and when he comes, his pass (height, horizon, speed, how close it comes, leaving after the breath; D-103), his sight lit and dark and against fog, gunshots, suspicion rise and fall and the moods it shows (and the slower fall with only the lights below deck on, D-106), the attack, and what the breath breaks and who it blacks out; how he looks, and his glow on the horizon (`horizon_glow`, D-102), centered on him (D-103) |

The testbed has its own folder, `games/testbed/config` (`app.ron`, `look.ron`, and `testbed.ron` for its scene; D-066).

## Build, test, and CI

- `run.cmd` (Windows) builds and starts TCS: `run`, `run debug`, `run ship`, `run safe` (safe mode), or the testbed with `run testbed` (D-060, D-066, D-072).
- `cargo build --workspace`, `cargo test --workspace`; `ENGINE_GPU_BACKEND=gl cargo test --workspace` runs GPU tests on OpenGL.
- CI (`.github/workflows/ci.yml`) on every PR: fmt, clippy (also with all features, and the shipping build without developer tools), dependency rules, cargo-deny, build and test on Windows (GPU tests on WARP) and Linux (Mesa llvmpipe), Miri on the ECS and the counting allocator, and a `tcs-sim` build for the Raspberry Pi Zero (`arm-unknown-linux-gnueabihf`). macOS runs on `main` and manual dispatch (D-005).
- Dev profile optimizes dependencies only (D-010).
- Seeing the game without a window: `TCS_VIEWS_DIR=<folder> cargo test -p tcs-game render_views -- --ignored` renders the bridge, boiler, hold, deck, hull (a skeleton climbing), the camera console, panel, and feeds, the cards, an over-the-shoulder shot with the flintlock, a felled skeleton, a swing with the hit border, the delivery report, the ship again with the lights out, Jerry near, far, and in a storm, and both light switches, with the ship's baked light, on the software renderer to BMP files, for checking by eye (D-076, D-077, D-109).
- `RAYON_NUM_THREADS=2 cargo test --release -p tcs-game time_views -- --ignored --nocapture` times the software renderer on the game's own scene (D-107).
- `UPDATE_BAKE=1 cargo test -p tcs-game shipped_light_bake` rewrites the ship's light bake after anything it depends on changes; the test fails while it is stale (D-108).

## Measured so far (Intel UHD 630, 8 GB, release build)

| What | Result |
|---|---|
| Greybox, retro path | 60 fps, 60 ticks/s (DX12 and OpenGL), also with the inspector open |
| GPU time per frame (DX12, 1280x720) | retro about 1.9 ms (scene 0.6 to 0.7 ms, upscale blit about 1.2 ms); forward about 3.6 ms; budget 4 ms (D-071) |
| Main-thread CPU time per frame | about 2.7 ms (DX12), 3.5 ms (OpenGL); budget 8 ms (D-071) |
| Process working set | DX12 145 MB at startup, 164 MB after a render-path switch; OpenGL 83 MB, 93 MB after a switch (budget 250 MB, D-049, D-059) |
| Game-owned memory | about 7.6 MB with the voyage and its 17 sounds (1.3 MB before sound; budget 64 MB; engine-alone target 16 MB); the ship's baked light adds about 90 KB (D-109, not measured in the game yet) |
| Sim tick cost | about 0.12 ms in a release build with the ship, player, collision, and the voyage (budget 1 ms) |
| Per-frame allocations | sim and extraction: none (tested); renderer: about 170 per frame inside wgpu (D-059) |
| Software renderer (i5-9400, 320x180, `soft_bench`) | about 2.4 ms on 6 threads, 5.0 ms on 2, 9.0 ms on 1; budget 10 ms on an older dual-core (D-073). With Jerry's glow at full strength: 5.9 ms average on 2 threads, 8.9 ms worst (D-102) |
| Software renderer in the game | 60 fps; working set 27 MB at 320x180, 25 MB in safe mode (budget 100 MB); game-owned 3.6 MB (D-073). With the ship in 0.75 m cells (16,104 triangles, from 1,524): 5.3 to 6.4 ms average on 2 threads, 7.1 ms worst (`time_views`, D-107); with baked light drawn, 5.7 to 7.3 ms average, usually under 9.3 ms worst (D-109) |
| Audio | 17 placeholder sounds decode to 2.0 MB; kira keeps its own stereo float copy of each sound played (audio budget 24 MB); 60 fps (D-074, D-076) |
