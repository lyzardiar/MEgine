//! Dynamic obstacle carving overlay and deterministic throttle state machine.

use std::{collections::BTreeMap, f32::consts::TAU, sync::Arc};

use crate::{BakedNavMesh3D, NavMesh3D, NavObstacle3D};

#[path = "carve_clip.rs"]
mod clip;
#[path = "carve_mesh.rs"]
mod mesh;

/// Horizontal carving footprint shape in world space.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum NavCarveShape3D {
    /// Oriented box centered at `center`, rotated around +Y by `yaw_radians`.
    Box { center: [f32; 3], half_extents: [f32; 3], yaw_radians: f32 },
    /// Upright cylinder centered at `center`. `segments == 0` defaults to 12 (non-zero clamped to `6..=32`).
    Cylinder { center: [f32; 3], radius: f32, half_height: f32, segments: u16 },
}

impl NavCarveShape3D {
    pub fn is_valid(self) -> bool {
        match self {
            Self::Box { center, half_extents, yaw_radians } => {
                center.iter().all(|v| v.is_finite())
                    && half_extents.iter().all(|v| v.is_finite() && *v > 0.0)
                    && yaw_radians.is_finite()
            }
            Self::Cylinder { center, radius, half_height, .. } => {
                center.iter().all(|v| v.is_finite())
                    && radius.is_finite()
                    && radius > 0.0
                    && half_height.is_finite()
                    && half_height > 0.0
            }
        }
    }

    pub fn from_aabb(obstacle: NavObstacle3D) -> Self {
        let center = ((obstacle.min + obstacle.max) * 0.5).to_array();
        let half_extents = ((obstacle.max - obstacle.min) * 0.5).to_array();
        Self::Box { center, half_extents, yaw_radians: 0.0 }
    }

    fn differs_beyond(self, other: Self, settings: NavCarveSettings3D) -> bool {
        match (self, other) {
            (
                Self::Box { center: c1, half_extents: h1, yaw_radians: y1 },
                Self::Box { center: c2, half_extents: h2, yaw_radians: y2 },
            ) => {
                center_dist(c1, c2) >= settings.move_threshold
                    || max_axis_diff(h1, h2) >= settings.size_threshold
                    || angle_diff(y1, y2) >= settings.yaw_threshold_rad
            }
            (
                Self::Cylinder { center: c1, radius: r1, half_height: h1, segments: s1 },
                Self::Cylinder { center: c2, radius: r2, half_height: h2, segments: s2 },
            ) => {
                s1 != s2
                    || center_dist(c1, c2) >= settings.move_threshold
                    || (r1 - r2).abs().max((h1 - h2).abs()) >= settings.size_threshold
            }
            _ => true,
        }
    }
}

/// World-space carving obstacle keyed by a caller-owned stable ID.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct NavCarveObstacle3D {
    pub id: u64,
    pub carve: bool,
    pub shape: NavCarveShape3D,
}

impl NavCarveObstacle3D {
    pub fn from_aabb(id: u64, carve: bool, obstacle: NavObstacle3D) -> Self {
        Self { id, carve, shape: NavCarveShape3D::from_aabb(obstacle) }
    }
}

/// Deterministic throttling thresholds for dynamic navmesh re-carving.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct NavCarveSettings3D {
    /// Minimum center translation (meters) before immediate re-carving.
    pub move_threshold: f32,
    /// Minimum yaw change (radians) before immediate re-carving.
    pub yaw_threshold_rad: f32,
    /// Minimum half-extent or radius change (meters) before immediate re-carving.
    pub size_threshold: f32,
    /// Still duration (seconds) before a sub-threshold move is flushed.
    pub still_time_secs: f32,
}

impl Default for NavCarveSettings3D {
    fn default() -> Self {
        Self { move_threshold: 0.1, yaw_threshold_rad: 0.05, size_threshold: 0.05, still_time_secs: 0.25 }
    }
}

impl NavCarveSettings3D {
    fn sanitized(self) -> Self {
        let non_neg = |v: f32, fallback: f32| if v.is_finite() { v.max(0.0) } else { fallback };
        Self {
            move_threshold: non_neg(self.move_threshold, 0.1),
            yaw_threshold_rad: non_neg(self.yaw_threshold_rad, 0.05),
            size_threshold: non_neg(self.size_threshold, 0.05),
            still_time_secs: non_neg(self.still_time_secs, 0.25),
        }
    }
}

/// Deterministically carves all valid `carve == true` obstacles out of `base`.
/// Input order does not affect the result; obstacles are applied in ascending `id` order.
pub fn carve_baked_navmesh_3d(base: &BakedNavMesh3D, obstacles: &[NavCarveObstacle3D]) -> BakedNavMesh3D {
    carve_with_sources(base, obstacles).0
}

fn carve_with_sources(base: &BakedNavMesh3D, obstacles: &[NavCarveObstacle3D]) -> (BakedNavMesh3D, Vec<usize>) {
    let mut canonical = BTreeMap::new();
    for &obs in obstacles {
        if obs.carve && obs.shape.is_valid() {
            canonical.insert(obs.id, obs.shape);
        } else {
            canonical.remove(&obs.id);
        }
    }
    let footprints: Vec<_> = canonical.values().filter_map(|&shape| clip::build_footprint(shape, base.settings)).collect();
    if footprints.is_empty() {
        return (base.clone(), (0..base.polygons.len()).collect());
    }
    mesh::rebuild_mesh(base, &footprints)
}

