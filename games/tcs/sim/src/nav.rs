//! Where creatures can walk on the ship (D-079): a small graph of named
//! floor points and the links between them, hand-placed in `ship.ron`
//! (`layout.nav`). Every link is a straight line that is clear to walk (or,
//! when it changes deck, a ladder to climb). No navmesh: the ship is small
//! and fixed, and a few dozen points cover it.

use engine_core::math::Vec3;
use serde::{Deserialize, Serialize};

/// The graph as written in the config file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NavConfig {
    pub points: Vec<NavPointConfig>,
    /// Pairs of point names; links go both ways.
    pub links: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NavPointConfig {
    pub name: String,
    /// A point on the floor, ship space.
    pub position: (f32, f32, f32),
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum NavError {
    #[error("nav link {0:?} - {1:?} names a point that doesn't exist")]
    UnknownPoint(String, String),
}

/// A link that changes height by more than this is a ladder.
pub const CLIMB_HEIGHT: f32 = 0.5;

/// The walkable graph, ready for path finding (config, not sim state).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NavGraph {
    names: Vec<String>,
    points: Vec<Vec3>,
    /// Neighbors of each point.
    links: Vec<Vec<usize>>,
}

impl NavGraph {
    pub fn new(config: &NavConfig) -> Result<Self, NavError> {
        let names: Vec<String> = config.points.iter().map(|p| p.name.clone()).collect();
        let points = config
            .points
            .iter()
            .map(|p| Vec3::from(p.position))
            .collect();
        let mut links = vec![Vec::new(); names.len()];
        for (a, b) in &config.links {
            let index = |n: &str| names.iter().position(|m| m == n);
            let (Some(i), Some(j)) = (index(a), index(b)) else {
                return Err(NavError::UnknownPoint(a.clone(), b.clone()));
            };
            links[i].push(j);
            links[j].push(i);
        }
        Ok(Self {
            names,
            points,
            links,
        })
    }

