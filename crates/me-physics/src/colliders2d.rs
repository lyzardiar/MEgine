use crate::{
    Collider2D, ColliderShape2D, CompositeCollider2D, ComputedTileColliderChunks2D, MIN_COLLIDER_SIZE_2D, TileColliderGeometryMode, TilemapCollider2D,
    components2d::{finite_or, same_dimension}, transforms2d::TransformFrame, world2d::polygon::PolygonGeometry,
};
use crate::{PhysicsMaterial2DRegistry, effective_surface_material_2d, material2d::solver_rule};
use me_base::{PhysicsMaterial2DData, Vec2};
use rapier2d::prelude::*;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Surface {
    material: PhysicsMaterial2DData,
    density: f32,
    pub sensor: bool,
    group: u32,
    mask: u32,
}

impl Surface {
    pub fn collider(config: &Collider2D, group: u32, registry: Option<&PhysicsMaterial2DRegistry>) -> Self {
        Self {
            material: effective_surface_material_2d(config.material, config.friction, config.restitution, false, registry),
            density: if config.density.is_finite() && config.density >= MIN_COLLIDER_SIZE_2D { config.density } else { 1.0 },
            sensor: config.is_sensor,
            group,
            mask: config.collision_mask,
        }
    }

    pub fn tilemap(config: TilemapCollider2D, group: u32, registry: Option<&PhysicsMaterial2DRegistry>) -> Self {
        Self {
            material: effective_surface_material_2d(config.material, config.friction, config.restitution, true, registry),
            density: 1.0,
            sensor: config.is_sensor,
            group,
            mask: config.collision_mask,
        }
    }

    pub fn composite(config: CompositeCollider2D, group: u32) -> Self {
        Self {
            material: PhysicsMaterial2DData {
                friction: finite_or(config.friction, 0.5).max(0.0),
                restitution: finite_or(config.restitution, 0.1).clamp(0.0, 1.0),
                ..Default::default()
            },
            density: 1.0, sensor: false, group, mask: config.collision_mask,
        }
    }

    pub(crate) fn with_layer_mask(mut self, mask: u32) -> Self {
        self.mask &= mask;
        self
    }

    pub(crate) fn groups(self) -> InteractionGroups {
        InteractionGroups::new(Group::from_bits_retain(self.group), Group::from_bits_retain(self.mask), InteractionTestMode::And)
    }

    pub fn collision_types(self) -> ActiveCollisionTypes {
        let mut types = ActiveCollisionTypes::default() | ActiveCollisionTypes::KINEMATIC_FIXED | ActiveCollisionTypes::KINEMATIC_KINEMATIC;
        if self.sensor { types |= ActiveCollisionTypes::FIXED_FIXED; }
        types
    }

    pub fn build(self, shape: SharedShape, pose: Pose) -> Collider {
        ColliderBuilder::new(shape)
            .position(pose)
            .friction(self.material.friction)
            .friction_combine_rule(solver_rule(self.material.friction_combine))
            .restitution(self.material.restitution)
            .restitution_combine_rule(solver_rule(self.material.restitution_combine))
            .density(self.density)
            .sensor(self.sensor)
            .collision_groups(self.groups())
            .active_events(ActiveEvents::COLLISION_EVENTS)
            .active_collision_types(self.collision_types())
            .build()
    }

    /// Return whether the effective contact coefficients or their combine rules changed.
    pub fn apply(self, collider: &mut Collider) -> bool {
        let friction_rule = solver_rule(self.material.friction_combine);
        let restitution_rule = solver_rule(self.material.restitution_combine);
        let material_dirty = collider.friction() != self.material.friction
            || collider.restitution() != self.material.restitution
            || collider.friction_combine_rule() != friction_rule
            || collider.restitution_combine_rule() != restitution_rule;
        if material_dirty {
            collider.set_friction(self.material.friction);
            collider.set_restitution(self.material.restitution);
            collider.set_friction_combine_rule(friction_rule);
            collider.set_restitution_combine_rule(restitution_rule);
        }
        collider.set_density(self.density);
        if collider.collision_groups() != self.groups() {
            collider.set_collision_groups(self.groups());
        } else if material_dirty {
            // Rapier 0.36 can recycle an old manifold after a material-only edit.
            refresh_pair_filters(collider);
        }
        material_dirty
    }
}

pub(crate) fn refresh_pair_filters(collider: &mut Collider) {
    crate::reflect_macros::refresh_pair_filters!(collider, InteractionGroups);
}

#[derive(Clone)]
pub(crate) enum Geometry {
    Single(ColliderShape2D),
    Polygon(Arc<PolygonGeometry>),
    Edge(Arc<crate::world2d::edge::EdgeGeometry>),
    Chunk { revision: u64, signed_scale: Vec2, mode: TileColliderGeometryMode },
}

