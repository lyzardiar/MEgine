//! Read-only runtime transforms derived after authoritative propagation.

use super::{LocalTransform, ParentEntity, WorldTransform};
use crate::SceneActive;
use bevy_ecs::prelude::*;
use me_base::{FxHashMap, Mat4, Vec2};
use std::cell::RefCell;
use std::collections::HashMap;

/// World XY and the rotation adjustment to the current world basis of a live body.
#[derive(Clone, Copy, Debug)]
pub struct RuntimeDisplayBody2D {
    pub position: Vec2,
    pub angle_delta: f32,
    pub interpolating: bool,
}

impl RuntimeDisplayBody2D {
    pub fn apply(self, world: Mat4) -> Mat4 {
        let mut display = Mat4::from_rotation_z(self.angle_delta) * world;
        display.w_axis = world.w_axis;
        display.w_axis.x = self.position.x;
        display.w_axis.y = self.position.y;
        display
    }
}

/// This frame's Game/Player transforms. Simulation and editor Scene views keep using WorldTransform.
#[derive(Default, Resource)]
pub struct RuntimeDisplayTransforms {
    alpha: f32,
    nodes: FxHashMap<Entity, DisplayNode>,
}

#[derive(Clone, Copy)]
struct DisplayNode {
    authority: Option<Mat4>,
    transform: Option<WorldTransform>,
    valid_chain: bool,
    interpolation_source: Option<Entity>,
}

struct InputNode {
    local: Mat4,
    world: Option<Mat4>,
    parent: Option<Entity>,
    active: bool,
}

const NO_SLOT: u32 = u32::MAX;

#[derive(Default)]
struct DisplaySampleScratch {
    raw: Vec<(Entity, InputNode)>,
    entity_to_idx: FxHashMap<Entity, u32>,
    parent_idx: Vec<u32>,
    first_child: Vec<u32>,
    next_sibling: Vec<u32>,
    order: Vec<u32>,
    visited: Vec<bool>,
    node_buf: Vec<DisplayNode>,
}

thread_local! {
    static SAMPLE_SCRATCH: RefCell<DisplaySampleScratch> = RefCell::new(DisplaySampleScratch::default());
}

impl RuntimeDisplayTransforms {
    pub fn get(&self, entity: Entity) -> Option<&WorldTransform> { self.nodes.get(&entity)?.transform.as_ref() }

    pub fn alpha(&self) -> f32 { self.alpha }

    /// The nearest independent interpolating body, if this entity inherits its display pose.
    pub fn interpolation_source(&self, entity: Entity) -> Option<Entity> { self.nodes.get(&entity)?.interpolation_source }

