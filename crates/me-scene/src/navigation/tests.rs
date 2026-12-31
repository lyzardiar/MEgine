use super::*;
use bevy_ecs::{schedule::IntoScheduleConfigs, system::RunSystemOnce};
use crate::SceneStatic;
use me_app::{App, Stage};
use me_base::Vec3;
use me_ecs::{LocalTransform, ParentEntity, SceneActive, SceneRecordId, World, WorldTransform};
use me_physics::{BodyKind, Collider3D, ColliderShape3D, RigidBody3D};
use me_render::{Camera3D, MeshRenderer, ShadowCastingMode, gizmo::PickMeshData, primitives::create_plane_mesh};
use std::{fs, path::PathBuf, sync::Arc};

#[test]
fn navigation_static_source_admission_f01_through_f14() {
    let mut world = World::new();
    world.init_resource::<me_ecs::HierarchyBuckets>();
    let inactive = world.spawn((SceneActive(false), LocalTransform::default())).id();
    let plane = MeshRenderer { mesh_id: 2, ..Default::default() };
    let cube = MeshRenderer::default();
    let shadows = MeshRenderer { cast_shadows: ShadowCastingMode::ShadowsOnly, ..cube };
    let imported = MeshRenderer { mesh_id: 6, ..cube };
    let collider = Collider3D { shape: ColliderShape3D::Cuboid { half_extents: Vec3::splat(0.5) }, ..Default::default() };
    let mut sample = create_plane_mesh(1.0);
    sample.indices.extend_from_slice(&[0, 1, 2]);
    let cooked = PickMeshData::from_cooked(&sample);
    let expected = [200, 200, 0, 0, 0, 0, 0, 12, 12, 0, 0, 200, 200, 0];
    for (case, triangles) in (1..=14).zip(expected) {
        let entity = world.spawn((SceneStatic(case != 4), SceneRecordId(case), LocalTransform::default(), WorldTransform::IDENTITY)).id();
        let mut owner = world.entity_mut(entity);
        match case {
            1 => { owner.insert(plane); }
            2 => { owner.insert((RigidBody3D { kind: BodyKind::Fixed, ..Default::default() }, imported)); }
            3 => { owner.insert((ParentEntity(inactive), cube, collider)); }
            4 => { owner.insert((cube, collider)); }
            5 => { owner.insert((RigidBody3D::default(), cube, collider)); }
            6 => { owner.insert((RigidBody3D { kind: BodyKind::KinematicPosition, ..Default::default() }, cube, collider)); }
            7 => { owner.insert(shadows); }
            8 => { owner.insert((shadows, collider)); }
            9 => { owner.insert(collider); }
            10 => { owner.insert(Collider3D { is_sensor: true, ..collider }); }
            11 => { owner.insert(MeshRenderer { enabled: false, ..cube }); }
            12 => { owner.insert((plane, LocalTransform { scale: [-1.0, 1.0, 1.0], ..Default::default() })); }
            13 => { owner.insert(imported); }
            14 => { owner.insert((cube, collider, LocalTransform { translation: [f32::NAN, 0.0, 0.0], ..Default::default() })); }
            _ => unreachable!(),
        }
        world.run_system_once(me_ecs::propagate_transforms_system).unwrap();
        let collected = collect_static_nav_geometry_3d(&mut world, NavBakeSettings3D::default(), |id| (id == 6).then_some(&cooked));
        assert_eq!(collected.triangles.len(), triangles, "F-{case:02}");
        if case == 12 {
            assert!(collected.triangles.iter().all(|triangle| {
                let [a, b, c] = triangle.map(Vec3::from_array);
                (b - a).cross(c - a).y > 0.0
            }));
        }
        let warnings: Vec<_> = collected.warnings.iter().map(|warning| (warning.kind, warning.entity_id)).collect();
        let expected_warnings = if case == 14 { vec![(NavGeometryWarningKind::NonFiniteWorldTransform, 14)] } else { Vec::new() };
        assert_eq!(warnings, expected_warnings, "F-{case:02}");
        world.despawn(entity);
    }
}

