# The Cursed Sea (TCS) and its Engine

A first-person strategy and survival game about operating a strangely modern wooden cargo ship across a cursed sea, built on a custom Rust game engine created alongside it.

> **Status:** Pre-production. **Phase 1 (vertical slice) is complete** (2026-10-07): a greybox three-deck ship you walk in first person while it pitches and rolls on a night sea under the stars, with an in-game inspector, a second test project, and saveable simulation state. The feel test passed and every budget is met. **Phase 2 is complete** (2026-10-08): a CPU software renderer (the game runs without any GPU) and sound (waves on the hull, creaking timbers, footsteps; placeholders). **Phase 3 is under way:** the first systems are playable (a night from dusk to dawn, the boiler, the COMPASS™, the cargo, on-screen prompts, and a delivery report on arrival). **The first enemy is in:** skeletons climb the hull and go for the cargo, and you can shoot them with a flintlock or a musket. Get too close and they swing at you: three hits and you black out. The night is paced for now at about 40% quiet. **The cameras are in:** a console under the quarterdeck shows four cameras fullscreen as cheap, staticky video while a boiler-charged battery lasts, and skeletons (or an overheated boiler) can knock out the electrics. **Jerry is in:** the fire dragon passes on some nights, and the ship's lights (there is no moon) decide whether he sees you; if he does, he breathes fire along the ship. The look now has a limited color depth with colored light (cold starlight, warm lamps). With the lights out, the night is nearly black, and as Jerry flies past (he never circles: that would mean he had seen you) his glow lights up the sky around him. **The lighting pass is under way:** the ship's light is baked ahead of time, so lamplight pools on the decks and fades into shadow, the decks and walls block it, and below deck the starlight no longer reaches. Skeletons, crates, and the instruments are lit by the same baked light, from a grid of it through the ship, and every lamp is now a lantern you can see, glowing while its switch is on. Next: the dripping water on climbing skeletons, then the fire Jerry's breath starts.

---

## What This Repository Contains

This repository holds two things:

1. **The engine:** a reusable, native game engine written in Rust, with no dependency on any existing game engine. It is built only as far as its client games need, but structured so it can support other games later.
2. **The Cursed Sea (TCS):** the first game built on the engine. You are a lone crew member on a night voyage, keeping the boiler healthy, the cargo safe, and the skeletons off the deck, and making sure Jerry the fire dragon never sees you. Deliver enough cargo intact and you move on to the next delivery; the nights never end, and each one is harder.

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
| [`CLAUDE.md`](CLAUDE.md) | Working rules and commands for Claude Code sessions |
| [`docs/spikes/`](docs/spikes/) | Short technical investigations (for example, choosing the reflection library) |

If the design document and the engine handoff disagree about game design, the design document wins. If they disagree about technology, the handoff wins.

---

## Goals

- **A real, reusable engine.** Good enough for commercial use, structured in layers with strict one-way dependencies.
- **Runs on anything, like Doom.** The reference target is Intel UHD 630-class integrated graphics. The engine falls back instead of crashing: through graphics backends (DX12 / Vulkan / Metal, then OpenGL), from 60 to 30 simulation ticks per second on weak devices, and to a CPU software renderer when there is no usable GPU. The original Raspberry Pi Zero is a stress target for the headless simulation.
- **Swappable renderers.** Both the renderer implementation and the render path (the look) can be switched live while the game runs.
- **Multiplayer-ready architecture.** Host-authoritative from the start, even though TCS is single-player: input reaches the simulation only as commands, players join and leave by command, and the whole simulation state can be saved and restored exactly.
- **An explorer.** An in-game inspector with a scene tree, component inspector, and performance and memory panels.
- **Build only what the games need.** TCS is the first client, and a small second test project keeps the engine from becoming TCS-shaped.

---

## Technology at a Glance

