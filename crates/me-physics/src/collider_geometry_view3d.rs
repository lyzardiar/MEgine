use me_base::Vec3;
use me_ecs::{Entity, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectiveColliderGeometryError3D {
    PhysicsUnavailable,
    MissingGeometry,
    MissingCollider,
    InactiveEntity,
    DisabledCollider,
    InvalidPose,
    InvalidScale,
    InvalidOffset,
    DynamicTriMesh,
    InvalidGeometry,
}

impl std::fmt::Display for EffectiveColliderGeometryError3D {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::PhysicsUnavailable => "3D physics is unavailable",
            Self::MissingGeometry => "Add complex collider geometry first",
            Self::MissingCollider => "Add a Collider 3D first",
            Self::InactiveEntity => "The entity or an ancestor is inactive",
            Self::DisabledCollider => "Collider 3D is disabled",
            Self::InvalidPose => "Collider 3D has an invalid world pose",
            Self::InvalidScale => "Collider 3D has a degenerate world scale",
            Self::InvalidOffset => "Collider 3D has an invalid world offset",
            Self::DynamicTriMesh => "Use convex hull or compound geometry on a dynamic rigid body",
            Self::InvalidGeometry => "Collider geometry cannot be cooked at the current scale",
        })
    }
}

impl std::error::Error for EffectiveColliderGeometryError3D {}

/// Cooked complex collider geometry at the current scene pose.
#[derive(Clone, Debug)]
pub struct EffectiveColliderGeometry3D {
    #[cfg(feature = "physics-3d")]
    pose: rapier3d::prelude::Pose,
    #[cfg(feature = "physics-3d")]
    shape: rapier3d::prelude::SharedShape,
}

pub fn effective_collider_geometry_3d(world: &World, entity: Entity) -> Option<EffectiveColliderGeometry3D> {
    effective_collider_geometry_3d_result(world, entity).ok()
}

#[cfg(not(feature = "physics-3d"))]
pub fn effective_collider_geometry_3d_result(_: &World, _: Entity) -> Result<EffectiveColliderGeometry3D, EffectiveColliderGeometryError3D> {
    Err(EffectiveColliderGeometryError3D::PhysicsUnavailable)
}

#[cfg(not(feature = "physics-3d"))]
impl EffectiveColliderGeometry3D {
    pub fn wire_segments(&self, _: usize) -> Vec<[Vec3; 2]> { Vec::new() }
    pub fn ray_toi(&self, _: Vec3, _: Vec3, _: f32) -> Option<f32> { None }
}

#[cfg(feature = "physics-3d")]
pub use runtime::effective_collider_geometry_3d_result;

#[cfg(feature = "physics-3d")]
mod runtime {
    use super::*;
    use crate::{Collider3D, ColliderGeometry3D, PhysicsWorld3D, RigidBody3D, transforms3d::hierarchy_transform};
    use rapier3d::{parry::{query::Ray, shape::{Shape, TypedShape}}, prelude::Pose};
    use std::collections::{HashMap, HashSet};

    const CIRCLE_STEPS: usize = 24;

    pub fn effective_collider_geometry_3d_result(world: &World, entity: Entity) -> Result<EffectiveColliderGeometry3D, EffectiveColliderGeometryError3D> {
        use EffectiveColliderGeometryError3D::*;
        let geometry = world.get::<ColliderGeometry3D>(entity).ok_or(MissingGeometry)?;
        let collider = *world.get::<Collider3D>(entity).ok_or(MissingCollider)?;
        let frame = hierarchy_transform(world, entity, &mut HashMap::new());
        if !frame.active { return Err(InactiveEntity); }
        if !collider.enabled { return Err(DisabledCollider); }
        if !frame.valid_pose() { return Err(InvalidPose); }
        if !frame.valid_scale() { return Err(InvalidScale); }
        let offset = frame.collider_offset(collider.sanitized()).ok_or(InvalidOffset)?;
        let kind = world.get::<RigidBody3D>(entity).filter(|body| body.enabled).map(|body| body.kind);
        if !geometry.supports_body_kind(kind) { return Err(DynamicTriMesh); }
        let scale = frame.signed_scale;
        let cached = world.get_resource::<PhysicsWorld3D>().and_then(|physics| physics.cached_geometry_shape(entity, geometry, scale));
        let shape = cached.cloned().unwrap_or_else(|| geometry.cook(scale)).ok_or(InvalidGeometry)?;
        Ok(EffectiveColliderGeometry3D { pose: frame.with_offset(offset), shape })
    }