    pub fn len(&self) -> usize {
        self.points.len()
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    pub fn position(&self, i: usize) -> Vec3 {
        self.points[i]
    }

    pub fn index(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }

    /// Every link once, as point indices (for tests and drawing).
    pub fn link_pairs(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.links
            .iter()
            .enumerate()
            .flat_map(|(i, n)| n.iter().filter(move |&&j| j > i).map(move |&j| (i, j)))
    }

    /// The point nearest `p`, counting height differences heavily, so a
    /// creature picks a point on its own deck.
    pub fn nearest(&self, p: Vec3) -> Option<usize> {
        let cost = |q: Vec3| {
            let d = q - p;
            Vec3::new(d.x, 0.0, d.z).length() + d.y.abs() * 10.0
        };
        (0..self.points.len())
            .min_by(|&a, &b| cost(self.points[a]).total_cmp(&cost(self.points[b])))
    }

    /// A route from `from` to `to`, as the points to walk through in order,
    /// ending at `to` itself: from the nearest point to `from`, along the
    /// shortest path of links, to the nearest point to `to`. Fills `route`
    /// (cleared first). False if `to` can't be reached.
    pub fn route(&self, from: Vec3, to: Vec3, route: &mut Vec<Vec3>) -> bool {
        route.clear();
        let (Some(start), Some(goal)) = (self.nearest(from), self.nearest(to)) else {
            return false;
        };
        // Dijkstra over a few dozen points.
        let n = self.points.len();
        let mut dist = vec![f32::INFINITY; n];
        let mut prev = vec![usize::MAX; n];
        let mut done = vec![false; n];
        dist[start] = 0.0;
        while let Some(i) = (0..n)
            .filter(|&i| !done[i] && dist[i].is_finite())
            .min_by(|&a, &b| dist[a].total_cmp(&dist[b]))
        {
            if i == goal {
                break;
            }
            done[i] = true;
            for &j in &self.links[i] {
                let d = dist[i] + self.points[i].distance(self.points[j]);
                if d < dist[j] {
                    dist[j] = d;
                    prev[j] = i;
                }
            }
        }
        if !dist[goal].is_finite() {
            return false;
        }
        let mut i = goal;
        loop {
            route.push(self.points[i]);
            if i == start {
                break;
            }
            i = prev[i];
        }
        route.reverse();
        route.push(to);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ship::ShipConfig;

    fn shipped() -> (crate::layout::ShipLayout, NavGraph) {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config/ship.ron");
        let config: ShipConfig = engine_core::config::load_ron(&path).unwrap();
        let graph = NavGraph::new(&config.layout.nav).unwrap();
        (config.layout, graph)
    }

    #[test]
    fn every_point_stands_on_a_floor_with_room_above() {
        let (layout, graph) = shipped();
        let geometry = layout.geometry().unwrap();
        assert!(graph.len() > 10);
        for (i, name) in graph.names.iter().enumerate() {
            let p = graph.position(i);
            assert!(
                geometry
                    .solids
                    .iter()
                    .any(|s| s.contains(p - Vec3::Y * 0.01)),
                "nav point {name:?} has no floor"
            );
            for y in [0.05, 0.9, 1.7] {
                assert!(
                    !geometry.solids.iter().any(|s| s.contains(p + Vec3::Y * y)),
                    "nav point {name:?} is inside a solid"
                );
            }
        }
    }

    #[test]
    fn walking_links_are_clear_and_on_a_floor() {
        let (layout, graph) = shipped();
        let geometry = layout.geometry().unwrap();
        for (i, j) in graph.link_pairs() {
            let (a, b) = (graph.position(i), graph.position(j));
            if (a.y - b.y).abs() > CLIMB_HEIGHT {
                continue; // a ladder
            }
            let steps = (a.distance(b) / 0.1).ceil() as usize;
            for k in 0..=steps {
                let p = a.lerp(b, k as f32 / steps.max(1) as f32);
                let what = format!("{} - {} at {p}", graph.names[i], graph.names[j]);
                // A body 0.3 m wide: check the middle and both sides.
                let side = (b - a).cross(Vec3::Y).normalize_or_zero() * 0.3;
                for q in [p, p + side, p - side] {
                    for y in [0.05, 0.9, 1.7] {
                        assert!(
                            !geometry.solids.iter().any(|s| s.contains(q + Vec3::Y * y)),
                            "blocked: {what}"
                        );
                    }
                }
                assert!(
                    geometry
                        .solids
                        .iter()
                        .any(|s| s.contains(p - Vec3::Y * 0.01)),
                    "no floor: {what}"
                );
            }
        }
    }

    #[test]
    fn the_hold_can_be_reached_from_every_point() {
        let (_, graph) = shipped();
        let hold = graph.position(graph.index("hold_fore").unwrap());
        let mut route = Vec::new();
        for (i, name) in graph.names.iter().enumerate() {
            assert!(
                graph.route(graph.position(i), hold, &mut route),
                "{name:?} is cut off"
            );
        }
    }

    #[test]
    fn routes_follow_links_and_end_at_the_goal() {
        let config = NavConfig {
            points: ["a", "b", "c", "d"]
                .iter()
                .zip([
                    (0.0, 0.0, 0.0),
                    (10.0, 0.0, 0.0),
                    (10.0, 0.0, 10.0),
                    (0.0, 0.0, 10.0),
                ])
                .map(|(n, p)| NavPointConfig {
                    name: (*n).into(),
                    position: p,
                })
                .collect(),
            links: vec![("a".into(), "b".into()), ("b".into(), "c".into())],
        };
        let graph = NavGraph::new(&config).unwrap();
        let mut route = Vec::new();
        assert!(graph.route(
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(9.0, 0.0, 11.0),
            &mut route
        ));
        assert_eq!(
            route,
            [
                Vec3::ZERO,
                Vec3::new(10.0, 0.0, 0.0),
                Vec3::new(10.0, 0.0, 10.0),
                Vec3::new(9.0, 0.0, 11.0)
            ]
        );
        // "d" has no links.
        assert!(!graph.route(Vec3::ZERO, Vec3::new(0.0, 0.0, 10.0), &mut route));
        let bad = NavConfig {
            links: vec![("a".into(), "nowhere".into())],
            ..config
        };
        assert!(NavGraph::new(&bad).is_err());
    }
}
