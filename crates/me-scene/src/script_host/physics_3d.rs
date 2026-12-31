use me_base::{Quat, Vec3};
use me_ecs::{Entity, World};
use me_physics::{Collider3D, ColliderShape3D, PhysicsEvent3D, PhysicsEventKind, PhysicsEvents3D, PhysicsWorld3D, QueryFilter3D};
use me_script::{ScriptCapsuleAxis3D, ScriptCharacterMovement3D, ScriptOverlapHit3D, ScriptPhysicsEvent3D as Event, ScriptPhysicsEventCursor3D, ScriptPhysicsEventKind3D as Kind, ScriptQueryShape3D, ScriptRayHit3D, ScriptRayQuery3D, ScriptShapeCastHit3D, ScriptShapeQuery3D};

pub(super) fn raycast(world: &World, query: ScriptRayQuery3D) -> Option<ScriptRayHit3D> {
    let physics = world.get_resource::<PhysicsWorld3D>()?;
    let filter = QueryFilter3D { layer_mask: query.layer_mask, include_sensors: query.include_sensors, include_solids: query.include_solids, exclude_entity: query.exclude_entity };
    let hit = physics.raycast_filtered(Vec3::from_array(query.origin), Vec3::from_array(query.direction), query.max_distance, query.solid, filter)?;
    Some(ScriptRayHit3D { entity: hit.entity?, toi: hit.toi, point: hit.point.to_array(), normal: hit.normal.to_array(), is_sensor: hit.is_sensor })
}

fn shape_query(query: ScriptShapeQuery3D) -> (ColliderShape3D, Vec3, Quat, QueryFilter3D) {
    let shape = match query.shape {
        ScriptQueryShape3D::Box { half_extents } => ColliderShape3D::Cuboid { half_extents: Vec3::from_array(half_extents) },
        ScriptQueryShape3D::Sphere { radius } => ColliderShape3D::Ball { radius },
        ScriptQueryShape3D::Capsule { half_height, radius, axis } => match axis {
            ScriptCapsuleAxis3D::X => ColliderShape3D::CapsuleX { half_height, radius },
            ScriptCapsuleAxis3D::Y => ColliderShape3D::CapsuleY { half_height, radius },
            ScriptCapsuleAxis3D::Z => ColliderShape3D::CapsuleZ { half_height, radius },
        },
    };
    let filter = QueryFilter3D { layer_mask: query.layer_mask, include_sensors: query.include_sensors, include_solids: query.include_solids, exclude_entity: query.exclude_entity };
    (shape, Vec3::from_array(query.origin), Quat::from_array(query.rotation), filter)
}

pub(super) fn shape_cast(world: &World, query: ScriptShapeQuery3D, direction: [f32; 3], max_distance: f32) -> Option<ScriptShapeCastHit3D> {
    let physics = world.get_resource::<PhysicsWorld3D>()?;
    let (shape, origin, rotation, filter) = shape_query(query);
    let hit = physics.shape_cast_all(shape, origin, rotation, Vec3::from_array(direction), max_distance, filter)
        .into_iter().find(|hit| world.get_entity(hit.entity).is_ok())?;
    Some(ScriptShapeCastHit3D { entity: hit.entity, distance: hit.distance, center: hit.center.to_array(), point: hit.point.to_array(), normal: hit.normal.to_array(), is_sensor: hit.is_sensor })
}

pub(super) fn overlap_shape(world: &World, query: ScriptShapeQuery3D) -> Vec<ScriptOverlapHit3D> {
    let Some(physics) = world.get_resource::<PhysicsWorld3D>() else { return Vec::new(); };
    let (shape, origin, rotation, filter) = shape_query(query);
    physics.overlap_shape(shape, origin, rotation, filter).into_iter().map(|hit| ScriptOverlapHit3D { entity: hit.entity, is_sensor: hit.is_sensor }).collect()
}

pub(super) fn character_movement(world: &World, entity: Entity) -> Option<ScriptCharacterMovement3D> {
    let movement = world.get_resource::<PhysicsWorld3D>()?.character_movement(entity)?;
    Some(ScriptCharacterMovement3D { translation: movement.translation.to_array(), grounded: movement.grounded, sliding_down_slope: movement.sliding_down_slope })
}

pub(super) fn mask(world: &World, entity: Entity) -> Option<u32> { world.get::<Collider3D>(entity).map(|collider| collider.collision_mask) }

pub(super) fn set_mask(world: &mut World, entity: Entity, mask: u32) {
    if let Some(mut collider) = world.get_mut::<Collider3D>(entity).filter(|collider| collider.collision_mask != mask) {
        collider.collision_mask = mask;
    }
}

pub(super) fn events(world: &World, cursor: &mut ScriptPhysicsEventCursor3D) -> Vec<Event> {
    let Some(source) = world.get_resource::<PhysicsEvents3D>() else {
        cursor.ordered = 0;
        return Vec::new();
    };
    let start = cursor.ordered.min(source.ordered.len());
    cursor.ordered = source.ordered.len();
    source.ordered[start..].iter().map(|event| match event {
        PhysicsEvent3D::Collision(event) => Event::Collision {
            kind: kind(event.kind), entity_a: event.entity_a, entity_b: event.entity_b,
            point: event.point.to_array(), normal_a_to_b: event.normal_a_to_b.to_array(),
        },
        PhysicsEvent3D::Trigger(event) => Event::Trigger { kind: kind(event.kind), sensor: event.sensor, other: event.other },
    }).collect()
}