    impl EffectiveColliderGeometry3D {
        /// Return up to `limit` finite world-space lines from the cooked shape.
        pub fn wire_segments(&self, limit: usize) -> Vec<[Vec3; 2]> {
            let mut wire = Wire { lines: Vec::new(), limit };
            wire.add_shape(self.pose, self.shape.as_ref());
            wire.lines
        }

        /// Cast against all cooked geometry. For a unit `direction`, the hit parameter is a world distance.
        pub fn ray_toi(&self, origin: Vec3, direction: Vec3, max_toi: f32) -> Option<f32> {
            if !origin.is_finite() || !direction.is_finite() || direction == Vec3::ZERO || !max_toi.is_finite() || max_toi < 0.0 { return None; }
            self.shape.as_ref().cast_ray(&self.pose, &Ray::new(origin, direction), max_toi, true).filter(|toi| (0.0..=max_toi).contains(toi))
        }
    }

    struct Wire {
        lines: Vec<[Vec3; 2]>,
        limit: usize,
    }

    impl Wire {
        fn full(&self) -> bool { self.lines.len() == self.limit }

        fn add(&mut self, pose: Pose, a: Vec3, b: Vec3) {
            if self.full() { return; }
            let line = [pose * a, pose * b];
            if line.into_iter().all(Vec3::is_finite) { self.lines.push(line); }
        }

        fn add_shape(&mut self, pose: Pose, shape: &dyn Shape) {
            if self.full() { return; }
            match shape.as_typed_shape() {
                TypedShape::TriMesh(mesh) => {
                    let mut seen = HashSet::new();
                    let faces = mesh.indices();
                    let spread = faces.len() > 1 && faces.len() > (self.limit - self.lines.len()) / 3;
                    let slots = if spread { faces.len().next_power_of_two() } else { faces.len() };
                    // A prefix of row-major faces hides the far side of a terrain. Odd multiplication
                    // permutes the power-of-two range; reversed low bits spread even a short GPU prefix.
                    for i in 0..slots {
                        let index = if spread { i.wrapping_mul(0x9e37_79b9).reverse_bits() >> (slots - 1).leading_zeros() } else { i };
                        let Some(&[a, b, c]) = faces.get(index) else { continue; };
                        for (a, b) in [(a, b), (b, c), (c, a)] {
                            if seen.insert((a.min(b), a.max(b))) { self.add(pose, mesh.vertices()[a as usize], mesh.vertices()[b as usize]); }
                            if self.full() { return; }
                        }
                    }
                }
                TypedShape::ConvexPolyhedron(hull) => {
                    let mut seen = HashSet::new();
                    // Only face boundaries exclude the coplanar edges kept in the topology table.
                    for face in hull.faces() {
                        let start = face.first_vertex_or_edge as usize;
                        let end = start + face.num_vertices_or_edges as usize;
                        for &edge in &hull.edges_adj_to_face()[start..end] {
                            if seen.insert(edge) {
                                let [a, b] = hull.edges()[edge as usize].vertices;
                                self.add(pose, hull.points()[a as usize], hull.points()[b as usize]);
                            }
                            if self.full() { return; }
                        }
                    }
                }
                TypedShape::Compound(compound) => {
                    for (part_pose, part) in compound.shapes() {
                        self.add_shape(pose * *part_pose, part.as_ref());
                        if self.full() { return; }
                    }
                }
                TypedShape::Cuboid(cuboid) => {
                    let points: [Vec3; 8] = std::array::from_fn(|index| Vec3::from_array([1, 2, 4].map(|bit| if index & bit == 0 { -1.0 } else { 1.0 })) * cuboid.half_extents);
                    for (index, &point) in points.iter().enumerate() {
                        for bit in [1, 2, 4] {
                            if index & bit == 0 { self.add(pose, point, points[index | bit]); }
                        }
                    }
                }
                TypedShape::Ball(ball) => self.add_ball(pose, ball.radius),
                TypedShape::Capsule(capsule) => {
                    let (a, b, radius) = (capsule.segment.a, capsule.segment.b, capsule.radius);
                    let direction = b * 0.5 - a * 0.5;
                    let Some(axis) = (direction / direction.abs().max_element()).try_normalize() else { self.add_ball(pose, radius); return; };
                    let (u, v) = axis.any_orthonormal_pair();
                    for center in [a, b] { self.add_arc(pose, center, u * radius, v * radius, CIRCLE_STEPS); }
                    for side in [u, v] {
                        let side = side * radius;
                        for normal in [side, -side] { self.add(pose, a + normal, b + normal); }
                        self.add_arc(pose, a, side, -axis * radius, CIRCLE_STEPS / 2);
                        self.add_arc(pose, b, side, axis * radius, CIRCLE_STEPS / 2);
                    }
                }
                TypedShape::HeightField(heightfield) => self.add_heightfield(pose, heightfield),
                _ => {}
            }
        }

