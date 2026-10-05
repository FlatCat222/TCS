# Architecture

How the engine is actually built right now. The plan lives in `ENGINE_HANDOFF.md`; this file describes reality and is updated as each layer lands. Decisions and their reasons are in `DECISIONS.md`.

**Current phase:** Phase 0 (Foundations), in progress.

---

## Workspace

One Cargo workspace at the repo root. Package names carry an `engine-` prefix (D-002).

| Folder | Package | Status | Purpose |
|---|---|---|---|
| `crates/core` | `engine-core` | Stub | Math re-exports, ids, handles, time, config, logging, profiling, errors |
| `crates/platform` | `engine-platform` | Stub | Window, input, gamepad, filesystem, event loop |
| `crates/ecs` | `engine-ecs` | Empty until Phase 1 | Own ECS |
| `crates/scene` | `engine-scene` | Empty until Phase 1 | Transform hierarchy, spatial structures |
| `crates/assets` | `engine-assets` | Empty until Phase 1 | Typed handles, loaders, versioned formats (CPU only) |
| `crates/render-api` | `engine-render-api` | Empty until Phase 1 | `RenderSnapshot`, `Renderer` trait, look definition |
| `crates/render-wgpu` | `engine-render-wgpu` | Empty until Phase 1 | wgpu renderer and render paths |
| `crates/presentation` | `engine-presentation` | Empty until Phase 1 | Integer-scaled blit to the window |
| `crates/inspector` | `engine-inspector` | Empty until Phase 1 | egui explorer |
| `crates/app` | `engine-app` | Stub | Main loop, fixed timestep, renderer switching |
| `games/tcs/sim` | `tcs-sim` | Stub | Headless TCS simulation |
| `games/tcs/game` | `tcs-game` (bin `tcs`) | Stub | TCS executable |

## Dependency graph (current)

```
tcs-game ──► engine-app ──► engine-platform ──► engine-core
   │                                             ▲
   └──────► tcs-sim ─────────────────────────────┘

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
