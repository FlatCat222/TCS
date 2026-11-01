# CLAUDE.md

This repo contains a reusable Rust game engine and its first game, **The Cursed Sea (TCS)**: a first-person ship-operation strategy game with a deliberate retro low-poly look.

## Read First

- `ENGINE_HANDOFF.md`: architecture, phases, budgets, working rules (source of truth for **technology**)
- `docs/tcs/GDD.md`: game design (source of truth for **game design**)
- `DECISIONS.md`: running log of decisions and assumptions
- `docs/ARCHITECTURE.md`: how the engine is actually built right now

If the GDD and the handoff disagree about game design, the GDD wins. About technology, the handoff wins.

## Current Phase

**Phase 3: TCS systems milestones** (in progress; update this line as milestones complete). **Now: milestone 5, the lighting pass** (designed in D-105): light baked at mesh corners on ~0.75 m cells for every setting, with live lights only for the fire in 4b. **Built so far** (2026-11-01): the lights and switches as data, with a second switch below deck whose lights don't show from outside (D-106); the ship's surfaces in 0.75 m cells (D-107); the light baker, a new engine crate `engine-light-bake`, with the ship's bake shipped in `assets/light/ship.bake` (D-108); and the bake drawn by both renderers (baked light on the mesh, channels in the snapshot, mixed per pixel; exact GPU/CPU match), with lamps along the deck, in the bridge and cabin, and below deck (D-109); and creatures and props lit from a grid of baked light (a `LightGrid` in the bake, 1 m apart, sampled per draw at its position through the existing per-draw light: skeletons, crates, instruments, the weapon in hand, Jerry's wings; `figure_light` in `look_test.ron`; D-110); and a lantern drawn at every lamp, glowing by its own switch, with an iron rod to the nearest wall, deck, or mast (`lanterns` in `look_test.ron`; D-111); and water dripping off skeletons (a fixed pool of drops in `skeletons.rs`, `drips` in `figures.ron`; they catch the lamplight through a new `LightScale` on what `extract_meshes_lit` gives; D-112). **Next:** play and close milestone 5 (tuning `figure_light`, the lamps' strength and reach, and the drips). **Then 4b, the fire with smoke** (fire is mostly light, so it waits for the lighting; D-099). **Milestone 4a (Jerry, no moon, the ship's lights) closed 2026-11-01 (D-104):** Jerry's rules in the sim (visits, sight by lights and fog, gunshots, hidden suspicion, the breath; D-094, close passes survivable in D-098), the ship's lights in the picture (per-draw light and fog on the render boundary, D-095), Jerry in the world and the press-not-hold light switch by the bridge door (D-096), his sounds (D-097), the pacing check (about 38% quiet, D-098), a limited color depth with colored light (a 6-level cube plus the old 32 colors, light tints, ramps per material and tint; D-100), a darker night (D-101), Jerry's glow over the sky and the fogged sea (an optional `Glow` in the render snapshot, D-102), centered on him, and his pass by the ship instead of circling (circling would mean he had seen it; D-103). Borderless fullscreen (F11 and Alt+Enter, D-092) is merged in from its own branch. After 4b: the audio pass, endless deliveries (with tougher skeletons), and sky and weather extras (with real storms and meteor showers) (D-082). Milestone 3 (the VHS camera feed, D-083 to D-091) closed 2026-10-14: the camera station under the quarterdeck with a battery charged by the boiler (2 minutes of watching, a 3 s boot, a reboot share after running flat), four auto-panning cameras (deck, hold, boiler room, a fixed top-down mast view), the fullscreen feed at 12 pictures a second with an overlay (camera name, REC, battery, the controls bottom right), the engine's VHS look (snow, a rolling tracking band, jitter, color bleed; GPU matches the CPU reference exactly), damage and repair (skeletons smashing the panel, the boiler venting, NO SIGNAL, HOLD E at the panel), and synthesized placeholder sounds. Milestone 2 (the skeleton and weapons, D-079 to D-082) closed 2026-10-12: the skeleton (director, climbing the hull, dawdling, the waypoint graph, smashing crates, greybox figure) the weapons (flintlock and musket, aim drift, ray hits, pouch and locker, held models, crosshair, readout), and health (the skeleton's wind-up swing, hits, healing, blacking out where you fell, with a countdown and a grace period after; random wind-ups), holstering (work needs free hands; D-080), and pacing tuned to an interim ~40% quiet with skeletons alone (staggered lashings, more skeletons spread through each phase, the COMPASS™ hold and warning lamp; D-081). Milestone 1 (the systems core, D-076 to D-078) closed 2026-10-10: the night clock and bell (the clock follows the ship's progress), the director, boiler problems, COMPASS™ calibration, cargo lashings, working on things with "HOLD E TO ..." prompts and a progress bar, the engine's in-game UI (pixel font in the render snapshot), and the delivery report on arrival with sailing again (D-078). The headless voyage runner and the Pi Zero targets are deferred until hardware is available (D-079). Phase 0 completed 2026-10-05. Phase 1 completed 2026-10-07 (D-071). Phase 2 completed 2026-10-08 (D-075): `render-soft` (D-073) and audio (D-074); `rapier` deferred until a system needs it.

