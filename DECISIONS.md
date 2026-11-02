# Decisions

A running log of technical decisions and assumptions. Newest entries at the bottom of each phase. Each entry says what was decided, why, and when to revisit it.

Budget misses (ENGINE_HANDOFF.md section 13) are recorded here too, with the reason.

---

## Phase 0

### D-001: Document locations (2026-10-05)
**Decision:** `README.md` and `ENGINE_HANDOFF.md` live at the repo root. The GDD lives at `docs/tcs/GDD.md`. `ABOUT.md` (player-facing) is a placeholder at the root.
**Why:** Matches the paths in `CLAUDE.md`, the README, and the handoff. GitHub only shows a root README.

### D-002: Engine crate naming (2026-10-05)
**Decision:** Folders follow the handoff layout (`crates/core`, `crates/platform`, ...). Package names use an `engine-` prefix (`engine-core`, `engine-platform`, ...), so code reads `engine_core::...`. TCS crates are `tcs-sim` and `tcs-game` (binary name `tcs`).
**Why:** A crate named plain `core` clashes with Rust's built-in `core` library. The prefix is a placeholder for the engine's eventual name and can be renamed with one search-and-replace.
**Approved by:** Wayne.

### D-003: Rust edition and toolchain (2026-10-05)
**Decision:** Edition 2024, workspace resolver 3, latest stable toolchain (not pinned). No MSRV is declared.
**Why:** One developer, no downstream users. CI uses `stable`, matching local.
**Revisit:** If a stable release breaks the build, pin with `rust-toolchain.toml`.

### D-004: World-position precision (2026-10-05)
**Decision:** World positions are `f64` (`glam::DVec3`) in the scene. During render extraction they are converted to **camera-relative `f32`**, so the GPU and the `RenderSnapshot` never see large coordinates. Local-space data (mesh vertices, ship-local player physics) stays `f32`.
**Why:** Simple to reason about, works for any world size TCS or a later game needs, and does not lock in a chunk scheme before streaming exists. Chunk streaming can later group entities by `f64` position without changing the precision model.
**Rejected:** Chunk coordinates plus `f32` local offsets (more bookkeeping from day one, no benefit until streaming exists).
**Approved by:** Wayne.

### D-005: CI cadence (2026-10-05)
**Decision:** GitHub Actions. On every PR and every push to `main`: fmt, clippy (`--all-targets`, warnings are errors), the dependency-rule check, cargo-deny, and build + test on Windows and Linux. macOS build + test runs only on pushes to `main` and on manual dispatch.
**Why:** The repo is private, and GitHub bills macOS minutes at 10x. This still catches macOS breakage as soon as it reaches `main`.
**Approved by:** Wayne.

### D-006: Git workflow (2026-10-05)
**Decision:** Work lands through branches and PRs, one PR per reviewable chunk. Wayne merges.
**Approved by:** Wayne.

### D-007: Line endings (2026-10-05)
**Decision:** `.gitattributes` stores all text files with LF.
**Why:** CI runs on three platforms. Mixed line endings would make `cargo fmt --check` and future golden files differ per platform.

### D-008: Enforcing dependency rules (2026-10-05)
**Decision:** `tools/check-deps.sh` runs in CI. It fails if `engine-core`, `engine-ecs`, `engine-scene`, `engine-assets`, `engine-render-api`, or `tcs-sim` pull in (directly or transitively) any GPU, windowing, input, or platform crate, if `tcs-sim` depends on any engine crate other than `engine-core` and `engine-ecs`, or if any engine crate depends on a game crate. `deny.toml` also bans known game engines outright.
**Why:** CLAUDE.md rules 3 and 4 are easy to break by accident and expensive to untangle later.

### D-009: `unsafe` policy (2026-10-05)
**Decision:** `unsafe_code = "deny"` at the workspace level. A crate that truly needs `unsafe` (for example the counting global allocator in Phase 1) overrides the lint locally and documents why at each use.

### D-010: Dev build profile (2026-10-05)
**Decision:** In the `dev` profile, dependencies build at `opt-level = 2`; our own crates stay unoptimized.
**Why:** Keeps debug builds of a wgpu game playable while our code stays fast to compile and easy to debug.

### D-011: License policy details (2026-10-05)
**Decision:** `deny.toml` allows MIT, MIT-0, Apache-2.0 (including the LLVM exception), BSD-2/3-Clause, ISC, Zlib, Unicode-3.0, Unicode-DFS-2016, and CC0-1.0. MPL-2.0 is deliberately absent, so it fails the check and forces a conversation. Our own crates are `publish = false` and exempt until the project picks a license.

### D-012: Development and reference hardware (2026-10-05)
**Note:** The development machine has an Intel UHD 630 and 8 GB RAM, the same as the GPU reference hardware in handoff section 13. Budgets can be measured directly on it.

### D-013: Tracy profiler viewer (2026-10-05)
**Decision:** The Tracy viewer app is installed after `tracing-tracy` is pinned, matching the Tracy protocol version that crate expects. (Done: see D-026.)