#[derive(Clone, Copy, Debug)]
struct TrackedObstacle {
    committed: NavCarveShape3D,
    pending: Option<(NavCarveShape3D, f32)>,
}

/// Maintains an immutable base mesh and a throttled, deterministically carved runtime `NavMesh3D`.
#[derive(Debug)]
pub struct NavMeshCarver3D {
    base: NavMesh3D,
    runtime: NavMesh3D,
    sources: Vec<usize>,
    settings: NavCarveSettings3D,
    tracked: BTreeMap<u64, TrackedObstacle>,
    revision: u64,
}

impl NavMeshCarver3D {
    pub fn from_base(base: BakedNavMesh3D) -> Self {
        Self::with_settings(Arc::new(base), NavCarveSettings3D::default())
    }

    pub fn with_settings(base: Arc<BakedNavMesh3D>, settings: NavCarveSettings3D) -> Self {
        Self::with_runtime_mesh(NavMesh3D::from_shared_baked(base), settings)
    }

    pub fn with_runtime_mesh(base: NavMesh3D, settings: NavCarveSettings3D) -> Self {
        let runtime = base.clone();
        let sources = (0..base.polygons().len()).collect();
        Self { base, runtime, sources, settings: settings.sanitized(), tracked: BTreeMap::new(), revision: 0 }
    }

    pub fn base(&self) -> &BakedNavMesh3D { self.base.baked() }
    pub fn mesh(&self) -> &NavMesh3D { &self.runtime }
    pub fn revision(&self) -> u64 { self.revision }
    pub fn settings(&self) -> NavCarveSettings3D { self.settings }
    pub fn set_settings(&mut self, settings: NavCarveSettings3D) { self.settings = settings.sanitized(); }
    pub fn active_count(&self) -> usize { self.tracked.len() }

    /// Changes a base polygon's area and updates its current fragments without re-carving.
    pub fn set_base_polygon_area(&mut self, poly: u32, area: u8) -> bool {
        let changed = self.base.polygon_area(poly) != Some(area);
        if !self.base.set_polygon_area(poly, area) { return false; }
        if changed {
            self.apply_areas();
            self.revision = self.revision.checked_add(1).expect("navmesh carve revision exhausted");
        }
        true
    }

    pub fn active_obstacles(&self) -> impl Iterator<Item = NavCarveObstacle3D> + '_ {
        self.tracked.iter().map(|(&id, state)| NavCarveObstacle3D { id, carve: true, shape: state.committed })
    }

    /// Updates tracked obstacles and re-carves when an obstacle is added, removed, crosses a
    /// threshold, or stays still after a sub-threshold change for `still_time_secs`.
    pub fn update(&mut self, obstacles: &[NavCarveObstacle3D], dt_secs: f32) -> bool {
        let dt = if dt_secs.is_finite() { dt_secs.max(0.0) } else { 0.0 };
        let mut incoming = BTreeMap::new();
        for &obs in obstacles {
            if obs.carve && obs.shape.is_valid() {
                incoming.insert(obs.id, obs.shape);
            } else {
                incoming.remove(&obs.id);
            }
        }
        let mut dirty = self.tracked.keys().any(|id| !incoming.contains_key(id));
        let mut next_tracked = BTreeMap::new();
        for (id, shape) in incoming {
            let Some(prev) = self.tracked.get(&id).copied() else {
                dirty = true;
                next_tracked.insert(id, TrackedObstacle { committed: shape, pending: None });
                continue;
            };
            if shape == prev.committed {
                next_tracked.insert(id, TrackedObstacle { committed: prev.committed, pending: None });
            } else if shape.differs_beyond(prev.committed, self.settings) {
                dirty = true;
                next_tracked.insert(id, TrackedObstacle { committed: shape, pending: None });
            } else {
                let elapsed = match prev.pending {
                    Some((pending_shape, acc)) if pending_shape == shape => acc + dt,
                    _ => 0.0,
                };
                if elapsed >= self.settings.still_time_secs {
                    dirty = true;
                    next_tracked.insert(id, TrackedObstacle { committed: shape, pending: None });
                } else {
                    next_tracked.insert(id, TrackedObstacle { committed: prev.committed, pending: Some((shape, elapsed)) });
                }
            }
        }
        self.tracked = next_tracked;
        if !dirty {
            return false;
        }
        self.rebuild();
        true
    }

    fn rebuild(&mut self) {
        if self.tracked.is_empty() {
            self.runtime = self.base.clone();
            self.sources = (0..self.base.polygons().len()).collect();
        } else {
            let list: Vec<_> = self.active_obstacles().collect();
            let (baked, sources) = carve_with_sources(self.base.baked(), &list);
            self.runtime = NavMesh3D::from_baked(baked);
            self.sources = sources;
            self.apply_areas();
        }
        self.revision = self.revision.checked_add(1).expect("navmesh carve revision exhausted");
    }

    fn apply_areas(&mut self) {
        let areas: Vec<_> = self.sources.iter().map(|&source| self.base.polygon_areas()[source]).collect();
        assert!(self.runtime.set_polygon_areas(&areas), "carving must preserve source polygon areas");
    }
}

fn center_dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn max_axis_diff(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).abs().max((a[1] - b[1]).abs()).max((a[2] - b[2]).abs())
}

fn angle_diff(a: f32, b: f32) -> f32 {
    let mut delta = (a - b).rem_euclid(TAU);
    if delta > std::f32::consts::PI {
        delta = TAU - delta;
    }
    delta.abs()
}

#[cfg(test)]
#[path = "carve_tests.rs"]
mod tests;