        fn add_heightfield(&mut self, pose: Pose, heightfield: &rapier3d::parry::shape::HeightField) {
            let budget = self.limit.saturating_sub(self.lines.len());
            if budget == 0 { return; }
            let heights = heightfield.heights();
            let (nrows, ncols) = (heights.nrows(), heights.ncols());
            if nrows < 2 || ncols < 2 { return; }
            let scale_y = heightfield.scale().y;
            let edge_count = |rz: usize, cx: usize| rz * (cx - 1) + cx * (rz - 1);
            let (mut rz, mut cx) = (nrows, ncols);
            let full = edge_count(rz, cx);
            if full > budget {
                let ratio = (budget as f64 / full as f64).sqrt();
                rz = ((nrows as f64 * ratio).floor() as usize).clamp(2, nrows);
                cx = ((ncols as f64 * ratio).floor() as usize).clamp(2, ncols);
                while edge_count(rz, cx) > budget && (rz > 2 || cx > 2) {
                    if rz >= cx && rz > 2 { rz -= 1; } else if cx > 2 { cx -= 1; }
                }
            }
            let sample_axis = |len: usize, count: usize| -> Vec<usize> {
                let mut out = Vec::with_capacity(count);
                for k in 0..count {
                    let idx = (k * (len - 1)) / (count - 1);
                    if out.last().copied() != Some(idx) { out.push(idx); }
                }
                out
            };
            let zs = sample_axis(nrows, rz);
            let xs = sample_axis(ncols, cx);
            let vertex = |iz: usize, ix: usize| Vec3::new(heightfield.x_at(ix), heights[(iz, ix)] * scale_y, heightfield.z_at(iz));
            for &iz in &zs {
                for pair in xs.windows(2) {
                    self.add(pose, vertex(iz, pair[0]), vertex(iz, pair[1]));
                    if self.full() { return; }
                }
            }
            for &ix in &xs {
                for pair in zs.windows(2) {
                    self.add(pose, vertex(pair[0], ix), vertex(pair[1], ix));
                    if self.full() { return; }
                }
            }
        }

        fn add_ball(&mut self, pose: Pose, radius: f32) {
            for (u, v) in [(Vec3::X, Vec3::Y), (Vec3::X, Vec3::Z), (Vec3::Y, Vec3::Z)] { self.add_arc(pose, Vec3::ZERO, u * radius, v * radius, CIRCLE_STEPS); }
        }

        fn add_arc(&mut self, pose: Pose, center: Vec3, u: Vec3, v: Vec3, steps: usize) {
            let mut a = center + u;
            for step in 1..=steps {
                if self.full() { return; }
                let (sin, cos) = (step as f32 * std::f32::consts::TAU / CIRCLE_STEPS as f32).sin_cos();
                let b = center + u * cos + v * sin;
                self.add(pose, a, b);
                a = b;
            }
        }
    }
}

