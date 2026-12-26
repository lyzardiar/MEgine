use super::*;
use me_base::{Quat, Vec2};
use me_physics::{BodyKind, Collider2D, ColliderShape2D, PhysicsPlugin, PhysicsSettings2D, PhysicsWorld2D, RigidBody2D, RigidBodyInterpolation2D as Mode, set_physics_settings_2d};

const H: f32 = 1.0 / 64.0;

struct Fixture { app: App, actor: Entity, child: Entity, independent: Entity, camera: Entity, child_camera: Entity }

fn camera(app: &mut App, target: Entity, stable_id: u64, offset: [f32; 2], damping: f32) -> Entity {
    app.world.spawn((Camera3D { projection: CameraProjection::Orthographic, ..Default::default() },
        LocalTransform::from_translation(Vec3::Z * 10.0),
        CameraFollow2D { target: RuntimeEntityBinding::Entity { entity: target, stable_id }, offset, damping: [damping; 2],
            dead_zone: [0.0; 2], teleport_distance: 8.0, snap_on_start: true, ..Default::default() })).id()
}

fn fixture(damping: f32, mode: Mode) -> Fixture {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin).add_plugin(CameraFollow2DPlugin);
    app.world.resource_mut::<Time>().fixed_dt = H;
    set_physics_settings_2d(&mut app.world, PhysicsSettings2D { gravity: [0.0; 2] });
    let start = Quat::from_rotation_z(170_f32.to_radians());
    let actor = app.world.spawn((SceneRecordId(41), LocalTransform::from_trs(Vec3::ZERO, start, Vec3::ONE),
        Collider2D { shape: ColliderShape2D::Ball { radius: 0.25 }, ..Default::default() },
        RigidBody2D { interpolation: Mode::Interpolate, linear_velocity: [128.0, 64.0], angular_velocity: 20_f32.to_radians() / H,
            angular_damping: 0.0, can_sleep: false, ..Default::default() })).id();
    let child = app.world.spawn((SceneRecordId(42), ParentEntity(actor), LocalTransform::from_translation(Vec3::new(1.0, 0.0, 3.0)), WorldTransform::IDENTITY)).id();
    let independent = app.world.spawn((ParentEntity(actor), LocalTransform::from_trs(start.inverse() * (Vec3::Y * 5.0), start.inverse(), Vec3::ONE),
        RigidBody2D { kind: BodyKind::KinematicPosition, interpolation: mode, linear_velocity: [256.0, 0.0], ..Default::default() })).id();
    let camera_id = camera(&mut app, actor, 41, [3.0, -2.0], damping);
    let child_camera = camera(&mut app, child, 42, [0.0; 2], 0.0);
    begin_play_camera_follow_2d(&mut app.world);
    // Match the shared physics trajectory's angular integration tolerance at the prescribed velocity.
    assert!(app.world.resource_mut::<PhysicsWorld2D>().set_body_additional_solver_iterations(actor, 60));
    Fixture { app, actor, child, independent, camera: camera_id, child_camera }
}

fn displayed(app: &App, entity: Entity) -> &WorldTransform { app.world.resource::<RuntimeDisplayTransforms>().get(entity).unwrap() }

fn expect_xy(actual: Vec3, expected: [f32; 2]) { assert!(actual.truncate().abs_diff_eq(Vec2::from_array(expected), 1e-4), "{actual:?} != {expected:?}"); }

fn expect_angle(transform: &WorldTransform, angle: f32) {
    let axis = transform.to_mat4().x_axis.truncate().truncate().normalize();
    assert!(axis.abs_diff_eq(Vec2::from_angle(angle.to_radians()), 0.01_f32.to_radians()), "{axis:?} != {angle}°");
}