- **Language:** Rust (stable)
- **Windowing and input:** `winit`, `gilrs` for gamepads
- **Graphics:** `wgpu` (Vulkan, Metal, DX12, OpenGL), shaders in WGSL; a CPU software renderer of our own
- **Audio:** `kira` (output through `cpal`); sounds decoded by `lewton` (Ogg Vorbis), `claxon` (FLAC), and our own WAV reader
- **Math:** `glam`
- **Reflection:** `bevy_reflect`, used standalone (powers the inspector and, later, scene files)
- **Data:** `serde` with `ron` (config files and simulation snapshots) and `postcard` (binary assets)
- **Developer tools:** `tracing` with Tracy for profiling; `egui` for the in-game inspector
- **Own implementations:** the ECS, the render boundary, the retro look, the CPU software renderer, the in-game UI with its pixel font, the cheap-video (VHS) effect, and the light baker
- **Planned:** `rapier` for physics, `steamworks` for Steam

The full dependency list, the reasoning behind it, and the license policy are in [`ENGINE_HANDOFF.md`](ENGINE_HANDOFF.md).

---

## Repository Layout

```
(repo root)
├── Cargo.toml              Workspace root
├── deny.toml               License and advisory rules (cargo-deny)
├── DECISIONS.md            Decision log
├── docs/                   Architecture notes and the TCS design document
├── config/                 Tunable values and data files
├── assets/                 Game assets (sounds), with their credits
├── crates/                 The engine
│   ├── core/               Math, handles, time, config, logging, profiling, errors
│   ├── platform/           Window, input, gamepad, filesystem, event loop
│   ├── ecs/                Entity component system
│   ├── scene/              Transform hierarchy and spatial structures
│   ├── assets/             Handles, loaders, async loading, versioned formats
│   ├── render-api/         Render snapshot and renderer interface (no GPU types)
│   ├── render-wgpu/        GPU renderer and render paths
│   ├── render-soft/        CPU software renderer (retro path, no GPU)
│   ├── light-bake/         Bakes light at mesh corners ahead of time (no GPU)
│   ├── presentation/       Gets finished frames to the window
│   ├── audio/              Sounds, audio snapshot, output interface (no OS audio)
│   ├── audio-kira/         Audio output through kira
│   ├── inspector/          The in-game explorer
│   └── app/                Main loop, fixed timestep, live renderer switching
├── games/
│   ├── tcs/
│   │   ├── sim/            Headless simulation (no platform or GPU code)
│   │   └── game/           The TCS executable
│   └── testbed/            Small second project without TCS code (its own config folder)
└── tools/                  CI scripts now; headless voyage runner and asset tools later
```

[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) describes what each crate contains today.

### Dependency rules

- Dependencies flow strictly downward: games, then `app`, then subsystems, then `core`.
- The engine never depends on any game, and the testbed never depends on TCS.
- `core`, `ecs`, `scene`, `assets`, `render-api`, `render-soft`, `light-bake`, and `audio` have no GPU, windowing, audio-device, or platform dependencies.
- `games/tcs/sim` depends only on `core`, `ecs`, and `scene` (D-062), and must build and test headless.

---

## Getting Started

### Requirements