fn kind(kind: PhysicsEventKind) -> Kind {
    match kind { PhysicsEventKind::Enter => Kind::Enter, PhysicsEventKind::Exit => Kind::Exit }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::SceneScriptHost;
    use me_app::{App, PhysicsFixedUpdate, Stage, Time};
    use me_base::AssetGuid;
    use me_ecs::{Changed, HierarchyOrder, IntoScheduleConfigs, LocalTransform, Resource, bevy_ecs};
    use me_physics::{BodyKind, PhysicsPlugin, RigidBody3D, SceneLayer};
    use me_script::{
        LoadedScriptModule, ScriptComponents, ScriptError, ScriptFixedUpdate, ScriptHost, ScriptHostAdapter, ScriptPlugin, ScriptRuntimeCommand,
        ScriptSessionMode, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader, begin_play_session, end_play_session,
    };
    use std::sync::Arc;

    #[test]
    fn physics_3d_mask_preserves_layer_31_and_same_value_change_ticks() {
        let mut world = World::new();
        let entity = world.spawn(Collider3D { collision_mask: 1 << 31, ..Default::default() }).id();
        let plain = world.spawn_empty().id();
        let host = SceneScriptHost;
        assert_eq!(host.get_collision_mask_3d(&world, entity), Some(1 << 31));
        assert_eq!(host.get_collision_mask_3d(&world, plain), None);

        world.clear_trackers();
        host.apply_runtime_command(&mut world, entity, ScriptRuntimeCommand::CollisionMask3D(1 << 31));
        host.apply_runtime_command(&mut world, plain, ScriptRuntimeCommand::CollisionMask3D(0));
        assert_eq!(world.query_filtered::<Entity, Changed<Collider3D>>().iter(&world).count(), 0);

        host.apply_runtime_command(&mut world, entity, ScriptRuntimeCommand::CollisionMask3D(u32::MAX));
        assert_eq!(host.get_collision_mask_3d(&world, entity), Some(u32::MAX));
        assert_eq!(world.query_filtered::<Entity, Changed<Collider3D>>().iter(&world).collect::<Vec<_>>(), [entity]);
    }

    struct PhysicsModule;

    impl ScriptSourceLoader for PhysicsModule {
        fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
            Ok(LoadedScriptModule { module_specifier: path.into(), source_map_v3: None, content_blake3: [0; 32], executable_js: r#"
                export default {
                    onAwake(ctx) {
                        const cast = (options) => ME.raycast3D([-2,3,0], [5,0,0], 5, options);
                        if (cast({layerMask: 0x80000000}) !== null) throw Error("default ray included sensor");
                        const hit = cast({layerMask: 0x80000000, includeSensors: true, includeSolids: false, excludeSelf: true});
                        if (hit?.toi !== 3.5 || !hit.isSensor || hit.point.join() !== "1.5,3,0") throw Error("F0 filtered ray");
                        if (cast({layerMask: 1, includeSensors: true}) !== null) throw Error("lower layer matched");
                        const mask = ctx.getCollisionMask3D();
                        ctx.setCollisionMask3D(0x80000000);
                        if (ctx.getCollisionMask3D() !== mask) throw Error("mask escaped staging");
                        ctx.log.info("F0");
                    },
                    onFixedUpdate(ctx) {
                        if (ctx.getCollisionMask3D() !== 0x80000000) throw Error("mask high bit lost");
                        ctx.log.info("fixed");
                    },
                    onCollisionEnter3D(ctx, e) { ctx.log.info("collision+" + e.sequence); },
                    onCollisionExit3D(ctx, e) { ctx.log.info("collision-" + e.sequence); },
                    onTriggerEnter3D(ctx, e) { ctx.log.info("trigger+" + e.sequence); },
                    onTriggerExit3D(ctx, e) {
                        if (ctx.isActive(e.sensor) || ctx.getCollisionMask3D(e.sensor) !== null) throw Error("removed sensor is live");
                        ctx.setCollisionMask3D(e.sensor, 0);
                        ctx.log.info("trigger-" + e.sequence);
                    },
                };
            "#.into() })
        }
    }

    #[derive(Resource)]
    struct PairEdit { zone: Entity, step: u32 }

    fn reclassify_then_despawn(world: &mut World) {
        let (zone, step) = {
            let mut edit = world.resource_mut::<PairEdit>();
            edit.step += 1;
            (edit.zone, edit.step)
        };
        match step {
            2 => world.get_mut::<Collider3D>(zone).unwrap().is_sensor = true,
            3 => { assert!(world.despawn(zone)); }
            _ => {}
        }
    }

    fn start(world: &mut World, mode: ScriptSessionMode) {
        let options = match mode {
            ScriptSessionMode::Editor => ScriptSessionOptions::editor(".", None),
            ScriptSessionMode::Player => ScriptSessionOptions::player(".", None),
        };
        let mut options = options.with_adapter(SceneScriptHost);
        options.loader = Some(Arc::new(PhysicsModule));
        begin_play_session(world, options).unwrap();
    }

    fn logs(world: &mut World) -> Vec<String> {
        world.non_send_mut::<ScriptHost>().drain_logs().into_iter().map(|entry| entry.message).collect()
    }

    #[test]
    fn physics_3d_quickjs_reads_f0_and_dispatches_only_current_substep() {
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);
        app.add_plugin(ScriptPlugin);
        let zone = app.world.spawn((Collider3D::default(), SceneLayer(31), HierarchyOrder(2), LocalTransform::from_translation(Vec3::X * 0.2))).id();
        let actor = app.world.spawn((Collider3D::default(), HierarchyOrder(1), RigidBody3D { kind: BodyKind::KinematicPosition, ..Default::default() },
            ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/physics.js".into(), ..Default::default() }], 2))).id();
        app.world.spawn((Collider3D { is_sensor: true, collision_mask: 0, ..Default::default() }, SceneLayer(31),
            LocalTransform::from_translation(Vec3::new(2.0, 3.0, 0.0))));
        app.insert_resource(PairEdit { zone, step: 0 });
        app.add_systems(Stage::FixedUpdate, reclassify_then_despawn.after(ScriptFixedUpdate).before(PhysicsFixedUpdate));

        assert_eq!(app.world.resource::<Time>().frame_count, 0);
        start(&mut app.world, ScriptSessionMode::Editor);
        assert_eq!(logs(&mut app.world), ["F0"]);
        assert_eq!(mask(&app.world, actor), Some(1 << 31));

        let dt = app.world.resource::<Time>().fixed_dt;
        app.tick((3.0 * dt).next_up());
        assert_eq!(app.world.resource::<Time>().fixed_steps_this_frame, 3);
        assert_eq!(logs(&mut app.world), ["fixed", "collision+0", "fixed", "collision-1", "trigger+2", "fixed", "trigger-3"]);
        assert_eq!(app.world.resource::<PhysicsEvents3D>().ordered.len(), 4);
        assert!(app.world.get_entity(zone).is_err());
        let mut cursor = ScriptPhysicsEventCursor3D::default();
        assert_eq!(events(&app.world, &mut cursor).len(), 4);
        assert!(events(&app.world, &mut cursor).is_empty());

        end_play_session(&mut app.world);
        app.tick_fixed_once();
        assert!(logs(&mut app.world).is_empty());
        start(&mut app.world, ScriptSessionMode::Player);
        assert_eq!(logs(&mut app.world), ["F0"]);
        app.tick(0.0);
        assert!(logs(&mut app.world).is_empty());
    }


    struct PhysicsMotionModule;

    impl ScriptSourceLoader for PhysicsMotionModule {
        fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
            let executable_js = if path.ends_with("motion2.js") { r#"
                export default { onAwake(ctx) {
                    const options = { layerMask: 0x80000000, includeSensors: true, includeSolids: false };
                    const hit = ctx.raycast2D([-2, 6], [10, 0], 5, options);
                    if (!hit?.isSensor || hit.toi !== 3.5 || !Object.isFrozen(hit.normal)) throw Error("filtered 2D ray");
                    if (ctx.raycast2D([-2, 6], [1, 0], 5) !== null) throw Error("default ray included sensor");
                    if (ctx.raycast2D([-2, 6], [1, 0], 5, {...options, excludeEntity: hit.entity}) !== null) throw Error("ray exclusion");
                    ctx.setGravity2D([0, 2]);
                    ctx.setBodyVelocity2D([1, 0]);
                    ctx.addImpulse2D([1, 0]);
                    ctx.addForce2D([60, 0]);
                } };
            "# } else if path.ends_with("motion3.js") { r#"
                export default { onAwake(ctx) {
                    const velocity = ctx.getBodyVelocity3D();
                    const gravity = ctx.getGravity3D();
                    ctx.setGravity3D([0, 3, 0]);
                    ctx.setBodyVelocity3D([2, 0, 0]);
                    ctx.addImpulse3D([1, 0, 0]);
                    ctx.addForce3D([60, 0, 0]);
                    if (ctx.getBodyVelocity3D().join() !== velocity.join() || ctx.getGravity3D().join() !== gravity.join()) throw Error("uncommitted write visible");
                } };
            "# } else { r#"
                export default { onAwake(ctx) {
                    ctx.setGravity2D([99, 0]);
                    ctx.setGravity3D([99, 0, 0]);
                    ctx.addImpulse3D([99, 0, 0]);
                    try { ctx.addForce2D(null, [NaN, 0]); } catch (_) { return; }
                    throw Error("invalid vector accepted");
                } };
            "# };
            Ok(LoadedScriptModule { module_specifier: path.into(), source_map_v3: None, content_blake3: [0; 32], executable_js: executable_js.into() })
        }
    }

    #[test]
    fn physics_3d_quickjs_motion_and_2d_ray_commit_as_a_callback_batch() {
        use me_physics::{Collider2D, PhysicsWorld2D, PhysicsWorld3D, RigidBody2D, sync_bodies_and_colliders_2d};
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);
        app.add_plugin(ScriptPlugin);
        let scripts = |path| ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: path, ..Default::default() }], 2);
        let cube = Collider3D { shape: ColliderShape3D::Cuboid { half_extents: Vec3::splat(0.5) }, ..Default::default() };
        let square = Collider2D::default();
        let actor2 = app.world.spawn((square, RigidBody2D::default(), HierarchyOrder(1), scripts("assets/motion2.js".into()))).id();
        let actor3 = app.world.spawn((cube, RigidBody3D::default(), HierarchyOrder(2), scripts("assets/motion3.js".into()))).id();
        let invalid = app.world.spawn((cube, RigidBody3D::default(), HierarchyOrder(3), scripts("assets/invalid.js".into()), LocalTransform::from_translation(Vec3::X * 8.0))).id();
        app.world.spawn((Collider2D { is_sensor: true, ..Default::default() }, SceneLayer(31), LocalTransform::from_translation(Vec3::new(2.0, 6.0, 0.0))));
        // The editor publishes 2D bodies and queries before invoking startup scripts.
        sync_bodies_and_colliders_2d(&mut app.world);
        let mut options = ScriptSessionOptions::editor(".", None).with_adapter(SceneScriptHost);
        options.loader = Some(Arc::new(PhysicsMotionModule));
        begin_play_session(&mut app.world, options).unwrap();

        let host = app.world.non_send::<ScriptHost>();
        for actor in [actor2, actor3] {
            let status = host.slot_status(actor, 1).unwrap();
            assert!(status.awake_called && status.fault.is_none(), "{status:?}");
        }
        assert!(host.slot_status(invalid, 1).unwrap().fault.is_some());
        let speeds = |world: &World| [
            world.resource::<PhysicsWorld2D>().body_velocity(actor2).unwrap().x,
            world.resource::<PhysicsWorld3D>().body_velocity(actor3).unwrap().x,
        ];
        assert_eq!(speeds(&app.world), [2.0, 3.0]);
        assert_eq!(app.world.resource::<PhysicsWorld3D>().body_velocity(invalid), Some(Vec3::ZERO));
        assert_eq!(SceneScriptHost.get_gravity_2d(&app.world), Some([0.0, 2.0]));
        assert_eq!(SceneScriptHost.get_gravity_3d(&app.world), Some([0.0, 3.0, 0.0]));
        let dt = app.world.resource::<Time>().fixed_dt;
        app.tick(dt.next_up());
        let first = speeds(&app.world);
        for (actual, initial) in first.into_iter().zip([2.0, 3.0]) { assert!((actual - initial - 60.0 * dt).abs() < 1e-4); }
        app.tick_fixed_once();
        for (actual, first) in speeds(&app.world).into_iter().zip(first) { assert!((actual - first).abs() < 1e-4); }
    }

    struct PhysicsEventModule2D;

    impl ScriptSourceLoader for PhysicsEventModule2D {
        fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
            Ok(LoadedScriptModule { module_specifier: path.into(), source_map_v3: None, content_blake3: [0; 32], executable_js: r#"
                export default {
                    onCollisionEnter2D(ctx, event) {
                        if (event.kind !== "enter" || !Object.isFrozen(event.point) || !Object.isFrozen(event.entityA)) throw Error("invalid collision event");
                        ctx.log.info("collision+");
                    },
                    onCollisionExit2D(ctx, event) {
                        if (event.kind !== "exit") throw Error("invalid exit");
                        ctx.log.info("collision-");
                    },
                    onTriggerEnter2D(ctx, sensor, other) {
                        if (!sensor || other.lo !== ctx.entity.lo || other.hi !== ctx.entity.hi) throw Error("legacy trigger arguments");
                        ctx.log.info("trigger+");
                    },
                    onTriggerExit2D(ctx, sensor, other) {
                        if (!sensor || other.lo !== ctx.entity.lo || other.hi !== ctx.entity.hi) throw Error("trigger exit arguments");
                        ctx.log.info("trigger-");
                    },
                };
            "#.into() })
        }
    }

    #[test]
    fn physics_2d_contact_and_trigger_callbacks_are_dispatched_once_per_substep() {
        use me_physics::{Collider2D, RigidBody2D};
        #[derive(Resource)]
        struct Contacts2D { solid: Entity, sensor: Entity, step: u32 }
        fn disable_pair(world: &mut World) {
            let mut contacts = world.resource_mut::<Contacts2D>();
            contacts.step += 1;
            let target = match contacts.step { 2 => contacts.solid, 3 => contacts.sensor, _ => return };
            world.get_mut::<Collider2D>(target).unwrap().enabled = false;
        }
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);
        app.add_plugin(ScriptPlugin);
        let offset = LocalTransform::from_translation(Vec3::X * 0.2);
        let solid = app.world.spawn((Collider2D::default(), offset)).id();
        let sensor = app.world.spawn((Collider2D { is_sensor: true, ..Default::default() }, offset)).id();
        app.world.spawn((Collider2D::default(), RigidBody2D { kind: BodyKind::KinematicPosition, ..Default::default() },
            ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/physics2.js".into(), ..Default::default() }], 2)));
        app.insert_resource(Contacts2D { solid, sensor, step: 0 });
        app.add_systems(Stage::FixedUpdate, disable_pair.after(ScriptFixedUpdate).before(PhysicsFixedUpdate));
        let mut options = ScriptSessionOptions::editor(".", None).with_adapter(SceneScriptHost);
        options.loader = Some(Arc::new(PhysicsEventModule2D));
        begin_play_session(&mut app.world, options).unwrap();
        let dt = app.world.resource::<Time>().fixed_dt;
        app.tick((3.0 * dt).next_up());
        assert_eq!(app.world.resource::<Time>().fixed_steps_this_frame, 3);
        assert_eq!(logs(&mut app.world), ["trigger+", "collision+", "collision-", "trigger-"]);
    }

    #[test]
    fn physics_2d_reclassification_closes_the_old_callback_before_the_new_one() {
        use me_physics::{Collider2D, RigidBody2D};
        use me_script::{ScriptPhysicsEvent2D, ScriptPhysicsEventCursor2D};
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);
        app.add_plugin(ScriptPlugin);
        let zone = app.world.spawn((Collider2D::default(), LocalTransform::from_translation(Vec3::X * 0.2))).id();
        let actor = app.world.spawn((Collider2D::default(), RigidBody2D { kind: BodyKind::KinematicPosition, ..Default::default() },
            ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/physics2.js".into(), ..Default::default() }], 2))).id();
        app.insert_resource(PairEdit { zone, step: 0 });
        app.add_systems(Stage::FixedUpdate, (|world: &mut World| {
            let mut edit = world.resource_mut::<PairEdit>();
            edit.step += 1;
            let (zone, step) = (edit.zone, edit.step);
            if step == 2 { world.get_mut::<Collider2D>(zone).unwrap().is_sensor = true; }
            if step == 3 { world.get_mut::<Collider2D>(zone).unwrap().enabled = false; }
        }).after(ScriptFixedUpdate).before(PhysicsFixedUpdate));
        let mut options = ScriptSessionOptions::editor(".", None).with_adapter(SceneScriptHost);
        options.loader = Some(Arc::new(PhysicsEventModule2D));
        begin_play_session(&mut app.world, options).unwrap();
        let dt = app.world.resource::<Time>().fixed_dt;
        app.tick((3.0 * dt).next_up());
        assert_eq!(app.world.resource::<Time>().fixed_steps_this_frame, 3);
        assert_eq!(logs(&mut app.world), ["collision+", "collision-", "trigger+", "trigger-"]);

        let mut cursor = ScriptPhysicsEventCursor2D::default();
        let events = SceneScriptHost.physics_events_2d(&app.world, &mut cursor);
        assert!(matches!(events.as_slice(), [
            ScriptPhysicsEvent2D::Collision { entered: true, .. },
            ScriptPhysicsEvent2D::Collision { entered: false, .. },
            ScriptPhysicsEvent2D::Trigger { entered: true, sensor, other },
            ScriptPhysicsEvent2D::Trigger { entered: false, .. },
        ] if (*sensor, *other) == (zone, actor)));
        assert!(SceneScriptHost.physics_events_2d(&app.world, &mut cursor).is_empty());
    }

    #[test]
    fn physics_2d_script_queries_skip_despawned_colliders_in_the_snapshot() {
        use me_physics::{Collider2D, sync_bodies_and_colliders_2d};
        use me_script::{ScriptOverlapPointQuery2D, ScriptQueryFilter2D, ScriptRayQuery2D};
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);
        let near = app.world.spawn((Collider2D::default(), LocalTransform::default())).id();
        let rear = app.world.spawn((Collider2D::default(), LocalTransform::from_translation(Vec3::X * 0.8))).id();
        sync_bodies_and_colliders_2d(&mut app.world);
        let filter = ScriptQueryFilter2D { layer_mask: u32::MAX, include_sensors: false, include_solids: true, exclude_entity: None };
        let ray = ScriptRayQuery2D { origin: [-2.0, 0.0], direction: [1.0, 0.0], max_distance: 5.0, solid: true, filter };
        let overlap = ScriptOverlapPointQuery2D { point: [0.4, 0.0], layer_mask: u32::MAX, include_sensors: false, include_solids: true, exclude_entity: None };
        assert_eq!(SceneScriptHost.raycast_2d(&app.world, ray).unwrap().entity, near);
        let hits = SceneScriptHost.overlap_point_2d(&app.world, overlap);
        assert_eq!(hits.len(), 2);
        assert!(hits.contains(&near) && hits.contains(&rear));
        assert!(app.world.despawn(near));
        assert_eq!(SceneScriptHost.raycast_2d(&app.world, ray).unwrap().entity, rear);
        assert_eq!(SceneScriptHost.overlap_point_2d(&app.world, overlap), [rear]);
        assert!(app.world.despawn(rear));
        assert!(SceneScriptHost.raycast_2d(&app.world, ray).is_none());
        assert!(SceneScriptHost.overlap_point_2d(&app.world, overlap).is_empty());
    }

    struct CharacterModule;

    impl ScriptSourceLoader for CharacterModule {
        fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
            let source = if path.ends_with("reject.js") { r#"
                export default { onAwake(ctx) { ctx.moveCharacter3D([4,0,0]); throw Error('discard character move'); } };
            "# } else { r#"
                let step = 0;
                const rotation = [0,0,0,1];
                const sphere = {kind: 'sphere', radius: 0.25};
                export default {
                    onAwake(ctx) {
                        const sensor = {layerMask: 0x80000000, includeSensors: true, includeSolids: false};
                        const cast = (options) => ME.shapeCast3D(sphere, [-2,3,0], rotation, [7,0,0], 4, options);
                        const hit = cast(sensor);
                        if (!hit?.isSensor || Math.abs(hit.distance - 3.25) > 1e-4 || Math.abs(hit.center[0] - 1.25) > 1e-4 ||
                            hit.normal[0] > -0.99 || !Object.isFrozen(hit.point) || !Object.isFrozen(hit.entity)) throw Error('F0 shape cast');
                        if (cast({layerMask: 0x80000000}) !== null || cast({...sensor, excludeEntity: hit.entity}) !== null) throw Error('cast filter');
                        const overlap = ctx.overlapShape3D({kind: 'box', halfExtents: [0.1,0.1,0.1]}, [2,3,0], rotation, {includeSensors: true});
                        if (overlap.length !== 2 || !overlap[0].isSensor || overlap[1].isSensor || !Object.isFrozen(overlap[0]) || !Object.isFrozen(overlap)) throw Error('F0 overlap order');
                        const capsule = {kind: 'capsule', halfHeight: 0.2, radius: 0.1, axis: 'z'};
                        if (ctx.overlapShape3D(capsule, [0,0,0], rotation).length !== 1 ||
                            ME.overlapShape3D(capsule, [0,0,0], rotation, {excludeSelf: true}).length !== 0) throw Error('callback owner exclusion');
                        let threw = false;
                        try { ME.overlapShape3D(sphere, [0,0,0], [0,0,0,0]); } catch (_) { threw = true; }
                        if (!threw) throw Error('zero quaternion accepted');
                        ctx.moveCharacter3D([0.25,0,0]);
                        ME.moveCharacter3D(ctx.entity, [0.25,0,0]);
                        if (ctx.getCharacterMovement3D() !== null || ctx.getTransform().position[0] !== 0) throw Error('move escaped staging');
                        ctx.log.info('shape F0');
                    },
                    onFixedUpdate(ctx) {
                        const movement = ctx.getCharacterMovement3D();
                        if (++step === 1) {
                            if (movement !== null) throw Error('fixed result before first step');
                        } else {
                            if (Math.abs(movement?.translation[0] - 0.5) > 1e-4 || movement?.grounded !== false ||
                                movement?.slidingDownSlope !== false || !Object.isFrozen(movement.translation)) throw Error('fixed character result');
                            ctx.log.info('character moved');
                        }
                    },
                };
            "# };
            Ok(LoadedScriptModule { module_specifier: path.into(), source_map_v3: None, content_blake3: [0; 32], executable_js: source.into() })
        }
    }

    #[test]
    fn physics_3d_quickjs_shapes_and_character_work_in_editor_and_player() {
        for mode in [ScriptSessionMode::Editor, ScriptSessionMode::Player] {
            let mut app = App::new();
            app.add_plugin(PhysicsPlugin);
            app.add_plugin(ScriptPlugin);
            app.world.spawn((Collider3D { is_sensor: true, ..Default::default() }, SceneLayer(31), HierarchyOrder(2), LocalTransform::from_translation(Vec3::new(2.0, 3.0, 0.0))));
            app.world.spawn((Collider3D::default(), HierarchyOrder(3), LocalTransform::from_translation(Vec3::new(2.2, 3.0, 0.0))));
            let actor = app.world.spawn((Collider3D::default(), HierarchyOrder(1), RigidBody3D { kind: BodyKind::KinematicPosition, ..Default::default() },
                me_physics::CharacterController3D::default(), ScriptComponents::from_slots(vec![
                    ScriptSlot { slot_id: 1, script_path: "assets/character.js".into(), ..Default::default() },
                    ScriptSlot { slot_id: 2, script_path: "assets/reject.js".into(), ..Default::default() },
                ], 3))).id();
            let options = match mode {
                ScriptSessionMode::Editor => ScriptSessionOptions::editor(".", None),
                ScriptSessionMode::Player => ScriptSessionOptions::player(".", None),
            };
            let mut options = options.with_adapter(SceneScriptHost);
            options.loader = Some(Arc::new(CharacterModule));
            begin_play_session(&mut app.world, options).unwrap();
            let startup = logs(&mut app.world);
            assert!(startup.iter().any(|message| message == "shape F0"), "{startup:?}");
            assert!(app.world.non_send::<ScriptHost>().slot_status(actor, 2).unwrap().fault.is_some());
            assert_eq!(app.world.get::<LocalTransform>(actor).unwrap().translation, [0.0; 3]);
            app.tick_fixed_once();
            assert!((app.world.get::<LocalTransform>(actor).unwrap().translation[0] - 0.5).abs() < 1e-4);
            app.tick_fixed_once();
            let fixed = logs(&mut app.world);
            assert!(fixed.iter().any(|message| message == "character moved"), "{fixed:?}");
            assert!((app.world.get::<LocalTransform>(actor).unwrap().translation[0] - 0.5).abs() < 1e-4);
        }
    }

    struct CharacterComponentModule;

    impl ScriptSourceLoader for CharacterComponentModule {
        fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
            let source = if path.ends_with("reject.js") { r#"
                import { Behaviour, CharacterController3D } from '@mengine/sdk';
                export default class Reject extends Behaviour {
                    static __mengine_component = true;
                    onAwake() {
                        this.getComponent(CharacterController3D).move([4,0,0]);
                        throw Error('discard SDK move');
                    }
                }
            "# } else { r#"
                import { Behaviour, CharacterController3D } from '@mengine/sdk';
                const type = CharacterController3D;
                function mounted(object) {
                    const value = object.getComponent(type);
                    const list = object.getComponents(type);
                    if (!(value instanceof type) || list.length !== 1 || !(list[0] instanceof type) ||
                        value.gameObject !== object || list[0].gameObject !== object || object.getComponent(type, 1) !== null) throw Error('mounted controller');
                    return value;
                }
                function missing(object) {
                    if (object.getComponent(type) !== null || object.getComponents(type).length !== 0) throw Error('missing controller');
                }
                export default class Probe extends Behaviour {
                    static __mengine_component = true;
                    #step = 0;
                    onAwake() {
                        this.own = mounted(this.gameObject);
                        if (this.getComponent(type)?.gameObject !== this.gameObject || this.getComponents(type).length !== 1) throw Error('behaviour lookup');
                        const sibling = name => this.gameObject.parent.children.find(child => child.name === name);
                        this.external = sibling('external');
                        this.other = mounted(this.external);
                        mounted(sibling('disabled'));
                        missing(sibling('plain'));
                        let constructed = false;
                        try { new CharacterController3D(this.gameObject); constructed = true; } catch (_) {}
                        let reassigned = false;
                        try { this.own.gameObject = this.external; reassigned = true; } catch (_) {}
                        if (constructed || reassigned || this.own.gameObject !== this.gameObject) throw Error('controller ownership');
                        this.own.move([0.25,0,0]);
                        this.other.move([0.5,0,0]);
                        if (this.own.getMovement() !== null || this.other.getMovement() !== null) throw Error('movement at startup');
                        this.ctx.log.info('SDK controller startup');
                    }
                    onFixedUpdate() {
                        if (++this.#step === 1) {
                            if (this.own.getMovement() !== null || this.other.getMovement() !== null) throw Error('movement before physics');
                            this.ctx.log.info('SDK controller first step');
                        } else if (this.#step === 2) {
                            const own = this.own.getMovement();
                            const other = this.other.getMovement();
                            if (!own || !other || Math.abs(own.translation[0] - 0.25) > 1e-4 ||
                                Math.abs(other.translation[0] - 0.5) > 1e-4 || !Object.isFrozen(other.translation)) throw Error('previous movement');
                            this.ctx.log.info('SDK controller previous step');
                        } else {
                            missing(this.gameObject);
                            missing(this.external);
                            this.ctx.log.info('SDK controller removed');
                        }
                    }
                }
            "# };
            Ok(LoadedScriptModule { module_specifier: path.into(), source_map_v3: None, content_blake3: [0; 32], executable_js: source.into() })
        }
    }

    #[test]
    fn character_controller_component_quickjs_lookup_and_move_transaction() {
        use crate::SceneName;
        use me_ecs::ParentEntity;
        use me_physics::CharacterController3D;

        for mode in [ScriptSessionMode::Editor, ScriptSessionMode::Player] {
            let mut app = App::new();
            app.add_plugin(PhysicsPlugin).add_plugin(ScriptPlugin);
            let root = app.world.spawn(LocalTransform::IDENTITY).id();
            let body = || RigidBody3D { kind: BodyKind::KinematicPosition, ..Default::default() };
            let actor = app.world.spawn((ParentEntity(root), Collider3D::default(), body(), CharacterController3D::default(),
                ScriptComponents::from_slots(vec![
                    ScriptSlot { slot_id: 1, script_path: "assets/controller.js".into(), ..Default::default() },
                    ScriptSlot { slot_id: 2, script_path: "assets/reject.js".into(), ..Default::default() },
                ], 3))).id();
            let external = app.world.spawn((ParentEntity(root), SceneName("external".into()), Collider3D::default(), body(),
                CharacterController3D::default(), LocalTransform::from_translation(Vec3::X * 8.0))).id();
            app.world.spawn((ParentEntity(root), SceneName("disabled".into()), CharacterController3D { enabled: false, ..Default::default() }));
            app.world.spawn((ParentEntity(root), SceneName("plain".into()), LocalTransform::IDENTITY));

            let options = match mode {
                ScriptSessionMode::Editor => ScriptSessionOptions::editor(".", None),
                ScriptSessionMode::Player => ScriptSessionOptions::player(".", None),
            };
            let mut options = options.with_adapter(SceneScriptHost);
            options.loader = Some(Arc::new(CharacterComponentModule));
            begin_play_session(&mut app.world, options).unwrap();
            let startup = logs(&mut app.world);
            let host = app.world.non_send::<ScriptHost>();
            let status = host.slot_status(actor, 2).unwrap();
            assert!(status.fault.as_ref().is_some_and(|fault| fault.message.contains("discard SDK move")), "{status:?}");
            assert!(startup.iter().any(|message| message == "SDK controller startup"), "{startup:?}");
            assert_eq!(app.world.get::<LocalTransform>(actor).unwrap().translation, [0.0; 3]);
            app.tick_fixed_once();
            assert_eq!(logs(&mut app.world), ["SDK controller first step"]);
            assert!((app.world.get::<LocalTransform>(actor).unwrap().translation[0] - 0.25).abs() < 1e-4);
            assert!((app.world.get::<LocalTransform>(external).unwrap().translation[0] - 8.5).abs() < 1e-4);
            app.tick_fixed_once();
            assert_eq!(logs(&mut app.world), ["SDK controller previous step"]);
            app.world.entity_mut(actor).remove::<CharacterController3D>();
            assert!(app.world.despawn(external));
            app.tick_fixed_once();
            assert_eq!(logs(&mut app.world), ["SDK controller removed"]);
        }
    }

    #[test]
    fn pst_05_physics_callbacks_read_the_completed_particle_step() {
        use me_vfx::{ParticleBurst, ParticleSystem2D, begin_particle_script_emit_session_2d, initialize_particle_simulation_2d};

        struct ParticleProbe;
        impl ScriptSourceLoader for ParticleProbe {
            fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
                Ok(LoadedScriptModule { module_specifier: path.into(), source_map_v3: None, content_blake3: [1; 32], executable_js: r#"
                    let step = 0;
                    function read(ctx, hook) {
                        const sample = ME.getParticleState2D(ctx.entity);
                        const copy = ME.getParticleState2D(ctx.entity);
                        if (sample) sample.particleCount = -1;
                        if (JSON.stringify(copy) !== JSON.stringify(ME.getParticleState2D(ctx.entity))) throw Error('state changed');
                        ctx.log.info(hook + step + ':' + (copy ? [copy.particleCount, +copy.isPlaying, +copy.isPaused] : 'null'));
                    }
                    export default {
                        onAwake(ctx) { read(ctx, 'awake'); },
                        onFixedUpdate(ctx) { ++step; read(ctx, 'fixed'); },
                        onCollisionEnter3D(ctx) { read(ctx, 'collision'); },
                        onTriggerEnter3D(ctx) { read(ctx, 'enter'); },
                        onTriggerExit3D(ctx) { read(ctx, 'exit'); },
                        onUpdate(ctx) { read(ctx, 'frame'); },
                    };
                "#.into() })
            }
        }

        for mode in [ScriptSessionMode::Editor, ScriptSessionMode::Player] {
            let mut app = App::new();
            app.add_plugin(PhysicsPlugin).add_plugin(ScriptPlugin).add_plugin(crate::SceneParticlePlugin2D);
            app.world.resource_mut::<Time>().fixed_dt = 0.125;
            let zone = app.world.spawn((Collider3D::default(), HierarchyOrder(2), LocalTransform::from_translation(Vec3::X * 0.2))).id();
            app.world.spawn((Collider3D::default(), HierarchyOrder(1), LocalTransform::IDENTITY, me_ecs::WorldTransform::IDENTITY,
                RigidBody3D { kind: BodyKind::KinematicPosition, ..Default::default() },
                ParticleSystem2D { duration: 0.25, lifetime: [0.25; 2], looping: false, rate_per_second: 0.0,
                    bursts: vec![ParticleBurst { time_seconds: 0.0, count: 2 }], ..Default::default() },
                ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/pst.js".into(), ..Default::default() }], 2)));
            app.insert_resource(PairEdit { zone, step: 0 });
            app.add_systems(Stage::FixedUpdate, reclassify_then_despawn.after(ScriptFixedUpdate).before(PhysicsFixedUpdate));
            begin_particle_script_emit_session_2d(&mut app.world);
            let options = match mode {
                ScriptSessionMode::Editor => ScriptSessionOptions::editor(".", None),
                ScriptSessionMode::Player => ScriptSessionOptions::player(".", None),
            };
            let mut options = options.with_adapter(SceneScriptHost);
            options.loader = Some(Arc::new(ParticleProbe));
            begin_play_session(&mut app.world, options).unwrap();
            assert_eq!(logs(&mut app.world), ["awake0:null"]);
            initialize_particle_simulation_2d(&mut app.world).unwrap();
            app.world.resource_mut::<Time>().fixed_accumulator = 0.125;
            app.tick(0.25);
            assert_eq!(logs(&mut app.world), ["fixed1:0,1,0", "collision1:2,1,0", "fixed2:2,1,0", "enter2:2,1,0", "fixed3:2,1,0", "exit3:0,0,0", "frame3:0,0,0"]);
            app.tick(0.0);
            assert_eq!(logs(&mut app.world), ["frame3:0,0,0"]);
        }
    }
}
