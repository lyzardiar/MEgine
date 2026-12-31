//! MEngine v2 Layer-1 ECS crate.
//!
//! Combines `bevy_ecs` (Archetype + SparseSet + per-row ChangeTick + multi-threaded scheduling)
//! with MEngine's specialized spatial indices (`SpaceGrid2D + RingDiffuseTable`, `Bvh3D`),
//! level-bucketed parallel Transform propagation, lockless `FrameTaskPool`, and memory-safe
//! Pod column packing for scripting bridges.

pub mod frame_task;
mod hierarchy;
mod scene_hierarchy;
pub mod script_bridge;
pub mod space_grid;
pub mod spatial_bvh;
pub mod tilemap;
pub mod transform;

pub use bevy_ecs;
pub use bevy_ecs::prelude::*;
pub use frame_task::{yield_frames, wait_seconds, FrameTaskPool};
pub use hierarchy::{SiblingIndex, SiblingOrdinal, sibling_sort_key};
pub use scene_hierarchy::{HierarchyOrder, SceneActive, SceneHierarchy, SceneLayer, SceneRecordId, SceneStatic};
pub use script_bridge::{
    apply_pod_transform_commands, pack_pod_transforms, PackedEntityTransform, SetPositionCommand,
    SetTransformCommand, OP_SET_LOCAL_POSITION, OP_SET_LOCAL_TRANSFORM,
};
pub use space_grid::{GridHandle, RingDiffuseTable, SpaceGrid2D};
pub use spatial_bvh::{Aabb3, Bvh3D, Ray3, RayHit3};
pub use transform::{
    propagate_transforms_system, HierarchyBuckets, HierarchyDepth, LocalTransform, ParentEntity,
    WorldTransform,
};