- A current stable Rust toolchain (install with [rustup](https://rustup.rs))
- A graphics driver with DX12, Vulkan, Metal, or OpenGL 3.3 / OpenGL ES 3.0 support
- On Windows, the Visual Studio C++ build tools (for the MSVC linker)
- On Linux, the usual windowing development packages for your distribution (X11 or Wayland), plus `libudev-dev` for gamepads and `libasound2-dev` for sound

### Build and test

```sh
cargo build --workspace
cargo test --workspace
```

### Run

On Windows, **double-click `run.cmd`** in the repo root. It builds the game if needed (the first build takes a few minutes) and starts it. From a terminal: `.\run.cmd` (optimized, with developer tools), `.\run.cmd debug`, `.\run.cmd ship` (no developer tools), `.\run.cmd safe` (safe mode: the software renderer, 30 ticks per second, and the lowest settings, for machines where the normal start fails), or `.\run.cmd testbed` (the engine testbed).

With cargo directly, on any platform:

```sh
cargo run -p tcs-game                    # The Cursed Sea
cargo run -p tcs-game --features tracy   # with Tracy profiling (viewer 0.14.1)
cargo run -p tcs-game -- --safe-mode       # safe mode (software renderer, lowest settings)
cargo build -p tcs-game --release --no-default-features   # shipping build: no developer tools
cargo run -p testbed                     # the engine testbed (no TCS code)
```

**What you can do now:** sail one night on the greybox ship (three decks, ladders, bridge, boiler room, cargo hold) in first person, from 8 PM to dawn (about 16 minutes). You start at the wheel on the bridge, hands free.

- **Keep the time:** a clock on the bridge's back wall shows the hour, and the ship's bell rings every in-game hour.
- **Keep on course:** the COMPASS™ in front of the wheel drifts; when its needle swings off the forward mark and the lamp on its dial starts blinking, calibrate it. It then holds true for a little while.
- **Keep the steam:** two or three times a night the boiler acts up. You hear a warning hiss anywhere on the ship, louder as the pressure climbs; turn the valve in the boiler room before the gauge reaches the red mark, or the safety valve vents and the ship crawls.
- **Keep the cargo:** the sea loosens the crates' lashings in the hold, a few at a time and faster in rough seas (one strap comes off as a warning, the second when it is loose), and a loose crate can break as the ship rolls. You need 6 of the 8 crates intact.
- **Working on things:** hold **E** while facing one, with your hands free (put your weapon away with **F**). The screen says what it will do ("HOLD E TO TURN THE VALVE"; on a gamepad it names X or □), a bar fills, and you hear the work.
- **Skeletons:** they climb the hull, wander the main deck, then go down to the hold and smash crates. Shoot them with the flintlock (about 25 m, quick) or the musket (about 60 m, slow to reload). Reloading takes shot from your pouch; refill it at the ammunition chest on the bridge.
- **Getting hit:** a skeleton that gets close winds up a swing (you hear it rattle: step back). Hits flash the screen red; a thin red border means one more will black you out. Then the night goes on without you for 30 seconds (counted down on screen), and you come to where you fell, with a few seconds before they notice you again.
- **The cameras:** at the console in the cabin under the quarterdeck, hold **E** to start the cameras. After a few seconds' boot the view goes fullscreen to grainy video from four cameras (the deck, the hold, the boiler room, and a top-down view from the mast); the left and right mouse buttons flip between them, and walking away switches them off. The battery, charged by the boiler, gives about 2 minutes of watching, with more static as it runs low. A skeleton smashing the electrical panel in the cabin, or a boiler left to vent, knocks out the electrics: the feed cuts to NO SIGNAL, and the cameras stay dead until you hold **E** at the panel to repair them.
- **Jerry and the lights:** there is no moon, so the ship's lights are how you see. Some nights (not all) Jerry the fire dragon passes: first an orange glow on the horizon, then he flies past the ship, near or far, and is gone over the other horizon in about a minute and a half. His glow lights up the sky around him. With the lights on he sees the ship from far off and grows suspicious; press **E** at the switch by the bridge door (it works with a weapon out) to put out the lights on deck, on the bridge, and in the cabin, and he only notices you if he passes close. A second switch below deck, by the aft hatch ladder, works the lights down there: they don't show from outside, but with only those on he takes longer to forget the ship. A gunshot gives the ship away for a moment. If he spots you he breathes fire along the ship: the electrics break, cargo lashings come loose, the COMPASS™ is thrown off course, and anyone out on deck blacks out for 15 seconds. (The fire it starts comes later.)
- **Arriving:** mistakes slow the ship, and the clock slows with it, so dawn always comes on arrival; the night just lasts longer.

You also hear waves against the hull (more often and louder in rougher seas), timbers creaking as the ship rolls, and your footsteps (placeholder sounds, credited in `assets/sounds/CREDITS.md`). The inspector's Game window (F1) shows the clock, the voyage's progress, and every system. At dawn the ship arrives and the delivery report shows how many crates arrived intact against how many were needed; press E to sail again (the next delivery if you passed, the same one if you failed).

| Key | Action |
|---|---|
| **W A S D**, mouse | Walk and look (gamepad: left stick and right stick) |
| **Shift** | Run (gamepad: left stick click) |
| **Left mouse** | Fire (gamepad: right trigger). With your hands free, it draws your weapon. Pulling the trigger on an empty gun starts reloading |
| **R** | Reload from your pouch (gamepad: B / right face button) |
| **Q** | Switch between the flintlock and the musket, and draw it (gamepad: Y / top face button) |
| **F** | Put your weapon away or draw it again. You start each night with your hands free; work (E) needs free hands (gamepad: left bumper) |
| **E** (hold) | Work on what you face: calibrate the COMPASS™ on the bridge, fix the boiler valve, tighten a crate's lashings, take shot from the ammunition locker on the bridge, start the cameras at the console, repair the electrics at the panel (gamepad: X / left face button). A quick **press** works a light switch: by the bridge door, or below deck by the aft hatch ladder |
| **Left / right mouse** at the camera console | Next / previous camera (gamepad: right / left bumper); move to step away |
| Ladders | Walk into one and press forward to climb; look down (or press back) to climb down |
| **Escape** | Release the mouse (click to capture it again) |
| **F11** or **Alt+Enter** | Borderless fullscreen on and off (the key is `window.fullscreen_key` in `app.ron`) |
| **F1** | Open the inspector (developer builds): scene tree, component editing, performance, memory, render path |
| **F2** | Switch render mode live: retro (the game's look), forward (plain full-resolution, for comparison), or soft (the CPU software renderer, which should look the same as retro) |
| **1** / **2** / **3** | Sea state: Calm, Moderate, Storm |
| **F3** | Overview camera (shows the player as a red box) |
| **F4** | Start a boiler problem now, for testing (developer builds) |
| **F5** | Send a skeleton up the hull now, for testing (developer builds) |
| **F6** | Damage the electrics now, for testing (developer builds) |
| **F7** | Jerry shows on the horizon now, for testing (developer builds) |
| **[** / **]** | Motion comfort down / up by 25% (scales view tilt, head bob, and stumbles) |

Settings live in `config/`:

| File | What you can change |
|---|---|
| `app.ron` | Window (size, fullscreen at start and its key), renderer (GPU or software) and graphics backend, vsync, internal resolution, tick rate and its fallback, water detail, audio on/off and volume, safe-mode settings, logging |
| `look.ron` | The color depth (levels per channel and hand-picked shades), the colors light can have, the materials (including the colors of Jerry's glow), dither strength, fog bands |
| `sea_states.ron` | Calm / Moderate / Storm: waves, fog distance, sky haze, stars; which one the game starts in |
| `ship.ron` | The ship: its motion on the waves (how heavy it feels, tilt scale) and the greybox layout (decks, walls, ladders, marked points, and its lamps: where the light comes from, its color, strength, and reach, and which switch works it) |
| `player.ron` | Walking: speeds, acceleration, ladders, body size, deck-tilt drift, stumbles, where you start; health: hits before blacking out, healing, how long you're out |
| `view.ron` | Looking: mouse and gamepad sensitivity, eye height, field of view, how much the view tilts with the ship, motion comfort, head bob |
| `look_test.ron` | The scene: overview camera, starlight (there is no moon), how much the ship's lights light the ship, sky gradient, stars, how finely the ship's surfaces are split for light, how the light is baked, and how bright the sky and the lamps make the ship and what is on it |
| `voyage.ron` | The night: voyage length, the clock, phases; the COMPASS™ drift, boiler problems, cargo lashings, how long each job takes; the light switches and which of them show from outside |
| `instruments.ron` | Where the bridge clock and boiler gauge are and how they look (the light switches are placed in `voyage.ron`) |
| `skeletons.ron` | Skeletons: how many come each part of the night, how fast they climb and walk, how long they dawdle and take to smash a crate, how close you can get before they swing |
| `jerry.ron` | Jerry the fire dragon: how often and when he comes, how far he sees the ship with its lights on and off, how a gunshot gives it away, how fast he grows suspicious, and what his fire breath breaks, and how his glow lights up the horizon |
| `figures.ron` | How the skeleton figures move (stride, swings, chopping) |
| `weapons.ron` | The flintlock and musket (range, spread, reload and raise times, aim drift), the pouch, and the ammunition locker |
| `held.ron` | How the weapon in your hands looks and moves (position, recoil, flash, crosshair) |
| `audio.ron` | The ship's sounds: which files, how often and how loud waves are per sea state, when timbers creak, footstep volumes; the cameras; Jerry (roar, wingbeats, breath, how they fade with distance) and the light switch |
| `cameras.ron` | The camera system: where the console, panel, and cameras are, boot time, battery and recharge times, static after a flip and on a low battery, how each camera pans, and damage and repair times |
| `feed.ron` | How the camera feed looks: the snow, jitter, color bleed, and tracking band, normally, after a flip, and with a low battery |
| `controls.ron` | The interact, weapon, and camera console bindings (a key and a gamepad button each), until there is an options menu |
| `ui.ron` | The on-screen prompt's wording and colors, the progress bar, and the delivery report |

Logs and crash logs are written to `%LOCALAPPDATA%\TCS\` on Windows, `~/Library/Application Support/TCS/` on macOS, and `~/.local/share/TCS/` on Linux.

If the game won't start on a machine, `cargo run -p engine-presentation --example gpu_probe` reports which graphics backends work there.

### Checks used in CI

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
bash tools/check-deps.sh
```

CI also runs the ECS tests under Miri, GPU tests on software renderers, and a build of the simulation for the Raspberry Pi Zero.

---

## Development Phases

| Phase | Focus | Status |
|---|---|---|
| 0 | Foundations: workspace, window, input, fixed-timestep loop, logging and profiling, CI | Done (2026-10-05) |
| 1 | Vertical slice: ECS, assets, render boundary, retro render path, a second render path, inspector, the TCS greybox ship, and the testbed | Done (2026-10-07) |
| 2 | CPU software renderer, audio (the physics upgrade waits until a system needs it) | Done (2026-10-08) |
| 3 | TCS systems: night clock, boiler, cargo, skeletons, VHS cameras, Jerry, baked lighting, audio, endless deliveries | In progress: the systems core, the skeleton and weapons, the VHS cameras, and Jerry (4a) are done; the lighting pass is under way (baked light drawn); then the fire (4b) |

Phase 1 exists to answer four feel questions about the game before more is built:

1. Does the low-resolution palette and dither look read as intentional?
2. Does walking a tilting ship feel good and comfortable?
3. Does visual shimmer on moving edges bother the player?
4. What walk and run speeds feel right across three decks?

**All four answered (2026-10-07):** the look reads as intentional; walking, running, and stumbling on the tilting ship feel good; shimmer is not a problem; and the walking pace is right as built (walk 3 m/s; bridge to boiler room about 16 s).

---

## Performance and Memory Targets

These are the starting targets, measured in Phases 1 and 2 and kept up to date since (DECISIONS.md D-059, D-071, D-073, D-076).

| Target | Budget | Measured so far (UHD 630, greybox ship) |
|---|---|---|
| Frame rate, retro path | steady 60 fps | 60 fps on DX12 and OpenGL |
| GPU time per frame, retro path on UHD 630 | 4 ms or less | about 1.9 ms at 1280x720 (scene 0.7 ms, upscale 1.2 ms; DX12) |
| Main-thread CPU time per frame | 8 ms or less | about 2.7 ms (DX12), 3.5 ms (OpenGL) |
| TCS game-owned memory | 64 MB or less | about 7.6 MB with the voyage and its sounds (counting allocator, inspector Memory window) |
| Process total, GPU path | 250 MB or less | 145–164 MB (DX12), 83–93 MB (OpenGL) |
| Process total, software renderer path | 100 MB or less | 27 MB (25 MB in safe mode) |
| Software renderer frame time (320x180) | 10 ms or less on an older dual-core | 5.0 ms on 2 threads of an i5-9400 for the test scene (D-073); in the game with baked light, about 5.7 to 7.3 ms (D-109) |
| Raspberry Pi Zero, headless sim | steady ≥ 30 Hz, ≤ 64 MB, ≤ 10 s from intro to sea | builds for the Pi in CI; voyage runner not built yet |

Details and the full breakdown are in section 13 of [`ENGINE_HANDOFF.md`](ENGINE_HANDOFF.md).

---

## Project Principles

- **The retro look is a deliberate choice, not a limitation.** It follows consistent rules and never breaks them by accident.
- **Strategy comes first.** The game is about decisions, not constant scares.
- **Simulation is separate from rendering.** Whole voyages can be tested without drawing a pixel.
- **Every feel-related number is a config value,** not a hard-coded constant.
- **Runs on anything.** Fall back rather than crash; developer tools cost nothing in normal play.
- **Permissive licenses only** for dependencies (MIT, Apache-2.0, BSD, ISC, zlib, Unicode, CC0). No GPL, LGPL, or AGPL. One approved MPL-2.0 exception: `triple_buffer`, which the audio library needs (D-074). Placeholder sounds are CC0 (`assets/sounds/CREDITS.md`).

---

## License

To be decided. Until a license is added, all rights are reserved.
