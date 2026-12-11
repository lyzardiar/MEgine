use super::*;
use me_base::Quat;
use me_render::{CameraClearFlags, ExtractedScene, PixelPerfectCamera2D, RenderPlugin};

fn app() -> App {
    let mut app = App::new();
    app.add_plugin(CameraFollow2DPlugin);
    app
}

fn spawn_target(app: &mut App, id: u64, x: f32) -> Entity {
    app.world.spawn((SceneRecordId(id), LocalTransform::from_translation(Vec3::new(x, 0.0, 0.0)))).id()
}

fn bind(entity: Entity, stable_id: u64) -> RuntimeEntityBinding { RuntimeEntityBinding::Entity { entity, stable_id } }

fn spawn_camera(app: &mut App, follow: CameraFollow2D) -> Entity {
    app.world.spawn((
        Camera3D { projection: CameraProjection::Orthographic, clear_flags: CameraClearFlags::SolidColor,
            pixel_perfect_2d: Some(PixelPerfectCamera2D::default()), ..Camera3D::default() },
        follow, LocalTransform::from_translation(Vec3::Z * 10.0),
    )).id()
}

fn state(app: &App, entity: Entity) -> CameraFollowRuntimeState2D { *app.world.get::<CameraFollowRuntimeState2D>(entity).unwrap() }
fn local(app: &App, entity: Entity) -> LocalTransform { *app.world.get::<LocalTransform>(entity).unwrap() }

#[test]
fn camera_follow_polygon_holds_invalid_and_resumes_snap_after_zero_extent() {
    let mut app = app();
    let target = spawn_target(&mut app, 17, 4.0);
    app.world.get_mut::<LocalTransform>(target).unwrap().translation[1] = 2.0;
    let camera = spawn_camera(&mut app, CameraFollow2D { target: bind(target, 17), bounds_enabled: true,
        bounds_shape: CameraFollowBoundsShape::ConvexPolygon, bounds_vertices: vec![[0., 0.], [1., 1.]], ..Default::default() });
    app.world.get_mut::<Camera3D>(camera).unwrap().orthographic_size = 1.0;
    app.world.get_mut::<LocalTransform>(camera).unwrap().translation = [1., 1., 10.];
    app.world.resource_mut::<CameraFollowViewport2D>().target_size = [800, 400];
    apply_script_command(&mut app.world, camera, me_script::ScriptCameraFollowCommand::Snap);
    begin_play_camera_follow_2d(&mut app.world);
    assert_eq!(local(&app, camera).translation, [1., 1., 10.]);
    assert!(state(&app, camera).snap_requested);

    app.world.get_mut::<CameraFollow2D>(camera).unwrap().bounds_vertices = vec![[-6., 0.], [0., -6.], [6., 0.], [0., 6.]];
    app.world.resource_mut::<CameraFollowViewport2D>().target_size = [0, 400];
    app.tick_fixed_once();
    assert_eq!(local(&app, camera).translation, [1., 1., 10.]);
    assert!(state(&app, camera).snap_requested);

    app.world.resource_mut::<CameraFollowViewport2D>().target_size = [800, 400];
    app.tick(0.0);
    assert_eq!(local(&app, camera).translation, [2.5, 0.5, 10.]);
    assert!(!state(&app, camera).snap_requested);
    app.world.resource_mut::<CameraFollowViewport2D>().target_size = [1600, 400];
    app.tick(0.0);
    assert_eq!(local(&app, camera).translation, [2.5, 0.5, 10.]);
    app.tick_fixed_once();
    let [x, y, z] = local(&app, camera).translation;
    assert!((x - 1.).abs() < 1e-5 && y.abs() < 1e-5 && z == 10.);

    use me_script::ScriptCameraFollowCommand::Bounds;
    apply_script_command(&mut app.world, camera, Bounds(Some(([-8., -1.], [12., 3.]))));
    apply_script_command(&mut app.world, camera, Bounds(None));
    let follow = app.world.get::<CameraFollow2D>(camera).unwrap();
    assert_eq!(follow.bounds_shape, CameraFollowBoundsShape::Rectangle);
    assert_eq!((follow.bounds_min, follow.bounds_max), ([-8., -1.], [12., 3.]));
    assert!(!follow.bounds_enabled && follow.bounds_vertices.len() == 4);
}

