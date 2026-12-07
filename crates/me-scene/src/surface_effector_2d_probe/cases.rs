use me_base::{Quat, Vec2, Vec3};
use me_ecs::{Entity, HierarchyOrder, LocalTransform, ParentEntity, World, WorldTransform};
use me_physics::{Collider2D, OneWayPlatform2D, PhysicsSettings2D, PhysicsWorld2D, QueryFilter2D, RigidBody2D, SceneLayer, SurfaceEffector2D,
    reset_physics_2d, sync_bodies_and_colliders_2d};

const SPEED: f32 = 1.2;
const ACTOR_LAYER: u8 = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Case {
    Stationary, Positive, Negative, PositiveSwapped, NegativeSwapped, PositiveMultistep,
    Rotated, MirrorX, MirrorY, ParentMirrorX, ScaleXY, Separated,
    LayerBlocked, LayerAllowed, Layer31Blocked, Layer31Allowed, PairBlocked, Sensor,
    Disabled, DisableRunning, RemoveRunning, DisableCollider, WakeReverse,
    OneWayFront, OneWayBack, OneWayDrop,
}

impl Case {
    pub(super) const ALL: [Self; 26] = [
        Self::Stationary, Self::Positive, Self::Negative, Self::PositiveSwapped, Self::NegativeSwapped, Self::PositiveMultistep,
        Self::Rotated, Self::MirrorX, Self::MirrorY, Self::ParentMirrorX, Self::ScaleXY, Self::Separated,
        Self::LayerBlocked, Self::LayerAllowed, Self::Layer31Blocked, Self::Layer31Allowed, Self::PairBlocked, Self::Sensor,
        Self::Disabled, Self::DisableRunning, Self::RemoveRunning, Self::DisableCollider, Self::WakeReverse,
        Self::OneWayFront, Self::OneWayBack, Self::OneWayDrop,
    ];

    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Stationary => ("SFE-01", "stationary"),
            Self::Positive => ("SFE-02", "positive"),
            Self::Negative => ("SFE-02", "negative"),
            Self::PositiveSwapped => ("SFE-02", "positive_swapped"),
            Self::NegativeSwapped => ("SFE-02", "negative_swapped"),
            Self::PositiveMultistep => ("SFE-02", "positive_multistep"),
            Self::Rotated => ("SFE-03", "rotated"),
            Self::MirrorX => ("SFE-03", "mirror_x"),
            Self::MirrorY => ("SFE-03", "mirror_y"),
            Self::ParentMirrorX => ("SFE-03", "parent_mirror_x"),
            Self::ScaleXY => ("SFE-03", "scale_xy"),
            Self::Separated => ("SFE-04", "separated"),
            Self::LayerBlocked => ("SFE-05", "layer_blocked"),
            Self::LayerAllowed => ("SFE-05", "layer_allowed"),
            Self::Layer31Blocked => ("SFE-05", "layer_31_blocked"),
            Self::Layer31Allowed => ("SFE-05", "layer_31_allowed"),
            Self::PairBlocked => ("SFE-05", "pair_blocked"),
            Self::Sensor => ("SFE-05", "sensor"),
            Self::Disabled => ("SFE-06", "disabled"),
            Self::DisableRunning => ("SFE-06", "disable_running"),
            Self::RemoveRunning => ("SFE-06", "remove_running"),
            Self::DisableCollider => ("SFE-06", "disable_collider"),
            Self::WakeReverse => ("SFE-06", "wake_reverse"),
            Self::OneWayFront => ("SFE-07", "one_way_front"),
            Self::OneWayBack => ("SFE-07", "one_way_back"),
            Self::OneWayDrop => ("SFE-07", "one_way_drop"),
        }
    }

    pub(super) fn id(self) -> &'static str { self.names().0 }
    pub(super) fn variant(self) -> &'static str { self.names().1 }

    pub(super) fn steps(self) -> u64 {
        match self {
            Self::OneWayBack => 20,
            Self::PairBlocked | Self::Sensor => 30,
            Self::Separated | Self::OneWayDrop => 135,
            Self::DisableRunning | Self::RemoveRunning | Self::WakeReverse => 180,
            _ => 120,
        }
    }

    fn swapped(self) -> bool { matches!(self, Self::PositiveSwapped | Self::NegativeSwapped) }

    pub(super) fn configure(self, world: &mut World, [platform, actor]: [Entity; 2]) -> Result<(), String> {
        let surface = world.get::<SurfaceEffector2D>(platform).ok_or("startup platform has no SurfaceEffector2D")?;
        if !surface.enabled || surface.speed != 0.0 || surface.affect_layers != u32::MAX {
            return Err("startup platform must have an enabled, zero-speed, all-layer surface effector".into());
        }
        if world.get::<Collider2D>(platform).is_none() || world.get::<RigidBody2D>(actor).is_none() || world.get::<Collider2D>(actor).is_none() {
            return Err("startup scene is missing the platform collider, actor collider or actor body".into());
        }
        let mut settings = *world.get_resource::<PhysicsSettings2D>().ok_or("missing 2D physics settings")?;
        let rotated = matches!(self, Self::Rotated | Self::MirrorX | Self::MirrorY | Self::ParentMirrorX | Self::ScaleXY);
        if rotated {
            let normal = Vec2::new(-0.5, 0.8660254);
            let scale = match self {
                Self::MirrorX | Self::ParentMirrorX => Vec3::new(-1.0, 1.0, 1.0),
                Self::MirrorY => Vec3::new(1.0, -1.0, 1.0),
                Self::ScaleXY => Vec3::new(2.0, 1.0, 1.0),
                _ => Vec3::ONE,
            };
            let transform = LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_z(std::f32::consts::FRAC_PI_6), scale);
            if self == Self::ParentMirrorX {
                let parent = world.spawn((transform, WorldTransform::IDENTITY)).id();
                world.entity_mut(platform).insert(ParentEntity(parent));
            } else { world.entity_mut(platform).insert(transform); }
            world.entity_mut(actor).insert(LocalTransform::from_translation((normal * 0.7).extend(0.0)));
            settings.gravity = (-12.0 * normal).to_array();
        }
        if matches!(self, Self::OneWayFront | Self::OneWayBack | Self::OneWayDrop) {
            world.entity_mut(platform).insert(OneWayPlatform2D::default());
        }
        if matches!(self, Self::PairBlocked | Self::Sensor | Self::OneWayBack) {
            settings.gravity = [0.0; 2];
            let mut collider = world.get_mut::<Collider2D>(platform).unwrap();
            if self == Self::PairBlocked { collider.collision_mask = 0; }
            if self == Self::Sensor { collider.is_sensor = true; }
            world.get_mut::<RigidBody2D>(actor).unwrap().linear_velocity = if self == Self::OneWayBack { [0.0, 6.0] } else { [0.0, -3.0] };
            if self == Self::OneWayBack { world.get_mut::<LocalTransform>(actor).unwrap().translation[1] = -1.0; }
        }
        if self.layer_case() {
            let layer = if matches!(self, Self::Layer31Blocked | Self::Layer31Allowed) { 31 } else { ACTOR_LAYER };
            world.entity_mut(platform).insert(SceneLayer(0));
            world.entity_mut(actor).insert(SceneLayer(layer));
        } else if self == Self::PairBlocked {
            world.entity_mut(platform).insert(SceneLayer(0));
            world.entity_mut(actor).insert(SceneLayer(ACTOR_LAYER));
        }
        if self == Self::WakeReverse { world.get_mut::<SurfaceEffector2D>(platform).unwrap().enabled = false; }

        // Physics allocates by HierarchyOrder and Rapier orders broad-phase pairs by collider index.
        // Keep stable scene IDs while reversing these native slots.
        let platform_order = u32::from(self.swapped());
        world.entity_mut(platform).insert(HierarchyOrder(platform_order));
        world.entity_mut(actor).insert(HierarchyOrder(1 - platform_order));
        reset_physics_2d(world, settings);
        sync_bodies_and_colliders_2d(world);
        let physics = world.resource::<PhysicsWorld2D>();
        let slot = |entity| physics.collider_handles(entity).next().map(|handle| handle.into_raw_parts().0);
        let (a, b) = (slot(platform).ok_or("missing platform collider slot")?, slot(actor).ok_or("missing actor collider slot")?);
        if a == b || (a > b) != self.swapped() { return Err(format!("unexpected collider slot order ({a}, {b})")); }
        self.check_step(world, [platform, actor], 0)
    }

    fn layer_case(self) -> bool { matches!(self, Self::LayerBlocked | Self::LayerAllowed | Self::Layer31Blocked | Self::Layer31Allowed) }

    pub(super) fn check_step(self, world: &World, [platform, actor]: [Entity; 2], step: u64) -> Result<(), String> {
        if (self.layer_case() && matches!(step, 0 | 61 | 120)) || (self == Self::PairBlocked && matches!(step, 0 | 30)) {
            let physics = world.resource::<PhysicsWorld2D>();
            let cast = |layer_mask| physics.raycast(Vec2::new(2.0, 2.0), Vec2::NEG_Y, 4.0, true,
                QueryFilter2D { layer_mask, exclude_entity: Some(actor), ..Default::default() });
            let hit = cast(1).ok_or("solid query lost the platform on layer 0")?;
            if hit.entity != platform || (hit.toi - 1.75).abs() > 1e-4 || cast(!1).is_some() {
                return Err("solid query layer filtering or hit distance changed".into());
            }
        }
        Ok(())
    }

    pub(super) fn apply(self, world: &mut World, [platform, actor]: [Entity; 2], step: u64) -> Result<(), String> {
        if self == Self::WakeReverse && step == 61 {
            let mut physics = world.resource_mut::<PhysicsWorld2D>();
            if !physics.has_active_collision_pair(platform, actor)
                || !physics.set_probe_body_motion(actor, Vec2::ZERO, 0.0, true)
                || physics.body_is_sleeping(actor) != Some(true)
            { return Err("failed to confirm sleeping actor in a persistent platform contact".into()); }
        }
        match (self, step) {
            (Self::Stationary | Self::DisableCollider, 61) => {},
            (Self::Negative | Self::NegativeSwapped, 61) => world.get_mut::<SurfaceEffector2D>(platform).unwrap().speed = -SPEED,
            (_, 61) => world.get_mut::<SurfaceEffector2D>(platform).unwrap().speed = SPEED,
            (Self::WakeReverse | Self::OneWayDrop, 121) | (Self::Separated, 122) => world.get_mut::<SurfaceEffector2D>(platform).unwrap().speed = -SPEED,
            _ => {},
        }
        match (self, step) {
            (Self::Disabled, 61) | (Self::DisableRunning, 121) => world.get_mut::<SurfaceEffector2D>(platform).unwrap().enabled = false,
            (Self::WakeReverse, 61) => world.get_mut::<SurfaceEffector2D>(platform).unwrap().enabled = true,
            (case, 61) if case.layer_case() => {
                let mask = 1u32 << world.get::<SceneLayer>(actor).unwrap().0;
                world.get_mut::<SurfaceEffector2D>(platform).unwrap().affect_layers = match self {
                    Self::LayerBlocked | Self::Layer31Blocked => u32::MAX ^ mask,
                    _ => mask,
                };
            }
            (Self::RemoveRunning, 121) => { world.entity_mut(platform).remove::<SurfaceEffector2D>(); }
            (Self::DisableCollider, 61) => world.get_mut::<Collider2D>(platform).unwrap().enabled = false,
            (Self::Separated, 121) => {
                let mut physics = world.resource_mut::<PhysicsWorld2D>();
                let mut pose = physics.display_sample(actor).ok_or("missing actor pose for lift")?.current;
                pose.position.y += 1.5;
                if !physics.queue_body_pose_reset(actor, pose) { return Err("failed to queue actor lift".into()); }
            }
            (Self::OneWayDrop, 121) => {
                let accepted = world.resource_scope(|world, mut physics: me_ecs::Mut<PhysicsWorld2D>|
                    physics.allow_one_way_pass_through(world, actor, Some(platform), 0.5));
                if !accepted { return Err("platform-specific down-through request rejected".into()); }
            }
            _ => {},
        }
        Ok(())
    }
}