#[test]
fn runtime_display_ri06_samples_rigidbody_boundaries_and_camera_centers() {
    for (damping, mode, centers, authority) in [
        (0.0, Mode::Interpolate, [[4.0, -1.5], [6.0, -0.5]], [[5.0, -1.0], [7.0, 0.0]]),
        (H / 2_f32.ln(), Mode::None, [[3.5, -1.75], [4.75, -1.125]], [[4.0, -1.5], [5.5, -0.75]]),
    ] {
        let Fixture { mut app, actor, child, independent, camera, child_camera } = fixture(damping, mode);
        expect_xy(displayed(&app, actor).translation(), [0.0, 0.0]);
        expect_xy(displayed(&app, camera).translation(), [3.0, -2.0]);
        assert_eq!(app.world.resource::<RuntimeDisplayTransforms>().alpha(), 0.0);
        app.tick(1.5 * H);
        let view = app.world.resource::<RuntimeDisplayTransforms>();
        assert_eq!(view.alpha(), 0.5);
        expect_xy(displayed(&app, child).translation(), [0.0, 0.5]);
        assert_eq!(displayed(&app, child).translation().z, 3.0);
        expect_xy(app.world.get::<WorldTransform>(child).unwrap().translation(), [2.0 + (-170_f32).to_radians().cos(), 1.0 + (-170_f32).to_radians().sin()]);
        expect_xy(displayed(&app, independent).translation(), [if mode == Mode::Interpolate { 2.0 } else { 4.0 }, 5.0]);
        expect_angle(displayed(&app, independent), 0.0);
        expect_angle(displayed(&app, actor), -180.0);
        expect_xy(displayed(&app, child_camera).translation(), [1.0 + 170_f32.to_radians().cos(), 0.5]);
        expect_xy(displayed(&app, camera).translation(), centers[0]);
        expect_xy(app.world.get::<WorldTransform>(camera).unwrap().translation(), authority[0]);
        app.tick(H);
        expect_xy(displayed(&app, camera).translation(), centers[1]);
        expect_xy(app.world.get::<WorldTransform>(camera).unwrap().translation(), authority[1]);
        let state = app.world.get::<CameraFollowRuntimeState2D>(camera).unwrap();
        expect_xy(Vec3::new(state.continuous_center_xy[0] as f32, state.continuous_center_xy[1] as f32, 0.0), authority[1]);
    }
}

#[test]
fn runtime_display_masks_pending_position_and_angle_until_fixed_commit() {
    let Fixture { mut app, actor, camera, .. } = fixture(0.0, Mode::Interpolate);
    app.tick(2.0 * H);
    *app.world.get_mut::<LocalTransform>(actor).unwrap() = LocalTransform::from_trs(Vec3::new(40.0, 20.0, 0.0), Quat::from_rotation_z(90_f32.to_radians()), Vec3::ONE);
    app.world.get_mut::<RigidBody2D>(actor).unwrap().lock_rotation = true;
    app.world.resource_mut::<PhysicsWorld2D>().set_body_velocity(actor, Vec2::ZERO);
    app.tick(H * 0.5);
    expect_xy(displayed(&app, actor).translation(), [3.0, 1.5]);
    expect_angle(displayed(&app, actor), -160.0);
    expect_xy(displayed(&app, camera).translation(), [6.0, -0.5]);
    assert_eq!(app.world.get::<CameraFollowRuntimeState2D>(camera).unwrap().continuous_center_xy, [7.0, 0.0]);
    app.tick(H * 0.5);
    expect_xy(displayed(&app, actor).translation(), [40.0, 20.0]);
    expect_angle(displayed(&app, actor), 90.0);
    expect_xy(displayed(&app, camera).translation(), [43.0, 18.0]);
}