#[test]
fn camera_follow_same_frame_fixed_physics_post_switch_and_pause() {
    let mut app = app();
    let left = spawn_target(&mut app, 11, 2.0);
    let right = spawn_target(&mut app, 22, -6.0);
    let follow = CameraFollow2D {
        target: bind(left, 11), dead_zone: [2.0, 1.0], damping: [0.1; 2], teleport_distance: 8.0,
        bounds_enabled: true, bounds_min: [-8.0, -4.0], bounds_max: [12.0, 4.0], ..Default::default()
    };
    let smooth = spawn_camera(&mut app, follow.clone());
    let snap = spawn_camera(&mut app, follow);
    app.add_systems(Stage::FixedUpdate, (move |time: Res<Time>, mut local: Query<&mut LocalTransform>| {
        if time.frame_count == 1 { local.get_mut(left).unwrap().translation[0] = 15.0; }
    }).in_set(PhysicsFixedUpdate));
    app.add_systems(Stage::ScriptUpdate, move |world: &mut World| {
        use me_script::ScriptCameraFollowCommand::Target;
        if world.resource::<Time>().frame_count == 2 {
            for (camera, mode) in [(smooth, FollowTransitionMode::Smooth), (snap, FollowTransitionMode::Snap)] {
                apply_script_command(world, camera, Target { binding: Some((right, 22)), mode: Some(mode) });
            }
        }
    });

    app.tick_edit_only();
    assert!(app.world.get::<CameraFollowRuntimeState2D>(smooth).is_none());
    begin_play_camera_follow_2d(&mut app.world);
    assert_eq!(app.world.get::<WorldTransform>(smooth).unwrap().translation().x, 2.0);
    app.tick_fixed_once();
    assert_eq!(local(&app, smooth).translation[0], 7.0);
    app.tick_fixed_once();
    assert_eq!(local(&app, smooth).translation[0], 7.0);
    assert_eq!(local(&app, snap).translation[0], -3.0);
    assert_eq!(app.world.get::<WorldTransform>(snap).unwrap().translation().x, -3.0);
    assert_eq!(app.world.get::<CameraFollow2D>(snap).unwrap().on_target_changed, FollowTransitionMode::Smooth);

    for _ in 0..3 { app.tick_edit_only(); }
    assert_eq!(local(&app, smooth).translation[0], 7.0);
    app.tick_fixed_once();
    assert!((state(&app, smooth).continuous_center_xy[0] - 5.15778).abs() < 1e-5);
    end_play_camera_follow_2d(&mut app.world);
    app.tick_fixed_once();
    assert!(app.world.get::<CameraFollowRuntimeState2D>(smooth).is_none());
}

#[test]
fn camera_follow_live_parent_inverse_preserves_local_z_rotation_and_scale() {
    let mut app = app();
    let target_parent = spawn_target(&mut app, 9, 12.0);
    let target = spawn_target(&mut app, 10, 3.0);
    app.world.entity_mut(target).insert((ParentEntity(target_parent), WorldTransform::default()));
    let camera_parent = app.world.spawn(LocalTransform::from_trs(Vec3::new(3.0, -2.0, 5.0), Quat::from_rotation_y(0.4), Vec3::new(2.0, 3.0, 4.0))).id();
    let camera = spawn_camera(&mut app, CameraFollow2D { target: bind(target, 10), ..Default::default() });
    let original = LocalTransform::from_trs(Vec3::new(0.0, 0.0, 7.0), Quat::from_rotation_z(0.2), Vec3::splat(2.0));
    app.world.entity_mut(camera).insert((ParentEntity(camera_parent), original));
    begin_play_camera_follow_2d(&mut app.world);
    let solved = local(&app, camera);
    assert_eq!((solved.translation[2], solved.rotation, solved.scale), (original.translation[2], original.rotation, original.scale));
    assert_eq!(state(&app, camera).continuous_center_xy, [15.0, 0.0]);
    assert!((app.world.get::<WorldTransform>(camera).unwrap().translation().x - 15.0).abs() < 1e-5);

    app.world.get_mut::<LocalTransform>(camera_parent).unwrap().translation[0] += 4.0;
    app.tick(0.0);
    assert!((state(&app, camera).continuous_center_xy[0] - 19.0).abs() < 1e-5);
    assert_eq!(local(&app, camera), solved);
    app.world.get_mut::<LocalTransform>(camera_parent).unwrap().scale[0] = 0.0;
    app.tick_fixed_once();
    assert!(state(&app, camera).warned_parent);
    assert_eq!(local(&app, camera), solved);
}

