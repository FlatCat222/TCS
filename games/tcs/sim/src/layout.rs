//! The ship's walkable layout (`config/ship.ron`, `layout`): boxes, ladders,
//! and named points, all in ship space (+Y up, bow toward -Z, starboard
//! toward +X, origin at the waterline).
//!
//! - **Solids** are boxes the player stands on and bumps into: hull, decks,
//!   walls, the boiler, crates. The game draws the same boxes.
//! - **Ladders** are climbable volumes (see `player`).
//! - **Markers** are named points, such as the bridge and the boiler room,
//!   for timing trips between them (handoff section 10).
//!
//! Material names are for drawing; the sim ignores them.

use bevy_reflect::Reflect;
use engine_core::math::Vec3;
use serde::{Deserialize, Serialize};

/// The layout as written in the config file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ShipLayout {
    pub solids: Vec<SolidConfig>,
    pub ladders: Vec<LadderConfig>,
    pub markers: Vec<MarkerConfig>,
    /// The inside of the hull, where no sea is drawn (otherwise the waves
    /// show through the lower deck). Presentation only; the sim ignores it.
    pub dry_area: Option<DryAreaConfig>,
    /// Where creatures can walk (`nav`, D-079).
    pub nav: crate::nav::NavConfig,
    /// The ship's lamps (D-105): where its light comes from, for baking the
    /// light. The sim only checks that each names a switch.
    pub lamps: Vec<LampConfig>,
}