#[test]
fn runtime_display_freezes_pause_steps_and_settles_before_resume() {
    let Fixture { mut app, actor, camera, .. } = fixture(0.0, Mode::Interpolate);
    app.tick(2.5 * H);
    let (before, center) = (*displayed(&app, actor), *displayed(&app, camera));
    expect_xy(before.translation(), [3.0, 1.5]);
    for _ in 0..3 {
        app.tick_edit_only();
        assert_eq!((*displayed(&app, actor), *displayed(&app, camera)), (before, center));
    }
    app.tick_fixed_once();
    let (step, center) = (*displayed(&app, actor), *displayed(&app, camera));
    expect_xy(step.translation(), [6.0, 3.0]);
    expect_xy(center.translation(), [9.0, 1.0]);
    app.tick_edit_only();
    assert_eq!((*displayed(&app, actor), *displayed(&app, camera)), (step, center));
    app.tick(H * 0.25);
    assert_eq!(app.world.resource::<RuntimeDisplayTransforms>().alpha(), 0.75);
    expect_xy(displayed(&app, actor).translation(), [6.0, 3.0]);
    expect_xy(displayed(&app, camera).translation(), [9.0, 1.0]);
    let sample = app.world.resource::<PhysicsWorld2D>().display_sample(actor).unwrap();
    assert_eq!(sample.previous, sample.current);
    end_play_camera_follow_2d(&mut app.world);
    app.tick_edit_only();
    assert!(!app.world.contains_resource::<RuntimeDisplayTransforms>());
    assert!(app.world.get::<CameraFollowRuntimeState2D>(camera).is_none());
    assert!(app.world.get::<CameraCenterHistory>(camera).is_none());
}

#[test]
fn runtime_display_discards_history_on_a_zero_step_mode_change() {
    let Fixture { mut app, actor, camera, .. } = fixture(0.0, Mode::Interpolate);
    app.tick(1.5 * H);
    expect_xy(displayed(&app, actor).translation(), [1.0, 0.5]);
    for mode in [Mode::None, Mode::Interpolate] {
        app.world.get_mut::<RigidBody2D>(actor).unwrap().interpolation = mode;
        app.tick(0.0);
        assert_eq!(app.world.resource::<Time>().fixed_steps_this_frame, 0);
        expect_xy(displayed(&app, actor).translation(), [2.0, 1.0]);
        expect_xy(displayed(&app, camera).translation(), [5.0, -1.0]);
    }
}

#[test]
fn runtime_display_follows_2d_components_without_freezing_3d_edit_refresh() {
    use me_render::{AuthoritativeScene, ExtractedScene, RenderPlugin};

    let mut app = App::new();
    app.add_plugin(RenderPlugin).add_plugin(PhysicsPlugin).add_plugin(CameraFollow2DPlugin);
    app.world.init_resource::<AuthoritativeScene>();
    app.world.resource_mut::<Time>().fixed_dt = H;
    set_physics_settings_2d(&mut app.world, PhysicsSettings2D { gravity: [0.0; 2] });
    let rig = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let camera = app.world.spawn((Camera3D::default(), ParentEntity(rig), LocalTransform::from_translation(Vec3::Z * 3.0), WorldTransform::IDENTITY)).id();
    app.add_systems(Stage::FixedUpdate, move |mut transforms: Query<&mut LocalTransform>| {
        transforms.get_mut(rig).unwrap().translation[2] += 1.0;
    });

    let check_camera = |app: &App, depth: f32, uses_display: bool| {
        let game = app.world.resource::<ExtractedScene>();
        let scene = AuthoritativeScene::get(&app.world);
        assert_eq!(app.world.contains_resource::<RuntimeDisplayTransforms>(), uses_display);
        assert_eq!(game.uses_runtime_display, uses_display);
        assert!(!scene.uses_runtime_display);
        for view in [game, scene] {
            assert_eq!(view.active_camera, Some(camera));
            assert_eq!(view.camera.position, Vec3::Z * depth);
        }
    };

    begin_play_camera_follow_2d_with_propagate(&mut app.world, false);
    app.tick_edit_only();
    check_camera(&app, 3.0, false);
    app.tick_fixed_once();
    assert_eq!(app.world.resource::<Time>().fixed_steps_this_frame, 1);
    check_camera(&app, 4.0, false);

    let step_time = *app.world.resource::<Time>();
    app.world.get_mut::<LocalTransform>(rig).unwrap().translation[2] = 4.0;
    app.tick_edit_only();
    check_camera(&app, 7.0, false);
    let after_edit = app.world.resource::<Time>();
    assert_eq!((after_edit.frame_count, after_edit.elapsed_seconds), (step_time.frame_count, step_time.elapsed_seconds));

    let body = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, RigidBody2D { interpolation: Mode::Interpolate, ..Default::default() })).id();
    app.tick(1.5 * H);
    check_camera(&app, 8.0, true);
    assert!(app.world.resource::<RuntimeDisplayTransforms>().get(body).is_some());

    app.world.entity_mut(body).remove::<RigidBody2D>();
    app.world.get_mut::<LocalTransform>(rig).unwrap().translation[2] = 6.0;
    app.tick_edit_only();
    check_camera(&app, 9.0, false);

    app.world.entity_mut(camera).insert(me_render::VirtualCameraRig2D::default());
    app.tick(0.0);
    check_camera(&app, 9.0, true);
    app.world.entity_mut(camera).remove::<me_render::VirtualCameraRig2D>();
    app.tick(0.0);
    check_camera(&app, 9.0, false);
}