struct TestProject(PathBuf);

impl TestProject {
    fn new() -> Self {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_4ac61692");
        fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap().join(format!("runtime-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}

impl Drop for TestProject {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn navigation_script_fixed_step_and_asset_recovery() {
    use me_script::{LoadedScriptModule, ScriptComponents, ScriptHost, ScriptPlugin, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader};

    struct Source;
    impl ScriptSourceLoader for Source {
        fn load(&self, _: Option<me_base::AssetGuid>, path: &str) -> Result<LoadedScriptModule, me_script::ScriptError> {
            Ok(LoadedScriptModule { module_specifier: path.into(), source_map_v3: None, content_blake3: [1; 32], executable_js: r#"
                export default {
                    onAwake(ctx) {
                        if (ME.getAgentStatus(ctx.entity)?.state !== "Stopped") throw Error("agent initialization");
                        const result = ctx.findPath3D([0, 0, 0], [4, 0, 0]);
                        if (result.status !== "Complete" || !Object.isFrozen(result.waypoints[0])) throw Error("path snapshot");
                        ctx.setDestination([4, 0, 0]);
                    },
                    onFixedUpdate(ctx) {
                        if (ctx.time.frame === 1) ctx.setDestination([0, 0, 4]);
                        if (ctx.time.frame === 2) {
                            ctx.stopAgent();
                            try { ctx.setDestination([NaN, 0, 0]); }
                            catch (error) { if (!(error instanceof RangeError)) throw error; }
                        }
                    }
                };
            "#.into() })
        }
    }

    let project = TestProject::new();
    let mut app = App::new();
    app.add_plugin(crate::ScenePlugin).add_plugin(ScriptPlugin);
    let world = &mut app.world;
    let surface = world.spawn((SceneRecordId(1), NavMeshSurface3D::default())).id();
    let ground = world.spawn((SceneRecordId(2), SceneStatic(true), LocalTransform::default(), WorldTransform::IDENTITY,
        MeshRenderer { mesh_id: 2, ..Default::default() })).id();
    let camera = world.spawn((Camera3D::default(), LocalTransform::default(), WorldTransform::IDENTITY)).id();
    let agent = world.spawn((SceneRecordId(3), NavAgent3D::default(),
        ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/agent.js".into(), ..Default::default() }], 2))).id();
    let (guid, path) = bake_scene_navmesh_3d(world, &project.0, "Navigation", surface, |_| None).unwrap();
    let binary = project.0.join(&path);
    let sidecar = project.0.join(format!("{path}.meta"));
    let original = fs::read(&binary).unwrap();
    let original_meta = fs::read(&sidecar).unwrap();
    let baked = world.resource::<NavMeshRegistry3D>().clone();
    for entity in [camera, agent] {
        world.get_mut::<LocalTransform>(entity).unwrap().translation[1] = 0.2;
    }
    world.run_system_once(me_ecs::propagate_transforms_system).unwrap();
    refresh_navmesh_editor_3d(world, &project.0, |_| None);
    assert_eq!(world.resource::<NavMeshRegistry3D>().status, NavMeshAssetStatus3D::Ready);
    world.get_mut::<LocalTransform>(ground).unwrap().translation[1] = 0.1;
    world.run_system_once(me_ecs::propagate_transforms_system).unwrap();
    refresh_navmesh_editor_3d(world, &project.0, |_| None);
    let stale = world.resource::<NavMeshRegistry3D>();
    assert_eq!(stale.status, NavMeshAssetStatus3D::StaleGeometry);
    assert_eq!(stale.revision, baked.revision);
    assert!(Arc::ptr_eq(stale.loaded_mesh.as_ref().unwrap(), baked.loaded_mesh.as_ref().unwrap()));
    for (height, status) in [(0.0, NavMeshAssetStatus3D::Ready), (0.1, NavMeshAssetStatus3D::StaleGeometry)] {
        world.get_mut::<LocalTransform>(ground).unwrap().translation[1] = height;
        world.run_system_once(me_ecs::propagate_transforms_system).unwrap();
        refresh_navmesh_editor_3d(world, &project.0, |_| None);
        let registry = world.resource::<NavMeshRegistry3D>();
        assert_eq!(registry.status, status);
        assert_eq!(registry.revision, baked.revision + 1);
    }

    let mut options = ScriptSessionOptions::editor(&project.0, None).with_adapter(crate::SceneScriptHost);
    options.loader = Some(Arc::new(Source));
    me_script::begin_play_session(world, options).unwrap();
    let logs = world.non_send_mut::<ScriptHost>().drain_logs();
    assert!(logs.iter().all(|log| log.fault_kind.is_none()), "{logs:?}");
    assert_eq!(world.get::<NavAgentRuntime3D>(agent).unwrap().destination, Some(Vec3::X * 4.0));
    app.add_systems(Stage::FixedUpdate, (move |world: &mut World| {
        if world.resource::<me_app::Time>().frame_count == 1 {
            let position = world.get::<LocalTransform>(agent).unwrap().translation;
            assert!(position[0].abs() < 1e-6 && position[2] > 0.0);
        }
    }).in_set(me_app::PhysicsFixedUpdate));
    app.tick_fixed_once();
    let first = app.world.get::<LocalTransform>(agent).unwrap().translation[2];
    app.tick_fixed_once();
    assert!(app.world.get::<LocalTransform>(agent).unwrap().translation[2] > first);

    for fault in [NavMeshAssetStatus3D::MissingAsset, NavMeshAssetStatus3D::CorruptNavMesh, NavMeshAssetStatus3D::UnsupportedVersion] {
        match fault {
            NavMeshAssetStatus3D::MissingAsset => fs::remove_file(&binary).unwrap(),
            NavMeshAssetStatus3D::CorruptNavMesh => fs::write(&binary, b"bad").unwrap(),
            NavMeshAssetStatus3D::UnsupportedVersion => {
                let mut bytes = original.clone();
                bytes[..8].copy_from_slice(b"MENAVM99");
                fs::write(&binary, bytes).unwrap();
            }
            _ => unreachable!(),
        }
        let before = *app.world.get::<LocalTransform>(agent).unwrap();
        let revision = app.world.resource::<NavMeshRegistry3D>().revision;
        for _ in 0..2 { app.tick_fixed_once(); }
        let registry = app.world.resource::<NavMeshRegistry3D>();
        assert_eq!(registry.status, fault);
        assert_eq!(registry.revision, revision + 1);
        assert_eq!(registry.warned_keys.len(), 1);
        let runtime = app.world.get::<NavAgentRuntime3D>(agent).unwrap();
        assert_eq!((runtime.state, runtime.last_path_status, runtime.velocity, runtime.current_speed),
            (AgentState::Stopped, Some(NavPathStatus3D::NavMeshUnavailable), Vec3::ZERO, 0.0));
        assert_eq!(*app.world.get::<LocalTransform>(agent).unwrap(), before);
        fs::write(&binary, &original).unwrap();
        app.tick_fixed_once();
        let registry = app.world.resource::<NavMeshRegistry3D>();
        assert_eq!(registry.revision, revision + 2);
        assert!(registry.warned_keys.is_empty());
        assert_eq!(app.world.get::<NavAgentRuntime3D>(agent).unwrap().state, AgentState::Moving);
    }

    me_script::end_play_session(&mut app.world);
    assert!(app.world.get::<NavAgentRuntime3D>(agent).is_none());
    let restored = app.world.resource::<NavMeshRegistry3D>();
    assert_eq!(restored.status, NavMeshAssetStatus3D::StaleGeometry);
    assert!(Arc::ptr_eq(restored.loaded_mesh.as_ref().unwrap(), baked.loaded_mesh.as_ref().unwrap()));
    assert_eq!(bake_scene_navmesh_3d(&mut app.world, &project.0, "Navigation", surface, |_| None).unwrap(), (guid, path.clone()));
    assert_eq!(fs::read(&sidecar).unwrap(), original_meta);
    fs::remove_file(&binary).unwrap();
    fs::remove_file(&sidecar).unwrap();
    assert_eq!(bake_scene_navmesh_3d(&mut app.world, &project.0, "Navigation", surface, |_| None).unwrap(), (guid, path.clone()));

    let moved = path.replace("NavMeshes/", "Moved/");
    fs::create_dir(project.0.join("assets/Moved")).unwrap();
    fs::rename(&binary, project.0.join(&moved)).unwrap();
    fs::rename(&sidecar, project.0.join(format!("{moved}.meta"))).unwrap();
    refresh_navmesh_editor_3d(&mut app.world, &project.0, |_| None);
    assert_eq!(app.world.get::<NavMeshSurface3D>(surface).unwrap().asset_path, path);
    assert_eq!(app.world.resource::<NavMeshRegistry3D>().active_path, moved);
    let saved = project.0.join("scenes/nav.mscene.ron");
    let scene = crate::capture_scene_document(&mut app.world, "Navigation");
    crate::save_scene_ron(&saved, &scene).unwrap();
    let reopened = crate::load_scene_ron(&saved).unwrap();
    let binding = reopened.entities.iter().find_map(|row| row.navmesh_surface_3d.as_ref()).unwrap();
    assert_eq!(binding.asset_guid, Some(guid));
    assert_eq!(binding.asset_path, moved);
    crate::restore_scene_snapshot(&mut app.world, &reopened);
    app.tick_edit_only();
    refresh_navmesh_editor_3d(&mut app.world, &project.0, |_| None);
    assert_eq!(app.world.resource::<NavMeshRegistry3D>().status, NavMeshAssetStatus3D::Ready);
}

#[test]
fn navigation_prefab_override_updates_live_component() {
    use crate::prefab_diff::{prefab_field_ids, write_prefab_field, read_prefab_field};
    let mut world = World::new();
    let original = NavAgent3D::default();
    let entity = world.spawn((SceneRecordId(1), original, NavMeshSurface3D::default())).id();
    let before = crate::format::capture_document_record(&mut world, entity).unwrap();
    let mut source = before.clone();
    source.nav_agent_3d.as_mut().unwrap().speed = 9.0;
    source.navmesh_surface_3d.as_mut().unwrap().settings.cell_size = 0.30;
    let mut edited = before.clone();
    for key in ["nav_agent_3d.speed", "navmesh_surface_3d.settings"] {
        let field = prefab_field_ids(&before).into_iter().find(|field| field.as_str() == key).unwrap();
        write_prefab_field(&mut edited, &field, read_prefab_field(&source, &field).unwrap().as_ref()).unwrap();
    }
    crate::format::apply_record_patch(&mut world, entity, &before, &edited, &Default::default(), None);
    assert_eq!(world.get::<NavAgent3D>(entity).unwrap().speed, 9.0);
    assert_eq!(world.get::<NavMeshSurface3D>(entity).unwrap().settings.cell_size, 0.30);
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn navigation_script_carving_validates_boolean_and_rolls_back() {
    use me_script::{LoadedScriptModule, ScriptComponents, ScriptHost, ScriptPlugin, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader};

    struct Source;
    impl ScriptSourceLoader for Source {
        fn load(&self, _: Option<me_base::AssetGuid>, path: &str) -> Result<LoadedScriptModule, me_script::ScriptError> {
            Ok(LoadedScriptModule { module_specifier: path.into(), source_map_v3: None, content_blake3: [2; 32], executable_js: r#"
                export default {
                    onAwake(ctx) { ctx.setNavObstacleCarving(true); },
                    onFixedUpdate(ctx) {
                        if (ctx.time.frame === 1) ME.setNavObstacleCarving(ctx.entity, false);
                        if (ctx.time.frame === 2) {
                            ctx.setNavObstacleCarving(ctx.entity, true);
                            try { ctx.setNavObstacleCarving(1); }
                            catch (error) { if (!(error instanceof TypeError)) throw error; }
                        }
                    }
                };
            "#.into() })
        }
    }

    let mut app = App::new();
    app.add_plugin(crate::ScenePlugin).add_plugin(ScriptPlugin);
    let script = || ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/obstacle.js".into(), ..Default::default() }], 2);
    let obstacle = app.world.spawn((SceneRecordId(1), crate::NavMeshObstacle3D::default(), script())).id();
    let bare = app.world.spawn((SceneRecordId(2), LocalTransform::default(), script())).id();
    let mut options = ScriptSessionOptions::editor(std::path::Path::new(""), None).with_adapter(crate::SceneScriptHost);
    options.loader = Some(Arc::new(Source));
    me_script::begin_play_session(&mut app.world, options).unwrap();
    assert!(app.world.get::<crate::NavMeshObstacle3D>(obstacle).unwrap().carve);
    assert!(app.world.get::<crate::NavMeshObstacle3D>(bare).is_none());
    app.tick_fixed_once();
    assert!(!app.world.get::<crate::NavMeshObstacle3D>(obstacle).unwrap().carve);
    let logs = app.world.non_send_mut::<ScriptHost>().drain_logs();
    assert!(logs.iter().all(|log| log.fault_kind.is_none()), "{logs:?}");
    app.tick_fixed_once();
    assert!(!app.world.get::<crate::NavMeshObstacle3D>(obstacle).unwrap().carve);
    let logs = app.world.non_send_mut::<ScriptHost>().drain_logs();
    assert!(logs.iter().any(|log| log.fault_kind.is_some()), "{logs:?}");
    me_script::end_play_session(&mut app.world);
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn navigation_script_avoidance_commits_rolls_back_and_clears_on_stop() {
    use me_nav::NavAvoidanceSettings3D;
    use me_script::{LoadedScriptModule, ScriptComponents, ScriptHost, ScriptPlugin, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader};

    struct Source;
    impl ScriptSourceLoader for Source {
        fn load(&self, _: Option<me_base::AssetGuid>, path: &str) -> Result<LoadedScriptModule, me_script::ScriptError> {
            Ok(LoadedScriptModule { module_specifier: path.into(), source_map_v3: None, content_blake3: [3; 32], executable_js: r#"
                export default {
                    onAwake(ctx) {
                        const settings = ME.getAgentStatus(ctx.entity)?.avoidance;
                        if (settings.priority !== 50 || settings.predictionTime !== 2 || settings.neighborLimit !== null || !Object.isFrozen(settings)) throw Error("default avoidance");
                        ctx.setAgentAvoidance({ priority: 10, predictionTime: 1.5, neighborLimit: 8 });
                    },
                    onFixedUpdate(ctx) {
                        if (ctx.time.frame === 1) {
                            const settings = ctx.getAgentStatus()?.avoidance;
                            if (settings.priority !== 10 || settings.predictionTime !== 1.5 || settings.neighborLimit !== 8) throw Error("published avoidance");
                            ME.setAgentAvoidance(ctx.entity, { priority: 25, neighborLimit: null });
                        }
                        if (ctx.time.frame === 2) {
                            ctx.setAgentAvoidance(ctx.entity, { priority: 90 });
                            try { ctx.setAgentAvoidance({ neighborLimit: 1.5 }); }
                            catch (error) { if (!(error instanceof RangeError)) throw error; }
                        }
                    }
                };
            "#.into() })
        }
    }

    let mut app = App::new();
    app.add_plugin(crate::ScenePlugin).add_plugin(ScriptPlugin);
    let script = ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/avoidance.js".into(), ..Default::default() }], 2);
    let agent = app.world.spawn((SceneRecordId(1), NavAgent3D::default(), script)).id();
    let mut options = ScriptSessionOptions::editor(std::path::Path::new(""), None).with_adapter(crate::SceneScriptHost);
    options.loader = Some(Arc::new(Source));
    me_script::begin_play_session(&mut app.world, options).unwrap();
    assert_eq!(nav_agent_avoidance_3d(&app.world, agent), Some(NavAvoidanceSettings3D { priority: 10, prediction_time: 1.5, neighbor_limit: Some(8) }));
    app.tick_fixed_once();
    let committed = Some(NavAvoidanceSettings3D { priority: 25, ..Default::default() });
    assert_eq!(nav_agent_avoidance_3d(&app.world, agent), committed);
    let logs = app.world.non_send_mut::<ScriptHost>().drain_logs();
    assert!(logs.iter().all(|log| log.fault_kind.is_none()), "{logs:?}");
    app.tick_fixed_once();
    assert_eq!(nav_agent_avoidance_3d(&app.world, agent), committed);
    let logs = app.world.non_send_mut::<ScriptHost>().drain_logs();
    assert!(logs.iter().any(|log| log.fault_kind.is_some()), "{logs:?}");
    me_script::end_play_session(&mut app.world);
    assert!(app.world.get::<NavAgentAvoidance3D>(agent).is_none());
    assert_eq!(nav_agent_avoidance_3d(&app.world, agent), Some(NavAvoidanceSettings3D::default()));
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn navigation_area_script_filter_applies_to_destination_and_replans_on_fixed_step() {
    use me_script::{LoadedScriptModule, ScriptComponents, ScriptHost, ScriptPlugin, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader};

    struct Source;
    impl ScriptSourceLoader for Source {
        fn load(&self, _: Option<me_base::AssetGuid>, path: &str) -> Result<LoadedScriptModule, me_script::ScriptError> {
            Ok(LoadedScriptModule { module_specifier: path.into(), source_map_v3: None, content_blake3: [4; 32], executable_js: r#"
                export default {
                    onAwake(ctx) {
                        ctx.setAgentAreaMask(0x80000000);
                        ctx.setAgentAreaCost(31, 2.5);
                        ctx.setDestination([3.5, 0, 0], { queryExtents: [0.01, 0.01, 0.01] });
                    },
                    onFixedUpdate(ctx) {
                        if (ctx.time.frame !== 1) return;
                        if (ctx.getAgentAreaMask() !== 0x80000000 || ME.getAgentAreaCost(ctx.entity, 31) !== 2.5) throw Error("published area filter");
                        ME.setAgentAreaMask(ctx.entity, 1);
                        ME.setAgentAreaCost(ctx.entity, 31, 7);
                    }
                };
            "#.into() })
        }
    }

    let mut app = super::link_tests::scene(super::link_tests::mesh([(0.0, 0.0)]));
    app.add_plugin(ScriptPlugin);
    assert!(set_navmesh_polygon_area_3d(&mut app.world, 0, 31));
    let script = ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/areas.js".into(), ..Default::default() }], 2);
    let agent = app.world.spawn((SceneRecordId(2), LocalTransform { translation: [0.5, 0.0, 0.0], ..Default::default() }, NavAgent3D::default(), script)).id();
    let mut options = ScriptSessionOptions::editor(std::path::Path::new(""), None).with_adapter(crate::SceneScriptHost);
    options.loader = Some(Arc::new(Source));
    me_script::begin_play_session(&mut app.world, options).unwrap();
    assert_eq!(app.world.get::<NavAgentRuntime3D>(agent).unwrap().last_path_status, Some(NavPathStatus3D::Complete));
    app.tick_fixed_once();
    let filter = nav_agent_area_filter_3d(&app.world, agent).unwrap();
    assert_eq!((filter.area_mask(), filter.area_cost(31)), (1, Some(7.0)));
    let runtime = app.world.get::<NavAgentRuntime3D>(agent).unwrap();
    assert_eq!(runtime.last_path_status, Some(NavPathStatus3D::InvalidStart));
    assert_eq!(runtime.destination, Some(Vec3::new(3.5, 0.0, 0.0)));
    let logs = app.world.non_send_mut::<ScriptHost>().drain_logs();
    assert!(logs.iter().all(|log| log.fault_kind.is_none()), "{logs:?}");
    me_script::end_play_session(&mut app.world);
    assert_eq!(nav_agent_area_filter_3d(&app.world, agent), Some(NavAreaFilter3D::DEFAULT));
}
