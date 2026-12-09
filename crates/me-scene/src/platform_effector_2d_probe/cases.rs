use super::Archive;
use me_base::{Quat, Vec2, Vec3};
use me_ecs::{Entity, HierarchyOrder, LocalTransform, ParentEntity, World, WorldTransform};
use me_physics::{Collider2D, ColliderShape2D, ComputedTileColliderChunks2D, OneWayPlatform2D, PhysicsSettings2D,
    PhysicsWorld2D, RigidBody2D, SceneLayer, TileChunkCollisionShape2D, TileColliderChunk2D, TilemapCollider2D,
    reset_physics_2d, sync_bodies_and_colliders_2d};

pub(super) const SLOPE: Vec2 = Vec2::new(-0.5, 0.8660254);

#[derive(Clone, Copy)]
pub(super) enum Case {
    Front,
    Back,
    Return,
    Slope { parent: bool, back: bool },
    Arc(i32),
    Side(bool),
    Seam,
    ChunkBack(bool),
    Trigger { platform: bool, back: bool },
    ToggleBack,
    ToggleFront,
    TemporaryDrop,
    Mask,
    Pair { opposite: bool, swapped: bool },
    Archive(Archive),
}

impl Case {
    pub(super) const RUNTIME: &'static [Self] = &[
        Self::Front, Self::Back, Self::Return,
        Self::Slope { parent: false, back: false }, Self::Slope { parent: false, back: true },
        Self::Slope { parent: true, back: false }, Self::Slope { parent: true, back: true },
        Self::Arc(59), Self::Arc(-59), Self::Arc(61), Self::Arc(-61), Self::Side(true), Self::Side(false),
        Self::Seam, Self::ChunkBack(false), Self::ChunkBack(true),
        Self::Trigger { platform: true, back: true }, Self::Trigger { platform: true, back: false },
        Self::Trigger { platform: false, back: true }, Self::Trigger { platform: false, back: false },
        Self::ToggleBack, Self::ToggleFront, Self::TemporaryDrop, Self::Mask,
        Self::Pair { opposite: true, swapped: false }, Self::Pair { opposite: false, swapped: false },
        Self::Pair { opposite: true, swapped: true }, Self::Pair { opposite: false, swapped: true },
    ];

    pub(super) fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Front => ("PE2-01", "front"),
            Self::Back => ("PE2-02", "back"), Self::Return => ("PE2-02", "return"),
            Self::Slope { parent: false, back: false } => ("PE2-03", "rotated-front"),
            Self::Slope { parent: false, back: true } => ("PE2-03", "rotated-back"),
            Self::Slope { parent: true, back: false } => ("PE2-03", "parent-front"),
            Self::Slope { parent: true, back: true } => ("PE2-03", "parent-back"),
            Self::Arc(59) => ("PE2-04", "plus-59"), Self::Arc(-59) => ("PE2-04", "minus-59"),
            Self::Arc(61) => ("PE2-04", "plus-61"), Self::Arc(_) => ("PE2-04", "minus-61"),
            Self::Side(true) => ("PE2-04", "180-boundary"), Self::Side(false) => ("PE2-04", "179-outside"),
            Self::Seam => ("PE2-05", "seam"), Self::ChunkBack(false) => ("PE2-05", "left-back"), Self::ChunkBack(true) => ("PE2-05", "right-back"),
            Self::Trigger { platform: true, back: true } => ("PE2-06", "platform-back"),
            Self::Trigger { platform: true, back: false } => ("PE2-06", "platform-front"),
            Self::Trigger { platform: false, back: true } => ("PE2-06", "actor-back"),
            Self::Trigger { platform: false, back: false } => ("PE2-06", "actor-front"),
            Self::ToggleBack => ("PE2-07", "toggle-back"), Self::ToggleFront => ("PE2-07", "toggle-front"),
            Self::TemporaryDrop => ("PE2-07", "temporary-drop"), Self::Mask => ("PE2-08", "mask"),
            Self::Pair { opposite: true, swapped: false } => ("PE2-08", "pair-allowed"),
            Self::Pair { opposite: false, swapped: false } => ("PE2-08", "pair-rejected"),
            Self::Pair { opposite: true, swapped: true } => ("PE2-08", "pair-allowed-swapped"),
            Self::Pair { opposite: false, swapped: true } => ("PE2-08", "pair-rejected-swapped"),
            Self::Archive(archive) => ("PE2-09", archive.name()),
        }
    }

    pub(super) fn steps(self) -> u64 {
        match self {
            Self::Back | Self::Slope { back: true, .. } | Self::ChunkBack(_) | Self::Trigger { .. } => 20,
            Self::Return => 110,
            Self::Seam | Self::ToggleBack => 70,
            Self::ToggleFront | Self::TemporaryDrop => 90,
            Self::Front | Self::Slope { back: false, .. } => 60,
            Self::Archive(Archive::LegacyRon | Archive::LegacyBin | Archive::Omitted) => 30,
            _ => 40,
        }
    }

    pub(super) fn multistep(self) -> bool { matches!(self, Self::TemporaryDrop) }

    pub(super) fn motion(self) -> (Vec2, Vec2, Vec2) {
        match self {
            Self::Back | Self::Trigger { back: true, .. } => (-Vec2::Y, Vec2::Y * 6.0, Vec2::ZERO),
            Self::Trigger { back: false, .. } => (Vec2::Y, Vec2::NEG_Y * 6.0, Vec2::ZERO),
            Self::Return => (-Vec2::Y, Vec2::Y * 8.0, Vec2::NEG_Y * 12.0),
            Self::Slope { back: true, .. } => (-SLOPE, SLOPE * 6.0, Vec2::ZERO),
            Self::Slope { back: false, .. } => (SLOPE, SLOPE * -3.0, SLOPE * -12.0),
            Self::Side(_) => (Vec2::X, Vec2::NEG_X * 3.0, Vec2::NEG_X * 12.0),
            Self::Seam => (Vec2::new(-1.0, 0.42), Vec2::X * 2.0, Vec2::NEG_Y * 12.0),
            Self::ChunkBack(right) => (Vec2::new(if right { 1.5 } else { -1.5 }, -1.0), Vec2::Y * 6.0, Vec2::ZERO),
            Self::ToggleBack | Self::Archive(Archive::LegacyRon | Archive::LegacyBin | Archive::Omitted) => (-Vec2::Y, Vec2::Y * 3.0, Vec2::Y * 12.0),
            _ => (Vec2::Y, Vec2::NEG_Y * 3.0, Vec2::NEG_Y * 12.0),
        }
    }

    pub(super) fn configure(self, world: &mut World, [platform, actor]: [Entity; 2]) -> Result<Option<OneWayPlatform2D>, String> {
        let authored = world.get::<OneWayPlatform2D>(platform).copied();
        let (position, velocity, gravity) = self.motion();
        if let Self::Archive(variant) = self {
            let expected = match variant {
                Archive::Enabled | Archive::Disabled => Some(OneWayPlatform2D {
                    enabled: variant == Archive::Enabled, local_up: [1.0, 0.0], surface_arc_deg: 90.0, max_penetration: 0.04,
                }),
                _ => None,
            };
            if authored != expected { return Err(format!("archived component expected {expected:?}, observed {authored:?}")); }
            if world.get_resource::<PhysicsSettings2D>().map(|settings| settings.gravity) != Some(gravity.to_array()) {
                return Err("archive fixture has incorrect gravity".into());
            }
        } else {
            world.entity_mut(actor).insert((
                LocalTransform::from_translation(position.extend(0.0)),
                RigidBody2D { linear_velocity: velocity.to_array(), angular_damping: 0.0, lock_rotation: true, ..Default::default() },
                Collider2D { shape: ColliderShape2D::Ball { radius: 0.2 }, friction: 0.0, restitution: 0.0,
                    is_sensor: matches!(self, Self::Trigger { platform: false, .. }), ..Default::default() },
                SceneLayer(1),
            ));
            world.entity_mut(platform).insert((self.platform_config(), SceneLayer(0)));
            if matches!(self, Self::Seam | Self::ChunkBack(_)) {
                let chunks = [([-1, 0], -1.5), ([0, 0], 1.5)].map(|(coords, x)| (coords, TileColliderChunk2D {
                    revision: 1, shape: TileChunkCollisionShape2D::Rectangles(vec![([x, 0.0], [1.5, 0.2])]),
                })).into();
                world.entity_mut(platform).remove::<Collider2D>().insert((
                    TilemapCollider2D { friction: 0.0, restitution: 0.0, ..Default::default() },
                    ComputedTileColliderChunks2D { chunks },
                ));
            } else {
                let half_extents = if matches!(self, Self::Side(_)) { [0.2, 3.0] } else { [3.0, 0.2] };
                world.entity_mut(platform).insert(Collider2D {
                    shape: ColliderShape2D::Cuboid { half_extents }, friction: 0.0, restitution: 0.0,
                    collision_mask: if matches!(self, Self::Mask) { u32::MAX ^ (1 << 1) } else { u32::MAX },
                    is_sensor: matches!(self, Self::Trigger { platform: true, .. }), ..Default::default()
                });
            }
            if let Self::Slope { parent, .. } = self {
                let transform = LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_z(std::f32::consts::FRAC_PI_6), Vec3::ONE);
                if parent {
                    let parent = world.spawn((transform, WorldTransform::IDENTITY)).id();
                    world.entity_mut(platform).insert(ParentEntity(parent));
                } else { world.entity_mut(platform).insert(transform); }
            }
            if let Self::Pair { opposite, .. } = self {
                world.entity_mut(actor).insert(OneWayPlatform2D { local_up: [0.0, if opposite { -1.0 } else { 1.0 }], ..Default::default() });
            }
        }
        let swapped = matches!(self, Self::Pair { swapped: true, .. });
        world.entity_mut(platform).insert(HierarchyOrder(u32::from(swapped)));
        world.entity_mut(actor).insert(HierarchyOrder(u32::from(!swapped)));
        reset_physics_2d(world, PhysicsSettings2D { gravity: gravity.to_array() });
        sync_bodies_and_colliders_2d(world);
        let physics = world.resource::<PhysicsWorld2D>();
        let platform_count = if matches!(self, Self::Seam | Self::ChunkBack(_)) { 2 } else { 1 };
        if physics.collider_handles(platform).count() != platform_count || physics.collider_handles(actor).count() != 1 {
            return Err("unexpected number of synchronized collider handles".into());
        }
        let slot = |entity| physics.collider_handles(entity).next().map(|handle| handle.into_raw_parts().0).unwrap();
        if (slot(platform) > slot(actor)) != swapped { return Err("unexpected collider slot order".into()); }
        Ok(authored.filter(|_| matches!(self, Self::Archive(_))))
    }

    fn platform_config(self) -> OneWayPlatform2D {
        let mut platform = OneWayPlatform2D::default();
        match self {
            Self::Arc(angle) => { let (x, y) = (angle as f32).to_radians().sin_cos(); platform.local_up = [x, y]; }
            Self::Side(allowed) => platform.surface_arc_deg = if allowed { 180.0 } else { 179.0 },
            Self::ToggleBack => platform.enabled = false,
            _ => {}
        }
        platform
    }

    pub(super) fn apply(self, world: &mut World, [platform, actor]: [Entity; 2], step: u64) -> Result<(), String> {
        match (self, step) {
            (Self::Seam, 61) => world.resource_mut::<PhysicsWorld2D>().set_body_velocity(actor, Vec2::new(2.0, 3.0)),
            (Self::ToggleBack, 31) | (Self::ToggleFront, 71) => world.get_mut::<OneWayPlatform2D>(platform).ok_or("missing effect")?.enabled = true,
            (Self::ToggleFront, 61) => world.get_mut::<OneWayPlatform2D>(platform).ok_or("missing effect")?.enabled = false,
            (Self::TemporaryDrop, 61) => {
                let accepted = world.resource_scope(|world, mut physics: me_ecs::Mut<PhysicsWorld2D>|
                    physics.allow_one_way_pass_through(world, actor, Some(platform), 0.5));
                if !accepted { return Err("platform-specific pass-through request rejected".into()); }
            }
            _ => {}
        }
        Ok(())
    }
}