    pub fn sample(world: &mut World, alpha: f32, bodies: &HashMap<Entity, RuntimeDisplayBody2D>, camera_centers: &HashMap<Entity, Vec2>) -> Self {
        if bodies.is_empty() && camera_centers.is_empty() {
            let mut fast_query = world.query_filtered::<(Entity, Option<&WorldTransform>, Option<&SceneActive>), With<LocalTransform>>();
            let cap = fast_query.iter(world).size_hint().0;
            let mut nodes = FxHashMap::with_capacity_and_hasher(cap, Default::default());
            let mut exact = true;
            for (entity, world_transform, active) in fast_query.iter(world) {
                match (world_transform, active.is_none_or(|a| a.0)) {
                    (Some(wt), true) if wt.to_mat4().is_finite() => {
                        nodes.insert(entity, DisplayNode {
                            authority: None,
                            transform: Some(*wt),
                            valid_chain: true,
                            interpolation_source: None,
                        });
                    }
                    _ => {
                        exact = false;
                        break;
                    }
                }
            }
            if exact {
                return Self { alpha, nodes };
            }
        }
        let mut query = world.query::<(Entity, &LocalTransform, Option<&WorldTransform>, Option<&ParentEntity>, Option<&SceneActive>)>();
        SAMPLE_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            scratch.raw.clear();
            scratch.entity_to_idx.clear();
            scratch.parent_idx.clear();
            scratch.first_child.clear();
            scratch.next_sibling.clear();
            scratch.order.clear();
            scratch.visited.clear();
            scratch.node_buf.clear();

            for (entity, local, world, parent, active) in query.iter(world) {
                let idx = scratch.raw.len() as u32;
                scratch.entity_to_idx.insert(entity, idx);
                scratch.raw.push((entity, InputNode {
                    local: Mat4::from(local.to_affine()),
                    world: world.map(WorldTransform::to_mat4),
                    parent: parent.map(|link| link.0),
                    active: active.is_none_or(|active| active.0),
                }));
            }
            let count = scratch.raw.len();
            scratch.parent_idx.resize(count, NO_SLOT);
            scratch.first_child.resize(count, NO_SLOT);
            scratch.next_sibling.resize(count, NO_SLOT);
            scratch.visited.resize(count, false);
            scratch.node_buf.resize(count, DisplayNode {
                authority: None,
                transform: None,
                valid_chain: false,
                interpolation_source: None,
            });
            for i in 0..count {
                if let Some(parent_entity) = scratch.raw[i].1.parent {
                    if let Some(&p) = scratch.entity_to_idx.get(&parent_entity) {
                        scratch.parent_idx[i] = p;
                        let prev = scratch.first_child[p as usize];
                        scratch.next_sibling[i] = prev;
                        scratch.first_child[p as usize] = i as u32;
                        continue;
                    }
                }
                scratch.order.push(i as u32);
            }

            let mut index = 0;
            while index < scratch.order.len() {
                let i = scratch.order[index] as usize;
                index += 1;
                let (entity, ref input) = scratch.raw[i];
                let p_idx = scratch.parent_idx[i];
                let parent = (p_idx != NO_SLOT).then(|| &scratch.node_buf[p_idx as usize]);
                let matrix = parent.and_then(|parent| parent.authority).unwrap_or(Mat4::IDENTITY) * input.local;
                let authority = input.world.filter(|matrix| matrix.is_finite()).or_else(|| matrix.is_finite().then_some(matrix));
                let mut valid_chain = input.active && input.local.is_finite() && input.world.is_none_or(|matrix| matrix.is_finite()) && authority.is_some()
                    && (input.parent.is_none() || parent.is_some_and(|parent| parent.valid_chain));
                let mut transform = authority;
                let mut interpolation_source = None;
                if valid_chain {
                    let authority = authority.expect("valid world basis");
                    let (mut display, source) = if let Some(body) = bodies.get(&entity) {
                        (body.apply(authority), body.interpolating.then_some(entity))
                    } else if let Some(parent) = parent {
                        (parent.transform.expect("valid parent basis").to_mat4() * input.local, parent.interpolation_source)
                    } else { (authority, None) };
                    if let Some(center) = camera_centers.get(&entity) {
                        display.w_axis.x = center.x;
                        display.w_axis.y = center.y;
                    }
                    if display.is_finite() {
                        transform = Some(display);
                        interpolation_source = source;
                    } else {
                        valid_chain = false;
                    }
                }
                scratch.node_buf[i] = DisplayNode {
                    authority,
                    transform: transform.map(|matrix| WorldTransform { matrix: matrix.to_cols_array() }),
                    valid_chain,
                    interpolation_source,
                };
                scratch.visited[i] = true;
                let mut child = scratch.first_child[i];
                while child != NO_SLOT {
                    scratch.order.push(child);
                    child = scratch.next_sibling[child as usize];
                }
            }

            let mut nodes = FxHashMap::<Entity, DisplayNode>::with_capacity_and_hasher(count, Default::default());
            for i in 0..count {
                let (entity, ref input) = scratch.raw[i];
                let node = if scratch.visited[i] {
                    scratch.node_buf[i]
                } else {
                    // A cycle and its dependent nodes have no valid parent-first ordering.
                    let authority = input.world.filter(|matrix| matrix.is_finite());
                    DisplayNode {
                        authority,
                        valid_chain: false,
                        interpolation_source: None,
                        transform: authority.map(|matrix| WorldTransform { matrix: matrix.to_cols_array() }),
                    }
                };
                nodes.insert(entity, node);
            }
            scratch.raw.clear();
            scratch.entity_to_idx.clear();
            scratch.order.clear();
            Self { alpha, nodes }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::{Quat, Vec3};

    #[test]
    fn display_tree_keeps_independent_world_boundaries_and_affine_basis() {
        let mut world = World::new();
        let parent_local = LocalTransform::from_trs(Vec3::new(2.0, 1.0, 2.0), Quat::from_rotation_z(0.6), Vec3::new(-2.0, 3.0, 1.0));
        let child_local = LocalTransform::from_trs(Vec3::new(1.0, 0.0, 3.0), Quat::from_rotation_z(0.7), Vec3::ONE);
        let parent_world = WorldTransform::from_affine(parent_local.to_affine());
        let child_world = WorldTransform::from_affine(parent_local.to_affine() * child_local.to_affine());
        let parent = world.spawn((parent_local, parent_world)).id();
        let child = world.spawn((child_local, child_world, ParentEntity(parent))).id();
        let grandchild = world.spawn((LocalTransform::from_translation(Vec3::X), ParentEntity(child))).id();
        let sibling = world.spawn((LocalTransform::from_translation(Vec3::X), ParentEntity(parent))).id();
        let bodies = HashMap::from([
            (parent, RuntimeDisplayBody2D { position: Vec2::new(1.0, 0.5), angle_delta: 0.2, interpolating: true }),
            (child, RuntimeDisplayBody2D { position: Vec2::new(4.0, 5.0), angle_delta: -0.3, interpolating: false }),
        ]);
        let tree = RuntimeDisplayTransforms::sample(&mut world, 0.5, &bodies, &HashMap::new());
        let body = tree.get(child).unwrap().to_mat4();
        let expected_rotation = Quat::from_rotation_z(-0.3);
        let authority = child_world.to_mat4();
        for (axis, authored) in [(body.x_axis, authority.x_axis), (body.y_axis, authority.y_axis), (body.z_axis, authority.z_axis)] {
            assert!(axis.truncate().abs_diff_eq(expected_rotation * authored.truncate(), 1e-6));
        }
        assert!(body.determinant() < 0.0);
        assert_eq!(body.w_axis.truncate(), Vec3::new(4.0, 5.0, 5.0));
        assert_eq!(tree.get(grandchild).unwrap().translation(), body.transform_point3(Vec3::X));
        assert_eq!(tree.interpolation_source(grandchild), None);
        assert_eq!(tree.interpolation_source(sibling), Some(parent));
        assert_eq!(*world.get::<WorldTransform>(child).unwrap(), child_world);
        assert_eq!(*world.get::<LocalTransform>(child).unwrap(), child_local);
    }

    #[test]
    fn display_tree_uses_authority_when_a_parent_is_missing_or_cyclic() {
        let mut world = World::new();
        let missing = world.spawn_empty().id();
        world.despawn(missing);
        let authority = WorldTransform::from_affine(LocalTransform::from_translation(Vec3::new(2.0, 3.0, 4.0)).to_affine());
        let entity = world.spawn((LocalTransform::IDENTITY, authority, ParentEntity(missing))).id();
        let bodies = HashMap::from([(entity, RuntimeDisplayBody2D { position: Vec2::ZERO, angle_delta: 1.0, interpolating: true })]);
        for parent in [missing, entity] {
            world.entity_mut(entity).insert(ParentEntity(parent));
            let tree = RuntimeDisplayTransforms::sample(&mut world, 0.5, &bodies, &HashMap::new());
            assert_eq!(tree.get(entity), Some(&authority));
            assert_eq!(tree.interpolation_source(entity), None);
        }
    }

    #[test]
    #[ignore = "Release microbenchmark"]
    fn bench_m3_transform_10k_static_50_dynamic() {
        use crate::propagate_transforms_system;
        use bevy_ecs::schedule::Schedule;
        use std::time::Instant;

        let mut world = World::new();
        world.init_resource::<crate::HierarchyBuckets>();
        let mut schedule = Schedule::default();
        schedule.add_systems(propagate_transforms_system);

        for r in 0..1_000 {
            let root = world.spawn((LocalTransform::from_translation(Vec3::new(r as f32, 0.0, 0.0)), WorldTransform::IDENTITY)).id();
            for c in 0..9 {
                world.spawn((LocalTransform::from_translation(Vec3::new(0.0, c as f32, 0.0)), WorldTransform::IDENTITY, ParentEntity(root)));
            }
        }
        let mut dynamic = Vec::with_capacity(50);
        for i in 0..50 {
            let e = world.spawn((LocalTransform::from_translation(Vec3::new(i as f32, 1.0, 0.0)), WorldTransform::IDENTITY)).id();
            dynamic.push(e);
        }
        schedule.run(&mut world);

        let iters = 200u32;
        let mut rebuild_ns = 0u128;
        for _ in 0..40 {
            world.resource_mut::<crate::HierarchyBuckets>().topology_dirty = true;
            let t = Instant::now();
            schedule.run(&mut world);
            rebuild_ns += t.elapsed().as_nanos();
        }
        let rebuild_us = rebuild_ns as f64 / (40.0 * 1e3);

        let mut dyn_ns = 0u128;
        for k in 0..iters {
            for &e in &dynamic {
                world.get_mut::<LocalTransform>(e).unwrap().translation[2] = k as f32 * 0.02;
            }
            let t = Instant::now();
            schedule.run(&mut world);
            dyn_ns += t.elapsed().as_nanos();
        }
        let dyn_us = dyn_ns as f64 / (iters as f64 * 1e3);

        let t_idle = Instant::now();
        for _ in 0..iters {
            schedule.run(&mut world);
        }
        let idle_us = t_idle.elapsed().as_secs_f64() * 1e6 / iters as f64;
        println!(
            "[BENCH me-ecs transform 10050 entities] rebuild={rebuild_us:.1}us | 50-dyn={dyn_us:.1}us ({:.1}x) | 0-dyn={idle_us:.1}us ({:.1}x)",
            rebuild_us / dyn_us.max(1e-6),
            rebuild_us / idle_us.max(1e-6)
        );
    }
}
