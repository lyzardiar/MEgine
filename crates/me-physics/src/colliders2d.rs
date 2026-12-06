use crate::{
    Collider2D, ColliderShape2D, CompositeCollider2D, ComputedTileColliderChunks2D, MIN_COLLIDER_SIZE_2D, TileColliderGeometryMode, TilemapCollider2D,
    components2d::{finite_or, same_dimension}, transforms2d::TransformFrame, world2d::polygon::PolygonGeometry,
};
use me_base::Vec2;
use rapier2d::prelude::*;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Surface {
    friction: f32,
    restitution: f32,
    density: f32,
    pub sensor: bool,
    group: u32,
    mask: u32,
}

impl Surface {
    pub fn collider(config: &Collider2D, group: u32) -> Self {
        Self {
            friction: finite_or(config.friction, 0.5).max(0.0),
            restitution: finite_or(config.restitution, 0.1).clamp(0.0, 1.0),
            density: if config.density.is_finite() && config.density >= MIN_COLLIDER_SIZE_2D { config.density } else { 1.0 },
            sensor: config.is_sensor,
            group,
            mask: config.collision_mask,
        }
    }

    pub fn tilemap(config: TilemapCollider2D, group: u32) -> Self {
        Self {
            friction: finite_or(config.friction, 0.5).max(0.0),
            restitution: finite_or(config.restitution, 0.0).clamp(0.0, 1.0),
            density: 1.0,
            sensor: config.is_sensor,
            group,
            mask: config.collision_mask,
        }
    }

    pub fn composite(config: CompositeCollider2D, group: u32) -> Self {
        Self {
            friction: finite_or(config.friction, 0.5).max(0.0),
            restitution: finite_or(config.restitution, 0.1).clamp(0.0, 1.0),
            density: 1.0, sensor: false, group, mask: config.collision_mask,
        }
    }

    fn groups(self) -> InteractionGroups {
        InteractionGroups::new(Group::from_bits_retain(self.group), Group::from_bits_retain(self.mask), InteractionTestMode::And)
    }

    pub fn build(self, shape: SharedShape, pose: Pose) -> Collider {
        ColliderBuilder::new(shape)
            .position(pose)
            .friction(self.friction)
            .restitution(self.restitution)
            .density(self.density)
            .sensor(self.sensor)
            .collision_groups(self.groups())
            .active_events(ActiveEvents::COLLISION_EVENTS)
            .active_collision_types(ActiveCollisionTypes::default() | ActiveCollisionTypes::KINEMATIC_FIXED | ActiveCollisionTypes::KINEMATIC_KINEMATIC)
            .build()
    }

    pub fn apply(self, collider: &mut Collider) {
        collider.set_friction(self.friction);
        collider.set_restitution(self.restitution);
        collider.set_density(self.density);
        if collider.collision_groups() != self.groups() {
            collider.set_collision_groups(self.groups());
        }
    }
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
            Self::Single(ColliderShape2D::Polygon { .. } | ColliderShape2D::Edge { .. }) => return None,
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

pub(crate) fn collider_specs(
    frame: TransformFrame, matrix: me_base::Mat4, attached: bool, group: u32, collider: Option<&Collider2D>,
    tilemap: Option<TilemapCollider2D>, computed: Option<&ComputedTileColliderChunks2D>, outline: Option<(Geometry, Vec2)>,
) -> BTreeMap<ColliderSlot, ColliderSpec> {
    let pose_with_offset = |offset: Vec2| {
        if attached { Pose::translation(offset.x, offset.y) } else { frame.with_offset(offset) }
    };
    let mut specs = BTreeMap::new();
    if let Some(collider) = collider
        && let Some((geometry, offset)) = match &collider.shape {
            ColliderShape2D::Polygon { .. } | ColliderShape2D::Edge { .. } => outline,
            _ => frame.geometry(collider, matrix).map(|(shape, offset)| (Geometry::Single(shape), offset)),
        }
    {
        specs.insert(ColliderSlot::Single, ColliderSpec {
            geometry,
            surface: Surface::collider(collider, group),
            pose: pose_with_offset(offset),
        });
    }
    if let (Some(config), Some(computed)) = (tilemap.filter(|config| config.enabled), computed) {
        let tile_frame = frame.tilemap_frame(matrix);
        let pose = pose_with_offset(tile_frame.scaled_offset(config.offset));
        if pose.translation.is_finite() {
            specs.extend(computed.chunks.iter().map(|(&coord, chunk)| {
                (ColliderSlot::Chunk(coord), ColliderSpec {
                    geometry: Geometry::Chunk { revision: chunk.revision, signed_scale: tile_frame.signed_scale, mode: config.geometry_mode },
                    surface: Surface::tilemap(config, group),
                    pose,
                })
            }));
        }
    }
    specs
}

#[derive(Clone)]
pub(crate) struct ColliderBinding {
    pub handle: ColliderHandle,
    pub spec: ColliderSpec,
}