#[test]
fn camera_follow_parent_camera_precedes_child_without_authored_order() {
    let mut app = app();
    let parent_target = spawn_target(&mut app, 41, 4.0);
    let child_target = spawn_target(&mut app, 42, 8.0);
    let child = spawn_camera(&mut app, CameraFollow2D { target: bind(child_target, 42), damping: [0.0; 2], ..Default::default() });
    let parent = spawn_camera(&mut app, CameraFollow2D { target: bind(parent_target, 41), damping: [0.0; 2], ..Default::default() });
    app.world.entity_mut(child).insert(ParentEntity(parent));
    begin_play_camera_follow_2d(&mut app.world);
    assert_eq!(local(&app, child).translation[0], 4.0);

    app.world.get_mut::<LocalTransform>(parent_target).unwrap().translation[0] = 6.0;
    app.tick_fixed_once();
    assert_eq!(local(&app, child).translation[0], 2.0);
    assert_eq!(app.world.get::<WorldTransform>(child).unwrap().translation().x, 8.0);
}

#[test]
fn camera_follow_inactive_missing_and_stable_recovery() {
    let mut app = app();
    let parent = spawn_target(&mut app, 41, 0.0);
    let target = spawn_target(&mut app, 42, 0.0);
    app.world.entity_mut(target).insert(ParentEntity(parent));
    let camera = spawn_camera(&mut app, CameraFollow2D { target: bind(target, 42), damping: [0.1; 2], teleport_distance: 8.0, ..Default::default() });
    let explicit_missing = spawn_camera(&mut app, CameraFollow2D { target: RuntimeEntityBinding::Missing(42), ..Default::default() });
    begin_play_camera_follow_2d(&mut app.world);
    app.world.get_mut::<LocalTransform>(target).unwrap().translation[0] = 2.0;
    app.tick_fixed_once();
    let before = local(&app, camera);
    assert!(before.translation[0] > 0.0);
    app.world.entity_mut(parent).insert(SceneActive(false));
    for _ in 0..3 { app.tick_fixed_once(); }
    assert_eq!(local(&app, camera), before);
    assert_eq!(state(&app, camera).warned_missing, None);

    app.world.entity_mut(parent).insert(SceneActive(true));
    app.tick_fixed_once();
    assert!(local(&app, camera).translation[0] > before.translation[0]);
    assert!(app.world.despawn(target));
    let before = local(&app, camera);
    app.tick_fixed_once();
    assert_eq!(app.world.get::<CameraFollow2D>(camera).unwrap().target, RuntimeEntityBinding::Missing(42));
    assert_eq!(state(&app, camera).warned_missing, Some(42));
    assert_eq!(local(&app, camera), before);

    app.world.get_mut::<CameraFollow2D>(camera).unwrap().enabled = false;
    let restored = spawn_target(&mut app, 42, 2.1);
    app.tick_fixed_once();
    assert_eq!(local(&app, camera), before);
    assert_eq!(app.world.get::<CameraFollow2D>(camera).unwrap().target, RuntimeEntityBinding::Missing(42));
    app.world.get_mut::<CameraFollow2D>(camera).unwrap().enabled = true;
    app.tick_fixed_once();
    assert_eq!(app.world.get::<CameraFollow2D>(camera).unwrap().target, bind(restored, 42));
    assert_eq!(app.world.get::<CameraFollow2D>(explicit_missing).unwrap().target, RuntimeEntityBinding::Missing(42));
    assert_eq!(state(&app, camera).warned_missing, None);
    assert!(local(&app, camera).translation[0] > before.translation[0]);

    app.world.get_mut::<LocalTransform>(restored).unwrap().translation[0] = f32::NAN;
    let before = local(&app, camera);
    app.tick_fixed_once();
    assert_eq!(local(&app, camera), before);
}