Phase 1 delivered: ECS and scene, assets, render boundary, presentation, retro path with water, sky, and stars, forward path with live switching, inspector with counting allocator and memory panel, the TCS greybox (sim ship motion, walkable 3-deck ship, first-person controller, comfort, trip timer, the sea kept out of the hull), the testbed, sim snapshots, and players joining by command. All acceptance criteria are met: feel test passed (D-070), and all budgets measured (retro GPU about 1.9 ms of 4, main-thread CPU about 3 ms of 8, D-071). `docs/ARCHITECTURE.md` describes what exists.

Planned for later phases (do not build yet): hatch covers, fog as weather independent of sea state, meteor showers, blocky clouds with depth (GDD 0.5–0.6, D-068, D-070).

Do not build anything from a later phase. Build only what a client game needs now.

## Non-Negotiable Rules

1. **No existing game engine** as a dependency. Libraries for windowing, math, GPU, UI, audio, and physics are fine.
2. **Native Rust app.** No browser, Electron, or webview.
3. **Dependency direction is strictly downward:** games, then `app`, then subsystems, then `core`. The engine never depends on a game.
4. **`core`, `ecs`, `scene`, `assets`, `render-api`, `render-soft`, `light-bake`, `audio`, and `games/tcs/sim` must have no GPU, windowing, audio-device, or platform dependencies.** `tcs/sim` must build and test headless (it may use `core`, `ecs`, and `scene`, D-062).
5. **The renderer never owns or mutates game state.** The game extracts a `RenderSnapshot` (plain data, no GPU types) and a `Renderer` consumes it. Presentation is a separate crate.
6. **Licenses are permissive only** (MIT, Apache-2.0, BSD, ISC, zlib, Unicode, CC0). No GPL, LGPL, or AGPL. Ask before adding anything MPL-2.0 (the one approved exception is kira's `triple_buffer`, D-074). Check `deny.toml`.
7. **Every feel-related number is a config value** in `config/`, never a hard-coded constant.
8. **The retro look is a deliberate choice.** One low internal resolution (default 320x180, capped at 640x360; 160x90 only as a last-resort low-detail fallback), one fixed, limited color depth (a cube of a few levels per channel plus hand-picked shades, at most 256 colors, in `look.ron`; light in a few fixed colors, D-100), banded fog and lighting with ordered dithering, integer nearest-neighbor upscaling, one pixel density for art and in-game UI. No smooth gradients, no vertex wobble, no affine texture warping. Higher graphics settings must never break these rules.
9. **Stay inside `wgpu` downlevel limits** for the default retro path (no compute shaders, no storage buffers) so it runs on the OpenGL backend.
10. **Comfort is required.** All ship motion effects must respect the comfort slider.
11. **Tick-rate independent.** The sim runs at 60 Hz and falls back to 30 Hz live. Every rate, speed, timer, and tunable is in seconds, never ticks; behavior must match at 30 and 60 (handoff section 15).
12. **Host-authoritative.** Input becomes plain-data player commands; the sim is the only writer of game state. Players are ordinary entities, sim randomness is seeded and stored in the sim, and sim state is serializable (handoff section 16).
13. **Runs on anything.** Never crash for lack of a hardware feature: fall back (handoff section 15). Developer tools are compiled out of release builds or cost essentially nothing.

## Working Agreements

- Ask before large architectural changes. Propose, explain tradeoffs briefly, and wait.
- When something is ambiguous, choose the simplest reasonable default, record it in `DECISIONS.md`, and keep going.
- Keep the repo buildable and runnable at the end of every commit. Small commits.
- Write tests for the ECS, wave function, ship motion, asset loading, and golden-image rendering.
- Prefer clarity over cleverness. This is a one-developer project.
- Avoid `unsafe` unless there is a clear reason, and document it where used.
- No per-frame heap allocations in the sim or render extraction.
- Do not add a dependency that behaves like an engine or scene framework without asking.
- Keep `docs/ARCHITECTURE.md` current as layers are built.
- Track performance and memory against the budgets in section 13 of the handoff. Record any miss in `DECISIONS.md` with the reason.

## Commands

```sh
cargo build --workspace
cargo test --workspace
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo deny check
bash tools/check-deps.sh
```

```sh
.\run.cmd                                # Windows launcher (also: debug, ship, safe, testbed; D-060)
cargo run -p tcs-game                    # run TCS
cargo run -p testbed                     # run the engine testbed (no TCS code; must never depend on TCS)
cargo run -p tcs-game --features tracy   # run TCS with Tracy profiling
cargo run -p tcs-game -- --safe-mode     # safe mode: software renderer, 30 Hz, lowest settings (D-072)
cargo run -p engine-render-soft --release --example soft_bench   # time the software renderer (RAYON_NUM_THREADS=2 for a dual-core)
cargo build -p tcs-game --release --no-default-features   # shipping build (no inspector, D-056)
cargo run -p tcs-game --example synth_sounds -- assets/sounds   # remake the synthesized camera and Jerry sounds (D-089, D-097)
```

Developer logging: set `RUST_LOG=info,input=debug` to log every input event (off in normal play, D-041).

In the game, **E** (held) works on what the player faces (calibrate, fix, tighten, take shot) and a press flips a light switch (by the bridge door, or below deck by the aft hatch ladder), **left mouse** fires, **R** reloads, **Q** switches weapons, **F** puts the weapon away or draws it (work needs free hands), at the camera console **left mouse** / **right mouse** flip to the next / previous camera and moving steps away, **F1** opens the inspector (default `dev-tools` feature, GPU only), **F2** switches render modes live (retro / forward / soft), **F3** toggles the overview camera, **F4** starts a boiler problem, **F5** sends a skeleton up the hull, **F6** damages the electrics, and **F7** summons Jerry (developer builds), **F11** or **Alt+Enter** toggles borderless fullscreen, **1** / **2** / **3** set the sea state, and **[** / **]** step motion comfort.

GPU: `ENGINE_GPU_BACKEND=gl cargo test --workspace` runs the GPU tests on OpenGL (the low-end path). `cargo run -p engine-presentation --example gpu_probe` shows which backends work on a machine.

Look: `cargo run -p engine-render-api --example look_preview -- out.bmp` renders the palette, ramps, and fog bands without a GPU.  Seeing the game without a window: `TCS_VIEWS_DIR=<folder> cargo test -p tcs-game render_views -- --ignored` renders the bridge, boiler, hold, deck, hull (a skeleton climbing), the camera console, the electrical panel, the deck camera, each camera feed (clean, just after a flip, and with the battery low), the boot card, and the NO SIGNAL card, an over-the-shoulder shot with the flintlock, a felled skeleton, a swing with the hit border, the blackout card, the delivery report, the bridge, hold, deck, and hull again with the lights out, Jerry passing by and far off in a storm, his glow on the horizon as he first comes (moderate and calm seas), and both light switches with their prompts, to BMP files on the software renderer. Pacing: `cargo test -p tcs-sim --test voyage pacing -- --ignored --nocapture` plays nights with a stand-in crew and prints quiet time per phase (D-081). Ship's light bake: `UPDATE_BAKE=1 cargo test -p tcs-game shipped_light_bake` rewrites `assets/light/ship.bake` after the layout, lamps, switches, cells, or bake settings change (a test fails while it is stale; the game bakes at startup meanwhile; D-108). Software renderer on the game's own scene: `RAYON_NUM_THREADS=2 cargo test --release -p tcs-game time_views -- --ignored --nocapture` (D-107). Golden images: `UPDATE_GOLDEN=1 cargo test -p engine-render-wgpu` rewrites them after an intended visual change (look at the result before committing).

Logs and crash logs: `%LOCALAPPDATA%\TCS\` on Windows (see DECISIONS.md D-020).

## About the Developer

Wayne is an independent developer who works with Claude as a co-designer. Explain tradeoffs, make recommendations, and be direct when you disagree.