impl Geometry {
    pub fn matches(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Single(a), Self::Single(b)) => a.same_size(b),
            (Self::Polygon(a), Self::Polygon(b)) => Arc::ptr_eq(a, b),
            (Self::Edge(a), Self::Edge(b)) => Arc::ptr_eq(a, b) || a.same_solver(b),
            (Self::Chunk { revision: a, signed_scale: sa, mode: ma }, Self::Chunk { revision: b, signed_scale: sb, mode: mb }) => {
                a == b && ma == mb && same_dimension(sa.x, sb.x) && same_dimension(sa.y, sb.y)
            }
            _ => false,
        }
    }

    pub fn build(&self, frame: TransformFrame, computed: Option<&ComputedTileColliderChunks2D>, slot: ColliderSlot) -> Option<SharedShape> {
        let shape = match *self {
            Self::Single(ColliderShape2D::Cuboid { half_extents: [x, y] }) => SharedShape::cuboid(x, y),
            Self::Single(ColliderShape2D::Ball { radius }) => SharedShape::ball(radius),
            Self::Single(ColliderShape2D::CapsuleX { half_height: 0.0, radius } | ColliderShape2D::CapsuleY { half_height: 0.0, radius }) => SharedShape::ball(radius),
            Self::Single(ColliderShape2D::CapsuleX { half_height, radius }) => SharedShape::capsule_x(half_height, radius),
            Self::Single(ColliderShape2D::CapsuleY { half_height, radius }) => SharedShape::capsule_y(half_height, radius),
            Self::Single(ColliderShape2D::Polygon { .. } | ColliderShape2D::MultiPolygon { .. } | ColliderShape2D::Edge { .. }) => return None,
            Self::Polygon(ref geometry) => geometry.shape.clone(),
            Self::Edge(ref geometry) => geometry.shape.clone(),
            Self::Chunk { mode, signed_scale, .. } => {
                let ColliderSlot::Chunk(coord) = slot else { return None };
                return computed?.chunks.get(&coord)?.shape.build(mode, TransformFrame { signed_scale, ..frame });
            }
        };
        Some(shape)
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ColliderSlot {
    Single,
    Chunk([i32; 2]),
}

#[derive(Clone)]
pub(crate) struct ColliderSpec {
    pub geometry: Geometry,
    pub surface: Surface,
    pub pose: Pose,
}

pub(crate) fn collider_specs_into(
    frame: TransformFrame, matrix: me_base::Mat4, attached: bool, group: u32, collider: Option<&Collider2D>,
    tilemap: Option<TilemapCollider2D>, computed: Option<&ComputedTileColliderChunks2D>, outline: Option<(Geometry, Vec2)>,
    registry: Option<&PhysicsMaterial2DRegistry>,
    out: &mut Vec<(ColliderSlot, ColliderSpec)>,
) {
    out.clear();
    let pose_with_offset = |offset: Vec2| {
        if attached { Pose::translation(offset.x, offset.y) } else { frame.with_offset(offset) }
    };
    if let Some(collider) = collider
        && let Some((geometry, offset)) = match &collider.shape {
            ColliderShape2D::Polygon { .. } | ColliderShape2D::MultiPolygon { .. } | ColliderShape2D::Edge { .. } => outline,
            _ => frame.geometry(collider, matrix).map(|(shape, offset)| (Geometry::Single(shape), offset)),
        }
    {
        out.push((ColliderSlot::Single, ColliderSpec {
            geometry,
            surface: Surface::collider(collider, group, registry),
            pose: pose_with_offset(offset),
        }));
    }
    if let (Some(config), Some(computed)) = (tilemap.filter(|config| config.enabled), computed) {
        let tile_frame = frame.tilemap_frame(matrix);
        let pose = pose_with_offset(tile_frame.scaled_offset(config.offset));
        if pose.translation.is_finite() {
            let surface = Surface::tilemap(config, group, registry);
            out.reserve(computed.chunks.len());
            out.extend(computed.chunks.iter().map(|(&coord, chunk)| {
                (ColliderSlot::Chunk(coord), ColliderSpec {
                    geometry: Geometry::Chunk { revision: chunk.revision, signed_scale: tile_frame.signed_scale, mode: config.geometry_mode },
                    surface,
                    pose,
                })
            }));
        }
    }
}

#[allow(dead_code)]
pub(crate) fn collider_specs(
    frame: TransformFrame, matrix: me_base::Mat4, attached: bool, group: u32, collider: Option<&Collider2D>,
    tilemap: Option<TilemapCollider2D>, computed: Option<&ComputedTileColliderChunks2D>, outline: Option<(Geometry, Vec2)>,
    registry: Option<&PhysicsMaterial2DRegistry>,
) -> BTreeMap<ColliderSlot, ColliderSpec> {
    let mut vec = Vec::new();
    collider_specs_into(frame, matrix, attached, group, collider, tilemap, computed, outline, registry, &mut vec);
    vec.into_iter().collect()
}

#[derive(Clone)]
pub(crate) struct ColliderBinding {
    pub handle: ColliderHandle,
    pub spec: ColliderSpec,
}