#[test]
fn camera_follow_render_extraction_minimized_and_fractional_bounds() {
    let mut app = app();
    app.add_plugin(RenderPlugin);
    let target = spawn_target(&mut app, 17, -100.0);
    let camera = spawn_camera(&mut app, CameraFollow2D { target: bind(target, 17), bounds_enabled: true,
        bounds_min: [0.01, -1.0], bounds_max: [20.02, 3.0], teleport_distance: 8.0, ..Default::default() });
    app.world.resource_mut::<CameraFollowViewport2D>().target_size = [0, 0];
    begin_play_camera_follow_2d(&mut app.world);
    assert_eq!(local(&app, camera).translation, [0.0, 0.0, 10.0]);
    assert!(state(&app, camera).snap_requested);

    app.world.resource_mut::<CameraFollowViewport2D>().target_size = [1024, 768];
    app.tick(0.0);
    let scene = app.world.resource::<ExtractedScene>();
    assert_eq!(scene.camera.position.to_array(), [5.01, 1.0, 10.0]);
    assert_eq!(scene.pixel_perfect_world_frame(4096).unwrap()[0].x, 1.0 / 32.0);
    assert_eq!(scene.frame_camera([1024, 768], 4096).unwrap().position.x, 5.03125);
    assert_eq!(local(&app, camera).translation[0], 5.01);

    app.world.get_mut::<LocalTransform>(target).unwrap().translation[0] = 100.0;
    app.tick(0.0);
    let scene = app.world.resource::<ExtractedScene>();
    assert_eq!(local(&app, camera).translation[0], 15.02);
    assert_eq!(scene.pixel_perfect_world_frame(4096).unwrap()[0].x, 10.0);
    assert_eq!(scene.frame_camera([1280, 720], 4096).unwrap().position.x, 15.0);

    app.world.entity_mut(target).insert(SceneActive(false));
    app.world.get_mut::<Camera3D>(camera).unwrap().pixel_perfect_2d = None;
    app.tick(0.0);
    assert!((local(&app, camera).translation[0] - (20.02 - 5.0 * 1024.0 / 768.0)).abs() < 1e-5);
    assert_eq!(local(&app, camera).translation[1], 1.0);
}

#[test]
fn camera_follow_perspective_and_unattached_camera_keep_author_pose() {
    let mut app = app();
    let target = spawn_target(&mut app, 17, 8.0);
    let camera = spawn_camera(&mut app, CameraFollow2D { target: bind(target, 17), ..Default::default() });
    let previous = local(&app, camera);
    app.world.get_mut::<Camera3D>(camera).unwrap().projection = CameraProjection::Perspective;
    let legacy = app.world.spawn((LocalTransform::from_translation(Vec3::X), Camera3D::default(), WorldTransform::default())).id();
    begin_play_camera_follow_2d(&mut app.world);
    app.tick_fixed_once();
    assert_eq!(local(&app, camera), previous);
    assert!(state(&app, camera).warned_perspective);
    assert!(app.world.get::<CameraFollowRuntimeState2D>(legacy).is_none());
    app.world.get_mut::<Camera3D>(camera).unwrap().projection = CameraProjection::Orthographic;
    app.tick_fixed_once();
    assert_eq!(local(&app, camera).translation[0], 8.0);
    assert!(!state(&app, camera).warned_perspective);
}