### D-014: Tracy integration (2026-10-05)
**Decision:** Profiling zones are plain `tracing` spans (`engine_core::profile_scope!`). The `tracy` cargo feature on `engine-core` adds a `tracing-tracy` 0.12 layer that streams them to Tracy. The feature is off by default. Tracy client features: `enable`, `broadcast`, `only-localhost`, `ondemand` (collects nothing until a viewer connects, so memory doesn't grow). Tracy's own crash handler is off, because our panic hook writes crash logs.
**Why:** One instrumentation API for both logs and profiling. No cost and no network listener in normal builds.

### D-015: Config file semantics (2026-10-05)
**Decision:** Each tunable group is a `serde` struct with `#[serde(default)]` and a `Default` impl. A RON file only needs the fields it changes. A **missing** file falls back to defaults with a warning. An **invalid** file (syntax error, or an unknown field where the struct uses `deny_unknown_fields`) is an error, never a silent fallback. `engine-core` reads only paths the caller passes, so it stays free of platform code.
**Revisit:** Hot reload in Phase 1, if practical (handoff section 10).

### D-016: Fixed-timestep spiral-of-death guard (2026-10-05)
**Decision:** At most `max_ticks_per_frame` sim ticks run per rendered frame (default 8). Time beyond that is dropped and counted in `FixedTimestep::dropped_time`, so a stall (debugger, window drag) slows the sim instead of freezing the game.

### D-017: Crash logs (2026-10-05)
**Decision:** The panic hook writes `crash-<unix seconds>-<pid>.log` with the version, OS, thread, location, message, and a forced backtrace, then chains to the default hook. `engine-core` takes the folder as a parameter; the app chooses it (PR 3).

### D-018: winit 0.30 (2026-10-05)
**Decision:** Use `winit` 0.30 (0.30.13), the current stable line. 0.31 is still in beta.
**Revisit:** When 0.31 is stable and `egui-winit` supports it.

### D-019: Input key and button enums (2026-10-05)
**Decision:** `engine-platform` re-exports `winit::keyboard::KeyCode` (physical key positions, so WASD stays in place on AZERTY) and `gilrs`'s `Button` and `Axis`, instead of defining our own copies. Mouse buttons and all event types are our own. Higher layers import these only through `engine_platform`, so swapping in our own enums later is a local change.
**Why:** Writing and maintaining a 150-variant key enum is pure overhead today.

### D-020: Filesystem locations (2026-10-05)
**Decision:** Logs and crash logs go to the per-user data folder: `%LOCALAPPDATA%\TCS` on Windows, `~/Library/Application Support/TCS` on macOS, `$XDG_DATA_HOME/TCS` or `~/.local/share/TCS` on Linux. That folder holds `logs/TCS.log`, overwritten each run, and `crashes/`. The `config/` folder is looked up in the working directory first (so `cargo run` from the repo root works), then next to the executable.
**Why:** We resolve these from environment variables ourselves. The usual crate (`directories`) pulls in `option-ext`, which is MPL-2.0 and would need approval for about 20 lines of code.

### D-021: Frame limiter (2026-10-05)
**Decision:** Until a vsync'd renderer exists, the platform loop caps frames at `window.frame_limit_hz` (default 60) using `ControlFlow::WaitUntil`. `0` means uncapped.
**Why:** Without a GPU surface there is no vsync, and an uncapped empty loop spins a CPU core at 100%.
**Note:** Still applies with the GPU renderer; with vsync on, presentation also paces frames.

### D-022: App config file (2026-10-05)
**Decision:** Engine-level settings (log filter, window, timestep) live in `config/app.ron` as `engine_app::AppConfig`. Game tunables get their own files, loaded with `AppContext::load_config`.
**Revisit:** When `games/testbed` arrives (late Phase 1), give each game its own config folder so the testbed doesn't read TCS's config.

### D-023: Per-frame vs per-tick input (2026-10-05)
**Note:** `InputState` mouse and wheel deltas cover one rendered frame and reset after it. A frame can run zero sim ticks, so motion read only inside `Game::tick` can be missed. Phase 1 mouse look should apply per frame (camera) and pass the result to the sim, not read raw deltas per tick.

### D-024: Gamepad init failure is non-fatal (2026-10-05)
**Decision:** If `gilrs` cannot initialize (for example no udev on a Linux box), the game logs a warning and runs without gamepads.

### D-025: Reflection library (2026-10-05)
**Decision:** `bevy_reflect` 0.19 (standalone, `default-features = false`, features `std` and `glam`), re-exported from `engine-core` as `engine_core::reflect` when Phase 1 first needs it. To match it, the workspace pins **`glam` to 0.32** (was 0.34).
**Update:** The re-export was dropped; crates that define components depend on `bevy_reflect` directly (D-027).
**Why:** In the spike it covered every need (field listing, edit by path, RON round-trip, create by type name, glam types) with no custom code. `facet` lacks glam support, a RON format, and a type registry, and needs `unsafe` for manual impls. A custom derive would cost 1 to 2 days plus ongoing edge cases. Full comparison: `docs/spikes/reflection.md`.
**Cost:** glam upgrades follow `bevy_reflect` releases (about every four months), and each upgrade may bring API changes. We pin the exact version and upgrade on purpose.
**Approved by:** Wayne.

### D-026: Tracy viewer installed (2026-10-05)
**Note:** Tracy viewer 0.14.1 (matching `tracy-client-sys` 0.30) is unzipped to `C:\Users\POS\Tools\tracy\`, outside the repo. If `tracing-tracy` is upgraded, check the Tracy version in `tracy-client-sys`'s `TracyVersion.hpp` and update the viewer to match.

### Phase 0 acceptance (2026-10-05)
All criteria from handoff section 9 met:
- Window opens and closes cleanly (`shut down cleanly` logged on close).
- Input events are logged: keys (including repeat), mouse buttons, and focus changes, checked by hand by Wayne. Gamepad translation is unit-tested but has not been tried with a physical controller yet.
- The fixed-timestep loop runs with measurable timing: 60.0 fps and 60.0 ticks/s, 16.67 ms average frame, 0 dropped time, on the UHD 630 reference machine.
- A Tracy zone is visible: `frame`, `sim_tick`, and `render` captured with Tracy 0.14.1 at about 60 per second (`sim_tick` about 1.8 µs).
- CI green on Windows, Linux, and macOS (main, run 37385755263).

---

## Phase 1

### D-027: How crates depend on bevy_reflect (2026-10-05)
**Decision:** `bevy_reflect` is declared once in `[workspace.dependencies]` (exact pin `=0.19.1`, `std` + `glam` features). Every crate that defines components or other reflected types lists it directly (`bevy_reflect.workspace = true`). The `engine_core::reflect` re-export planned in the spike is dropped.
**Why:** The `Reflect` derive resolves its own paths from the deriving crate's `Cargo.toml`. It needs a direct `bevy_reflect` (or `bevy`) dependency, so a re-export does not work. The workspace entry still keeps the version in one place.

### D-028: ECS design (2026-10-05)
**Decision:** Sparse-set storage (one packed column per component type), components are any `Reflect` type (blanket `Component` impl), tuple queries of up to 4 elements with `With`/`Without` filters (up to 4), resources stored by type, no scheduler (systems are plain functions). Columns and resources sit behind `RefCell`, so conflicting borrows panic with a message naming the type.
**Why:** Simplest storage to get right, and cheap add/remove for live inspector edits. Requiring `Reflect` makes every component visible to the inspector and scene files. Fine at TCS scale (hundreds to low thousands of entities).
**Approved by:** Wayne.
**Revisit:** If a later game needs tens of thousands of entities with wide queries, swap in archetype storage behind the same `World` / `Query` API.

### D-029: `unsafe` in ECS queries (2026-10-05)
**Decision:** `crates/ecs/src/query.rs` allows `unsafe_code`. Fetching `&mut T` for a query creates each `&mut` from a raw pointer into the column, because safe Rust cannot hand out many `&mut` into one `Vec` in data-dependent order. The soundness argument is written at the top of that module. The `QueryData` / `QueryFilter` traits are sealed so outside code cannot add unsound implementations.
**Check:** CI runs the ECS tests under Miri (`cargo miri test -p engine-ecs`) on every PR.
**Rejected:** A closure-only API (`query.for_each(|e, (a, b)| ...)`) avoids `unsafe` but loses `for` loops, early `break`, and iterator adapters.

### D-030: Transforms and hierarchy (2026-10-05)
**Decision:** `Transform` (local) is translation `DVec3` + rotation `Quat` + scale `Vec3`; `GlobalTransform` wraps the same struct in world space. Composition is scale, then rotate, then translate, done in `f64` for translation. Non-uniform parent scale combined with child rotation (shear) is not represented; the greybox uses uniform scale. The renderer gets camera-relative `f32` matrices via `GlobalTransform::relative_matrix(camera_pos)` (D-004).
`Parent`/`Children` components are changed only through `set_parent`, `remove_parent`, and `despawn_recursive`, which reject cycles and dead entities. `TransformPropagation::run` recomputes globals once per sim tick, depth-first from roots, reusing one buffer (no per-tick allocation after warm-up). Entities without a `Transform` inside a hierarchy count as identity.
**Spatial hook:** games query through the `SpatialIndex` trait; `LinearIndex` (full scan) is the Phase 1 implementation.

### D-031: Asset storage and async-ready loading (2026-10-05)
**Decision:** `Assets<T>` stores one asset type behind generational `Handle<T>`s. `remove` unloads and invalidates the handle. Loading goes through `reserve()` (the handle exists, state `Loading`), then `fill()` or `fail()`. Phase 1 fills immediately on the same thread. A background loader can fill from another thread later without changing callers, which covers handoff section 8's "async loading in the design from the start". No reference counting yet: owners unload explicitly, per voyage or scene (handoff 13).

### D-032: Versioned asset container (2026-10-05)
**Decision:** Binary files are an 8-byte header (magic `ENGA`, `u16` asset kind, `u16` per-kind version, little-endian) followed by a `postcard` body. Readers accept every version up to the current one and upgrade old bodies in the reader. Files from a newer build fail with `TooNew` instead of being misread. `postcard` 1.x (MIT/Apache) is the packed format, as the handoff allows.

### D-033: Mesh vertex format (2026-10-05)
**Decision:** 16-byte vertices: position `u16`x3 quantized within the mesh AABB (plus 2 bytes padding), normal `i8`x4 snorm, color RGBA8. Indices are `u16` (at most 65,536 vertices per mesh). Flat-shaded shapes duplicate vertices per face so each carries its face normal. The ocean grid shares vertices; it is displaced on the GPU and flat-shaded there. `Mesh::lods` exists but is unused (handoff 8). `Vertex` derives `bytemuck::Pod` (bytemuck: Zlib/MIT/Apache) for direct upload.
**Why:** Handoff section 13 asks for quantized positions, packed colors, and packed normals. This is half the size of an `f32` position + normal + color vertex. On a 50 m ship the quantization step is under 1 mm.
**Update:** Superseded for color by D-034: vertices store a ramp index plus 3 reserved bytes instead of RGBA.

### D-034: The retro look: material ramps and a TCS placeholder palette (2026-10-05)
**Decision:** Doom-style material ramps. Vertices store a ramp index (replacing the RGBA color in D-033; still 16 bytes). Per pixel: light level → step along the ramp (dithered rounding), then banded fog shown as an ordered-dither density between the lit color and the fog color. Every output is a palette index. Emissive ramps (lantern, fire) ignore lighting. The algorithm is specified in `crates/render-api/src/look.rs`, whose CPU functions are the reference that GPU shaders and a future software renderer must match.
`config/look.ron` holds an original 32-color placeholder palette for TCS and 11 ramps (sea, foam, sky, wood, canvas, iron, bone, lantern, fire, signal red, signal green). Colors are hex strings; ramps list palette colors brightest first, and `Look::new` rejects any mistake (unknown color, duplicate, empty ramp, bad dither size). Defaults: 4x4 Bayer, full dither strength, 4 fog bands.
**Why:** Every pixel is a deliberate color from the right material family, banding falls out of the ramp steps, and the CPU reference makes software/GPU parity testable.
**Approved by:** Wayne (color model and palette approach).
**Revisit:** Jerry's glow through fog (M5) may need emissive ramps to resist fog.

### D-035: Upscale rules and the render boundary (2026-10-05)
**Decision:** The frame shows at the largest integer scale that fits, centered and letterboxed; when the window is smaller than the frame, scale 1, cropped around the center. Internal resolution is clamped to 640x360. `RenderSnapshot` holds a camera (rotation, projection, world position for reference), camera-relative draw items (`Handle<Mesh>` plus `Mat4`), lighting (ambient plus one directional), fog (start, end, palette index), and a clear color; it is reused each frame. The `Renderer` trait exposes named render paths with live `set_path`, `set_look`, `set_internal_resolution`, and `render(snapshot, meshes)`. It is a first version, to be refined when `render-wgpu` implements it.

### D-036: Game structure changes in GDD 0.3 (2026-10-05)
**Decision (Wayne):** No money, economy, or upgrades. Progression is an endless sequence of deliveries; passing needs at least X packages intact, failing means retrying the same delivery. Difficulty rises from more dangerous routes, an aging ship that breaks down more, and more enemies; the ship, threat types, and night length stay the same. The game opens with a pre-rendered intro on shore and each delivery ends with a pre-rendered arrival video. No land is ever visible during play. Handoff milestone M8 is rewritten to match.
**Engine impact:** none on Phase 1. Later: a delivery/difficulty model in `tcs-sim`, and video playback (D-038).

### D-037: Raspberry Pi Zero stress target (2026-10-05)
**Decision (Wayne):** The original Pi Zero (2015) is a stress target standing in for thermal-throttled devices (handoff section 13). Starting numbers, to refine once the headless voyage runner exists (M2):
- **Tick:** the headless voyage runner holds a steady rate for a full voyage with zero dropped time: at least 30 Hz (average tick at most 16 ms, worst at most 33 ms on the Pi Zero), and 60 Hz if it can (average at most 8 ms). Updated by D-040.
- **Memory:** the headless runner's process stays at or under 64 MB resident.
- **Load:** from the end of the intro video to out at sea and controllable in at most 10 s on Pi Zero microSD storage, reading the same packed asset data the full game uses; later stages (details, enemies) may stream in afterwards.
**Implications:** the sim must be fast as plain single-threaded scalar code (no NEON, one core); `rayon`/the job interface must degrade to one thread; assets ship as a packed archive with few large reads; a CI job will cross-compile `tcs-sim` for `arm-unknown-linux-gnueabihf` (added with the next code PR). Rendering on the Pi Zero is not required (the wgpu GL backend needs OpenGL ES 3.0; the Pi Zero has 2.0).

### D-038: Video playback approach (2026-10-05, proposal, not yet decided)
**Proposal:** Play intro and arrival videos as engine-native, low-resolution, palette-indexed frame sequences (same 320x180 look, compressed per frame), instead of decoding a standard video codec. Tiny files, no codec dependency or licensing questions, cheap enough for a Pi Zero, and the look matches the game exactly.
**Decide at:** milestone M8, together with how the videos are produced.

### D-039: Atmosphere direction and palette follow-up (2026-10-05)
**Direction (Wayne):** dark overall; long view distance to an open horizon on clear nights; fog that varies with weather; storms visible on the horizon before they arrive, drawn with heavy LOD; the ship in a dark, spruce-like wood. Recorded in GDD 18.1 and section 10.
**Follow-up:** palette and ramp changes (darker sea and sky, a dark spruce ramp for the hull, fog colors per sea state) will be made once the greybox renders in 3D, so they can be judged in-game rather than from swatches. Fog distance and color become per-sea-state values in config.

### D-040: Tick rate fallback (2026-10-05)
**Decision (Wayne):** The sim runs at 60 Hz and falls back to 30 Hz live, automatically, with a setting to lock it to 60 or 30. In multiplayer the host's rate applies. All sim rates and tunables are in seconds; systems use `dt`; tests check that 30 and 60 Hz agree within a tolerance. Switching never resets state.
**Engine work (Phase 1):** `FixedTimestep` gains a live rate change; `engine-app` gains the fallback policy (drop after sustained lost time, rise after sustained headroom; thresholds in `config/app.ron`).

### D-041: Developer tools in normal play (2026-10-05)
**Decision (Wayne):** Developer tools cost essentially nothing in normal play or are compiled out. Inspector, counting allocator, and Tracy stay behind cargo features. The default log filter becomes quiet (`info`, no per-event input logging); a developer config enables `input=debug`.
**Fix needed:** `config/app.ron` currently enables input debug logging by default; corrected in the next code PR.

### D-042: Low-end fallback chain (2026-10-05)
**Decision (Wayne):** Never refuse to run for lack of a hardware feature. Startup picks the best working option: GPU via Vulkan/DX12/Metal, then GPU via OpenGL, then the CPU software renderer (Phase 2), plus reduced settings (30 Hz, shorter view distance, coarser ocean, fewer effects, reduced audio). Last resort: a **160x90 low-detail** internal resolution (exactly half of 320x180; same palette, banding, dither, integer scaling), allowed only as a fallback. A safe-mode launch option starts at the bottom of the chain.

### D-043: Host-authoritative, multiplayer-ready architecture (2026-10-05)
**Decision (Wayne):** Build host-authoritative from Phase 1, though multiplayer is not planned: player input becomes plain-data `PlayerCommand`s (player id, tick) applied by the sim, which is the only writer of game state; players are ordinary entities; sim randomness is seeded and stored in the sim; sim state is serializable; the host sets the tick rate. Single-player is a host with nobody connected; the headless voyage runner (M2) can act as a dedicated server. No networking code until it is actually needed.
**Rejected:** Deterministic lockstep (needs bit-identical math across ARM and x86, and breaks when one machine falls back to 30 Hz).

### D-044: Memory fallbacks (2026-10-05)
**Decision (Wayne):** Assets get a tier: **essential** or **evictable**. Under memory pressure the engine evicts evictable assets and reloads them on demand. The engine keeps a memory budget and evicts before hitting it, because Rust aborts on allocation failure (no recovery). At startup, if available memory cannot hold the essential tier plus a margin, the game refuses to launch with a clear message. Handoff section 15.
**When:** asset tiers and per-asset sizes as assets are added; the startup check and eviction policy once real asset sets exist (staged loading, M2 onward).

### D-045: Tick-rate governor details (2026-10-06)
**Decision:** Implements D-040. `FixedTimestep::set_tick_rate` changes the step live and keeps the interpolation position, so rendering doesn't jump. `TickRateGovernor` (pure, in `engine-core::time`) measures **sim load**, the share of real time spent computing ticks:
- At the normal rate, it falls back at the end of a 2 s window if load > 0.5, or immediately if the timestep dropped any time.
- At the fallback rate, it returns after a 10 s window if the load the normal rate *would* have (load x 60/30) is < 0.25 and nothing was dropped.
All thresholds and rates are in `config/app.ron` (`timestep.fallback`); `mode: Normal` / `Fallback` lock the rate. Rate changes are logged.
**Why sim load:** it measures what the fallback actually relieves. Slow rendering is handled by the renderer fallbacks (D-042); a frame so slow that time is dropped also triggers the fallback.
**Default logging is now quiet** (D-041): `filter: "info"`; developers use `RUST_LOG=info,input=debug`.
**Pi Zero CI** (D-037): a job builds `tcs-sim` for `arm-unknown-linux-gnueabihf` on every PR.
**Update:** Dropped time no longer triggers an immediate fallback; see D-055.

### D-046: GPU backend order and the driver crash guard (2026-10-06)
**Finding:** On the development machine (Intel UHD 630, driver 27.20.100.9664), the **Vulkan driver crashes the process** (access violation) while wgpu creates a device, with any limits. DX12 and OpenGL work. A crash inside a driver cannot be caught, so the fallback chain alone cannot protect against it.
**Decision:** (1) Backends are tried one at a time in a per-platform order: Windows DX12, Vulkan, GL; macOS Metal, GL; others Vulkan, GL. An explicit `render.gpu.backend` goes first, then the rest of the chain. (2) A **crash guard**: before creating a device, the engine writes `gpu_attempt.txt` (backend, adapter, driver) in the user data folder and removes it afterwards. A marker found at startup means the last run died there; that entry goes into `gpu_blocklist.txt` and is skipped from then on. Entries include the driver version, so a driver update gets a fresh try. Deleting the blocklist retries everything.
**Diagnostic:** `cargo run -p engine-presentation --example gpu_probe` tries each backend separately and prints what works.

### D-047: Presentation and the palette-indexed frame (2026-10-06)
**Decision:** Every renderer outputs a palette-indexed `R8Uint` frame at the internal resolution. `engine-presentation` owns GPU setup and the window surface, and a `Blitter` does palette lookup, integer nearest-neighbor scaling, and the black letterbox in one fullscreen pass (uniforms and `textureLoad` only, downlevel-safe). The surface prefers a non-sRGB format so palette bytes reach the screen unchanged; on an sRGB-only surface the palette is linearized first. The device is created with WebGL2-class downlevel limits, so wgpu itself rejects compute or storage buffers (CLAUDE.md rule 9).
**Verified:** on the UHD 630, DX12 and OpenGL both show the exact palette color in the window at 60 fps; GPU tests pass on both backends (`ENGINE_GPU_BACKEND=gl` selects GL for headless tests).
**Also:** if no GPU works at all, the game logs it and keeps running the sim unrendered (until `render-soft` exists). A missing `look.ron` falls back to a built-in grey look. Config files tolerate a UTF-8 byte-order mark (Windows editors add one). `Game::render(alpha)` became `Game::extract(alpha, &mut RenderSnapshot)` plus `Game::meshes()`. CI installs Mesa (lavapipe) on Linux so GPU tests run there; Windows CI uses WARP.

### D-048: Retro mesh path implementation (2026-10-06)
**Decision:** The retro path draws meshes straight from the 16-byte vertex: position as `Unorm16x4` (dequantized by folding the mesh bounds into the per-draw model matrix), normal as `Snorm8x4`, ramp as `Uint8x4`. Normals and ramps use flat interpolation (every vertex of a triangle carries the same values, so GL's last-vertex provoking rule doesn't matter). The look reaches the shader as an `R8Uint` ramp table (row per ramp: length, emissive flag, palette indices; ramps are capped at 30 colors, `MAX_RAMP_LEN`) and a uniform holding the Bayer table, dither strength, fog bands, fog, and lighting. Per-draw matrices use one uniform buffer with dynamic offsets that grows and is reused, so frames don't allocate after warm-up. Meshes upload on first use and their GPU copies are dropped when the asset is unloaded. Depth is `Depth32Float`, back faces culled.
**Spec change:** fog bands round with `floor(x + 0.5)` in both the CPU reference and the shader (WGSL `round` is half-to-even, Rust's is half-away-from-zero).
**Verified:** on the UHD 630, both DX12 and OpenGL match the CPU reference on all 57,600 pixels of a camera-facing plane spanning dithered ramp steps and all fog bands, and match the golden cube scene exactly. Golden images allow 1% differing pixels, since GPUs rasterize triangle edges differently; `UPDATE_GOLDEN=1` rewrites them after an intended change.
**Look-test scene:** `games/tcs/game/src/look_test.rs` with `config/look_test.ron` is a temporary scene for judging the look in 3D; the greybox replaces it (item 8). Known gap: the flat sea grid ends before the fog is complete, so the horizon shows an edge until the ocean and sky work (next PR).

### D-049: GPU memory: favor memory usage, first measurements (2026-10-06)
**Finding (Wayne noticed ~289 MB):** on the UHD 630 the look-test scene used 324 MB working set / 290 MB private on DX12, but only 80 MB / 19 MB on OpenGL, in both debug and release builds. Our own allocations are tiny; the difference is wgpu's default DX12 memory allocator reserving very large blocks (on an integrated GPU, video memory is system RAM).
**Decision:** request `wgpu::MemoryHints::MemoryUsage` when creating the device. DX12 dropped to **136 MB working set / 109 MB private** at the same 60 fps.
**Against the budgets (handoff 13):** GPU-path process working set 136 MB (DX12) and 80 MB (GL) vs. the 250 MB budget. Game-owned memory is not measured separately yet; that needs the counting allocator (Phase 1 acceptance).

### D-050: Wave function and sea states (2026-10-06)
**Decision:** The sea surface is a sum of up to 4 directional sine waves (`engine_core::waves`): height = sum of `a * sin(k * (d . p) - k * c * t + phi)`, with amplitude, wavelength, direction (degrees, counter-clockwise from +X toward +Z), phase speed, and phase offset per wave. Height only (no horizontal Gerstner displacement), so the sim can query exact heights at any point. It lives in `engine-core` so both `tcs-sim` (which may only depend on core) and the renderer use the one definition. For the GPU, per-wave phases at the grid origin and current time are folded on the CPU in `f64` (`WaveSet::gpu_params`), so the shader adds only small local offsets: precision holds 10,000 km out and hours in (tested).
**Sea states** are named wave sets plus fog distances in `config/sea_states.ron` (Calm, Moderate, Storm; speeds from deep-water physics). The sim owns the current state; the game copies the sim's waves into the snapshot, so there is one parameter source.
**Tests:** golden heights (each checked by hand), exact peak and trough positions, travel speed, the GPU split far from the origin, 30 vs 60 Hz sea height in the sim, and a GPU test that turns the rendered water's depth buffer back into world points and checks them against the sim's heights (worst error 6.7 mm on the UHD 630; skipped where depth can't be read back, e.g. OpenGL).

### D-051: Water rendering (2026-10-06)
**Decision:** One water grid (`engine_assets::mesh::water_grid`): fine cells near the center, then cells growing geometrically to the horizon (default 48 x 2 m cells each side, then 40 cells growing by 1.12: about 1.7 km and 31,000 vertices). The renderer centers it on `Water::center`, snapped to the fine cell size so it doesn't swim. Wave height fades out between 150 and 600 m so coarse distant cells don't shimmer. Facet normals come from screen-space derivatives (flat per triangle). Water shares the look code with meshes: `look.wgsl` (frame data, Bayer, `shade()`) is prepended to `mesh.wgsl` and `water.wgsl`. Grid detail and fade distances are in `config/app.ron` (`render.water`); a coarser grid is a low-end fallback.

### D-052: Darker sea (2026-10-06)
**Decision (Wayne):** The sea ramp now runs `27405a, 1d2b3f, 141a26, 0b0c10` (was starting at the brighter `4a7a8c`), and the look-test moonlight is dimmer (ambient 0.15, moon 0.6). Only wave faces turned toward the moon catch light. Further palette tuning continues in-game (D-039).

### D-053: Sky and stars (2026-10-06)
**Decision (Wayne asked for stars):** The sky is a fullscreen pass drawn first, behind everything. Each pixel's elevation picks a step along the sky ramp through the shared look algorithm (light = 1 - elevation / gradient, fog = haze), so the CPU reference covers it: `Look::shade(sky, sky_light(elevation, gradient), haze, ...)`. Stars are single-pixel points at infinity, placed by a seeded generator in `render-api` (`generate_stars`, so every renderer gets the same sky). Each star has a base brightness step on the `stars` ramp and twinkles one step dimmer and back (stepped, never faded). Haze hides stars with the same banded dither as fog; `visibility` hides a consistent subset. Sea states set `sky_haze` and `star_visibility` (Calm 0 / 1.0, Moderate 0.25 / 0.5, Storm 0.75 / 0); star count, seed, gradient, and twinkle rate are scene config. The sky ramp now starts darker (`1d2b3f, 141a26, 0b0c10`); a `stars` ramp was appended to `look.ron` (appending keeps existing ramp ids).
**Cost:** one fullscreen pass plus about 450 points.
**Verified:** sky pixels match the CPU reference (6 of 57,600 differ, at band edges from float rounding in `asin`); stars show at full visibility, fewer at 0.3, none at 0. Same on DX12 and OpenGL.
**Shader note:** `look.wgsl` now has `shade_lit(ramp, light, fog, frag)`, the exact GPU twin of the CPU `Look::shade`; `shade()` (meshes, water) computes light and fog and calls it.

### D-054: Second render path and live switching (2026-10-06)
**Decision:** The wgpu renderer has two paths: **"retro"** (default; the TCS look, palette-indexed at the internal resolution) and **"forward"** (full window resolution, smooth light and fog, smooth sky gradient, each ramp's brightest color as albedo, no stars; deliberately plain). Only the active path exists. `set_path` builds the new path from CPU-side data (look, water settings, internal and output sizes) and drops the old one, freeing its GPU memory; GPU mesh copies are shared and kept. Presentation takes a `Frame`: `Indexed` (palette lookup + integer upscale) or `Color` (shown 1:1). The `Renderer` trait gained `set_output_size`. Shared shader and Rust pieces: `waves.wgsl` (both paths draw the same sea), `common.rs` (depth target, per-draw uniforms, mesh pipeline). **F2** cycles render paths live (developer key; the inspector gets a control in item 7).
**Verified:** a GPU test renders retro, switches to forward and back: the retro frame is pixel-identical, mesh uploads survive, the snapshot is never touched. The forward path shows 95 distinct colors in a fogged scene (vs. the 32-color palette). In the window, F2 switches both ways at 60 fps.
**Cost of a switch:** building the new path's pipelines takes a noticeable moment the first time in a debug build (about 0.7 to 0.9 s on the UHD 630). The app excludes that time from the game clock.

### D-055: Tick-rate governor ignores single stalls (2026-10-06)
**Problem (found by the live-switch test):** D-045's governor fell back to 30 Hz the moment any frame dropped time, so one render-path switch (a ~0.9 s hitch) dropped the game to 30 Hz until a 10 s calm window passed.
**Decision:** dropped time is counted per frame within the governor's window; the governor falls back only if at least `min_dropped_frames` (default 2) frames in one window dropped time, or sim load is too high. A genuinely slow device drops time every frame and still falls back. The app also restarts its frame clock after stalls it causes itself (render path switches), so they produce no catch-up ticks. Verified: switching paths live stays at 60 ticks/s in debug and release.

### D-056: Inspector approach (2026-10-06)
**Decision (Wayne):** For item 7:
- **Scene content:** the look-test scene moves into an `engine-ecs` `World` (ship root, one child per part, a camera entity), so the inspector has real, live entities now; the greybox (item 8) builds on that World.
- **Input:** `engine-platform` gets a raw window-event pass-through behind an `inspector` feature, used only by `engine-inspector` with `egui-winit`. winit types still don't reach any other crate.
- **Edits:** the inspector writes component values straight into the World. This is a developer-only exception to D-043 (the sim as the only writer), compiled only with the inspector feature. A host-authoritative "debug command" path can come later if multiplayer ever happens.
- **Build flag:** a default-on `dev-tools` feature on the game includes the inspector and the counting allocator; shipping builds use `--no-default-features`, and CI checks that build. **F1** toggles the inspector.
**Versions:** `egui` / `egui-wgpu` / `egui-winit` 0.36.2 (MIT OR Apache-2.0) match our `wgpu` 30 and `winit` 0.30.13 exactly.

### D-057: Reflecting handles; render interpolation of entities (2026-10-06)
**Decision:** `Handle<T>` reflects as an **opaque value** (`#[reflect(opaque)]`: shown by its `Debug` text, cloned whole), so components can hold asset handles and stay inspectable. `engine-core` now depends on `bevy_reflect` (no GPU or platform code; D-025's glam pin already matches), and asset types derive `TypePath` (`Mesh` does).
`engine-scene` adds `Name` (a label for the scene tree) and `PreviousGlobalTransform` with `record_previous_transforms` (call at the start of each tick) and `GlobalTransform::interpolate_from(previous, alpha)`. Rendering draws entities `alpha` of the way from the previous tick to the latest (one tick of latency), which keeps motion smooth at 30 Hz. Sea and sky time use the same moment (`elapsed - (1 - alpha) * dt`), so a floating ship will not drift a tick off its waves.
**Look-test port:** `MeshInstance`, `Roll`, and `Lens` are components in `tcs-game` for now. When the testbed (item 9) needs to draw meshes too, `MeshInstance` and the extraction loop move into the engine.
**Open for item 8:** `tcs-sim` may depend only on `engine-core` and `engine-ecs`, so it cannot use `engine-scene` transforms. The greybox's ship motion and player positions are sim state (D-043); either `tcs-sim` is allowed `engine-scene` (it is headless-safe) or the sim keeps its own pose types and the game mirrors them into the scene. To decide with Wayne when item 8 starts.

### D-058: The inspector (2026-10-06)
**Decision:** `engine-inspector` is built on `egui` 0.36 with `egui-winit` (input) and `egui-wgpu` (drawing). It shows two windows: **Performance** (fps, frame and tick times, sim rate, dropped time, entity count, a 4-second frame-time graph, the GPU, and a live render-path selector) and **Scene** (the entity tree from `Parent`/`Children`, labeled by `Name`, and the selected entity's components).
- **Component editing** is driven by reflection: numbers, booleans, strings, `Vec2`/`Vec3`/`DVec3`, and `Quat` (as yaw/pitch/roll in degrees) get widgets; structs, tuples, and lists recurse; opaque values (such as handles) and enums show as text. `Parent`, `Children`, `GlobalTransform`, and `PreviousGlobalTransform` are read-only: the hierarchy changes only through `engine_scene` functions, and the globals are recomputed every tick.
- **Wiring:** `engine-platform`'s `raw-events` feature adds `PlatformApp::raw_window_event` and `Platform::raw_window` and re-exports `winit`. A consumed key or button *press* (or wheel turn) never becomes an `InputEvent`; releases always do, so keys can't stick. `engine-presentation` gains an `Overlay` trait that `Presenter::present` draws after the blit at window resolution, so presentation does not know about egui. `engine-app`'s `inspector` feature owns the `Inspector`; `Game::world()` hands it the game's `World`. **F1** toggles it. Opening it stalls a few hundred milliseconds in a debug build (GPU setup, font upload), so the app restarts its frame clock after that frame, like a render-path switch (D-055).
- **Builds:** `tcs-game`'s default `dev-tools` feature turns it on. Shipping builds use `--no-default-features`; CI lints that build and fails if `egui` or `engine-inspector` appears in its dependency tree.
- **Licenses (Wayne):** egui's default fonts (`epaint_default_fonts`: OFL-1.1, Ubuntu-font-1.0) and its clipboard support (`arboard`, `clipboard-win`: BSL-1.0) are not on our license list, so both features are off. The inspector embeds **ProggyClean** (MIT, Tristan Grimmer; `crates/inspector/fonts/`, from github.com/bluescan/proggyfonts, `ProggyOriginal/ProggyClean.ttf`, commit `26a451f`) at its native 13 px. ProggyVector was rejected because it derives from Bitstream Vera. Roboto Mono was rejected because it is now OFL. No copy and paste in the inspector.
**Verified:** on the UHD 630, both DX12 and OpenGL run at 60 fps with the inspector open. The render path switches live from the panel, and component edits apply live. Opening the inspector adds 0 ms of dropped time. A headless test runs the full UI over a scene, with every component kind going through the editor.

### D-059: Counting allocator and memory measurement (2026-10-06)
**Decision:** `engine_core::memory` counts game-owned memory by the handoff's budget categories (meshes, textures, audio, render, sim, other) plus **tools** (the inspector; not game-owned). Code marks what it allocates for with `memory::scope(Category::…)` (a guard; nests; per thread). Untagged allocations count as **other**. The app tags sim ticks as sim and graphics setup, rendering, and path switches as render; the inspector tags itself as tools; TCS tags its setup as sim and its meshes as meshes.
- **`CountingAllocator`** (feature `alloc-stats`) wraps the system allocator. Each block gets a small header (`max(align, 8)` bytes) holding its category, so a free credits the category it was *allocated* in, on any thread. Counted sizes are the requested sizes, not including headers. This is the counting allocator D-009 anticipated: `crates/core/src/memory/counting.rs` allows `unsafe_code` locally and documents the safety argument, and CI runs its test under Miri with Tree Borrows. (Stacked Borrows flags reading the header just before the caller's pointer, because that pointer is retagged for its own bytes only; Tree Borrows, the newer model, permits this `container_of`-style access.) The game binary installs it only with `dev-tools` (on by default), so shipping builds use the plain system allocator and pay nothing.
- **Process memory** (working set and committed, as the OS reports them) comes from `engine_platform::memory`, using the `memory-stats` crate (MIT/Apache; one small OS call; adds a second `windows-sys` version). It is sampled once a second with the timing report, and the `timing` log line now includes `working_set_mb` and `game_owned_mb`.
- **Inspector Memory window:** current, peak, budget, and allocations per second for each category; game-owned total against 64 MiB; process working set against 250 MB.
- **No per-frame allocations, tested:** with the real counting allocator, 240 ticks plus extractions of the look-test scene allocate nothing after warm-up (a test, verified to fail on a single injected allocation). Live, the sim category shows 0 allocations per second.

**Measured (Intel UHD 630, release build, look-test scene, handoff section 13):**

| Moment | DX12 working set | OpenGL working set | Game-owned |
|---|---|---|---|
| Startup | 144.7 MB | 83.4 MB | 1.2 MB |
| After switching to the forward path | 163.4 MB | 93.2 MB | 1.1 MB |
| After switching back to retro | 163.8 MB | 92.8 MB | 1.2 MB |

All within budget: 250 MB process (GPU path) and 64 MB game-owned (also under the 16 MB "engine alone" target). After a path switch the driver keeps 10 to 20 MB it doesn't return. **Render-category churn:** about 170 allocations per frame (about 10,000 per second), almost all inside wgpu (command encoders, passes, views); our extraction allocates nothing. That is within the rule (which covers the sim and extraction), but it is recorded here to revisit if it ever shows in a profile. The inspector itself makes about 30,000 allocations per second while open (tools; excluded).

### D-060: Launcher script (2026-10-06)
**Decision (Wayne asked for a way to launch the game):** `run.cmd` at the repo root builds if needed and starts TCS: double-click it, or run `run` (optimized, with developer tools), `run debug`, or `run ship` (no developer tools). On failure it pauses and points to the logs folder. `.gitattributes` checks out `*.cmd` with CRLF, because cmd.exe misreads some LF-only batch files.

### D-061: No debug info for dependencies in dev builds (2026-10-06)
**Problem (Wayne noticed ~26 GB of disk gone):** `target/` had grown to 14 GB (debug 12.7 GB: one compiled copy of wgpu, egui, winit, and the rest per feature combination, with full debug info, plus 4.2 GB of incremental caches). The Windows page file also grew to 5.7 GB while compiling on 8 GB of RAM.
**Decision (Wayne):** `cargo clean`, and `debug = false` for dependencies in the dev profile (`[profile.dev.package."*"]`). Our own crates keep full debug info, so stepping through engine and game code is unchanged; we rarely debug inside wgpu or egui. After the change, a full `cargo test --workspace` plus the game build takes 1.8 GB.
**Note:** building several feature combinations (default, all features, no default features) multiplies `target/`. When disk runs low, `cargo clean` is always safe; the next build just takes a few minutes.

### D-062: The sim owns an ECS world; ship motion (2026-10-06)
**Decision (Wayne):** `tcs-sim` may depend on `engine-scene` as well as `engine-core` and `engine-ecs`. All three are headless, so the Pi Zero and headless-test rules still hold. `tools/check-deps.sh` and the handoff (section 4) are updated. The sim keeps its state in an ECS `World` with real transforms, so in item 8c the player can be a child of the ship and walk a rolling deck in ship-local space with no special math.
- **Commands:** `Sim::push_command(Command)` queues plain-data requests, applied in order at the start of the next tick. The first is `SetSeaState(name)`; keys **1**, **2**, **3** pick the first three states in `config/sea_states.ron`. Player commands join in item 8c. The queue is swapped out while applying, so it doesn't allocate after warm-up.
- **Ship motion** (`tcs_sim::ship`): each tick the sea is sampled at bow, stern, port, and starboard (36 m and 10 m apart by default). The average gives the target height; the differences give pitch and roll. The ship eases toward them exponentially (`heave_response_secs` 1.0, `tilt_response_secs` 1.5), the same curve at any tick rate. `ShipMotion` also keeps pitch and roll rates for stumbles (8c). Ship space: +Y up, bow toward -Z, starboard toward +X, origin at the waterline; `heading_degrees` turns the ship (0 toward -Z, 90 toward -X). The tunables are `config/ship.ron` and also a component on the ship, so they are live-editable in the inspector.
- **Starting values** (shipped sea states, one minute after settling): Calm ±1.3° roll, ±0.3° pitch, 0.14 m heave; Moderate ±4.2° roll, ±1.2° pitch, 1.0 m heave; Storm ±9.9° roll, ±2.2° pitch, 3.4 m heave. To be tuned by feel once you can walk the deck (8c/8d).
- **Sea-state switches are instant;** the ship's easing softens the jump. Gradual weather changes come with the storm system (Phase 3).
- **Two worlds, both inspectable:** `Game::world()` became `Game::worlds()`, a list of named worlds. The inspector's Scene window gets a tab per world: "sim" (game state) and "scene" (presentation: the camera and visual meshes, which copy the sim ship's pose each tick). Meshes stay out of the sim.

### D-063: The greybox ship layout (2026-10-06)
**Decision (Wayne approved the layout):** the ship is data in `config/ship.ron` (`layout`), in ship space, with the hull 40 m x 10 m:
- **Quarterdeck** (floor y = 5) at the stern with the **bridge** cabin (door forward, wheel inside).
- **Main deck** (floor y = 2), open, with two 2 m hatches (forward and aft).
- **Lower deck** (floor y = -1.8): **cargo hold** forward and **boiler room** aft, with a bulkhead and door between them, and a store behind the boiler room.
- **Three ladders:** main deck to quarterdeck (on the quarterdeck's front face), and one down each hatch. Each reaches a meter above the upper floor so you can climb out.
- **Markers** `bridge`, `boiler_room`, and `cargo_hold` for timing walks (8d). The bridge-to-boiler-room route is about 14 m of walking plus two ladders.

The layout has three lists: **solids** (axis-aligned boxes you stand on and bump into; the game draws the same boxes, with a look-ramp material per box), **ladders** (climbable volumes, drawn as rails and rungs), and **markers** (named floor points). The sim validates it (`ShipLayout::geometry`, which names any inverted box) and keeps `ShipGeometry` (solids and ladders) on the ship entity for collision in 8c. Markers are named child entities of the ship. Tests check that every marker stands on a floor with headroom and that every ladder starts on a floor.
**Engine addition:** `MeshBuilder::add_box` puts several boxes in one mesh (ladders). `cuboid` is built on it, and the golden images are unchanged.
**Why boxes:** the handoff asks for boxes and capsule-vs-box collision in Phase 1, and the layout must be easy to rearrange while tuning by feel. A pointed bow, stairs, and real models come later.

### D-064: The player controller (2026-10-06)
**Decision:** players walk the ship in ship space (handoff section 10), sim-side in `tcs_sim::player`:
- **Entity:** the player is an ordinary entity (`Player { id }`), a child of the ship, with `PlayerInput`, `PlayerState`, and its tunables `PlayerConfig` (`config/player.ron`; also a component, so live-editable). It spawns at the layout marker `spawn_marker` (default the bridge); an unknown marker is a startup error.
- **Commands:** each tick the game pushes `Command::Player(PlayerCommand)`: player id, tick, movement (strafe, forward), run, and look (yaw and pitch, ship space). The sim never reads a device.
- **Collision:** the body is a vertical capsule (radius 0.3 m, height 1.75 m). It is collided exactly against the layout's boxes (the closest points between its core segment and each box) and pushed out the short way. Movement is split into steps of at most 0.1 m so nothing tunnels. Ledges up to 0.3 m are stepped onto.
- **Walking:** velocity eases toward the wished velocity at 25 m/s² (4 m/s² in the air). Starting speeds: walk 3.0 m/s, run 5.5 m/s.
- **Ladders:** standing in a ladder volume below its top 1 m climbs instead: forward climbs up, back climbs down, forward while looking down (past 25°) climbs down; gravity is off on a ladder. In the top 1 m you walk, so pressing forward at the top steps onto the deck. Climbing speed 2.2 m/s.
- **Deck tilt:** a share of gravity's sideways pull along the tilted deck drifts a standing player (`tilt_drift_secs` 0.3: about 0.5 m/s at a 10° roll).
- **Stumbles:** when the ship pitches or rolls faster than 9°/s (storms only, with the shipped sea states), a standing player is shoved 1.5 m/s roughly downhill (±40°, from the seeded sim RNG) with 20% control for 0.5 s, at most every 2 s. `PlayerState::comfort` scales the shove; 8d connects it to the comfort setting.
- **Randomness:** `SimRng` (SplitMix64) lives in the sim, seeded by the host through `SimConfig::seed` (TCS picks a new seed each run).
- **Client:** `tcs-game` turns WASD or the left stick, Shift or the left stick click (run), mouse motion (applied per frame, D-023), and the right stick into look angles and commands (`config/view.ron`: sensitivity, invert, deadzone, eye height, FOV). The camera sits at eye height and follows `camera_tilt` (0.5) of the ship's pitch and roll; 8d scales that by comfort and adds head bob.
- **Mouse capture:** `Platform::set_cursor_captured` (locked where supported, else confined, and hidden). The app captures the mouse when the game asks (`Game::wants_cursor_capture`), the window has focus, and the inspector is closed. **Escape** releases it and a click captures it again. `Game::cursor_captured` tells the game, so mouse look only applies while captured.
- **F3** toggles the fixed overview camera, which also shows the player as a red box.
**Tests:** walking speeds, yaw, walls at the capsule radius, steps vs. crates, ladders up and down and out at the top, drift, stumbles scaled by comfort, penetration directions, 30 vs 60 Hz. Against the real layout: spawning on the bridge, climbing to the quarterdeck, climbing out of the boiler room, riding out a storm on deck, and 30 vs 60 Hz. No allocations across ticks with player commands plus extraction.

### D-065: Comfort, head bob, trip timing, and the Game readouts (2026-10-06)
**Decision:** the last greybox pieces (handoff section 10):
- **Comfort** (GDD 19) is a client setting, `comfort` in `config/view.ron` (0 to 1, default 1). It scales the camera's tilt with the ship (`camera_tilt` × comfort; at 0 the view stays level with the horizon), head bob, and stumbles. Stumbles are sim-side, so the game sends `Command::SetPlayerComfort` whenever the value changes: it is that player's own accessibility choice, applied host-side. The deck-tilt drift is movement, not a view effect, so comfort doesn't scale it (GDD 19 lists tilt, bob, and stumbles). Until an options menu exists, **[** and **]** step comfort by 25%.
- **Head bob** is presentation only: a phase that advances with distance walked on the deck (`bob_stride` 1.5 m per two steps), rising up to `bob_height` (4 cm) per step. It fades with speed and stops on ladders and in the air. It is interpolated between ticks and scaled by comfort.
- **Live view settings:** `ViewConfig` is a component on a "view" entity in the scene world, so sensitivity, eye height, FOV, tilt, comfort, and bob are all editable in the inspector while playing.
- **Trip timer** (`tcs_sim::traversal`): each player has a `TraversalTimer`. Leaving a layout marker starts a trip; reaching a different marker (within 1.5 m, same deck) records it in sim seconds and logs `trip timed from=… to=… seconds=…`.
- **Game readouts:** `Game::debug_lines` lets a game add (label, value) lines to an inspector **Game** window (only while the inspector is open; tools memory). TCS shows the sea state, comfort, player speed and state (on deck, on a ladder, in the air, stumbling), walk and run speeds (edit them in sim › player › `PlayerConfig`), the running trip, and the last trip. Together with the Performance window this is the handoff's debug overlay.
**Baseline for feel question 4:** a scripted walk of the real route (bridge, door, quarterdeck ladder down, around the aft hatch, hatch ladder down, boiler room) is a test, so the route stays walkable. At the default speeds (walk 3.0 m/s, ladders 2.2 m/s) it takes **about 16 s**, twice the ~8 s target (handoff section 14). The scripted walker stops at each waypoint, so a person is a bit quicker, and running brings it toward 10 s. Left for Wayne to tune by feel (speeds live in the inspector, or ship size in `ship.ron`) rather than guessed here.
**Open design question:** there is no fall damage, so dropping straight down a hatch is faster than its ladder. Whether that is fine, or hatches need covers, damage, or a slowdown, is a GDD question (travel time is a strategic cost, GDD 6.6).

### D-066: The testbed (2026-10-06)
**Decision:** `games/testbed` (package and binary `testbed`) is the small second project on the engine (handoff section 1, rule 2; Phase 1 item 9). It has a different shape from TCS on purpose: a daytime scene in its own look (`games/testbed/config/look.ron`) where blocks orbit a pillar and spin, one carries a moon (a child entity), and the camera circles. Game logic is plain ECS systems in the binary, with no separate sim crate. It starts on the **forward** path, and F1 and F2 work as in TCS. `tools/check-deps.sh` fails if it ever depends on a `tcs-*` crate. Run it with `run testbed` or `cargo run -p testbed`.
**What it made general in the engine:**
- **Per-game config folders** (D-022 revisited): `AppInfo::config_dir` is the game's config folder during development (`config` for TCS, `games/testbed/config` for the testbed). Shipped builds read `config` next to the executable.
- **Starting render path:** `render.path` in `app.ron` (default "retro").
- **Mesh extraction in the engine** (D-057's plan): `MeshInstance`, a `Hidden` marker, and `extract_meshes(world, alpha, eye, snapshot)` moved from `tcs-game` into `engine-render-api`. That crate stays GPU-free, now depending on `engine-ecs` and `engine-scene`. Entities with a `PreviousGlobalTransform` draw interpolated, others where they are. TCS hides the player's body box in first person with `Hidden`.
**Verified:** the testbed's configs are valid, its motion matches at 30 and 60 Hz (tests). In the window it runs at 60 fps on the forward path, and F2 switches to the retro path in the testbed's own palette. Game-owned memory is 1.2 MB.

### D-067: Sim snapshots and joining players (2026-10-06)
**Decision (Wayne: build it in Phase 1):** handoff section 16's "serializable state" rule is now implemented and tested, closing the main gap for adding multiplayer later.
- **Engine (`engine-ecs`):** `World::snapshot` / `World::restore`. A `WorldSnapshot` holds the entity allocator's state (`engine_core::AllocatorState`), so entity ids, and the ids handed out next, come back exactly. Components that hold entities (`Parent`, `Children`) stay valid. Every component is written through reflection as RON text, sorted by type, so the same world always saves the same text. Restoring finds each type by name through `ReflectEcsComponent` type data, registered with every component type (`World::register_component` registers one up front). Everything is read and checked before the world changes. Resources are not saved: state that must survive lives in components.
- **Sim:** `Sim::snapshot` / `Sim::restore` with `SimSnapshot` (tick count, sim time, current sea state by name, RNG state, the ship entity, and the world). It is serde, so it can go to RON or any other format. Restoring needs a sim built from the same configuration, and it clears queued commands (input, not state). `Sim::new` registers every sim component type.
- **Players join and leave by command:** `Command::AddPlayer { player }` (spawned at the spawn marker; ignored if already playing) and `Command::RemovePlayer { player }`. The host is player 0, spawned at startup; single-player is the host alone. Player entities are named "player {id}".
**Proof:** a test saves a sim mid-storm (stumbles use the RNG), writes it to text and back, restores it into a sim built with a different seed, and runs both for 10 more seconds with the same input. Positions, ship pose, player state, and a second snapshot match **exactly**. Another test adds a second player, moves only that player, and removes them.
**Multiplayer readiness now:** commands for all input, the sim as the only writer, players as ordinary entities with ids, joining and leaving by command, seeded RNG in the sim, a host-chosen tick rate, and full state snapshots. Still for later, only when needed: the network transport, sending snapshots or deltas to clients, client interpolation (the same as render interpolation), and per-player cameras on the client (the game reads player 0 today).

### D-068: Greybox feedback and design follow-ups (2026-10-06)
**Decisions (Wayne), recorded in GDD 0.5:**
- **Feel question 4 answered:** the walking pace as built feels right (walk 3.0 m/s, run 5.5 m/s, ladders 2.2 m/s; bridge to boiler room about 16 s at a walk). The defaults stay; the handoff's 8 s estimate is superseded.
- **Hatch covers later** (a later milestone, possibly Phase 2): for now an open hatch can be dropped through as a shortcut.
- **Fog is independent of storms** (GDD 10, 18.1): a calm night can be foggy and a rough one clear. **Engine impact:** `config/sea_states.ron` currently bundles fog distances, sky haze, and star visibility into each sea state. When the weather system is built (Phase 3), visibility becomes a separate state (clear to thick fog) that combines with any sea state. No change now.
- **Meteor showers** (GDD 18.1): an occasional event on clear nights, a few single-pixel streaks at a time in palette colors, stepped like the stars. Built in Phase 3 with the weather work: the sim decides when (seeded), and the retro path draws them in the existing stars pass, so they cost essentially nothing.
**Also:** handoff section 10's "hot reload if practical" was met differently: every tunable (ship motion, player, view) is live-editable in the inspector, which covers tuning by feel. File hot reload is not planned unless that proves insufficient.
**Phase 1 acceptance still open:** feel questions 1 to 3 (does the look read as intentional, does walking the tilting ship feel good and comfortable, does shimmer on moving edges bother you), and measuring GPU time per frame against the 4 ms budget. wgpu timestamp queries aren't available on the OpenGL path, so this would be measured with an external GPU profiler, or with timestamps on DX12 only.

### D-069: Keeping the sea out of the ship (2026-10-07)
**Problem (Wayne):** the sea surface showed inside the lower deck. The waterline is y = 0 and the lower deck floor is at y = -1.8, so the water plane ran straight through the hold and boiler room, looking flooded and clipping through things.
**Decision:** `Water` in the render snapshot gains an optional **dry box** (`DryBox`: world center, rotation, half size). Both render paths' water shaders skip any water pixel inside it: one matrix in the water uniform takes camera-relative positions into the box's space. The discard comes after the facet-normal derivatives (which need every pixel) and is allowed on the downlevel and OpenGL path. TCS sets the box from `dry_area` in `config/ship.ron` (the hull's outer footprint, from below the keel to above the bridge), moved with the visual ship's interpolated pose each frame. Outside the hull the sea is unchanged and meets the hull walls flush. The sim ignores `dry_area` (presentation only, like materials).
**Verified:** a GPU test looks straight down at the sea with a dry box below the camera. On both paths the middle has no water and the edges do (DX12; on OpenGL the shader runs but depth can't be read back, so the check is skipped). In the game, the cargo hold in a storm is dry, and from outside the sea still meets the hull.
**Later:** a single box suits the boxy greybox hull. A shaped hull may need a hull-shaped dry mesh drawn into the depth or stencil buffer instead. Water coming aboard (waves over the deck, leaks) would be its own effect, not the sea surface.

### D-070: Phase 1 feel test results; clouds (2026-10-07)
**Feel test (Wayne), handoff section 10 and GDD 22.2, all four answered:**
1. The low-resolution palette and dither read as intentional.
2. Walking and running on the tilting ship feel good. Stumbles feel like the character actually stumbling, the intended effect, not like accidental physics sliding.
3. Shimmer on moving edges is not bad; no change needed.
4. The walking pace is right as built (D-068).
**GPU time per frame** (budget 4 ms on the UHD 630) is **not measured yet**: Wayne can't measure it right now. Recorded as an open item, not a miss. Every other Phase 1 budget is measured (D-049, D-059). Ways to measure later: wgpu timestamp queries on DX12 or Vulkan (not available on the OpenGL path), or an external GPU profiler (PIX, Intel GPA).
**Clouds (Wayne, GDD 18.1), a planned sky feature (Phase 3, with weather):** blocky like Minecraft's clouds, but with depth: thicker in the middle and thinning toward the edges, like real clouds. Starting technical interpretation, to confirm when built: seeded low-poly box meshes in palette ramps (no textures or smooth shading, so the retro rules hold), drifting, lit faintly by the moon, hiding the stars and meteor showers behind them, heavier and lower in storms, with distant storm clouds drawn at low LOD. No change now.
**Meteor showers** were already recorded (GDD 0.5, D-068); GDD 0.6 now also lists them, independent fog, clouds, and hatch covers as milestone 8 in GDD 22.4.

### D-071: Phase 1 complete (2026-10-07)
**GPU and CPU frame budgets, measured** (Wayne chose temporary timers to avoid downloads). Timestamp queries around each render pass and a main-thread timer were added on a scratch branch (`scratch/gpu-timing`, local only, not merged), used once, and left out of the engine. Release build, Intel UHD 630, DX12, 1280x720 window, 320x180 internal resolution, Storm sea, about 120 frames per sample:

| Scenario | Scene render | Upscale blit | GPU total |
|---|---|---|---|
| First person on deck, retro | 0.62 ms | 1.16 ms | about 1.8 ms |
| Overview (most sea on screen), retro | 0.73 ms | 1.15 ms | about 1.9 ms (p95 about 2.0) |
| Overview, forward path (comparison) | 2.52 ms | 1.04 ms | about 3.6 ms |

- **GPU time per frame (retro path) is about 1.9 ms against the 4 ms budget.** OpenGL can't measure GPU time from inside wgpu (no timestamp queries); it runs the same shaders at 60 fps.
- **The upscale blit costs more than the scene.** It runs once per window pixel (palette lookup and integer upscale), so it grows with window size: about 2.6 ms projected at 1920x1080, about 3.3 ms total, still within budget. If larger windows or weaker GPUs push it over, the blit is the place to optimize (for example, expanding the palette once at the internal resolution and then scaling a color texture).
- **Main-thread CPU time per frame** (ticks, inspector closed, extraction, and command recording, up to presenting): DX12 about 2.7 ms average (max 5.2 ms; this includes the scratch timers' own GPU waits, so it is an upper bound), OpenGL about 3.5 ms average (max 5.5 ms). **Budget 8 ms: met.**
- Sim tick about 0.03 ms in release (budget 1 ms). Game-owned memory 1.3 MB (budget 64 MB). Process working set 145 to 168 MB on DX12 and 83 to 93 MB on OpenGL (budget 250 MB) (D-059).

**Phase 1 acceptance (handoff section 9), all met:**
1. The greybox answers the four feel questions (D-070).
2. Render paths switch live from the inspector without restarting, with no state loss (D-054, D-058; a GPU test checks the round trip).
3. `render-api`, `ecs`, `scene`, `assets`, `core`, and `tcs-sim` build with no GPU or platform dependencies (`tools/check-deps.sh` in CI), and `tcs-sim` tests pass headless, including the Pi Zero build in CI.
4. A steady 60 fps at default settings, with the retro path on OpenGL (D-049, D-059).
5. Performance and memory budgets measured and reported (D-049, D-059, this entry), with no misses.
6. Golden-image tests exist for the retro path (D-048).
7. The testbed builds and runs on the same engine crates with no TCS dependencies (D-066).
8. The sim behaves the same at 30 and 60 ticks per second (tests for the sea, ship motion, player, and testbed), and the live fallback works (D-045, D-055).
9. Player movement goes through player commands, with the sim as the only writer (D-064), plus serializable sim state (D-067).
10. No smooth gradients or high-resolution game UI in the retro path output (the inspector is developer tooling and exempt).

**Phase 1 is complete.** Next is Phase 2 (handoff section 9): `render-soft` (the CPU software rasterizer for the retro path), audio, and a physics upgrade as TCS needs it. Not started.

---

## Phase 2

### D-072: Phase 2 plan and scope (2026-10-07)
**Decisions (Wayne):**
- **Order:** `render-soft` first, then audio. The **rapier physics upgrade is deferred** until a system actually needs it: capsule-vs-box collision in ship space covers the greybox, and nothing in TCS needs more yet (skeletons, cargo, and weapons are Phase 3). Revisit when the first Phase 3 system needs dynamic bodies or shapes other than boxes.
- **Showing a CPU-rendered frame:** two ways. Without a usable GPU, a new CPU presenter built on `softbuffer` (MIT/Apache-2.0) does the palette lookup, integer upscale, and letterbox on the CPU and writes straight to the window. When a GPU exists, the software renderer's frame is uploaded into the existing wgpu presenter and drawn by the same blit, so live switching works and the inspector still draws on top.
- **Reaching the software renderer:** all three ways. (1) **Automatic fallback:** when no GPU backend works, startup uses the software renderer instead of running unrendered (fallback chain step 3, D-042). (2) **Live switching:** F2 and the inspector cycle through every renderer and path (wgpu retro, wgpu forward, software retro) when a GPU exists. (3) **Config and safe mode:** `render.renderer` in `app.ron` (`Auto` or `Soft`, D-073), and a `--safe-mode` launch flag that starts at the bottom of the chain.
- **Audio** (after `render-soft`): an `audio` crate wrapping `kira` behind a thin trait, fed by a per-frame plain-data audio snapshot like the render one. TCS plays a few CC0 placeholder sounds (waves on the hull by sea state, creaks driven by roll, footsteps); the sim knows nothing about audio. Downloading small CC0 sound files is approved; disk space on the development machine is tight, so keep them few and small.
**Engine boundary change (Wayne approved):** renderers can now hand presentation a CPU frame (a palette-index buffer at the internal resolution) as well as a GPU texture.

### D-073: The software renderer (2026-10-07)
**Decision:** `crates/render-soft` (`engine-render-soft`) is a CPU renderer for the retro path only, as the handoff scopes it. It has no GPU dependency (checked by `tools/check-deps.sh` like the other pure crates) and no `unsafe`.
- **How it draws:** meshes and the sea are transformed to clip space with the same matrices as the wgpu path, clipped against all six view-volume planes, culled (counter-clockwise front, meshes only), and filled at pixel centers with the top-left rule. Depth is NDC depth with the GPU's `Less` test, cleared to 1. Shading is flat per triangle (the first corner's normal, like the GPU's provoking vertex; the sea's facet normal) and goes through the look's CPU reference (`Look::shade`, `light_level`, `fog_factor`); the fog distance per pixel is rebuilt from `w` and the pixel's view ray, which equals the GPU's perspective-correct position. The sky, stars, sea displacement (snapping, folded phases, distance fade), and dry box follow the WGSL step for step.
- **Parallelism:** the job interface in `engine-core` (`jobs`: `for_each_mut`, `for_each_chunk_mut`, `thread_count`) runs on rayon behind the new `jobs` feature and runs in order without it, so `tcs-sim` (and the Pi Zero build) carries no threading dependency. The frame is split into 8-row bands, each with its own color and depth rows; sea vertices and sea triangle setup run in jobs too. `RAYON_NUM_THREADS` limits the threads.
- **Matching the GPU** (the handoff's "render a fixed scene on both and compare"): 0 of 57,600 pixels differ from the CPU look reference on the facing-plane test; 14 differ from the wgpu golden cube scene (0.02%); a full scene with sky, stars, sea, dry box, and meshes differs from the live wgpu retro path in 5 pixels on DX12 and 6 on OpenGL; the drawn sea is within 6.7 mm of the sim's surface (the GPU: 6.7 mm).
- **Speed** (`cargo run -p engine-render-soft --release --example soft_bench`: a 150-box ship, the full-size sea, sky, and 900 stars at 320x180, on the development machine's Intel Core i5-9400, 6 cores at 2.9 GHz): about 2.4 ms per frame on 6 threads, **5.0 ms on 2 threads** (worst about 9.7 ms), 9.0 ms on 1 thread. The budget is 10 ms on an "older dual-core" reference CPU, which isn't available; two threads of this CPU are the stand-in, so the result is an approximation, about 2x under budget. The sea is the largest cost (displacing 31,000 vertices and setting up 62,000 triangles). If a real old dual-core misses the budget, the coarse sea (safe mode's grid) is the first lever.
- **In the game** (release build, 1280x720 window): with `renderer: Soft` at 320x180, 60 fps, 60 ticks/s, working set **27 MB** (budget 100 MB for the software path), game-owned 3.6 MB. In safe mode (160x90, coarse sea, 30 Hz): 60 fps, 30 ticks/s, working set 25 MB.
- **Presentation:** without a GPU, `SoftPresenter` (softbuffer) upscales on the CPU, sharing the integer-viewport rules with the GPU blit (tested: exact scale, letterbox, crop). With a GPU, `Frame::Pixels` uploads the frame into a reused `R8Uint` texture and the existing blit draws it.
- **App:** `render.renderer` is `Auto` (the GPU when any backend works, otherwise the software renderer; until now the game ran unrendered without a GPU) or `Soft` (no GPU touched at all, so a broken driver can't crash it). `render.path` now names a render mode: `retro`, `forward`, or `soft` (the software renderer shown through the GPU). F2 and the inspector cycle all three when a GPU is in use; switching renderers builds the new one from CPU-side data and drops the old one, like a path switch. `--safe-mode` (`run safe`) uses `Soft`, the fallback tick rate, and the `safe_mode` settings in `app.ron` (160x90, a coarse sea).
- **Without a GPU there is no inspector:** it draws with egui-wgpu. F1 does nothing in that case (logged at startup). Revisit if debugging on GPU-less machines ever needs it.
- `Look::bayer` now masks instead of using `%` (the matrix size is a power of two, so the values are identical); it runs for every pixel on the CPU.
**Not verified yet:** switching renderers live with F2 in the running game (no automated test can press keys in the window). Starting the game in each mode was checked: `soft` through the GPU, `Soft`, and safe mode. The automatic fallback when no GPU backend works shares the `Soft` path but could not be triggered on this machine.

### D-074: Audio (2026-10-07)
**Decision:** two crates, mirroring rendering. `crates/audio` (`engine-audio`) is plain data with no OS audio (checked like the other pure crates): `Sound` (decoded mono 16-bit samples), the per-frame `AudioSnapshot` (sounds to start, each with a volume and playback rate), and the thin `AudioOutput` trait (handoff section 3) with `SilentOutput`. `crates/audio-kira` (`engine-audio-kira`) plays snapshots through kira 0.12 on cpal, converting each sound to kira's format the first time it plays.
- **Decoding:** kira's own decoders use symphonia (MPL-2.0), so kira is built with only its `cpal` feature, and sounds are decoded by `lewton` (Ogg Vorbis, MIT/Apache-2.0) and `claxon` (FLAC, Apache-2.0), both pure Rust. Stereo files are mixed down to mono at load (handoff section 13). Sounds are short and fully decoded for now; streaming long ambience comes when a long sound exists.
- **MPL-2.0 exception (Wayne approved):** kira itself depends on `triple_buffer` (MPL-2.0), with no way to build without it. `deny.toml` allows MPL-2.0 for that one crate only. MPL is file-level copyleft: used unmodified, nothing of ours has to be published. Any other MPL crate still needs asking.
- **App:** `audio` in `app.ron` (`enabled`, `volume`). Startup opens the default audio device; with audio off, or if no device works, the game runs silent (the fallback chain's "no audio", D-042). Each frame, after rendering, the app clears the snapshot, calls `Game::audio`, and plays it against `Game::sounds`. Games get an assets folder (`AppInfo::assets_dir`, `AppContext::assets_dir`; `assets` next to the executable in shipped builds). Linux CI now installs `libasound2-dev` for cpal.
- **TCS (presentation only, `games/tcs/game/src/audio.rs`, `config/audio.ron`):** the sim knows nothing about sound. After each tick the client derives sounds from sim state, using its own random numbers (not the sim's seeded RNG). **Waves** against the hull at a random interval and volume per sea state (Calm rare and quiet, Storm frequent and loud). **Creaks** when the ship's roll or pitch turns around at a tilt of 1.5 degrees or more, louder toward 8 degrees, at least 1.5 s apart. **Footsteps** on deck, one per step length walked (the remainder carries over, so the rhythm is the same at 30 and 60 Hz, tested), louder when running; on ladders, one per 0.4 m climbed. The inspector's Game window shows how many sounds have played.
- **Placeholder sounds** (`assets/sounds`, 1.7 MB, all CC0, credited in `assets/sounds/CREDITS.md`): four wave recordings (transitking via OpenGameArt), a tree creak standing in for timbers (Department64/AntumDeluge via OpenGameArt), and five wooden footsteps (Kenney Impact Sounds). Real recorded-style sounds (GDD 18.3) replace them in the audio pass (GDD 22.4).
- **Measured:** in the game, 60 fps with audio on; the ten sounds decode to 1.5 MB; game-owned memory 7.2 MB in total (kira keeps its own stereo float copy of each sound played; the audio budget is 24 MB).
**Not verified:** how it sounds. That needs Wayne's ears; the volumes, intervals, and creak thresholds in `config/audio.ron` are first guesses to tune by ear.
**Update, same day (Wayne's listening test):** waves and creaks sound good; footsteps were too loud and walking sounded like a trot. Footsteps followed the head bob, a step every 0.75 m: 4 a second at the 3 m/s walk, over 7 running. They now have their own step lengths in `audio.ron`: 0.83 m walking (10% slower, about 3.6 a second) and 0.94 m running (20% slower, about 5.9), blended in between by speed; volumes roughly halved (walk 0.2, run 0.3, ladder 0.18). The head bob is unchanged, so steps and bob no longer line up exactly; at 4 cm of bob that should not show, but if it does, the bob's stride can follow the same step lengths.

### D-075: Phase 2 complete (2026-10-08)
**Decision:** Phase 2 is done (Wayne moved on to Phase 3 planning after the audio was merged; say so if anything should be added first). Delivered: `render-soft`, the CPU software renderer, with automatic fallback, live switching, and safe mode (D-073); audio with kira and CC0 placeholder ship sounds, tuned by ear (D-074). The `rapier` physics upgrade is deferred to whichever Phase 3 milestone first needs dynamic bodies or shapes other than boxes (D-072). Next: Phase 3, starting with milestone 1, the systems core (GDD 22.4).

---

## Phase 3

### D-076: The night clock, pacing, and the systems core (2026-10-08)
**Design (Wayne, GDD 0.7, sections 5.3, 5.4, 6.1, 6.5, 12):**
- The night runs from 8 PM to 6 AM of in-game time over the voyage length (16 minutes: about 96 s per in-game hour). **Arrival comes from voyage progress:** perfect play arrives exactly at dawn. Only player mistakes make it late: an uncalibrated COMPASS™ drifts the ship off course, and boiler trouble slows it. Progress never stops, so the overrun stays around a minute at worst. Threats continue until arrival.
- The time is read on a clock on the bridge (walking there is part of the time management). The ship's bell rings once per in-game hour.
- A seeded director schedules events by phase of the night (dusk, early night, witching hours, before dawn), sometimes deliberately overlapping them. The boiler has 2 or 3 problems per voyage. The enemies are the heart of the night: threats keep the player busy for most of it, with only about 10% quiet (tunable down to 5%), and the director aims for that. Chores (COMPASS™ calibration on the bridge, cargo lashings in the hold) add pressure by competing with threats for the player's time; they are never filler or busywork (Wayne). **Consequence:** the quiet-time target can only be tested once skeletons exist (milestone 2); the systems core builds the director so it can measure quiet time, but with no enemies yet the night will feel empty, and that is expected.
- Order: the systems core first, then the skeleton and weapon, then the VHS camera, then Jerry (he depends on the lanterns and lighting).
**How it will be built (simplest defaults, revisit as needed):**
- **All in `tcs-sim`, as components** on a voyage entity and on the boiler, the COMPASS™, and each crate (sim snapshots save components, not resources, D-067). Times in seconds, so 30 and 60 Hz agree (rule 11). Randomness from the sim's seeded RNG. Tunables in a new `config/voyage.ron`.
- **Progress:** the ship's progress per second is a base rate (so a perfect voyage takes exactly the voyage length) times a course factor (falls as the heading error grows) times a speed factor (falls when the boiler is short of steam), never below a configured floor.
- **Interacting:** player commands gain a held "interact" input; the sim finds the nearest interactable the player is facing, within reach, and holding it for a configured time completes the job (calibrate, re-tighten, fix). This is the first player action beyond moving.
- **Showing state without a HUD:** the bridge clock's hands, the boiler's pressure needle, and the COMPASS™ needle are meshes the client turns from sim state. No text UI is needed yet (prompts and the delivery report will bring the bitmap font later).
- **Sounds:** the hourly bell and the job sounds join the presentation-side ship audio (D-074).
- **The headless voyage runner** (handoff M2, the Pi Zero stress test) comes in the same milestone, once a voyage can be played start to finish by a scripted player.
**Built (systems core, part 1, 2026-10-08):**
- The sim as planned above: `tcs_sim::voyage` (clock, phases, progress, director, quiet-time measure), `tcs_sim::systems` (`Compass`, `Boiler`, `Crate`), `tcs_sim::interact` (facing a job within reach, holding to finish it). The greybox's five static crates in `ship.ron` became eight sim crates (two rows each side of the hold, 6 of 8 needed); crates are solid.
- The client draws it in the world (`instruments.rs`, `config/instruments.ron`): the bridge clock, the COMPASS™ binnacle with its needle (shown at twice the real error so small drifts read at 320x180), the boiler gauge with a red mark, and crates that lose their straps when loose and collapse when broken. The COMPASS™ moved to z = 14.0 so a player at the wheel (the spawn point) faces it.
- **Glowing dials (a stopgap):** with no lights aboard yet, faces turned away from the moon are nearly black, so the clock and gauge faces use the emissive `lantern` ramp (`dial_ramp`). Revisit in the lighting pass. Checked by eye with an ignored test that renders three views on the software renderer to BMP (`TCS_VIEWS_DIR=<folder> cargo test -p tcs-game render_views -- --ignored`).
- **Sounds:** the hourly bell; a **boiler warning** hiss every 6 s while there is a problem, louder as the pressure rises, so the player hears it anywhere on the ship (the decision "fix it or deal with the skeleton" needs it); the vent; job-done sounds; a crate breaking. New CC0 files: five more Kenney impact sounds and one steam hiss (bart, OpenGameArt), credited. `engine-audio` now also reads uncompressed PCM WAV (its own small reader, no dependency).
- **Controls:** hold E, or the gamepad's left face button (X on Xbox), to work on what you face.
- **Measured:** neglecting everything makes a voyage about 106 to 116 s late (seeds 1 to 5; most of it from never calibrating the COMPASS™); a perfect crew arrives within 0.1 s of dawn; 30 and 60 Hz agree within 0.5 s. In the game: 60 fps, sim tick about 0.12 ms (budget 1 ms), game-owned memory 8.4 MB.
**Not done yet (milestone 1 continues):** what happens on arrival (the delivery report), collision for the binnacle, the director deliberately overlapping events (needs threats), and the headless voyage runner.

### D-077: In-game UI, interaction prompts, and the clock following the ship (2026-10-08)
**Decisions (Wayne):**
- **The clock follows the ship.** When the ship slows (off course, boiler vented), the bridge clock slows with it, while physics and everything else run at normal speed. Dawn always comes on arrival (never 10 AM in the dark); a slow ship makes a longer night in real time. Built: the clock and phases come from progress, and boiler problems are scheduled as points in the night, so they keep their place on the clock. GDD 5.3 updated.
- **Interaction prompts:** facing a job shows "HOLD <button> TO <action>" at the bottom of the screen. The button is the interact binding on the device used last: E on a keyboard (by default), X on Xbox, □ on PlayStation. While holding, a progress bar fills, and a working sound repeats (a click at the COMPASS™, a ratchet at the valve, a creak at the lashings). Job-done sounds are about twice as loud, and the boiler warning starts louder (Wayne never heard it; the first problem can come several minutes in).
- **Font:** uppercase only (Wayne), a hand-made 5x7 pixel font.
- **The UI goes in the render snapshot** (Wayne).
**How it is built:**
- **Engine (`engine-render-api`):** `font` (5x7 uppercase glyphs drawn for this engine, so no font license; lowercase prints as uppercase; plus ™ and the pad shapes □ ○ △) and `ui` (`UiLayer` in `RenderSnapshot`: text with an optional shadow, and filled boxes, placed by anchor so layouts work at 320x180 and 160x90; text is formatted into a reused buffer, so frames don't allocate). `ui::draw` is the one CPU rasterizer. The software renderer calls it on its frame. The wgpu retro path calls it on a buffer where palette index 255 means "no UI", uploads it, and draws it over the frame in a small pass (downlevel-safe; palette index 255 is reserved for this). The forward path (developer comparison) draws no UI. UI pixels match exactly between the two renderers (parity test, DX12 and OpenGL).
- **Engine (`engine-platform`):** `labels`: names for keys and pad buttons, a `GamepadStyle` (Xbox, PlayStation, Nintendo) from the pad's USB vendor id, and `InputState::last_device` (switches on a key, a click, mouse movement, a pad button, or a stick pushed past half). Pads are announced once with their style, even if already plugged in at startup.
- **Sim:** `PlayerAction` records the job the player faces; `Sim::player_work` reports the job (`Calibrate`, `TurnValve`, `Tighten`), whether it is held, and how far along. `Command::StartBoilerProblem` is a developer command (F4 in developer builds).
- **TCS:** `prompt.rs` draws the prompt and bar (`config/ui.ron`: wording, palette colors, bar size and position); `config/controls.ron` holds the interact binding by name (until there is an options menu). The ™ glyph is too cramped to read at 5x7, so the prompt says "COMPASS".
**Checked:** rendered views by eye ("HOLD E TO CALIBRATE THE COMPASS" with the bar 60% full on the bridge; "HOLD □ TO TURN THE VALVE" at the boiler); tests for the font, layout anchors and clipping, labels per pad, the last device, the prompt and bar, working sounds, and the clock reading 6:00 on a late arrival. Not checked: a real PlayStation or Xbox pad (none here); the vendor ids are Sony 0x054C and Nintendo 0x057E, anything else gets Xbox labels.

### D-078: The delivery report and sailing again (2026-10-10)
**Decisions (Wayne):**
- **Until milestone 7, the player sails again in place.** After the report, a press of interact starts a new night from dusk. A pass moves on to the next delivery (same difficulty for now, new seed); a failure retries the same delivery with the **same seed**, so the boiler problems come at the same points in the night and the COMPASS™ drifts the same way (GDD 5.2: "retrying the same delivery"). Rising difficulty is still milestone 7.
- **The report is minimal:** "DELIVERY 2", "CRATES INTACT: 5 OF 8", "NEEDED: 6", then "DELIVERED" or "NOT ENOUGH: TRY AGAIN", then "PRESS E TO SAIL AGAIN" (GDD 5: packages intact against packages required). No lateness or score.
- **On arrival the screen goes to a dark card**, a placeholder for the arrival video. Players can only look around until they sail again.
**How it is built:**
- **Sim:** a `Delivery` component (number and seed) on the voyage entity; each night (the director's schedule and the COMPASS™ drift) is drawn from the delivery's seed, not the sim's running RNG. On arrival the night's systems stop (nothing wears, drifts, or breaks in port), the intact crates are counted then (`Voyage::crates_delivered`), and player movement and interact are ignored. `Sim::delivery_report` returns a `DeliveryReport` once arrived. `Command::SailAgain` (ignored before arrival) resets the voyage, the COMPASS™, the boiler, the crates, and the players (back to the spawn point, keeping their comfort); the sea, ship motion, and sim clock carry on. Report and reset are sim state, so the headless voyage runner can play delivery after delivery.
- **Client:** `report.rs` draws the card (wording, color, spacing, and the delay in `config/ui.ron`). Sailing again takes a **fresh press** after the card has been up for `report_min_seconds` (2 s), so holding E through arrival doesn't skip it. The boiler warning hiss is silent in port, and the reset plays no fix, calibrate, or tighten sounds. The inspector's Game window shows the delivery.
**Checked:** sim tests (the report on arrival and nothing breaking after; players stay put in port; a pass moves on with a new seed and everything reset; a failure sails the same night again, players back at the spawn); client tests (the card's lines and verdicts, the fresh press and the delay, a quiet port and reset). The card rendered by eye on the software renderer (`render_views`, now also `report.bmp`). Neglecting everything still makes a voyage 107 to 115 s late (seeds 1 to 5) with the per-delivery seeds.
**Not done yet:** the headless voyage runner (next), and the real arrival video and progression (milestone 7).

### D-079: Milestone 1 closed; the skeleton and weapon milestone (2026-10-10)
**Decisions (Wayne):**
- **Milestone 1 (the systems core) is closed without the headless voyage runner.** There is no Raspberry Pi Zero to test on, so the runner and the Pi Zero targets (D-037, D-040) are deferred until hardware is available. The sim stays headless and testable as before.
- **Milestone 2, as agreed:** the first skeleton **goes for the cargo**: it climbs the hull to the main deck, dripping, dawdles (wanders, stops, sometimes walks the wrong way), then goes down a hatch to the hold and smashes crates one at a time until stopped. **Getting hit wears down health; at zero the player blacks out** and wakes on the bridge after the skeletons have had the ship to themselves for a while. **Both weapons:** the flintlock (short range, quick) and the musket (long range, slow reload). **Ammunition:** a pouch carried by the player, refilled at a locker on the bridge from a limited stock for the night.
- Numbers are starting points, to tune by playing (Wayne).
**Plan (one PR each):** (1) the skeleton: director scheduling by phase, climbing, dawdling, walking a waypoint graph to the hold, smashing crates, greybox figure; (2) the weapons: flintlock and musket, aim drift with the deck, ray hits in the sim, held models, pouch and locker, a small pixel readout; (3) health, the skeleton's wind-up swing, blacking out; (4) pacing: skeletons count as busy time, tune toward about 10% quiet.
**Defaults (simplest, revisit by playing):** the waypoint graph is hand-placed in `ship.ron` (no navmesh, no new dependency); shooting is ray tests in the sim against skeleton capsules and the ship's boxes (still no `rapier`); both weapons share one kind of shot; 3 hits to black out; a 30 s blackout of sim time; a 0.6 s wind-up; skeleton tunables in `config/skeletons.ron`.
**Built (step 1, the skeleton, 2026-10-10):**
- **Sim:** `tcs_sim::nav`: the waypoint graph in `ship.ron` (`layout.nav`): two lanes along the main deck clear of the hatches and mast, both hatch ladders, and the lower deck through the bulkhead door; shortest routes by Dijkstra. Tests check every point has a floor and headroom and every walking link is clear for a 0.6 m wide body. `tcs_sim::skeleton`: the per-phase schedule (from the delivery's seed, so a retry gets the same skeletons at the same points in the night) and `step` (climbing, boarding over the rail in an arc, wandering, pausing, going for a random intact crate, smashing it, then the next). `Command::SpawnSkeleton` (**F5**, developer builds). Skeletons count as busy time, freeze in port, and stay behind when sailing again.
- **Client:** `skeletons.rs` and `config/figures.ron`: a pool of `max_aboard` greybox figures in the bone ramp (pelvis, spine, ribs, skull with dark sockets, jaw, limbs pivoting at hip and shoulder), posed per tick. Sounds are placeholders from files already here (a pitched-up wave for the splash and drips, a low crate break for knocks); real ones in the audio pass.
- **Measured:** a skeleton is over the rail at 8.0 s and breaks its first crate about 85 s after it starts climbing, the same at 30 and 60 Hz (within 0.1 s). Undefended, the first three skeletons stay aboard (there is no way to stop them yet) and wreck all 8 crates in one night; the next can't come while three are about.
- **Seen:** rendered views (software renderer): one climbing the starboard hull hand over hand (seen from outside), one walking the main deck, one chopping at a crate in the hold. A climber is hidden from the deck below the rail: spotting and shooting one means leaning over the side (relevant to the musket).
**Open question for step 2:** once the hold is empty (or for variety), should a skeleton ever go back overboard by itself (GDD 8 lists "fall off the ship")? Until weapons exist, skeletons stay aboard forever.
**Built (step 2, the weapons, 2026-10-10):**
- **Sim:** `tcs_sim::weapons`: `Arms` on each player (the weapon in hand, each weapon's loaded shot, the pouch, a busy timer, shots and hits); `PlayerCommand` gains `fire`, `reload`, `switch`, acted on as presses. Pulling the trigger on an empty gun starts a reload; the shot leaves the pouch when the reload finishes; switching drops a half-done reload (the shot stays in the pouch). A shot is a ray from the eyes with a random spread (flintlock 2.5 degrees, musket 0.6) that stops at the first ship box (crates and the locker included), out to the weapon's range (12 m, 40 m); the first standing skeleton it meets is felled and gone 2 s later. The `AmmoLocker` (bridge, starboard wall, solid) is a job: "HOLD E TO TAKE SHOT" fills the pouch from a stock of 18 (hidden while the pouch is full). Sailing again restocks it and resets arms.
- **Aim drift and comfort (a tradeoff):** the aim drifts with the deck's tilt and a slow wobble of the hands, and the drift is scaled by the comfort slider, because rule 10 says every ship-motion effect respects it, and because a drift the player can't see (no gun sway at comfort 0) would feel like unfair misses. The cost: low comfort makes aiming easier in a storm. Revisit if it matters in play (one option: keep the drift and show it only through the crosshair).
- **Client:** `held.rs` and `config/held.ron`: the weapon in hand drawn as camera-relative draw items along the sim's exact aim (ship rotation, look, drift), so the gun and the crosshair point where the shot will go; recoil, muzzle flash (the fire ramp), lowered while reloading or raising. The crosshair is a small emissive cross in the scene 2 m along the aim, so it projects correctly at any internal resolution (the game doesn't know the resolution, and the UI layer places by pixels). The readout bottom-left: "FLINTLOCK - LOADED" over "SHOT 5". Bindings in `controls.ron`: left mouse (only while the mouse is captured, so the click that captures it doesn't fire) or the right trigger fires, R or B reloads, Q or Y switches. Shot skeletons tip over backward and fall apart, or drop into the sea from the hull. The locker is drawn as a chest with iron bands.
- **Sounds:** `assets/sounds/shot.wav` is synthesized for this project (a noise crack, a low thump, a filtered rumble; credited as our own, CC0); the musket plays it lower and louder. Hits, reloads, and switching reuse existing impact sounds.
- **Checked:** sim tests (fire, reload, switch; the locker; rays against boxes and capsules; walls stop shots; a shot fells a skeleton on deck and it is gone after 2 s; the bulkhead stops a shot; sailing again restocks); client tests (bindings, the readout and what is drawn when, weapon sounds). Rendered views: the flintlock just after a shot at a skeleton on deck (recoil, flash, readout), the crosshair, and the skeleton fallen apart. Not played live.
- **Seen in passing:** a player standing still on the bridge drifts about 0.6 m sideways in 1.5 s on a calm sea (the Phase 1 deck drift). Probably fine on a rolling deck, but worth a look in play: it can carry a player out of reach of the locker mid-hold.
**Built (step 3, health and blacking out, 2026-10-10):**
- **The swing:** a skeleton going about its business on deck or below (wandering, standing about, going for or smashing a crate) that finds a player within 1.3 m on the same deck stops and winds up for 0.6 s, turning to follow them; it lands only if they are still within 1.6 m and within 60 degrees of where it faces. Then it pauses 1.2 s and goes back to the cargo (or wandering). It doesn't chase: it is after the cargo, and the player chooses whether to get close. Tunables in `skeletons.ron`.
- **Health** (`tcs_sim::health`, tunables in `player.ron`): 3 hits black the player out for 30 s of the night (shown in real time, the night going on: the skeletons have the ship to themselves); input is ignored and skeletons ignore them; then they wake on the bridge (`wake_marker`) healed. One hit heals after 25 s without another. Sailing again restores everyone.
- **Client:** no health number (GDD 18.4 spirit): a 6-pixel red border flashes for 0.35 s on a hit, a 2-pixel border stays while one more hit would black the player out, and blacked out, a dark card reads "YOU BLACKED OUT". Figures draw both arms back during the wind-up and chop down on the swing. Sounds: a dry rattle on the wind-up (the cue to step back) and a heavy thud on a hit (placeholders from existing impact sounds).
- **Checked:** sim tests (stepping back during the wind-up dodges; standing in front, the first hit lands at 0.6 s; three hits black out; no hits and no moving while out; awake on the bridge healed after 30 s), client tests (the border, warning, and card; the sounds). Rendered: a skeleton winding up in the player's face with the hit border; the blackout card.
- **Worth trying in play:** 30 s on a dark card is a long time to stare at nothing. If it drags, options are a shorter blackout, or running the sim faster while the card is up (the same night time in fewer real seconds).

### D-080: First play notes on skeletons, weapons, and health (2026-10-10)
**Notes (Wayne, after playing):**
- **Blackout:** show the seconds until the player comes to ("30 S", "29 S", ...); keep the player where they fell rather than moving them to the bridge, and stop them sliding while out.
- **Hands:** the "HOLD E TO ..." prompt overlapped the weapon readout, and holding a weapon while working on things doesn't fit: there should be a way to put the weapon away, and to swap.
- **The flintlock's range felt like point blank.**
- **Skeleton attacks were far too slow and easy to avoid:** shorten the time to damage.
- **Skeletons should climb the hull more slowly.**
- **Future (not now):** melee weapons, each weapon with its own specialty; more enemy types beyond skeletons and Jerry, such as more durable skeletons that give the musket a reason to exist. Added to the GDD's open questions.
**Done:**
- **Blackout:** the card reads "YOU BLACKED OUT" over a countdown ("30 S"); the player lies still where they fell (`move_players` skips them, so no deck drift) and comes to there. The wake marker is gone from `player.ron`.
- **Holstering:** `Arms::drawn`; each night starts with hands free. **F** (gamepad left bumper) puts the weapon away or draws it; **Q** switches and draws; the trigger with hands free draws. Work needs free hands: facing a job with a weapon out shows "PRESS F TO FREE YOUR HANDS" instead of the prompt, and holding E does nothing. Putting the weapon away drops a reload in progress (the shot stays in the pouch). The weapon, crosshair, and readout only show while a weapon is out, and the prompt moved up (`bar_from_bottom` 12 to 30) so it never overlaps the readout.
- **Retuned:** flintlock range 12 to 25 m and spread 2.5 to 1.2 degrees; musket range 40 to 60 m and spread 0.6 to 0.4 (keeping its edge). Skeleton wind-up 0.6 to 0.3 s, swing reach 1.3 to 1.6 m, hit reach 1.6 to 2.0 m, recovery 1.2 to 0.8 s. Climbing the hull 8 to 14 s (also more time to shoot climbers).
**Checked:** sim and client tests updated (free hands at dusk, drawing, holstering, work blocked while armed, lying still while out and coming to in place, the countdown, the free-hands prompt); rendered the blackout card with its countdown and the bridge prompt in its new place.
**More play notes (Wayne, 2026-10-12):**
- **The wind-up is random:** each swing's wind-up is drawn from a triangular distribution between 0.4 and 0.7 s, most likely 0.6 s (`windup_seconds: (0.4, 0.6, 0.7)` in `skeletons.ron`; `SimRng::triangular`, seeded like all sim randomness). Average about 0.57 s. Each skeleton remembers its current wind-up so the figure's arms rise over exactly that time.
- **Grace after coming to:** skeletons leave the player alone for 3 s after a blackout (`grace_seconds` in `player.ron`): they can't be hit, and a swing already coming misses.
- **Shooting stars** (Wayne asked whether they were in the plan): yes, as the meteor showers of GDD 18.1, scheduled for milestone 8 of this phase (sky and weather extras, with independent fog and blocky clouds, D-068). Not built now.

### D-081: Pacing, step 4 of milestone 2 (2026-10-12)
**COMPASS™ notes (Wayne, after playing):** it drifted a bit quickly; nothing showed that the drift had become a problem (the needle alone reads like an oddly turned clock); and after calibrating it should hold true for 20 to 30 seconds before drifting again, so the prompt goes away and the player sees the fix took.
**Done:**
- Drift 2.0 to 1.2 degrees a minute. After calibrating, and at dusk, it holds true for a random 20 to 30 s (`hold_seconds`, seeded); the prompt only shows once it drifts again.
- **A warning lamp** on the dial's far corner, seen from the wheel: dark iron while the course is fine, blinking twice a second in the glowing fire ramp once the drift needs attention (10 degrees, the same threshold the director counts as busy). `compass_lamp_blink_hz` in `instruments.ron`.
- Neglecting everything now makes a voyage 68 to 78 s late (seeds 1 to 5; was 107 to 115).
**The pacing measurement:** `pacing_report` (an ignored test in `tcs-sim/tests/voyage.rs`) plays nights with a stand-in crew that deals with each thing after a human-ish delay (a skeleton 25 s after boarding, the boiler 30 s, the COMPASS™ 20 s after the lamp, loose crates 30 s) and prints quiet time per phase. First results (seeds 1 to 5): **70 to 77% of the night is quiet** (witching hours 53 to 70%), against the target of about 10%; 8 to 10 skeletons a night.
**Found: loose lashings wreck the cargo.** That same crew arrives with only 1 to 3 of 8 crates. With instant lashing repairs it keeps all 8 (skeletons included); with instant skeleton kills but 30 s lashing repairs it still loses 5 to 7. Cause (from milestone 1): every crate's lashing wears at exactly the same rate, so all 8 go loose at the same moment (about 8 minutes in, moderate seas), and each roll then gives each loose crate a 25% chance to break.
**Correction:** the first pacing numbers above (70 to 77% quiet) were wrong: the test crew tracked skeletons by entity index, which is reused after a despawn, so new skeletons were "seen off" the moment they boarded. Keyed by index and generation, the original counts give **51 to 60% quiet**.
**Decisions (Wayne):**
- **Lashings: stagger and soften.** Each crate's lashing wears at its own rate, 0.6 to 1.4 times the sea's, drawn with the night (so a retry gets the same crates); they now go loose a few at a time. A loose crate breaks on a lurch with a 4% chance (was 25%; 8% was tried first and still lost 1 to 3 crates to a crew taking 30 s). With the test crew, lashings now cost 0 to 2 crates a night.
- **Pacing: an interim target of about 40% quiet** with skeletons as the only threat; Jerry, storms, and the camera fill the rest later, and then we retune toward 10% (GDD 5.4). Skeletons per phase (2, 3), (3, 5), (5, 7), (2, 3) (was (1, 2), (2, 3), (3, 4), (1, 2)), 12 to 16 a night, and their arrival times are now spread through each phase (one at a random point in each even slot) instead of drawn uniformly, which bunched them.
**Result** (`pacing_report`, seeds 1 to 5): **33 to 48% quiet, about 41% on average**; dusk 45 to 72%, early night 34 to 47%, witching hours 10 to 41% (the peak), before dawn 43 to 56%. The test crew arrives with 5 to 8 of 8 crates (one seed of five fails the delivery). This is a stand-in crew, not a player: the real check is Wayne playing full nights.

### D-082: Milestone 2 closed; where the gaps go; half-strapped crates (2026-10-12)
**Decisions (Wayne, after playing):**
- **The skeleton count is right for now**, a little low, which is fine: Jerry and later threats will fill more of the night. **Milestone 2 (the skeleton and weapons) is closed** with the pacing of D-081. Next: milestone 3, the VHS camera feed.
- **Gaps from the roadmap:** real storms (visible on the horizon, then arriving; GDD 22.3's "one storm") go in **milestone 8** with the weather work; the dripping-water particles on climbing skeletons (handoff M3) come with the **lighting pass (milestone 5)**, when visual effects get attention (the drips are sound only for now); **tougher skeletons** (and other enemy types) belong to **milestone 7**'s "more enemies" scaling. Melee weapons stay an open question (GDD 24).
- **Half-strapped crates:** a crate's two straps came off together, with no warning before it was loose. Now one strap comes off once the lashing wears below 0.65 (`strap_half_below` in `instruments.ron`), the other when it is loose (below 0.35). Presentation only; tested (`straps_on`). The hold is very dark until the lighting pass, so the straps are hard to read for now; a sound when a strap slips would be a stronger warning (not built; Wayne's call).

### D-083: The camera system, designed (milestone 3) (2026-10-12)
**Decisions (Wayne):** written into GDD 0.9 (sections 6.3 and 6.6).
- **The station** is on the electrical deck (deck 2 of the final ship, with the electrics and ammunition); on the placeholder ship, the cabin under the quarterdeck. The final ship has 3 full decks plus the quarterdeck.
- **Power:** switching on boots for about 3 s, then the view goes fullscreen. A battery charged by the boiler gives about 3 minutes of viewing; static grows as it runs low, then it shuts off and won't boot again below about 25 to 30%. Recharge rate tuned by feel. Stepping away powers it down (another boot to look again).
- **Flipping** starts in heavy static that clears to normal over about 2 s.
- **Cameras:** deck (at the bow, looking aft along the main deck), cargo hold, boiler room, and the mast (top-down, still 3D). They **auto-pan** like a fan: about 3 s per sweep and 1.5 to 2 s at each end, not player-controlled, so a skeleton can climb on while the camera looks away.
- **Damage:** skeletons and storms can damage the electrical system; it is repaired by hand ("HOLD E TO ...", free hands). A wrench to equip for electrical repairs (and perhaps lashings) comes later; not built now.
**Assumptions (mine, to confirm or change):**
- **The mast camera is fixed** looking straight down (it already sees the whole deck); the other three auto-pan.
- **"Trouble at the boiler"** damaging the electrics: read as a boiler problem that can trip the electrics, and a troubled boiler charging the battery slowly or not at all. Storm damage comes with real storms (milestone 8).
- **A hit while watching** throws the player out of the feed and powers it down, since the player can't see their own room.
- **The feed is drawn at the normal internal resolution** (the main frame from the selected camera), with the VHS look as a pass in palette colors (static, tracking lines, color bleed, a lower frame rate), keeping one pixel density (CLAUDE.md rule 8). Being fullscreen, it needs no render-to-texture.

### D-084: The camera rules in the sim, step 1 of milestone 3 (2026-10-12)
**Decision:** the camera system of D-083 is sim state (`tcs_sim::cameras`, `config/cameras.ron`), built before anything is drawn. A camera station entity (a child of the ship, at the console under the quarterdeck) carries a `CameraSystem`; holding interact at it (`Job::StartCameras`, 0.5 s, free hands) boots it. Its numbers: boot 3 s, battery 180 s, recharge 240 s from empty (tune by feel), reboot at 30% after running flat, static from 20% down, 2 s of flip static (the first picture after booting comes up through it too), charging at half rate with a boiler problem and none while vented.
- **Stepping away is literal:** movement input of 0.5 or more while watching powers it down. It needs no extra button, and nobody gets stuck at the console while the feed isn't drawn yet. Arriving in port, blacking out, a hit, or the viewer leaving the game also power it down.
- **Only a flat battery has to recharge first:** switching off early can boot again at any charge (each boot still costs 3 s).
- **No charging while it is on:** a full battery is exactly 3 minutes of watching.
- **The viewer is busy:** they stand still at the console, work on nothing else, and the weapon stays put away (fire and draw do nothing).
- **Panning is a pure function of sim time** (`CameraConfig::pan`), so it needs no saved state and every viewer sees the same thing. Each sweep eases in and out (smoothstep); the cameras are offset (0, 3.3, 6.6 s) so they don't turn together. The mast camera is fixed (`pan_degrees: 0`).
- `PlayerCommand::camera_flip` (-1, 0, +1, acted on presses). The client sends 0 until the feed gets its bindings (step 3).
- Placement (greybox, tune when drawn): the console at (-4.1, 3.0, 13.0) against the cabin's port wall; DECK on a post at the bow looking aft, pitch -18, sweep 70 degrees; HOLD high on the bulkhead looking forward; BOILER on the bulkhead's aft side looking aft; MAST below the yard, pitch -65, looking aft. Each camera has its own field of view (presentation only, like `dry_area`).
**Checked:** unit tests (boot and battery length at 30 and 60 Hz, the reboot share, switching off early, charge rates, flips on presses wrapping both ways with clearing static, low-battery static, pan timing) and voyage tests through commands (booting at the console, flipping, no weapon or other work while watching, standing still, stepping away; a hit knocks the player off; the boiler's state sets the charge rate).

### D-085: The camera console, panel, and cameras in the world, step 2 of milestone 3 (2026-10-12)
**Decision:** `tcs-game`'s `cameras.rs` draws the camera system's props from the sim's state, in greybox boxes like the instruments (sizes in code, placement in `config/cameras.ron`).
- **The console** (0.6 x 1.0 x 1.2 m) stands against the port wall of the cabin under the quarterdeck, and is solid in the sim like the ammunition locker. `station` is now its floor center (with `station_size`); players reach for the middle of its top (`CamerasConfig::console_top`). Its screen is dark iron while off and glows (the lantern ramp) while booting or on.
- **Four charge lamps on the console show the battery even while off**, so the player can judge what a look will cost before walking over and booting. Each lamp is a quarter of the battery and stays lit while any of its share is left, so the last one goes out only when the battery is empty. They fill from the player's left.
- **The electrical panel** (`panel`, `panel_size`): an iron cabinet with a label plate on the starboard wall, across the cabin from the console. Not solid; it becomes the repair job in step 5.
- **The cameras:** iron boxes with a lens, turning as they pan (from `CameraConfig::look`, so what a player sees on deck matches the feed), with a small red lamp lit while the system is on: from the deck, a lit lamp tells the player someone is watching. The deck camera stands on a post (`post_from`, the floor height a post rises from; presentation only).
**Checked:** a unit test for the charge lamps; `render_views` gains three shots (the console switched on at 60%, the panel, the deck camera on its post), looked at.

### D-086: The fullscreen camera feed, step 3 of milestone 3 (2026-10-12)
**Decision:** at the console, the client's `Feed` (`tcs-game` `cameras.rs`) replaces the first-person view with the selected camera, plus an overlay. Clean video for now: static, tracking lines, and color bleed are step 4.
- **The picture is the main frame drawn from the camera** at the normal internal resolution (one pixel density, rule 8), seen from `feed_lens_offset` (0.25 m) in front of the lens so the camera's own box stays out, turned as the camera pans and riding the ship.
- **12 pictures a second, held in between** (`feed_fps`), like cheap video: everything in the picture (the sway, the sea, skeletons) moves in steps. Holding a frame needed one engine addition, `RenderSnapshot::copy_scene_from` (copies the scene, not the UI, into reused capacity, so no allocation per frame). A flip refreshes at once. The refresh lands on the beat (`floor(t / period)`) so the cadence stays steady.
- **The overlay:** top left "CAM 2 - HOLD"; top right "REC" with a red light blinking once a second, and "BATT" with a bar, red below `low_charge`. **Bottom right, the controls (Wayne)**, like the "HOLD E" prompt and naming the device used last: "LMB  NEXT CAMERA", "RMB  PREVIOUS CAMERA", "WASD  STEP AWAY" (on a pad: its bumpers by their own labels, "R1"/"RB", and "L STICK"). While booting, a dark card reading "CAMERAS STARTING" over a bar, with only the step-away line (flips do nothing yet). The hit border still shows over the feed. The weapon prompt and crosshair don't (hands are free at the console).
- **Bindings (Wayne):** the left and right mouse buttons (only while the mouse is captured, like firing) or the pad's bumpers (`camera_next_button`, `camera_prev_button` in `controls.ron`). On a pad the left bumper is also holster, but the viewer's weapon buttons are ignored. `controls::player_command` now takes its bindings as one `Bindings` struct.
- **The hold camera moved** to the centerline, over the bulkhead doorway, looking down the aisle: from beside the starboard hull, half of its sweep was wall.
- (In the new feed path the player's config is borrowed, not cloned. The first-person path still clones `PlayerConfig`, which holds a `String`, every frame: a small per-frame allocation from milestone 2, to fix separately.)
**Checked:** tests for holding the picture between refreshes, refreshing after a flip, and the overlay's text per device (glyphs included); `render_views` gains the boot card and a shot from each camera, looked at (skeletons read on the deck, mast, and hold feeds).

### D-087: The VHS look, step 4 of milestone 3 (2026-10-13)
**Decision:** the cheap-video look is an engine effect in palette-index space, asked for per frame by `RenderSnapshot::vhs` (a plain-data `Vhs`), applied over the scene and under the UI.
- **What it does:** snow (random pixels in four given palette colors), a tracking band that rolls up the picture shifting its rows right by a few pixels, rows that jitter by one pixel, and color bleed (every other pixel on a checker shows the color from a pixel or two to its left, so colors smear right). It only moves the frame's own colors around and adds the snow colors: no new colors, no gradients (rule 8).
- **One definition, matched exactly:** `engine-render-api`'s `vhs::apply` is the reference (an integer hash, thresholds out of 65536, and rows worked out by `Vhs::params` from the renderer's own frame height, so the game never needs the resolution). The software renderer calls it; the retro GPU path runs the same arithmetic in `vhs.wgsl`. A GPU test renders a scene clean, applies the CPU reference, and requires the GPU's own pass to match every pixel: it does on DX12 and OpenGL (UHD 630).
- **On the GPU, no texture copy:** with the effect on, the retro path renders the scene into the VHS pass's own index texture, and the pass writes the frame from it. Copying between textures isn't reliable on older OpenGL ES. One extra fullscreen pass at 320x180. The forward path, which draws no in-game UI (developer comparison), skips it too.
- **The game's side** (`config/feed.ron`, `FeedConfig::vhs`): each strength is the normal amount plus the extra after a flip (scaled by the sim's fading flip static) plus the extra of a low battery (scaled by how low). New snow 30 times a second over a picture that holds at 12; the band rolls from the bottom to the top in 7 s.
- **Fairness, tuned by looking (GDD 6.3 says silhouettes must stay readable through flip static and low-battery static):** the first renders used light snow, which hid the pale skeletons. Now: three of the four snow colors are dark (bone stands out against the static), the peaks are mostly jitter, shifting rows, and a taller band rather than snow, and snow is capped at 30% (`max_snow`). Normal: 1.5% snow, a 5%-tall band. Just after a flip: about 11.5% snow, a third of the picture in the band. An empty battery: 26.5%. The overlay text (camera name, REC, battery, controls) sits on dark boxes so it reads over any static.
- **Still to judge in play:** stills are the hardest case for static (in motion the snow averages out and moving shapes show through), so whether the flip peak is fair is Wayne's call from playing; every number is in `feed.ron`.
- The cost of `apply` on the software renderer (two hashes per pixel, one thread) has not been measured yet; at 320x180 it should be well under a millisecond.
**Checked:** render-api unit tests (no change when off, snow share and colors, the band shifting only its rows, bleed on a checker, rows from shares at any height, the hash spreading shifts evenly); the GPU exact-match test (DX12, OpenGL); a game test that the strengths add up, cap, roll, and reseed; `render_views` gains the hold just after a flip and a second later, and the mast and deck with the battery nearly flat and flat, looked at.

### D-088: Damage and repair, step 5 of milestone 3 (2026-10-13)
**Decisions (Wayne):** a "NO SIGNAL" card when the electrics go mid-watch (1 s, then off), and the flip static clears in **1 s** instead of 2 ("2 seconds feels a bit too much when playing"; `flip_static_seconds`).
**Built:**
- **The electrics are `CameraSystem::damaged`.** Damaged: the cameras won't boot, the battery doesn't charge, and it counts as busy time, until repaired at the electrical panel ("HOLD E TO REPAIR THE ELECTRICS", `repair_seconds` 4, free hands; `Job::RepairElectrics`). The panel is its own entity (`ElectricalPanel`) on the cabin's starboard wall, with a warning lamp that blinks in the fire ramp while damaged (`panel_lamp_blink_hz`).
- **Mid-watch:** `Power::NoSignal` for `no_signal_seconds` (1), the viewer still at the console, a dark "NO SIGNAL" card with only the step-away line; then off. It doesn't fade like a flat battery, so the player knows something broke.
- **Skeletons:** one done dawdling goes for the panel instead of the cargo with `panel_chance` (0.25, `skeletons.ron`), only while the electrics work. It walks in through the door under the quarterdeck (new nav points `cabin_outside`, `cabin_mid`, `cabin_panel`; `panel_nav_point` in `cameras.ron`), smashes it for `smash_seconds`, then goes for the cargo. Targets are now a crate or the panel (`Skeleton::target_state`). A player watching from the console is across the cabin, out of swinging reach.
- **The boiler:** reading "trouble at the boiler" (D-083) as the safety valve venting: an ignored problem that reaches the red line trips the electrics (`vent_trips_electrics`). Fixing the boiler in time protects the cameras too; a boiler problem alone only halves charging (D-084).
- **Developer key F6** damages the electrics (`Command::DamageElectrics`), like F4 and F5. The inspector's Game window shows the cameras' power, battery, and damage.
**Pacing** (`pacing_report`, the stand-in crew now also repairs the electrics 40 s after they go): 33 to 48% quiet, about 41% on average, as before (D-081). That crew sees skeletons off 25 s after boarding and fixes the boiler before it vents, while a skeleton needs about 75 s to reach the panel, so for it the electrics rarely break; a busy player will see more of it.
**Checked:** unit tests (NO SIGNAL for its time at 30 and 60 Hz, then off; no starting or charging until repaired; damage while off); voyage tests (NO SIGNAL then off, nothing to start at the console; repairing at the panel; a vent tripping the electrics; a skeleton with `panel_chance` 1 smashing the panel 75 s after arriving, cutting a feed that someone watches, and not the boiler); two tests adjusted for the 1 s flip static; `render_views` gains the NO SIGNAL card and the panel with its lamp lit, looked at.

### D-089: Camera sounds and the pacing check, step 6 of milestone 3 (2026-10-13)
**Decision:** placeholder sounds for the cameras, in `config/audio.ron` (`cameras`), reacting to changes in the player's own feed and the voyage status like the other ship sounds (one-shots and repeats with volumes; there is no positional audio yet):
- **Booting:** a relay clunk, then mains hum and a tube whine rising as it warms (`cam_boot.wav`).
- **Static** on the first picture and every flip; a quiet **hiss** repeating while watching (every 0.45 s, volume 0.1), rising to 0.45 as the battery dies (the sim's battery static); a lower, louder **crackle** at NO SIGNAL (all `static.wav` at different rates and volumes).
- **Switching off** (stepping away, a hit, a flat battery): a click. After NO SIGNAL no second sound: the crackle said it.
- **Damaged electrics buzz** every 1.6 s until repaired, heard all over the ship like the boiler's warning hiss (`buzz.wav`), and a clunk when repaired. Not in port.
- **Synthesized, and kept reproducible this time:** `static.wav`, `cam_boot.wav`, and `buzz.wav` are made by `games/tcs/game/examples/synth_sounds.rs` (a fixed-seed noise source, mono 16-bit 44.1 kHz like `shot.wav`, about 240 KB together), credited as our own (CC0) in `assets/sounds/CREDITS.md`. (`shot.wav`'s generator from D-079 was not kept.) Run it with `cargo run -p tcs-game --example synth_sounds -- assets/sounds`.
- Degraded *feed* audio (hearing what a camera hears, GDD 18.3) is not built: it belongs with positional audio in the audio pass (milestone 6).
**Pacing check:** the stand-in crew (D-081, D-088) gives 33 to 48% quiet, about 41% on average, the same as before the cameras. That is expected: the cameras are a tool, not a threat, and the stand-in crew never watches; the only new pressure is the electrics, which that crew rarely lets break. GDD 5.4 expected "the camera" to fill some of the quiet; in practice it fills the player's time by choice (a look costs a trip and a boot), which a stand-in crew can't measure. **Recommendation:** keep the interim 40% until Jerry, and judge the cameras' pull on the night by playing.
**Checked:** a test that drives the sounds through a whole watch (boot, first picture, a flip, ten seconds of hiss at its volume, louder with a dying battery, NO SIGNAL then silent power-down, a click on stepping away, buzzing while damaged, a clunk on repair, quiet after); the shipped cues load.

### D-090: A shorter battery (2026-10-14)
**Decision (Wayne, after playing):** pacing feels right in terms of skeletons. Both camera times shorter, same ratio: the battery lasts **120 s** of watching (was 180) and recharges from empty in **160 s** (was 240), so 3:4 as before. With static from 20%, the warning now starts 24 s before it dies (was 36 s); reboot after running flat at 30% is 48 s of charging (was 72 s). `battery_seconds` and `recharge_seconds` in `cameras.ron`; GDD 6.3 updated.
**Checked:** all tests pass unchanged (they read the config). The pacing report is the same (33 to 48% quiet, about 41%): the stand-in crew never watches.

### D-091: Milestone 3 (the VHS camera feed) closed (2026-10-14)
**Decision (Wayne, after playing):** milestone 3 is closed with D-083 to D-090: the camera station and battery, four auto-panning cameras, the fullscreen feed with its overlay and controls, the VHS look, damage and repair with NO SIGNAL, and placeholder sounds; tuned after playing to a 1 s flip static (D-088) and a 2-minute battery (D-090). Pacing stays at the interim ~40% quiet; skeletons feel right. Next: milestone 4, Jerry (GDD 9 and 22.4: glow in the fog, the lights-off response).
**Carried forward, not built:** the wrench (D-083); camera feed audio, with positional sound in the audio pass; cameras on the hull sides or the engine room, and the final camera set, with the final ship; static from storms and an aging ship, and cameras damaged one at a time (GDD 6.3 hooks), with storms and endless deliveries; the first-person path's per-frame `PlayerConfig` clone (D-086), a small fix to do separately; and timing the VHS pass on the software renderer (D-087).
**Budgets (handoff section 13), estimated:** the milestone adds one 320x180 index texture for the VHS pass (57.6 KB; 230 KB at the 640x360 cap) and a same-size scratch buffer on the software renderer, against 8 MB for render targets; and about 0.3 MB of decoded camera sounds (`static.wav` is decoded once per cue that names it, three times, about 130 KB together), against 24 MB for audio. No GPU time was measured for the extra fullscreen pass at 320x180; at Phase 1's ~1.9 ms of 4 for the whole retro path it is not a concern.
**Docs brought up to date:** CLAUDE.md (current phase), the GDD (status, 5.4 pacing and the electrics chore, 6.3, 22.3, 22.4, the 0.9 revision row), the handoff (Phase 3 status; its M4 is the GDD's milestone 3), README (status, phases, own implementations), ARCHITECTURE (current phase, crate and config tables, the testbed's config folder), and ABOUT.md (the cameras for players).

### D-092: Borderless fullscreen (2026-10-16)
**Context:** F11 did nothing, and a maximized or resized window showed black bars. The bars are rule 8 working as intended: the 320x180 frame is only ever scaled up by whole pixels and letterboxed. A maximized window on a 1080p screen has a client area of about 1920x1017, so it drops to 5x (1600x900) with large bars; a true fullscreen 1920x1080 is exactly 6x, and 2560x1440 exactly 8x.
**Decision:** borderless fullscreen on the current monitor (winit `Fullscreen::Borderless`), never exclusive fullscreen (no display-mode changes, fast switching, nothing to restore after a crash).
- **Where:** in `engine-platform`, so every game gets it. The platform toggles on `window.fullscreen_key` (F11 by default) or Alt+Enter (always; the Windows convention), on a press that isn't a key repeat, before the app sees the key. `window.fullscreen` in `app.ron` starts in fullscreen (default false). Keys are otherwise code constants in the app (F1, F2) and the game (F3); this one is config because Wayne asked for it, which needed winit's `serde` feature (no new crates).
- **Presenters:** nothing changed. Both the GPU presenter and the softbuffer presenter already reconfigure their surface on `resized`, and the integer viewport (`render-api::integer_viewport`) is recomputed every present.
- **Frame clock:** a fullscreen switch stalls the next frame by about 0.2 s, which the sim counted as dropped time (67 to 133 ms per switch). Any resize now restarts the frame clock, like a render-mode switch (D-055). Measured after: 0 ms dropped over four switches.
- **Sizes that still leave bars:** only windows (fullscreen covers the monitor). Common fullscreen sizes: 1280x720 4x, 1600x900 5x, 1920x1080 6x, 2560x1440 8x, 3840x2160 12x, all exact. 1366x768 is 4x (1280x720) with 43 px side bars and 24 px top and bottom; 1920x1200 and 2560x1600 (16:10) are 6x and 8x with 60 and 80 px bars top and bottom; 3440x1440 ultrawide is 8x with 440 px side bars (an aspect ratio difference, not a scaling one). None are large enough to need anything now. Options if Wayne wants them gone later, none built: (a) crop: pick the next scale up and cut a few rows or columns off the frame edges (1366x768 at 5x would show only 273 of 320 columns and 153 of 180 rows, far too much; it suits only sizes just short of a multiple); (b) widen the internal resolution to match the screen's aspect ratio at the same height (for example 344x180 for 1366x768, 420x180 for ultrawide), which keeps whole pixels and fills the screen, but changes the field of view and the frame size per monitor; (c) fill bars with a palette color or a frame instead of black. Recommendation if it comes up: (b) for ultrawide and 16:10, since it keeps rule 8 and shows more of the world rather than less.
**Verified (UHD 630, 1920x1080 monitor):** F11 and Alt+Enter each switch 1280x720 to 1920x1080 and back on DX12, DX12 with F2 on soft, and `--safe-mode` (softbuffer); screenshots show the frame edge to edge with no bars. On OpenGL (`backend: Gl`) the window becomes 1920x1080, frames keep running at 60 fps with no errors, and a maximized GL window resizes and draws correctly, but screen captures of GL fullscreen (GDI and PrintWindow) show the old windowed image over black. This matches the Intel GL driver taking a window that covers the monitor into exclusive scanout, which GDI capture can't see. **Not verified:** what GL fullscreen looks like on the monitor; Wayne to check by eye. If it is wrong, the usual fix is a borderless window one pixel taller than the monitor on the GL backend. No 1440p monitor was available; 2560x1440 is 8x by arithmetic.

### D-093: Jerry, designed (milestone 4) (2026-10-17)
(D-092 is the borderless fullscreen toggle, committed on its own branch from `main`.)
**Decisions (Wayne):** written into GDD 1.0 (sections 6.4, 9, 18.1, 18.2, 22.4, 24).
- **Sight:** Jerry doesn't seek light, but light sets his sight range: lights on, far; lights off, only up close. A gunshot gives the ship away for a moment at long range; shooting *at* him does no harm and brings him in faster. Fog shortens his sight as it shortens the player's, while his fire still shows.
- **Suspicion:** hidden, read from his behavior (drift, turn toward the ship, roar, come in). Slow enough to reach the lights, not slow enough to relax. It falls more slowly than it rises.
- **The visit:** at most once a night, about 70% of nights, at a random time in the middle half of the night. A glow on the horizon about 30 s before he can see the ship, 60 to 90 s at a distance, then gone. No new skeletons while he is close; he counts as threat time.
- **The attack:** one breath along the ship. The electrics break, several lashings come loose, and the COMPASS™ is thrown off; the boiler is spared. Anyone on the open deck blacks out for about 15 s (30 for a skeleton's). A fire starts. It is a heavy setback because it can be avoided, but a delivery stays passable if the player responds well.
- **Fire (4b):** spreads in steps along the decks and ladders and destroys crates, the panel, and the cameras in its path; never sinks the ship; burns out on its own at a heavy cost. A burning ship is visible to Jerry while he is still about. The extinguisher hangs in the boiler room: hands full (no weapon, no work), a limited charge for a decently handled fire, refilled there, put down where the player stands (F). No skeletons climb aboard while the main deck burns, except a rare one that climbs into the flames, catches fire, and falls back into the sea.
- **No moon:** starlight only, which shows shapes and nothing more; the ship's lights are how the player sees. For now one switch on the bridge, pressed (not held). After the lighting pass: a few lanterns, a main light in the cabin, and lights below deck. With only the below-deck lights on, suspicion falls a little more slowly than when fully dark.
- **Milestone 4 is split:** 4a (Jerry and the lights), then 4b (fire and the extinguisher).
- **Melee, for later (milestone 7):** quiet, so useful near Jerry, but 3 to 5 hits per skeleton and more for tougher ones.
**Assumptions (mine, to confirm or change):** each melee hit staggers the skeleton and cancels its wind-up (otherwise melee trades hits and loses); the switch is on the bridge; 70%, 30 s, 20 s of being seen, and 15 s out are starting numbers in config; a developer key F7 summons Jerry, like F4 to F6; for now Jerry is a blocky greybox dragon in the fire colors.
**Proposed steps for 4a** (each a small commit, like milestone 3):
1. **Jerry's rules in the sim** (`games/tcs/sim`): the visit (roll, timing, the path past the ship), sight range from the lights, fog, and gunshots, suspicion rising and falling, the attack breaking the electrics, lashings, and COMPASS™ and blacking out anyone on deck, no new skeletons while he is near; the lights as sim state with a `Command` to switch them. Tests at 30 and 60 Hz, and voyage tests (dark ship unseen, lit ship attacked, a gunshot giving it away).
2. **No moon, and the lights in the picture:** starlight replaces moonlight in `look_test.ron`, and the ship's surfaces get brighter when the lights are on while the sea and sky don't. This needs **one change to the render boundary**: a per-draw light level (and, for step 3, a per-draw "glows through fog" flag) on `DrawItem`, in both renderers, with golden images updated. It is small, and the lighting pass will need per-draw light anyway, but it is the render boundary, so it waits for Wayne's OK.
3. **Jerry in the world:** the greybox dragon and its glow, which reads through the fog bands; the switch on the bridge ("PRESS E TO PUT OUT THE LIGHTS", a new press-not-hold kind of prompt); the cameras seeing by the same light.
4. **Sounds:** the distant roar, the wingbeats or rumble growing with distance, the breath; synthesized placeholders through `synth_sounds`.
5. **Pacing check** with the stand-in crew (it switches the lights off when it sees the glow), then playing, and closing 4a.

### D-094: Jerry's rules in the sim, step 1 of milestone 4a (2026-10-17)
**Built** (`games/tcs/sim/src/jerry.rs`, `config/jerry.ron`; every number a starting point to tune by playing):
- **The visit:** `Voyage::jerry_at`, drawn per night from a separate stream of the delivery seed (`seed ^ JERRY_STREAM`), so adding Jerry changed nothing else about a seed's night (every earlier test passes unchanged). 70% of nights, somewhere between 25% and 75% of the way through. The glow shows 1000 m out; 30 s later he is circling at 300 m for 60 to 90 s, with one closer pass in the middle (60 to 220 m, picked per visit); then 25 s to leave. Dawn ends a visit wherever it is.
- **Sight:** 350 m with the lights on, 90 m with them off, capped by the sea state's `fog_end` (Storm's 220 m hides even a lit ship at 300 m). With the lights on, he can see the ship about 28 s after the glow, and suspicion takes 20 s to fill, so **the breath comes about 54 s after the glow** if nothing is done (6 s of that is him coming in). Suspicion drains over 40 s.
- **Gunshots:** every shot (`run_arms` now collects the eye and aim of each) shows the ship as if lit for 3 s. One aimed within 8° of him adds half a suspicion.
- **What the player reads:** `Jerry::mood`, which is Unaware, Turning from 0.35, Roaring from 0.7, or Attacking. The suspicion number itself is never shown.
- **The breath:** damages the electrics, loosens 2 to 4 random intact crates to 0.15 (loose below 0.35), throws the COMPASS™ 35° off with no hold, and knocks out anyone with nothing solid within 12 m above their head for 15 s (`Health::knock_out`). Inside the bridge, the cabin, or below decks counts as sheltered; the open main deck and the quarterdeck outside the bridge don't. One breath per visit, then he leaves.
- **The director:** no skeletons spawn while he is about (from the glow until he is gone). The skeletons still to come wait, keeping their spacing (their times shift with the progress made during his visit). He counts as busy time.
- **The lights:** `ShipLights` on the ship, on at dusk and after sailing again. `Command::SetLights` stands in for the bridge switch until step 3.
- **Developer key F7** summons him (`Command::SummonJerry`). For now he shows only in the log and the inspector: nothing draws him until step 3.
**Pacing** (`pacing_report`, a stand-in crew that never switches the lights off, so every visit ends in a breath): 31 to 46% quiet, about 40% on average (was 33 to 48%, about 41%). That crew's response to Jerry comes in step 5.
**Checked:** unit tests (a lit ship spotted when expected and breathed on; a dark ship he never passes close to goes unseen; a close pass sees even a dark ship; suspicion drains more slowly than it rises; the moods in order; a gunshot reveals a dark ship for its 3 s; shooting at him adds suspicion and a wide miss doesn't; fog hides the ship; the same visit at 30 and 60 Hz; about 7 nights in 10). Voyage tests:
- the breath at about the same moment at 30 and 60 Hz, with everything breaking, the player on deck out for 15 s while the one on the bridge is not, and no skeletons during the visit
- a dark ship riding out a far visit
- a shot fired through the sim giving a dark ship away
- the visit coming at its scheduled point, gone in port, lights on after sailing again
- a snapshot mid-visit continuing exactly

### D-095: No moon, and the ship's lights in the picture, step 2 of milestone 4a (2026-10-17)
**Render boundary change (approved by Wayne):** `DrawItem` gains `light` (added to the scene's light level for that mesh, after `look::light_level`'s clamp; 0 for none) and `fog` (multiplies the unbanded fog factor; 1 as usual, 0 means it glows through fog, for Jerry in step 3). `DrawItem::new(mesh, model)` gives the defaults. `extract_meshes` takes a light for every mesh in the world, and an entity with a `DrawLight` component gets its own light and fog instead (the testbed passes 0). Both renderers apply the two values the same way. On the GPU they are a third vec4 in each draw's uniform (128 to 144 bytes; the stride stays 256 on the UHD 630), passed to the fragment as a flat varying. Water and sky are unchanged. The forward path applies them too.
**Checked:**
- A new GPU test (a plane with its own light and half fog) matches the CPU reference exactly: 0 of 57,600 pixels differ on OpenGL, and it passes on DX12.
- The parity scene now gives the hull its own light: software vs GPU 5 of 57,600 pixels differ on DX12, 6 on OpenGL (allowed 1%).
- An extraction test covers the given light and a `DrawLight` override.
- The golden images are unchanged, since a default draw renders exactly as before.
**No moon** (`config/look_test.ron`): the moon's ambient 0.15 and light 0.6 become starlight, an ambient of 0.06 and a 0.12 light from high above. **`ship_light` 0.45** is added to every mesh in the scene while the ship's lights are on: the ship, the instruments, the figures (skeletons, so creatures are lit like the ship around them, GDD 18.2), and the weapon in the player's hands. The sea and sky get none. The scene follows `Sim::lights_on` each tick, and the camera feeds see by the same light.
**Looked at** (`render_views`, which now also writes `bridge_dark`, `hold_dark`, `deck_dark`, `hull_dark`):
- Lights on, the ship reads much as before.
- Lights off, the deck is an outline against the sky, with the rail and mast just there. In the hold you see the crates' edges, and a skeleton reads as a pale shape.
- That is the "shapes and little else" Wayne asked for.
- One cost: with no strong light from one direction, lit surfaces are flatter than under the moon (tops and sides close in shade). The lighting pass (milestone 5) brings per-light shading, so I left it.
- All four numbers are in config for tuning by playing. There is no way to switch the lights in the game until the switch on the bridge in step 3.

### D-096: Jerry in the world, and the light switch, step 3 of milestone 4a (2026-10-17)
**Built:**
- **The switch:** on the bridge's starboard wall by the door (`voyage.ron`, `lights.switch_position`; an iron plate with a lever that tilts up while the lights are on). A new kind of job, a **press**: a workable with `hold_seconds` 0 is done on a fresh press of interact, once (`PlayerAction::was_held`). So holding E doesn't flicker the lights, and walking up with E already held doesn't flip it. It works **with a weapon out** (my call: it is a switch, and the moment Jerry shows is the worst time to make the player holster). The prompt reads "PRESS E TO PUT OUT THE LIGHTS" or "PRESS E TO TURN ON THE LIGHTS" (`ui.ron`, `lights_off` and `lights_on`), with no bar. `Command::SetLights` stays as a test and developer tool.
- **The lanterns** (layout solids of the "lantern" material) turn to dark glass while the lights are out. The clock and gauge faces still glow, like luminous dials: to revisit in the lighting pass.
- **Jerry:**
  - A greybox dragon 20 m long: body, head, and tail in the glowing fire ramp, with dark red wings beating 0.4 times a second.
  - He flies level at the ship's position plus `Jerry::position`, not riding its pitch and roll. He faces his way along the circle, faces the ship while coming in or once he has noticed it (mood Turning or more), and faces away while leaving.
  - His parts carry a `DrawLight`: no ship light, and the fire parts get 0.3 of the fog (`glow_fog`).
  - The first render showed a problem: at 600 m in a storm he was smaller than a pixel, so the "glow on the horizon" didn't exist. Now a glow box scales with his distance so it never looks smaller than 1.2° (`glow_min_degrees`): a few pixels on the horizon, hidden inside him up close.
  - All of this is in `config/jerry.ron` (presentation numbers the sim ignores, like `cameras.ron`'s).
- **The cameras** see Jerry and the dark the same way the player does: the feed draws the same scene, with the same lights.
**Looked at** (`render_views` adds `jerry`, `jerry_storm_dark`, and `switch`):
- Circling at 150 m with the lights on, he is a small bright body with dark wings, head-on toward the ship.
- At 600 m in a storm with the lights out, he is a bright orange point that stands out against the fog and dark sea.
- The switch's prompt reads correctly.
- Head-on he is a narrow shape; his size and look are greybox until his final design (GDD 24).
**Checked:**
- A unit test: a press job is done once per press, and is not done when interact was already held on arrival.
- A voyage test: from the bridge, a held press puts the lights out once, and the prompt changes. With the flintlock out, a press turns them on again.
- A test of his facing.
- fmt, clippy, the workspace tests, and dependency rules pass.

### D-097: Jerry's sounds and the switch click, step 4 of milestone 4a (2026-10-17)
**Built** (`config/audio.ron`, `jerry`, and `voyage.light_switch`; reacting to changes in Jerry's state after each tick, like the other ship sounds):
- **A roar** when his glow first shows, and again when he starts roaring at the ship (the mood the player reads as "very nearly coming in"). Both are scaled by distance.
- **A full roar** as he comes in to breathe fire, at full volume.
- **A wingbeat** every 2.5 s while he is about, scaled by distance.
- **The fire breath**, at full volume.
- **The light switch:** a sharp click either way (`calibrate.ogg` pitched up).
- **No sound in port.**
- **Distance falloff:** full volume within 40 m, 15% of it from 1000 m out, linear in between. There is no positional audio yet (audio pass, milestone 6), so he is heard all over the ship, like the boiler's warning hiss. That is fair: hearing him from anywhere is the warning that sends the player to the lights.
**Synthesized and reproducible** like the camera sounds (D-089), all mono 16-bit 44.1 kHz (about 440 KB of files together). The camera sounds remade bit for bit.
- `roar.wav` (1.8 s): a growling sawtooth falling from 110 to 55 Hz, with rasping filtered noise.
- `wingbeat.wav` (0.7 s): a deep whoosh with a 45 Hz thump.
- `breath.wav` (2.5 s): a roaring rush with a low rumble and crackles.
- Made by `synth_sounds` and credited CC0 as our own.
**Budget:** the roar is loaded twice (two cues name it), so about 1 MB of decoded sound at most, against 24 MB for audio. Not measured.
**Checked:** a test walks a whole visit: nothing while he is away; the far roar at 15%; a wingbeat 1000 m out, then a much louder one at 100 m after its interval; the roar on roaring; the full attack roar; the breath; no roar while leaving; the click when the lights go out. The shipped cues load. fmt, clippy, the workspace tests, and dependency rules pass. Not yet heard in play.

### D-098: The pacing check with Jerry, step 5 of milestone 4a (2026-10-17)
**The stand-in crew** (`pacing_report`) now also puts the lights out a set time after Jerry's glow shows and turns them on 5 s after he is gone. It runs twice: a crew in time (15 s) and one too late (60 s). Jerry's visit counts as busy in the report, as it already did in the sim.
**What it found:** a close pass could not be survived. With the closest pass at 60 to 75 m and the longest circling, he sees even a dark ship for 20 to 29 s, longer than the 20 s a lit ship takes to fill his suspicion. So a crew that did everything right was still breathed on (seed 2). **Fix (my call, to confirm):** a dark ship fills his suspicion more slowly, over 45 s (`dark_suspicion_rise_seconds`), while a lit ship or a gunshot still uses 20 s. The closest pass now takes him to turning and roaring (about 0.64) and he leaves. It is a real scare, and a gunshot during it is still a disaster. GDD 9 updated. A unit test covers the closest, longest pass.
**Results** (5 seeds; Jerry came on 3 of them, near the expected 70%):
- **In time (15 s):** no breaths. Quiet 30 to 43%, about 38% on average (was about 40% before Jerry). His visit takes about two minutes of a night, mostly in the witching hours: for example seed 2's witching hours went from 30% to 18% quiet.
- **Too late (60 s):** a breath on all 3 visits. The deliveries came in at 5, 6, and 8 crates of 8 (6 needed), so 2 of 3 still passed with the crew's slow fixes (electrics after 40 s, lashings after 30 s, the COMPASS™ after 20 s). That is a heavy setback that can be survived, as designed (GDD 9, 1.0). A crew 45 s late still escapes: the breath comes at about 48 s, so that is the real window from the glow.
- Crate counts move a little between the two crews even without a breath (seed 2: 6 then 5 of 8), because the sim's random draws differ once anything changes. Five seeds can't say more.
**Recommendation:** keep the interim ~40% quiet. Jerry fills only one stretch of a night, and only on most nights, so the move toward 10% quiet (GDD 5.4) waits for the fire (4b) and storms. The real test is playing: whether 30 s of warning and the run to the bridge feel tense rather than unfair, and whether he is heard and seen early enough. Every number is in `jerry.ron` and `audio.ron`.
**Checked:** fmt, clippy, the workspace tests, and the Jerry unit and voyage tests pass, with the report run as above.

### D-099: After playing 4a: the glow, the dark, the color depth, and the order (2026-10-17)
**Wayne, after playing 4a** (everything else felt fine):
- **Jerry's warning is too small:** in the distance, he should light up basically the whole horizon in his direction.
- **The dark is too bright:** barely enough to make out colors. The player sees by the sky and the sea being brighter than the ship, which gives shapes away and little else.
- **The look should move off the single hand-picked palette to a limited color depth.** The same feel, but light can have color: Jerry's glow tinting sky and fog, warm lanterns, a cold starlit deck, and fire. This changes rule 8 in CLAUDE.md and the handoff, so it is **its own step, proposed first and approved before code**. Color depth stays a fixed part of the look, not a graphics setting, because darkness is gameplay.
- **Order:** finish 4a with the color-depth change, then the horizon glow and the darker night, and close it. Then the lighting pass (5). Then 4b, the fire: fire is mostly light, so it is built once the lighting exists.
- **Lighting plan (confirmed):** lower settings use lighting baked on the developer's machine and shipped with the game; higher settings light live.
  - My additions, which Wayne agreed with: bake each light on its own and add up the ones switched on while playing, since there will be several lights to toggle.
  - Light moving creatures from a coarse grid of baked light.
  - Fire is always lit live.
  - Live lighting must match baked lighting's brightness, so no setting sees more in the dark.
- **Smoke in fires:** heavy smoke on a burning deck and the decks below cuts what you can see to a few meters: enough to find your way, part of the challenge, true to real fires. It is distance fog with a smoke color and a short range while the player is in it, so the software renderer draws less there. The saving is small (the frame is already well inside budget); the real reason is play. GDD 9 and 22.4 updated.

### D-100: A limited color depth instead of one hand-picked palette (2026-10-17)
**Decision (Wayne, approving my proposal after playing 4a):** the look moves from one fixed palette of 32 hand-picked colors to a fixed, limited color depth, so light can have color (Jerry's glow, warm lamps, cold starlight, fire). Same feel: 320x180, integer scaling, banded light and fog, ordered dithering, one pixel density, no smooth gradients. Rule 8 in CLAUDE.md and section 5 rule 2 of the handoff are rewritten. The depth is part of the look, not a graphics setting, since darkness is gameplay.
**How it works:**
- **The palette** is a color cube plus extras. The cube is 6 levels per channel (0, 24, 52, 92, 150, 230; closer together in the darks), 216 colors. The extras are the old 32 hand-picked colors, kept as `extra_colors` (the night's dark blues, browns, and greys). That makes 248 colors, still one byte per pixel. So the frame, the VHS effect, the on-screen text, how frames are shown, and the software renderer's output are all untouched.
- **Materials** have a base color, or a hand-made list of colors (the sky and the stars).
- **Light has a color from a small set of tints:** white, starlight (8c9fd6), lamplight (ffe2b0), and fire (ff9a5a).
- **Ramps are generated:** each material gets one ramp per tint, 6 colors from base times tint down to black, each snapped to the nearest palette color. Shading is unchanged (light picks a ramp step and dithers to the next), so a surface still dithers between just two colors.
- **The tint:** the scene has one (starlight). A draw's own light (the ship's lamps) has its own, and wins where it is the stronger (`look::draw_light`). The GPU reads the row `material * tint_count + tint` from the same ramp table.
- **Config:** `look_test.ron` names the scene's tints (`starlight_tint`, `ship_light_tint`). `DrawItem`, `DrawLight`, and `Lighting` gained a `tint`, and `extract_meshes` takes a base `DrawLight`.
**Changed from the proposal:**
- The proposal multiplied light into each color channel and dithered each channel separately. That would mix up to four colors on one surface, a speckle noisier than today. The per-tint ramps (how Quake did colored light on a fixed palette) keep two-color dithering.
- The first preview had different levels per channel: greys and creams drifted purple and green as they darkened. Shared levels plus the old colors fixed that.
- Plain nearest-color matching turned canvas olive. Matching now weighs hue twice as much as brightness (in YCoCg), so a shade keeps its hue as it darkens.
**Looked at:** `look_preview` and before/after `render_views`.
- The ship looks much as before, warmed by lamplight.
- Skeletons read as warm bone where they were grey-blue.
- With the lights off the hold is darker and nearly colorless (the direction Wayne asked for).
- The sea is darker than before under starlight. The next step (the darker night) tunes the sea to sit brighter than the ship.
**Checked:**
- New look tests: the cube, snapping, generated ramps under a tint, emissive ignoring tint, a draw's tint winning, validation.
- The GPU per-draw test now also covers a draw's lamplight winning over starlight: 0 of 57,600 pixels differ from the CPU reference on OpenGL and DX12.
- Software vs GPU: 6 of 57,600 pixels differ on DX12, 7 on OpenGL. The sky is 6 pixels off on OpenGL, as before.
- The golden cube scene was rewritten and looked at.
- The forward test now checks for many colors, mostly outside the palette, instead of "more than the palette".
- fmt, clippy, the workspace tests, and dependency rules pass.
**Budgets:** the software renderer takes 5.09 ms average on 2 threads (7.85 ms worst) of 10, unchanged. Ramp rows go from 12 to 48 (one byte each per color), and each draw's uniform gains one float.

### D-101: A darker night (2026-10-17)
**Wayne, after playing D-100:** with the lights off it was still easy to see, and the game was fully playable. Lights out should leave the player going off almost nothing.
**Why it was bright:** starlight was an ambient of 0.06 plus 0.12 from above, so every surface got 0.06 to 0.18 of light. A ramp has 6 steps, so that light put the whole ship on the darkest colored step (20% of the base color), dithered only lightly toward black. Every face was a readable dark grey, and the hold got the same starlight as the open deck, since nothing blocks light until the lighting pass.
**Changed** (`config/look_test.ron`, config only):
- **Ambient 0.06 to 0:** faces turned away from the sky are now black.
- **Starlight 0.12 to 0.05:** faces toward the sky are a sparse dither of that darkest step, about 1 pixel in 4.
- **`ship_light` 0.45 to 0.55:** makes up for the starlight lost under the ship's lights, so with the lights on the ship looks about as before.
**Looked at** (`render_views`, before and after):
- **Lights out:** the deck reads as a black shape against the sky and the fogged horizon, with a faint scatter of dots on the planking. In the hold the crates and the ladder are faint dotted outlines, and a skeleton is a few dots. On the hull, a climbing skeleton is a silhouette only where it stands against the sky.
- **Lights on:** about as before.
- **The sea near the ship** is now as black as the hull. Only the sky and the fogged sea toward the horizon are brighter than the ship, which is what was asked for (D-099).
**Tradeoffs to judge by playing:**
- GDD 18.2 asks that moving figures stay visible in the darkest bands. In the hold they barely are now, so with the lights out the player relies more on sound (the rattle, the knocks). That is the cost Wayne asked for.
- The hold is still lit by starlight like the open deck. Below decks should really be darker than the deck. That waits for the lighting pass (5), which bakes starlight with occlusion.
**Checked:** the `tcs-game` tests pass. The CPU/GPU parity and golden tests use their own scenes and are unaffected.
**Played** (Wayne): good for now; tune later if needed.

### D-102: Jerry's glow on the horizon (2026-10-26)
**Render boundary change (proposed and approved by Wayne):** an optional `Glow` in the `RenderSnapshot`, like the `Vhs` one but part of the scene (`copy_scene_from` copies it, so the camera feeds see it).
- **What it holds:** a bearing (`toward`, world space), a strength from 0 to 1, how far it reaches to either side and up (and down over the sea) in degrees, and a hand-made ramp, the new `glow` material in `look.ron` (ffc15e, f07a24, c2401a, 7a1f0e, 5c3a12, brightest first).
- **The reference (render-api `glow`):** `Glow::prepare` gives a `GlowFrame` once a frame. `GlowFrame::factor` is strongest at the bearing on the horizon. Across, it is the cosine of the angle to the bearing measured against the cosine of the width; up, it is the sine of the elevation against the sine of the height. `glow::over` bands the factor like fog, dithers by it, and picks the color from the ramp by the same factor.
- **Where it shows:** over the sky, and in place of the fog color wherever fog is drawn (meshes and the sea far off). The ship is not lit by it: real light on surfaces is the lighting pass (5).
- **Both renderers:** the software renderer calls the reference (the view ray turned into the world by the camera's rotation). The retro GPU path mirrors it in `look.wgsl` (`lit_index`, `glow_factor`, `glow_over`; `shade_lit` now takes the fog color) with two more vec4s in the frame uniform (368 to 400 bytes). It needs no new pass and stays within the downlevel limits. The forward path ignores it.
**Changed from the proposal:** the first version measured the falloff in angles (`acos` and `asin` per sky or fog pixel). With a full-screen glow, the software renderer's worst frame reached 10.1 ms of its 10 ms budget (6.5 ms average on 2 threads). Measuring in cosines and sines worked out once a frame needs no trigonometry per pixel: 5.9 ms average, 8.9 ms worst. It also makes the middle of the glow broader, which reads better as "the whole horizon in his direction".
**The game** (`config/jerry.ron` `horizon_glow`, presentation only):
- `JerryFigure::tick` gives the scene a glow toward him each tick. The scene aims it from the camera.
- **Strength:** full (1.0) from 250 m out, fading to 0.3 at 40 m (by then he is in plain sight). It fades in over 4 s as he first shows and out over 4 s as he goes.
- **Reach:** 70° to either side, 14° up and down.
**Looked at** (`render_views` adds `jerry_far` and `jerry_far_calm`, 900 m out with the lights off, past the fade-in):
- A wide orange band lights the horizon in his direction, brightest where sky meets sea at his bearing. The ship stands against it as a black silhouette.
- In a storm (`jerry_storm_dark`, 600 m), more of the scene is fog, so more of the sea glows. In fog the player has the edge (GDD 9).
- Circling at 150 m, the glow is weaker and lower, under him.
**Checked:**
- Unit tests for the factor (full at the bearing, halfway out, up, and down, none outside, straight up, no bearing) and for `over`.
- A test of his glow strength by distance and phase.
- A new parity scene: a glow over the sky and fogged sea, with more than 2.5% of the pixels glowing. Software vs GPU: 2 of 57,600 pixels differ on DX12 and on OpenGL. The full scene is unchanged (6 on DX12, 7 on OpenGL), and the golden images are unchanged (no glow draws exactly the old picture).
- fmt, clippy, the workspace tests, and dependency rules pass.
**Budgets:** `soft_bench` now always draws the glow at full strength, so it times the costliest night.
**To judge by playing:** whether the glow is big and bright enough as a warning, and whether its fade as he comes close feels right. Every number is in `jerry.ron`, and the colors are in `look.ron`.

### D-103: Jerry passes by, and his glow centers on him (2026-10-31)
**Wayne, after playing D-102:**
- Jerry flies high, but his glow sat on the horizon below him and looked like a sunset. It should follow him up and down too, so the dragon himself reads as glowing.
- **He should pass by, not circle:** circling implies he has seen the boat.
**The glow** (render-api `glow`, both renderers):
- `Glow::toward` now points at the glow's center, elevation included. `GlowFrame` gains `sin_elevation`, and the falloff above and below is measured from the center's sine instead of from the horizon. On the GPU it goes in the frame uniform's spare slot (`glow_s.z`).
- The game already aimed the glow at his real position, so it now centers on him.
- After looking at it, the reach changed from 70° by 14° to **40° wide and 18° high** (`jerry.ron`). The wide band still read as a stripe across the sky. The rounder shape reads as a halo around him up close, and as a glowing dome on the horizon centered on him far off.
- Parity: the glow scene now puts the center above the horizon. 2 of 57,600 pixels differ on DX12 and OpenGL. `soft_bench`: 5.9 ms average on 2 threads, 8.5 ms worst.
**The pass** (`tcs_sim::jerry`):
- **The path:** a visit is a straight line in ship space, set when he arrives: the bearing of its closest point (`pass_bearing`), how close it comes (`pass_distance`, picked between 60 and 220 m, the old closest-pass range), and which way he flies (`side`).
- **Speed and timing:** he flies at `speed`, 22 m/s, from the horizon (1000 m) to the far horizon, about 90 s in all, and is then gone. The phase is now `JerryPhase::Passing`; `Approaching` and `Circling` are gone, and so are their tunables (`approach_seconds`, `linger_seconds`, `circle_distance`, `closest_distance`, `circle_degrees_per_second`).
- **Suspicion, the attack, and leaving after the breath are unchanged.** Once he has noticed the ship (mood Turning), his figure faces it as he flies on (his head turns). While unaware, he faces along his line.
- **The glow's fade-out** now comes at the end of the pass. It also fixes a bug: the fade after a breath read `phase_seconds`, which was never set for leaving. It now uses `leave_seconds`.
**What changed in play, by the numbers:**
- **Lit ship:** the breath comes about 52 s after the glow on the farthest pass (it was about 54 s). A lit ship is always seen: even the farthest pass keeps a lit ship in sight for about 25 s, longer than the 20 s its suspicion takes to fill.
- **Dark ship:** the closest pass (60 m) sees a dark ship for only about 6 s, so his suspicion reaches about 0.13. He doesn't turn; he flies on. The close-pass scare from D-098 (turning and roaring) is now rare. Close passes are survivable with no help from the slower dark rise. A gunshot during one is still a disaster.
- **Pacing** (5 seeds; Jerry came on 3):
  - A crew in time: no breaths, 30 to 44% quiet, about 39% on average (was about 38%).
  - A crew a minute late: a breath on all 3 visits, and all 3 deliveries passed (6, 6, and 7 of 8; 6 needed).
**Checked:**
- New unit tests: he flies a straight line past (nearest at the pass distance, every point on the line, across the sea, the expected time); the closest pass glimpses a dark ship and flies on; the glow centered above the horizon is as strong above as below and fainter at the horizon; his facing along the pass and toward the ship once he has noticed it; the glow fading in and out over a pass.
- The voyage tests were updated (`pass_distance`, `Passing`, waiting until he is within lit sight).
- fmt, clippy, the workspace tests (GPU tests on DX12 and OpenGL), and dependency rules pass.
**To judge by playing:** the pass's speed and distances, and whether the halo reads as his fire. Every number is in `jerry.ron`. If close passes should scare more, the lever is `dark_suspicion_rise_seconds` (45 s now).
**Played** (Wayne): perfect as-is.

### D-104: Milestone 4a (Jerry, no moon, the ship's lights) closed (2026-11-01)
**Built and played (D-094 to D-103):**
- **Jerry's rules in the sim:** about 7 nights in 10, one visit in the middle half of the night. He sees a lit ship from far off and a dark one only up close; a gunshot gives the ship away; fog shortens his sight.
- **Suspicion and the breath:** hidden suspicion, read from his behavior. The breath breaks the electrics, loosens lashings, throws the COMPASS™ off, and blacks out anyone on the open deck. No skeletons spawn while he is about.
- **No moon, and the ship's lights:** the ship's lights in the picture through a per-draw light and fog on the render boundary. A press-not-hold switch by the bridge door.
- **Jerry in the world:** his greybox figure, his sounds, and his glow over the sky and fog, centered on him.
- **His path:** he passes by in a straight line and never circles.
- **The look:** a limited color depth with colored light, and a dark night in which, with the lights out, the ship is a near-black shape against the sky.
- **Pacing:** about 39% quiet with a crew that reacts in time. A crew a minute late is breathed on and can still pass.
**Carried forward:**
- **Lighting pass (milestone 5):** the hold still gets the open deck's starlight until it is baked with occlusion (D-101). The glow does not yet light the ship's surfaces, and the lanterns and below-deck lights come then (GDD 6.4).
- **Fire (4b):** the fire his breath starts, after the lighting pass (D-099).
- **Later:** Jerry's final look and how his visits change across deliveries (GDD 24).
- **Not merged:** borderless fullscreen (D-092) is still on its own branch.
**Next:** the lighting pass, proposed before any code since it touches the render boundary and the asset pipeline.

### D-105: The lighting pass, designed (milestone 5) (2026-11-01)
**Decisions (Wayne, choosing between proposed options):**
- **Light is baked at mesh corners**, with the ship's boxes split into cells of about 0.75 m. Light changes in chunky, banded, dithered steps across a surface. Lightmaps (light textures) were the alternative, with finer light but texture coordinates on every mesh and texture sampling in the software renderer.
- **Every setting uses baked light** for the ship's lights. Live lights arrive with the fire in 4b, as moving lights added on top of the baked ones. Whether a high setting gets anything more is decided later. **Why:** live light without shadows would shine through the decks, so a higher setting would see more in the dark, against D-099. Live shadows from point lights are costly and awkward on OpenGL.
- **Two switches:** the bridge switch for the deck lanterns and the cabin's main light, and a second switch below deck for the lights there, which show less from outside (GDD 6.4).
**My defaults (to confirm or change):**
- The below-deck switch is at the foot of the main hatch ladder on the lower deck.
- Starlight is baked as how much open sky each corner can see, so the hold is dark when the lights are out.
**Steps** (each a small commit; render-boundary details shown before they are built):
1. **The ship's lights as data** (position, tint, strength, reach, switch), and the second switch in the sim, with Jerry's sight by which lights are on.
2. **Splitting the ship's boxes** into cells, with the software renderer timed against its budget before going on.
3. **The baker:** a new engine crate with no GPU code. It bakes per-corner light for each light (rays against the ship, so decks and walls block it) and the sky's share for starlight. The result goes to a versioned file in `assets/`, with a test that fails when it no longer matches `ship.ron`; developer builds bake at startup when it is stale.
4. **The render boundary:** per-corner baked light for each light group alongside the meshes, and each group's on/off brightness and tint in the snapshot. Both renderers combine the groups that are on at each corner (the strongest light's tint wins) and shade per pixel as before. The software renderer interpolates light with perspective correction. A parity test, and new golden images.
5. **Creatures lit from a grid of baked light** (about 1 m): skeletons, Jerry near the ship, and the weapon in hand, through the existing per-draw light.
6. **More lights:** a few lanterns on deck, the cabin's main light, and lights below deck.
7. **The skeletons' dripping water** (from milestone 2; built in D-112).
8. Playing it, then closing milestone 5.

### D-106: The lights and switches as data, step 1 of the lighting pass (2026-11-01)
**Built:**
- **Switches** (`voyage.ron`, `lights.switches`): each has a name, a position, which way it faces out of its wall, and whether its lights show from outside the ship.
  - **The bridge switch** (the deck lanterns and the cabin) shows from outside.
  - **The below-deck switch** doesn't. It is on the port hull wall by the aft hatch ladder (x -4.55, 1.3 m above the lower deck), my default from D-105.
- **The sim state:** `ShipLights` is now one bit per switch (at most 32), all on at dusk and after sailing again. `LightSwitch { index }` marks each switch's entity.
- **Jobs and commands:** the jobs are `Job::LightsOff { switch }` and `LightsOn { switch }`. `Command::SetSwitch` sets one switch; `Command::SetLights` still sets them all (a test and developer tool, and what the pacing crew uses). `VoyageStatus` gains `switches_on`.
- **Jerry** (`Sight::inside_lights_on`): he sees the ship from far off only while lights that show from outside are on. With only the lights below deck on, his suspicion falls over `inside_lights_fall_seconds` (60 s) instead of 40 s (GDD 6.4).
- **Lamps** (`ship.ron`, `layout.lamps`): name, position, tint, strength, reach, and switch. These are for baking (step 3); the sim only checks that each names a switch (`SimError::UnknownLampSwitch`).
  - The bridge lantern, on the bridge switch.
  - A lamp in the hold and one in the boiler room, on the below-deck switch.
  - More lanterns and the cabin's main light come in step 6 (placed in D-109, drawn in D-111).
**The game:**
- Both switches are drawn, each with its lever pointing out of its own wall.
- **Prompts:** one per switch in `ui.ron` ("PRESS E TO PUT OUT THE LIGHTS", "... THE LIGHTS BELOW").
- **The click** plays when any switch flips.
- **Until the bake:** the ship still gets `ship_light` everywhere while any switch is on. Which light falls where comes with the bake (steps 3 and 4).
- **`render_views`** adds `switch_below`.
**Checked:**
- Unit tests: the switch bits; a lamp naming a missing switch; the lights below deck slowing his forgetting.
- Voyage tests: the bridge switch puts out only its lights; the below-deck switch works only its own.
- Audio test: the click for the switch below deck alone.
- fmt, clippy, the workspace tests, and dependency rules pass.

### D-107: The ship's surfaces in cells, step 2 of the lighting pass (2026-11-01)
**Built:**
- `MeshBuilder::add_box_cells` (engine-assets) splits each face of a box into a grid of cells no bigger than a given size. Vertices are shared within a face, and each face keeps its own normal.
- The game builds every layout solid this way, with cells of `light_cell` (`look_test.ron`, 0.75 m; 0 keeps faces whole). Ladders, instruments, figures, and the weapon stay as they were: the baker only needs the ship's surfaces.
**Measured** (`time_views`, a new ignored test that times the software renderer on the game's own scene; release build, 2 threads of an i5-9400):
- **Triangles:** from 1,524 to 16,104.
- **Bridge:** 5.07 to 6.41 ms average (worst 7.12).
- **Deck:** 4.18 to 5.25 ms (worst 5.95).
- **Hold:** 4.38 to 5.40 ms (worst 6.18).
- **Budget:** 10 ms on an older dual-core. That leaves room for step 4's light interpolation and Jerry's glow (about 0.8 ms at full strength, D-102), but the margin is smaller. If it gets tight, a coarser cell (1 m) or cells only on the faces light reaches are the levers.
- **Memory:** about 10,000 more vertices at 16 bytes, about 160 KB (meshes budget 8 MB).
**Looked at:** `render_views` with and without cells are the same picture. Most views match byte for byte; the deck and hull views each differ by one pixel where cell edges meet. Flat shading is unchanged, so the cells are invisible until baked light is stored at their corners.
**Checked:** a unit test (cells per edge, vertex and triangle counts, the same area facing each way as the whole box, no splitting at 0); fmt, clippy, the workspace tests, and dependency rules pass.

### D-108: The light baker, step 3 of the lighting pass (2026-11-01)
**Built:**
- **`engine-light-bake`**, a new engine crate with no GPU types. It is checked by `tools/check-deps.sh` with the other pure crates.
  - It bakes light at every corner of the given surfaces.
  - **Point lights** add `strength * (1 - distance / reach) * cos(angle)` to their channel where the corner can see them; the surfaces themselves block light.
  - **The sky** (channel 0) is the share of 64 fixed, cosine-weighted rays per corner that point upward and travel 200 m without hitting anything.
  - Rays are tested through a bounding volume hierarchy over the triangles. The work is split per corner over the job interface, and the result is the same every run.
- **`engine-assets` `light`:** `LightBake` (per mesh, per vertex, 8 channels of 0 to 255, and a key), a versioned file kind (`AssetKind::LightBake`), and `stable_hash` (FNV-1a; the standard library's hash isn't promised to stay the same).
- **The game** (`light.rs`):
  - **Channels:** channel 0 is the sky, and channel `1 + i` is the lamps of light switch `i`, so up to 7 switches.
  - **What is baked:** every layout solid but the glowing lanterns, in ship space.
  - **The shipped file:** `assets/light/ship.bake` (80 KB for 10,318 corners) carries a key hashed from the solids, the lamps, the switch names, the cell size, the bake settings (`look_test.ron`, `bake`), and `BAKE_VERSION`.
  - **Loading:** at startup the game uses the shipped bake when its key matches. Otherwise it bakes then and logs it: 0.03 s in a release build, 0.24 s in a debug build. A stale bake costs a moment at startup, never a crash.
  - **Keeping it current:** a test fails while the shipped bake is stale, like a golden image. `UPDATE_BAKE=1 cargo test -p tcs-game shipped_light_bake` rewrites it.
  - The inspector's Game window says whether the bake was shipped or baked, and its size.
**What it found** (a test checks these):
- **The sky:** the main deck sees 0.79 of it on average (the rails and rigging take some). The lower deck floor sees 0.09; 83% of it sees under 0.1, and what it does see comes in through the hatches, up to about 3 m from them.
- **The lights below:** they reach 0.27 on the hold floor under the hold lamp, and nothing on the main deck above.
**Not drawn yet:** the renderers and the snapshot don't use the bake until step 4. The picture is unchanged.
**Checked:**
- Unit tests in the new crate: a lamp's falloff and facing; a deck's shadow; the sky open, covered, and at an edge; the same bake twice; the sky rays' spread; the tree against testing every triangle.
- The light bake file round trip.
- The game's two bake tests.
- fmt, clippy (also the shipping build), the workspace tests, dependency rules, and cargo deny pass.

### D-109: Baked light drawn, step 4 of the lighting pass (2026-11-01)
**Render boundary change (laid out and approved by Wayne):**
- **`Mesh::light`:** baked light per vertex, 8 levels each, empty when not baked. Mesh files are now version 2; version 1 files still read, as unbaked.
- **`Lighting::channels`:** 8 `ChannelLight`s (scale and tint), the channels as they are this frame.
- **The `Renderer` trait and `DrawItem` are unchanged.**
**How a baked surface is shaded** (`look::baked_light`, the reference):
- Each channel's level is interpolated across the triangle with perspective correction.
- Per pixel, each level is multiplied by its channel's scale; they are summed and clamped, and the tint comes from the channel giving the most. Then `draw_light` adds the draw's own light, and the ramp, dither, and fog are as before.
- Unbaked meshes are shaded exactly as before (the golden images are unchanged).
**Changed from the plan:** the plan mixed the channels at each corner and took the tint from a triangle's first corner. On OpenGL, 1,054 of 57,600 pixels differed, because OpenGL takes flat values from a different corner than DX12 and the CPU. Mixing per pixel removes any dependence on corner order. It is also finer: tint boundaries fall per pixel instead of per triangle. Software and GPU now match exactly, 0 of 57,600 pixels, on DX12 and OpenGL.
**In the renderers:**
- **GPU:** a second vertex buffer per mesh (zeros when not baked), a baked flag in the draw uniform, and the channels in the frame uniform (400 to 464 bytes). The fragment shader mixes the levels.
- **Software renderer:** the clipper and rasterizer carry a baked triangle's 8 levels over w (`TriShade`).
**The game:**
- **What is baked:** the solids and the ladders. Baked surfaces get no flat `ship_light`.
- **Channels:** channel 0 is the sky at `sky_light` (0.06) in starlight. Channel `1 + i` is switch `i`'s lamps at `lamp_light` (1.8) in lamplight while the switch is on.
- **Lamps placed now** (pulled forward from step 6, as recommended):
  - On the bridge switch: the bridge lantern, a lamp in the bridge, the cabin's main light, four rail lanterns, one on the mast, and one on the quarterdeck.
  - On the below-deck switch: two in the hold, and two in the boiler room, one of them over the valve.
  - Only the bridge lantern is drawn; the fixtures come in step 6.
- **Not baked yet:** instruments, crates, figures, and the weapon in hand keep the flat `ship_light` while any switch is on, until the grid of baked light (step 5). For now they look brighter than what's around them.
**Looked at** (`render_views`):
- **Lights on:** pools of warm light on the deck, bridge, cabin, hold, and boiler room, fading into shadow where decks and walls block it.
- **Lights out:** the deck is a silhouette under the stars, and the bridge, hold, and boiler room are near black (a little sky shows under the hatches). That is what D-101 asked for, now with occlusion.
- **One fix while looking:** the boiler room lamp was off to one side, so the boiler's valve side got no light at all. It now hangs over the walkway beside the valve.
**Measured** (`time_views`, 2 threads of an i5-9400, release):
- **Averages:** the bridge 7.1 to 7.3 ms (was 6.4), the deck 5.7 to 6.0, the hold 5.8.
- **Worst frames:** usually 6.5 to 9.3 ms. Over three runs, two single frames of 18 and 29 ms in 600 did not repeat; I take them for the machine, not the renderer.
- `soft_bench` (with Jerry's glow) averages 6.3 ms, 9.0 ms worst. Budget 10 ms.
- **Memory:** about 90 KB for baked light on the CPU, and the same again on the GPU.
**Checked:**
- New tests: the mesh format v1 upgrade and a baked mesh round trip; `baked_light` mixing; perspective-correct baked light in the software rasterizer; a baked parity scene (exact on both backends); the bake's sanity test.
- fmt, clippy (also the shipping build), the workspace tests (GPU tests on DX12 and OpenGL), and dependency rules pass.
**To judge by playing:** how bright the lamps are (`lamp_light`, and each lamp's strength and reach in `ship.ron`), and whether the dark is still dark enough. After changing lamps, `UPDATE_BAKE=1 cargo test -p tcs-game shipped_light_bake` ships a new bake (the game bakes at startup meanwhile).

### D-110: Creatures and props lit from a grid of baked light, step 5 of the lighting pass (2026-11-01)
**Built:**
- **`LightGrid`** (engine-assets `light`): baked light at points spaced evenly through a box, a level per channel at each point, like a mesh corner with no surface. Points inside something solid are **closed**: they hold no light and are left out when sampling, so a figure by a wall isn't darkened by the wall's inside. `sample` blends the eight points around a position (trilinear) over the open ones; outside the grid it gives nothing.
- **The bake file** is version 2: a `LightBake` can carry a grid. Version 1 files still read, with no grid.
- **`engine_light_bake::bake_grid`**: the light at every open point, with the surfaces blocking it. A point has no surface, so a lamp adds `strength * (1 - distance / reach)` with no facing; the sky is the share of the upper half it sees.
- **`extract_meshes_lit`** (render-api): like `extract_meshes`, but each draw without a `DrawLight` of its own takes its light from a function of its world position. **The render boundary is unchanged:** it is the existing per-draw light (D-095), as D-105 planned.
**The game:**
- **The grid** covers the ship's solids plus one spacing, at `bake.grid_spacing` (1 m; `look_test.ron`): 13 x 26 x 40 points, 1,757 of them closed (inside or within 5 cm of a solid). It is baked and shipped with the rest (`assets/light/ship.bake`, now 207 KB; the grid is 118 KB). `BAKE_VERSION` is 2.
- **What it lights:** everything that isn't baked: skeletons, crates, instruments, the switches, the weapon in hand (sampled where the player stands), and Jerry's wings, should he come within the lamps' reach. Each draw samples the grid at its own origin, in ship space. The light is the sum of the channels of the switches that are on, times **`figure_light`** (1.5), in lamplight.
- **The grid's sky is left out:** what isn't baked still gets the scene's faint starlight from above, as before, even below deck. Leaving it out of the grid keeps the boundary unchanged; occluding starlight for figures would need a per-draw scale on the scene's light. The starlight is faint (D-101), and a few dots on a skeleton in the dark hold help GDD 18.2's "moving figures stay visible".
- **`ship_light`** is now only the fallback when the bake has no grid (a bake that doesn't match the ship).
**Tuned while looking:** `figure_light` started at 0.9 (my guess, halving for faces turned away). Next to the surfaces' `lamp_light` (1.8, with a facing factor), crates came out darker than the floor around them. At 1.5 they match their surroundings: crates near a hold lamp read like the floor beside them, a skeleton by a deck lantern is brighter than before, and things away from the lamps are dimmer than the old flat 0.55.
**Looked at** (`render_views`, before and after): the hold (crates and the skeleton on the ladder now as bright as the hold around them, no longer lit evenly), the bridge (nearly the same), the swing on deck (the skeleton brighter beside a lantern), and the boiler (the valve wheel brighter under its lamp). With the lights out, nothing changes.
**Checked:**
- New tests: the grid's layout, blending, and closed points; the version 1 bake upgrade and a round trip with a grid; `bake_grid` (a lamp's falloff, a roof keeping the sky off, a wall's shadow, closed points); `extract_meshes_lit`; the shipped grid (the hold lit by the switch below and not the bridge's, the deck the other way, nothing off the ship).
- fmt, clippy (also the shipping build), the workspace tests, and dependency rules pass.
**Budgets:** the renderers do the same work as before (one light per draw). Sampling is a few dozen multiplies per draw, with no allocation (the extraction test still passes). The bake grows by 118 KB (meshes and baked light budget 8 MB); baking at startup takes 0.54 s in a debug build when the shipped bake is stale.
**To judge by playing:** `figure_light`, and whether creatures in the hold with the lights out are too visible from the starlight. If so, the lever is a per-draw scale on the scene light (a small boundary change).

### D-111: Lanterns at every lamp, step 6 of the lighting pass (2026-11-01)
**Built:**
- **A lantern at every lamp** in `ship.ron` (13): glass centered on the lamp's position, an iron cap, and an iron rod. The rod runs straight out along the ship's axes to the nearest solid face within `mount_reach` (1 m); a lantern resting on something, or with nothing that close, has none. So the lamps' positions decide the fixtures, and there is nothing to keep in step between two lists.
- **Each lantern glows by its own switch.** Before, the one drawn lantern glowed while *any* switch was on; now the hold's lanterns go dark with the switch below deck and the deck's with the bridge switch. Lit glass is in the emissive `lantern` ramp with `glow_fog` (0.7) of the fog, so it reads through fog; dark glass is iron, lit by the grid of baked light like the rest of what isn't baked.
- **Not baked, not solid:** lanterns don't block their own light or anyone's, and players don't bump into them (none hangs at head height).
- **The old `bridge_lantern` solid is gone** (it was the only solid of the `lantern` material, and the bake and the scene skipped it by material). Every solid is now baked.
- **`look_test.ron` `lanterns`:** `glass` (0.3 x 0.4 x 0.3 m), `mount_reach`, `glow_fog`. The cap and rod sizes are constants, like the ladder's rails and rungs.
- **`LookTest::new` takes the switches** (`LightsConfig`), to know which switch lights each lantern.
**Lamps moved, so each lantern sits somewhere sensible** (the bake moved with them):
- The four rail lanterns stand on the bulwarks (x ±4.8, y 3.2), and the quarterdeck lantern on its port side (-4.8, 6.2, 10.0). They were floating inboard of the rails.
- The bridge lantern is on the bridge's front wall beside the door (2.7, 6.8, 11.75), on a short bracket. It was beside the wall's corner, touching nothing.
- The bridge lamp hangs to port of the compass, higher (-1.5, 7.15, 14.5). Over the compass at 7.0 it hung in the way while calibrating.
- The cabin lamp hangs a little lower (4.3), so its rod shows.
- The mast lantern hangs on a bracket off the mast, and the lamps below deck hang from the deck above, where they were.
**Looked at** (`render_views`): the deck (lanterns on both bulwarks and the mast, pools of light around each), the hull from outside (the deck lanterns show over the rail, as GDD 6.4 has the bridge switch's lights do), the hold (its lamp hanging over the hatch ladder), the bridge, the boiler room, and the lights-out views (dark lanterns, no glow).
**Tuning:** the lamps' strength and reach are unchanged. The views read well; how bright it all is, is for playing.
**Measured** (`time_views`, 2 threads of an i5-9400, release): unchanged at bridge 7.1 ms, deck 5.6, hold 5.7 (26 more small draws). The bake is still 207 KB.
**Checked:**
- New tests: where a rod goes (up to a deck, sideways to a nearer wall, none when resting or out of reach); every lantern on the ship has a rod or rests on something, and none is inside a solid; each lantern glows only while its own switch is on.
- fmt, clippy (also the shipping build), the workspace tests, and dependency rules pass.

### D-112: Water dripping off skeletons, step 7 of the lighting pass (2026-11-01)
**Built** (GDD 8: "when they climb aboard, water drips and falls from them"; sound only since milestone 2, D-082):
- **Drops** (`skeletons.rs`): a fixed pool of `drips.max` (96) small boxes, built up front and hidden when not falling, so nothing is spawned while playing. Presentation only: no sim state, their own little randomness.
- **When:** `per_second` (20) while a skeleton climbs the hull and boards; once aboard, fewer and fewer over `after_seconds` (25) as it dries; none from a felled one (drops already falling finish). Rates are per second, so 30 Hz and 60 Hz match (a test checks both).
- **Where:** each starts beside the ribs and arms (0.18 to 0.34 m off the centerline, hips to shoulders) and falls straight down in ship space under `gravity` until it reaches the sea (off the hull: the waterline) or the deck under the skeleton's feet (aboard). A drop shows from its second tick, so a reused one never blends in from where it last landed.
- **How they look:** 4 x 10 x 4 cm, in the sea color, lit like the other things that aren't baked (the grid of baked light, D-110), times `glint` (3): water catches the lamplight more than bone does, and in the dark it stays dark.
**Engine:** `LightScale(f32)` (render-api `extract`): a component that scales the light `extract_meshes_lit` gives a draw from where it is (not a `DrawLight` of its own). The render boundary is unchanged.
**Tuned while looking** (`render_views`; the views now run the drops for a second, with every skeleton as if just aboard):
- At 3 x 8 x 3 cm in the foam color, they were under a pixel at 320x180 a few meters off, and nearly black away from the lamps: invisible. Hence `glint` and a bigger drop.
- Starting inside the body, they fell in front of the bones and read as lumps of bone; now they start beside it and fall clear of the legs.
- The pale foam color in warm lamplight came out cream, like bone. The sea color reads as dark teal streaks of water against both bone and deck.
- Below a climber's feet the outside of the hull gets almost no light, so drops there stay dark. That is right for the night; you see them where the lanterns reach.
**Budgets:** at most 96 more draws of 12 triangles (1,152, against the scene's 16,500), and no allocation while playing. Not timed in `time_views` (its views don't drip).
**Checked:**
- New tests: drips off a climber at 30 and 60 Hz (the same count, falling into the sea, reused once landed); aboard, onto the deck, fewer and fewer, then none; `LightScale` scales the light from where a draw is and not its own `DrawLight`; the shipped `figures.ron` loads.
- fmt, clippy (also the shipping build), the workspace tests, and dependency rules pass.
**Played (Wayne):** the timing, size, and amount are good and look natural for the style. A small detail that can be left out on lower graphics settings if needed: `drips.max: 0` turns them off already (no drops are built, and none are started); a graphics setting can set that when there is one.

### D-113: Playtesting the lighting pass: pacing (2026-11-02)
**Context:** before closing milestone 5, I re-ran the pacing check (unchanged from D-098: about 39% quiet, 29 to 44% across seeds; no breaths with the lights out in time) and raised five worries. Wayne played and answered them.
**Decisions (Wayne):**
1. **The dark stays as it is.** The pacing check can't see the dark (the stand-in crew knows where everything is), but in play the risk is the player's own: they put the lights out, so it feels like having to be careful, not frustration.
2. **The lights below deck get a cost later, through hatches.** Today leaving them on is free (Jerry can't see them from afar; they only make his suspicion fall over 60 s instead of 40 s, D-106). Hatches to the lower decks that are opened and closed will be where that cost comes from, and a place to tune pacing if it is off. This joins the hatch covers already planned (GDD 6.6, 22.4 item 8); not built now.
3. **Crates are paced well.** Seeds where a crew in time saves only 6 of 8 (the bare minimum) are the stand-in crew's doing: it overestimates how long it takes to get places.
4. **Dusk's quiet** (45 to 72% across seeds, against GDD 5.4's "short quiet stretches"): open. My recommendation below.
5. **The quiet target is 20 to 30%** (was 10%; GDD 5.4, 1.2), and may move as the game is iterated on. The fire (4b) and storms are still expected to close most of the gap from 39%.
**On dusk (my recommendation; tried in D-114):** the spread comes from dusk's 2 or 3 skeletons in 192 s, each at a random point in its own even slot, so on a 2-skeleton night the first can come 96 s in. Rather than more skeletons, the first one of the night could always come early (within the first ~30 to 45 s, a config value), keeping the counts. That opens every night with a visitor, narrows the spread, and leaves the end of dusk as the breather. Worth trying only if a slow start shows up in play.
**Docs:** GDD 1.2 (5.4's target, 6.6's hatches, the history).

### D-114: The night's first skeleton comes early (2026-11-02)
**Built** (trying D-113's recommendation, Wayne's go-ahead): `first_within_seconds` (`skeletons.ron`, 40 s). The night's first skeleton comes within that long of dusk, and never later than it would have. It uses the same random draw over a narrower slot, so the rest of each seed's night is unchanged. A test checks it over 100 seeds.
**What the pacing report showed** (5 seeds, crew in time; dusk quiet before, then after):
- **Overall quiet is unchanged:** about 39%, 30 to 44%.
- **Dusk barely moves:** seed 2 61 to 55%, seed 4 59 to 53%, the rest the same (seed 3 still 72%).
- **Why:** moving the first skeleton earlier moves dusk's quiet stretch to its end without shortening it. Dusk's quiet comes from how many skeletons come, not when: 2 skeletons (seed 3) can't fill 192 s.
- **Dusk at exactly 3** (`per_phase` (3, 3), was 2 or 3) narrows dusk to 44 to 52% (was 45 to 72%). The other phases shift by seed noise, because the random draws after dusk change: overall quiet 30 to 45%, about 38%.
**So:** the early first skeleton does what it was for: every night opens with a visitor, and the breather comes at the end of dusk instead of the start. **Wayne chose exactly 3 at dusk as well**, so dusk is a short quiet stretch on every night (GDD 5.4), not a long one on some.
**Checked:** fmt, clippy, the workspace tests (the sim's 93 unit and 30 voyage tests), and dependency rules pass.