/// One of the ship's lamps (D-105).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LampConfig {
    pub name: String,
    /// Where the light comes from, ship space (x, y, z).
    pub position: (f32, f32, f32),
    /// Its color: a tint in `look.ron` (for example "lamplight").
    pub tint: String,
    /// The light it adds right beside it (0 to 1, like light levels), and
    /// how far it reaches before it is gone, meters.
    pub strength: f32,
    pub reach: f32,
    /// The switch that works it (`voyage.ron`, `lights.switches`).
    pub switch: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolidConfig {
    pub name: String,
    pub min: (f32, f32, f32),
    pub max: (f32, f32, f32),
    /// Look ramp to draw it with (for example "wood").
    pub material: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LadderConfig {
    pub name: String,
    /// The climbable volume: standing inside it and moving toward the
    /// ladder climbs.
    pub min: (f32, f32, f32),
    pub max: (f32, f32, f32),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarkerConfig {
    pub name: String,
    /// A point on the floor.
    pub position: (f32, f32, f32),
}

/// A box in ship space (see `ShipLayout::dry_area`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DryAreaConfig {
    pub min: (f32, f32, f32),
    pub max: (f32, f32, f32),
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum LayoutError {
    #[error("{kind} {name:?}: min {min:?} must be below max {max:?} on every axis")]
    InvertedBox {
        kind: &'static str,
        name: String,
        min: (f32, f32, f32),
        max: (f32, f32, f32),
    },
}

/// An axis-aligned box in ship space.
#[derive(Debug, Clone, Copy, Default, PartialEq, Reflect)]
pub struct Box3 {
    pub min: Vec3,
    pub max: Vec3,
}

impl Box3 {
    pub fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }

    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    pub fn size(&self) -> Vec3 {
        self.max - self.min
    }

    /// Whether `p` is inside or on the boundary.
    pub fn contains(&self, p: Vec3) -> bool {
        p.cmpge(self.min).all() && p.cmple(self.max).all()
    }

    /// The point of the box nearest to `p`.
    pub fn closest_point(&self, p: Vec3) -> Vec3 {
        p.clamp(self.min, self.max)
    }
}

/// The layout the sim collides with, on the ship entity. Visible (and,
/// during development, editable) in the inspector.
#[derive(Debug, Clone, Default, PartialEq, Reflect)]
pub struct ShipGeometry {
    pub solids: Vec<Box3>,
    pub ladders: Vec<Box3>,
}

/// A named point on the ship (a child of the ship entity).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Reflect)]
pub struct Marker;

fn checked(
    kind: &'static str,
    name: &str,
    min: (f32, f32, f32),
    max: (f32, f32, f32),
) -> Result<Box3, LayoutError> {
    let (lo, hi) = (Vec3::from(min), Vec3::from(max));
    if lo.cmplt(hi).all() {
        Ok(Box3::new(lo, hi))
    } else {
        Err(LayoutError::InvertedBox {
            kind,
            name: name.to_owned(),
            min,
            max,
        })
    }
}

impl ShipLayout {
    /// Checks every box and builds the collision geometry.
    pub fn geometry(&self) -> Result<ShipGeometry, LayoutError> {
        Ok(ShipGeometry {
            solids: self
                .solids
                .iter()
                .map(|s| checked("solid", &s.name, s.min, s.max))
                .collect::<Result<_, _>>()?,
            ladders: self
                .ladders
                .iter()
                .map(|l| checked("ladder", &l.name, l.min, l.max))
                .collect::<Result<_, _>>()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ship::ShipConfig;

    fn shipped() -> ShipLayout {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config/ship.ron");
        let config: ShipConfig = engine_core::config::load_ron(&path).unwrap();
        config.layout
    }

    #[test]
    fn shipped_layout_is_valid() {
        let layout = shipped();
        let geometry = layout.geometry().unwrap();
        assert!(geometry.solids.len() > 20);
        assert_eq!(geometry.ladders.len(), 3);
    }

    #[test]
    fn markers_stand_on_a_floor_and_inside_nothing() {
        let layout = shipped();
        let geometry = layout.geometry().unwrap();
        for marker in &layout.markers {
            let p = Vec3::from(marker.position);
            // Standing room for a person: nothing solid from 5 cm up to 1.8 m.
            for y in [0.05, 0.9, 1.8] {
                let q = p + Vec3::Y * y;
                assert!(
                    !geometry.solids.iter().any(|s| s.contains(q)),
                    "marker {:?} is inside a solid at {q}",
                    marker.name
                );
            }
            let floor = geometry
                .solids
                .iter()
                .any(|s| s.contains(p - Vec3::Y * 0.01));
            assert!(floor, "marker {:?} has no floor under it", marker.name);
        }
        let names: Vec<_> = layout.markers.iter().map(|m| m.name.as_str()).collect();
        assert!(names.contains(&"bridge") && names.contains(&"boiler_room"));
    }

    #[test]
    fn every_ladder_starts_on_a_floor() {
        let layout = shipped();
        let geometry = layout.geometry().unwrap();
        for (ladder, config) in geometry.ladders.iter().zip(&layout.ladders) {
            let foot = Vec3::new(ladder.center().x, ladder.min.y - 0.01, ladder.center().z);
            assert!(
                geometry.solids.iter().any(|s| s.contains(foot)),
                "ladder {:?} floats",
                config.name
            );
        }
    }

    #[test]
    fn inverted_boxes_are_rejected_with_their_name() {
        let layout = ShipLayout {
            solids: vec![SolidConfig {
                name: "backwards".into(),
                min: (1.0, 0.0, 0.0),
                max: (0.0, 1.0, 1.0),
                material: "wood".into(),
            }],
            ..Default::default()
        };
        let err = layout.geometry().unwrap_err();
        assert!(err.to_string().contains("backwards"), "{err}");
    }

    #[test]
    fn box_queries() {
        let b = Box3::new(Vec3::ZERO, Vec3::new(2.0, 1.0, 4.0));
        assert_eq!(b.center(), Vec3::new(1.0, 0.5, 2.0));
        assert!(b.contains(Vec3::new(2.0, 1.0, 4.0)));
        assert!(!b.contains(Vec3::new(2.1, 0.5, 1.0)));
        assert_eq!(
            b.closest_point(Vec3::new(5.0, -1.0, 2.0)),
            Vec3::new(2.0, 0.0, 2.0)
        );
    }
}