#[test]
fn camera_follow_quickjs_commit_rollback_and_same_frame_requests() {
    use crate::{SceneName, SceneScriptHost};
    use me_script::{LoadedScriptModule, ScriptComponents, ScriptHost, ScriptPlugin, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader};

    struct Source;
    impl ScriptSourceLoader for Source {
        fn load(&self, _: Option<me_base::AssetGuid>, rel_path: &str) -> Result<LoadedScriptModule, me_script::ScriptError> {
            Ok(LoadedScriptModule {
                module_specifier: rel_path.into(), source_map_v3: None, content_blake3: [1; 32],
                executable_js: r#"
                    export default {
                        onEnable(ctx) {
                            ctx.setCameraFollowTarget(ctx.findEntityByName("A"));
                            ME.setCameraFollowOffset(ctx.entity, [1, 0]);
                            ctx.setCameraFollowBounds({ min: [100, 100], max: [-100, -100] });
                        },
                        onStart(ctx) { ctx.snapCameraFollow(); },
                        onFixedUpdate(ctx) {
                            if (ctx.time.frame === 1) ctx.setPosition(ctx.findEntityByName("A"), [15, 0, 0]);
                        },
                        onUpdate(ctx) {
                            const b = ctx.findEntityByName("B");
                            if (ctx.time.frame === 1) ME.setCameraFollowTarget(ctx.entity, b, "smooth");
                            if (ctx.time.frame === 2) {
                                ctx.setCameraFollowOffset(ctx.entity, [2, 0]);
                                ME.setCameraFollowBounds(ctx.entity, [-20, -20, 20, 20]);
                                ctx.snapCameraFollow();
                            }
                            if (ctx.time.frame === 3) {
                                ctx.setCameraFollowTarget(ctx.entity, null);
                                ME.snapCameraFollow(ctx.entity);
                                ctx.setCameraFollowBounds(null);
                            }
                        },
                        onCanvasClick(ctx) {
                            ctx.setCameraFollowTarget(ctx.findEntityByName("B"), "snap");
                            ctx.setCameraFollowOffset([99, 99]);
                            ctx.setPosition([100, 100, 100]);
                            try { ME.setCameraFollowBounds(ctx.entity, [NaN, 0, 1, 2]); }
                            catch (err) { if (!(err instanceof RangeError)) throw err; }
                        }
                    };
                "#.into(),
            })
        }
    }

    let mut app = app();
    app.add_plugin(ScriptPlugin);
    let a = spawn_target(&mut app, 17, 2.0);
    let b = spawn_target(&mut app, 23, -6.0);
    app.world.entity_mut(a).insert(SceneName("A".into()));
    app.world.entity_mut(b).insert(SceneName("B".into()));
    let camera = spawn_camera(&mut app, CameraFollow2D { damping: [0.1; 2], teleport_distance: 8.0, ..Default::default() });
    app.world.entity_mut(camera).insert(ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/follow.js".into(), ..Default::default() }], 2));

    let mut options = ScriptSessionOptions::editor(env!("CARGO_MANIFEST_DIR"), None).with_adapter(SceneScriptHost);
    options.loader = Some(std::sync::Arc::new(Source));
    me_script::begin_play_session(&mut app.world, options).unwrap();
    let startup_logs = app.world.get_non_send_mut::<ScriptHost>().unwrap().drain_logs();
    assert!(startup_logs.iter().all(|log| log.fault_kind.is_none()), "{startup_logs:?}");
    begin_play_camera_follow_2d(&mut app.world);
    assert_eq!(local(&app, camera).translation[0], 3.0);
    let follow = app.world.get::<CameraFollow2D>(camera).unwrap();
    assert_eq!((follow.target, follow.bounds_min, follow.bounds_max), (bind(a, 17), [-100.0; 2], [100.0; 2]));

    app.tick_fixed_once();
    assert_eq!(local(&app, camera).translation[0], 16.0);
    assert_eq!(app.world.get::<CameraFollow2D>(camera).unwrap().target, bind(b, 23));
    app.tick_fixed_once();
    assert_eq!(local(&app, camera).translation[0], -4.0);
    assert_eq!(app.world.get::<WorldTransform>(camera).unwrap().translation().x, -4.0);
    app.tick_fixed_once();
    let before = app.world.get::<CameraFollow2D>(camera).unwrap().clone();
    assert_eq!(before.target, RuntimeEntityBinding::Unassigned);
    assert!(!before.bounds_enabled && !state(&app, camera).snap_requested);
    let pose = local(&app, camera);
    assert!(app.world.get_non_send_mut::<ScriptHost>().unwrap().drain_logs().iter().all(|log| log.fault_kind.is_none()));

    let _ = me_script::dispatch_canvas_click(&mut app.world, camera, 1, None);
    assert_eq!(*app.world.get::<CameraFollow2D>(camera).unwrap(), before);
    assert_eq!(local(&app, camera), pose);
    let logs = app.world.get_non_send_mut::<ScriptHost>().unwrap().drain_logs();
    assert!(logs.iter().any(|log| log.fault_kind.is_some() && log.formatted_message().contains("setCameraFollowBounds")), "{logs:?}");
}