#[cfg(all(test, feature = "physics-3d"))]
mod tests {
    use super::*;
    use crate::{Collider3D, ColliderGeometry3D, ColliderShape3D, CompoundColliderPart3D, PhysicsPlugin, PhysicsWorld3D, RigidBody3D, sync_bodies_and_colliders_3d};
    use me_app::App;
    use me_base::Quat;
    use me_ecs::{LocalTransform, ParentEntity, SceneActive};

    fn mesh() -> ColliderGeometry3D {
        ColliderGeometry3D::TriMesh { vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]], indices: vec![[0, 1, 2], [0, 2, 3]] }
    }

    #[test]
    fn mirrored_mesh_matches_runtime_and_sees_edits_before_sync() {
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);
        let world = &mut app.world;
        let collider = Collider3D { offset: [0.25, 0.0, 0.0], ..Default::default() };
        let entity = world.spawn((collider, mesh(), LocalTransform::from_trs(Vec3::ZERO, Quat::IDENTITY, Vec3::new(-2.0, 1.0, 1.0)))).id();
        sync_bodies_and_colliders_3d(world);
        let origin = Vec3::new(-1.0, 0.25, 2.0);
        let geometry = effective_collider_geometry_3d_result(world, entity).unwrap();
        let runtime_hit = world.resource::<PhysicsWorld3D>().raycast(origin, Vec3::NEG_Z, 3.0).unwrap();
        assert_eq!(runtime_hit.entity, Some(entity));
        assert_eq!(geometry.ray_toi(origin, Vec3::NEG_Z, 3.0), Some(runtime_hit.toi));
        assert_eq!(geometry.wire_segments(24).len(), 5);
        assert_eq!(geometry.wire_segments(1).len(), 1);
        assert!(geometry.wire_segments(0).is_empty());
        assert!(geometry.wire_segments(24).iter().flatten().all(|p| (-2.5..=-0.5).contains(&p.x)));

        let mut edited = world.get_mut::<ColliderGeometry3D>(entity).unwrap();
        let ColliderGeometry3D::TriMesh { vertices, .. } = &mut *edited else { unreachable!(); };
        for vertex in vertices { vertex[0] += 4.0; }
        let changed = effective_collider_geometry_3d_result(world, entity).unwrap();
        assert_eq!(changed.ray_toi(origin, Vec3::NEG_Z, 3.0), None);
        assert_eq!(changed.ray_toi(origin - Vec3::X * 8.0, Vec3::NEG_Z, 3.0), Some(2.0));
    }

    #[test]
    fn budgeted_terrain_wires_cover_the_grid_without_duplicate_edges() {
        for cells in [31u32, 32, 64, 128] {
            let mut world = World::new();
            let stride = cells + 1;
            let vertices = (0..stride * stride).map(|i| [(i % stride) as f32, 0.0, (i / stride) as f32]).collect();
            let indices = (0..cells * cells).flat_map(|i| {
                let a = i + i / cells;
                [[a, a + stride, a + 1], [a + 1, a + stride, a + stride + 1]]
            }).collect();
            let entity = world.spawn((Collider3D::default(), ColliderGeometry3D::TriMesh { vertices, indices }, LocalTransform::IDENTITY)).id();
            let geometry = effective_collider_geometry_3d_result(&world, entity).unwrap();
            let lines = geometry.wire_segments(2048);
            assert_eq!(lines.len(), 2048);
            assert_eq!(geometry.wire_segments(512), lines[..512]);
            let mut seen = std::collections::HashSet::new();
            let mut coverage = [false; 16];
            for (i, line) in lines.iter().enumerate() {
                let mut endpoints = line.map(|p| p.z as u32 * stride + p.x as u32);
                endpoints.sort_unstable();
                assert!(seen.insert(endpoints));
                if i < 512 {
                    let p = (line[0] + line[1]) * (2.0 / cells as f32);
                    coverage[p.z.min(3.0) as usize * 4 + p.x.min(3.0) as usize] = true;
                }
            }
            assert_eq!(coverage, [true; 16], "{cells} cells");
            if cells == 31 {
                let edges = (cells * (3 * cells + 2)) as usize;
                assert_eq!(geometry.wire_segments(edges + 1).len(), edges);
            }
        }
    }

    #[test]
    fn compound_outline_uses_rotated_scaled_parts_with_one_budget() {
        let mut world = World::new();
        let parts = vec![
            CompoundColliderPart3D { shape: ColliderShape3D::Cuboid { half_extents: Vec3::new(1.0, 0.25, 0.25) }, translation: [2.0, 0.0, 0.0], rotation: Quat::from_rotation_z(std::f32::consts::FRAC_PI_2).to_array() },
            CompoundColliderPart3D { shape: ColliderShape3D::Ball { radius: 0.5 }, translation: [5.0, 0.0, 0.0], rotation: Quat::IDENTITY.to_array() },
        ];
        let collider = Collider3D { offset: [0.0, 1.0, 0.0], ..Default::default() };
        let local = LocalTransform::from_trs(Vec3::ZERO, Quat::IDENTITY, Vec3::new(2.0, 1.0, 1.0));
        let entity = world.spawn((collider, ColliderGeometry3D::Compound { parts }, local)).id();
        let effective = effective_collider_geometry_3d_result(&world, entity).unwrap();
        let lines = effective.wire_segments(13);
        assert_eq!(lines.len(), 13);
        for p in lines[..12].iter().flatten() {
            assert!(((p.x - 4.0).abs() - 0.5).abs() < 1e-5);
            assert!(((p.y - 1.0).abs() - 1.0).abs() < 1e-5);
        }
        assert!(lines[12].into_iter().all(|p| p.x > 8.0));
        let hit = effective.ray_toi(Vec3::new(2.0, 1.0, 0.0), Vec3::X, 3.0).unwrap();
        assert!((hit - 1.5).abs() < 1e-5);
    }

    #[test]
    fn hull_outline_has_only_real_boundaries() {
        let mut world = World::new();
        let mut points = vec![[0.0; 3]];
        for x in [-1.0, 1.0] { for y in [-1.0, 1.0] { for z in [-1.0, 1.0] { points.push([x, y, z]); } } }
        let entity = world.spawn((Collider3D::default(), ColliderGeometry3D::ConvexHull { points })).id();
        let effective = effective_collider_geometry_3d(&world, entity).unwrap();
        let lines = effective.wire_segments(50);
        assert_eq!(lines.len(), 12);
        for [a, b] in lines {
            assert_eq!(a.abs(), Vec3::ONE);
            assert_eq!(b.abs(), Vec3::ONE);
            assert_eq!((a - b).length(), 2.0);
        }
    }

    #[test]
    fn projection_reports_current_dependency_and_hierarchy_failures() {
        use EffectiveColliderGeometryError3D::*;
        let mut world = World::new();
        let parent = world.spawn(SceneActive(false)).id();
        let entity = world.spawn((mesh(), ParentEntity(parent))).id();
        let issue = |world: &World| effective_collider_geometry_3d_result(world, entity).unwrap_err();
        assert_eq!(issue(&world), MissingCollider);
        world.entity_mut(entity).insert(Collider3D::default());
        assert_eq!(issue(&world), InactiveEntity);
        world.get_mut::<SceneActive>(parent).unwrap().0 = true;
        world.get_mut::<Collider3D>(entity).unwrap().enabled = false;
        assert_eq!(issue(&world), DisabledCollider);
        world.get_mut::<Collider3D>(entity).unwrap().enabled = true;
        world.get_mut::<LocalTransform>(entity).unwrap().scale[0] = 0.0;
        assert_eq!(issue(&world), InvalidScale);
        world.get_mut::<LocalTransform>(entity).unwrap().scale[0] = 1.0;
        world.entity_mut(entity).insert(RigidBody3D::default());
        assert_eq!(issue(&world), DynamicTriMesh);
        world.get_mut::<RigidBody3D>(entity).unwrap().enabled = false;
        assert!(effective_collider_geometry_3d(&world, entity).is_some());
    }
}