#[test]
fn paused_display_releases_removed_virtual_rig_with_rigidbody_present() {
    use crate::virtual_camera_2d::VirtualCameraDiagnostics2D;
    use me_render::{CameraStack2D, CameraStackPlan2D, CameraStackTarget2D, ExtractedScene, RenderPlugin, ScreenCameraCandidate2D,
        VirtualCamera2D, VirtualCameraOutput2D, VirtualCameraRig2D};

    let mut app = App::new();
    app.add_plugin(RenderPlugin).add_plugin(PhysicsPlugin).add_plugin(CameraFollow2DPlugin);
    app.world.resource_mut::<Time>().fixed_dt = H;
    let body = app.world.spawn((SceneRecordId(1), LocalTransform::from_translation(Vec3::X * 16.0), WorldTransform::IDENTITY,
        RigidBody2D { kind: BodyKind::Fixed, ..Default::default() })).id();
    let follow = CameraFollow2D { target: RuntimeEntityBinding::Entity { entity: body, stable_id: 1 }, ..Default::default() };
    let candidate = app.world.spawn((SceneRecordId(2), LocalTransform::IDENTITY, WorldTransform::IDENTITY, VirtualCamera2D::default(), follow)).id();
    let camera = Camera3D { projection: CameraProjection::Orthographic, orthographic_size: 2.0, ..Default::default() };
    let rig = VirtualCameraRig2D { blend_ticks: 4, ..Default::default() };
    let base = app.world.spawn((SceneRecordId(3), LocalTransform::from_translation(Vec3::new(4.0, 0.0, 10.0)), WorldTransform::IDENTITY,
        camera, CameraStack2D::default(), rig)).id();
    begin_play_camera_follow_2d(&mut app.world);
    app.world.get_mut::<VirtualCameraRig2D>(base).unwrap().cameras[0] = RuntimeEntityBinding::Entity { entity: candidate, stable_id: 2 };
    app.tick_fixed_once();
    app.tick_fixed_once();

    let frame = |app: &App| {
        let scene = app.world.resource::<ExtractedScene>();
        assert!(scene.uses_runtime_display);
        let cameras = [ScreenCameraCandidate2D { entity: base, stable_id: Some(3), hierarchy_order: 0, hierarchy_active: true, target: Default::default(),
            camera: app.world.get::<Camera3D>(base), transform: Some(displayed(app, base)), follow: None, held_polygon_center: None,
            stack: app.world.get::<CameraStack2D>(base) }];
        let target = CameraStackTarget2D { size: [640, 360], max_texture_side: 4096, has_depth: true };
        let output = app.world.get_resource::<VirtualCameraOutput2D>().copied();
        CameraStackPlan2D::build_with_virtual(scene, &cameras, target, output).members()[0].frame.unwrap()
    };
    let blended = frame(&app);
    assert_eq!(blended.position, Vec3::new(7.0, 0.0, 10.0));
    let body_display = *displayed(&app, body);
    app.tick_edit_only();
    assert_eq!(frame(&app), blended);
    assert_eq!(app.world.resource::<VirtualCameraOutput2D>().elapsed_ticks, 1);

    app.world.entity_mut(base).remove::<VirtualCameraRig2D>();
    app.tick_edit_only();
    assert_eq!(frame(&app).position, Vec3::new(4.0, 0.0, 10.0));
    assert_eq!(*displayed(&app, body), body_display);
    assert!(!app.world.contains_resource::<VirtualCameraOutput2D>());
    assert!(!app.world.contains_resource::<VirtualCameraDiagnostics2D>());
}
