use me_base::Vec3;
use me_ecs::{Entity, World};
use me_physics::{Collider3D, PhysicsEvent3D, PhysicsEventKind, PhysicsEvents3D, PhysicsWorld3D, QueryFilter3D};
use me_script::{ScriptPhysicsEvent3D as Event, ScriptPhysicsEventCursor3D, ScriptPhysicsEventKind3D as Kind, ScriptRayHit3D, ScriptRayQuery3D};

pub(super) fn raycast(world: &World, query: ScriptRayQuery3D) -> Option<ScriptRayHit3D> {
    let physics = world.get_resource::<PhysicsWorld3D>()?;
    let filter = QueryFilter3D { layer_mask: query.layer_mask, include_sensors: query.include_sensors, include_solids: query.include_solids, exclude_entity: query.exclude_entity };
    let hit = physics.raycast_filtered(Vec3::from_array(query.origin), Vec3::from_array(query.direction), query.max_distance, query.solid, filter)?;
    Some(ScriptRayHit3D { entity: hit.entity?, toi: hit.toi, point: hit.point.to_array(), normal: hit.normal.to_array(), is_sensor: hit.is_sensor })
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
