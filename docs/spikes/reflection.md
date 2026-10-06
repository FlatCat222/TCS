# Spike: Reflection Library (Phase 0)

**Date:** 2026-10-05
**Outcome:** `bevy_reflect` 0.19, with `glam` pinned to 0.32 to match it. Approved by Wayne. See DECISIONS.md D-025.

Reflection powers the inspector (Phase 1), scene and asset serialization, and later scripting (ENGINE_HANDOFF.md section 3).

## What we need

1. **List fields:** names and types of a component's fields at runtime (inspector tree).
2. **Edit by name or path:** set `walk_speed` or `transform.position.y` from the inspector.
3. **Serialize:** round-trip a value to RON and back through reflection (scene files).
4. **Create by type name:** build a default value from a string (spawning components named in a scene file).
5. **`glam` types:** `Vec3`, `DVec3`, and `Quat` must reflect like any other field.
6. Permissive license, maintained, not an engine framework, reasonable build cost.

## Candidates and results

Each candidate was tried in a throwaway crate on a test type: a `Ship` with a `String`, an `f32`, an enum (`SeaState`), a `Vec<f32>`, and a nested `Transform { position: DVec3, rotation: Quat, scale: Vec3 }`.

| Need | `bevy_reflect` 0.19.1 | `facet` 0.46.5 | Custom derive |
|---|---|---|---|
| 1. List fields | Yes | Yes | Would write |
| 2. Edit by path | Yes (`path_mut("transform.position.y")`) | Partial API, more complex | Would write |
| 3. RON round-trip | Yes (`ReflectSerializer` / `ReflectDeserializer` with any serde format) | No RON format crate | Use serde directly |
| 4. Create by name | Yes (`TypeRegistry` + `ReflectDefault`) | No registry | Would write |
| 5. `glam` | Yes, but **only glam 0.32** (0.33 in the 0.20 RC) | No support; hand impls are `unsafe` | Our own impls |
| License | MIT OR Apache-2.0, whole tree passes our `deny.toml` | MIT OR Apache-2.0 | n/a |
| Maturity | ~2.2M recent downloads, used by all of Bevy | ~175K; 0.50 has been in RC since June 2026 | n/a |
| Cost | 49 crates; ~37 s clean debug build of the spike | 31 crates; ~17 s | ~500 to 800 lines, 1 to 2 days |

All four needs passed with `bevy_reflect` on the first try, in about 40 lines of spike code.

## Why `bevy_reflect`

- It covers everything the inspector and scene files need today, including the awkward cases (enums with data, collections, nested paths) that a custom derive would have to grow into.
- Usable standalone. It is a reflection library, not an engine; the handoff names it as a candidate. It does not pull in any Bevy ECS, renderer, or app code.
- Its optional `functions` feature gives a path toward scripting later.

## Costs we accept

- **glam is pinned to 0.32** (from 0.34). We upgrade glam when `bevy_reflect` does, roughly every four months with each Bevy release. The 0.32 to 0.34 difference does not matter for our code.
- **API changes with each Bevy release.** We pin an exact minor version and upgrade on purpose.
- **Build cost:** about 49 crates. Acceptable for an engine core that already depends on serde and tracing.

## Integration plan (Phase 1, not done in this spike)

> **Update (D-027):** the re-export below did not work, because the `Reflect` derive needs a direct `bevy_reflect` dependency in each crate that uses it. Crates that define components depend on `bevy_reflect` directly; the version is pinned once in `[workspace.dependencies]`. The rest of this plan was carried out as written.

- Add `bevy_reflect` (`default-features = false`, features `std`, `glam`) to `engine-core` and re-export it as `engine_core::reflect`, so no other crate names the library directly. This keeps a later swap possible.
- ECS components derive `Reflect` and register in a `TypeRegistry` owned by the app.
- The inspector reads and edits components through `ReflectRef` and `path_mut`.
- `engine-core` stays free of GPU and platform dependencies (`bevy_reflect`'s optional `wgpu-types` feature stays off).

## Spike code (bevy_reflect)

```rust
use bevy_reflect::serde::{ReflectDeserializer, ReflectSerializer};
use bevy_reflect::{FromReflect, GetPath, PartialReflect, Reflect, ReflectRef, TypeRegistry,
    std_traits::ReflectDefault};
use glam::{DVec3, Quat, Vec3};
use serde::de::DeserializeSeed;

#[derive(Reflect, Default, Debug, PartialEq)]
#[reflect(Default)]
struct Transform { position: DVec3, rotation: Quat, scale: Vec3 }

#[derive(Reflect, Default, Debug, PartialEq)]
#[reflect(Default)]
enum SeaState { #[default] Calm, Moderate, Storm }

#[derive(Reflect, Default, Debug, PartialEq)]
#[reflect(Default)]
struct Ship { name: String, walk_speed: f32, sea: SeaState, decks: Vec<f32>, transform: Transform }

fn main() {
    let mut reg = TypeRegistry::default();
    reg.register::<Ship>();
    let mut ship = Ship { name: "Driftwood".into(), walk_speed: 3.0, sea: SeaState::Storm,
        decks: vec![0.0, 2.5, 5.0], transform: Transform { scale: Vec3::ONE, ..Default::default() } };

    // 1. List fields.
    if let ReflectRef::Struct(s) = ship.reflect_ref() {
        for i in 0..s.field_len() {
            println!("{} : {}", s.name_at(i).unwrap(), s.field_at(i).unwrap().reflect_type_path());
        }
    }
    // 2. Edit by path.
    *ship.path_mut::<f32>("walk_speed").unwrap() = 4.5;
    *ship.path_mut::<f64>("transform.position.y").unwrap() = 12.0;

    // 3. RON round trip.
    let text = ron::ser::to_string_pretty(&ReflectSerializer::new(&ship, &reg), Default::default()).unwrap();
    let mut de = ron::Deserializer::from_str(&text).unwrap();
    let dynamic: Box<dyn PartialReflect> = ReflectDeserializer::new(&reg).deserialize(&mut de).unwrap();
    assert_eq!(Ship::from_reflect(dynamic.as_ref()).unwrap(), ship);

    // 4. Create by type name.
    let made = reg.get_with_type_path("spike_bevy::Ship").unwrap()
        .data::<ReflectDefault>().unwrap().default();
    assert!(made.downcast_ref::<Ship>().is_some());
}
```

Dependencies: `bevy_reflect = { version = "=0.19.1", default-features = false, features = ["std", "glam"] }`, `glam = "0.32"`, `ron = "0.12"`, `serde = "1"`.
