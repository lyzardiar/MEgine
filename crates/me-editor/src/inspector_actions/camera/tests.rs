use super::*;
use crate::{color_picker, control_actions::handle_unity_command, inspector_actions::apply_inspector_slider};
use me_ecs::{LocalTransform, SceneRecordId};
use me_render::{CameraClearFlags, CameraStack2D, VirtualCameraRig2D};
use me_scene::{CameraTargetTexture, PrefabInstanceNode, TransactionLog};

fn fixture(camera: Camera3D) -> (EditorState, App, Entity) {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let entity = app.world.spawn((SceneRecordId(916), LocalTransform::IDENTITY, camera)).id();
    state.select_entity(Some(entity), &app);
    (state, app, entity)
}

fn history(app: &App) -> usize { app.world.resource::<TransactionLog>().undo_len() }
fn command(state: &mut EditorState, app: &mut App, name: &str) {
    assert!(handle_unity_command(name, state, app, None), "{name}");
}
fn read(app: &App, owner: Entity) -> Camera3D { *app.world.get::<Camera3D>(owner).unwrap() }

#[test]
fn camera_inspector_locked_owner_active_projection_and_clear_have_independent_history() {
    let camera = Camera3D::default();
    let (mut state, mut app, owner) = fixture(camera);
    let other = app.world.spawn((LocalTransform::IDENTITY, camera)).id();
    let target = CameraTargetTexture { target_path: "assets/A.rendertexture.ron".into(), ..Default::default() };
    app.world.entity_mut(owner).insert(target.clone());
    state.select_entity(Some(other), &app);
    state.inspector_locked = true;
    state.locked_entity = Some(owner);
    let count = history(&app);
    command(&mut state, &mut app, "CamActiveToggle");
    command(&mut state, &mut app, "CamProjPickBtn");
    command(&mut state, &mut app, "CanvasPick_CamProjPickBtn_1");
    command(&mut state, &mut app, "CamClearFlagsPickBtn");
    command(&mut state, &mut app, "CanvasPick_CamClearFlagsPickBtn_1");
    command(&mut state, &mut app, "OpenColor_Camera");
    let color = [0.1, 0.2, 0.3, 0.4];
    color_picker::apply_color(&mut app, &mut state, color);
    let expected = Camera3D { active: false, projection: CameraProjection::Orthographic,
        clear_flags: CameraClearFlags::SolidColor, clear_color: color, ..camera };
    assert_eq!(read(&app, owner), expected);
    assert_eq!(history(&app), count + 4);
    assert_eq!(read(&app, other), camera);
    for _ in 0..4 { state.undo(&mut app).unwrap(); }
    assert_eq!(read(&app, owner), camera);
    for _ in 0..4 { state.redo(&mut app).unwrap(); }
    assert_eq!(read(&app, owner), expected);
    assert_eq!(app.world.get::<CameraTargetTexture>(owner), Some(&target));
    state.locked_entity = Some(other);
    color_picker::apply_color(&mut app, &mut state, [1.0; 4]);
    assert_eq!(read(&app, other), camera);
    state.locked_entities.insert(other.to_bits());
    command(&mut state, &mut app, "CamActiveToggle");
    command(&mut state, &mut app, "CanvasPick_CamProjPickBtn_1");
    assert!(apply_inspector_slider("Slider_CamFar", 0.9, &mut state, &mut app));
    assert_eq!(history(&app), count + 4);
    assert_eq!(read(&app, other), camera);
}

#[test]
fn camera_inspector_drag_previews_coalesce_restore_and_cancel() {
    let original = Camera3D::default();
    let (mut state, mut app, owner) = fixture(original);
    let count = history(&app);
    state.scene_dirty = false;
    for (i, id) in ["Slider_CamFov", "Slider_CamNear", "Slider_CamFar"].into_iter().enumerate() {
        prefab_input::begin(&mut state, &mut app);
        for t in [0.1, 0.75, 1.0] {
            assert!(apply_inspector_slider(id, t, &mut state, &mut app));
            assert_eq!(history(&app), count + i);
        }
        if i == 0 { assert!(!state.scene_dirty); }
        assert!(color_picker::finish_input_color_drag(&mut app, &mut state, true));
    }
    let end = Camera3D { fov_y_degrees: 120.0, near: 5.0, far: 2000.0, ..original };
    assert_eq!(read(&app, owner), end);
    assert_eq!(history(&app), count + 3);
    assert!(state.scene_dirty);
    for _ in 0..3 { state.undo(&mut app).unwrap(); }
    assert_eq!(read(&app, owner), original);
    for _ in 0..3 { state.redo(&mut app).unwrap(); }
    assert_eq!(read(&app, owner), end);
    assert!(apply_inspector_slider("Slider_CamFar", f32::NAN, &mut state, &mut app));
    command(&mut state, &mut app, "OpenColor_Camera");
    for apply in [false, true] {
        prefab_input::begin(&mut state, &mut app);
        color_picker::apply_color(&mut app, &mut state, [0.6; 4]);
        color_picker::apply_color(&mut app, &mut state, [0.9; 4]);
        assert_eq!(read(&app, owner).clear_color, [0.9; 4]);
        assert!(color_picker::finish_input_color_drag(&mut app, &mut state, apply));
        if !apply { assert_eq!(read(&app, owner), end); }
    }
    assert_eq!(history(&app), count + 4);
    state.undo(&mut app).unwrap();
    assert_eq!(read(&app, owner), end);
    prefab_input::begin(&mut state, &mut app);
    apply_inspector_slider("Slider_CamFar", 0.25, &mut state, &mut app);
    app.world.get_mut::<Camera3D>(owner).unwrap().near = 0.2;
    assert!(prefab_input::finish(&mut app, &mut state, false));
    assert_eq!(read(&app, owner), Camera3D { near: 0.2, ..end });
    assert_eq!(history(&app), count + 3);
}

#[test]
fn camera_clip_sliders_keep_the_other_plane_fixed_through_preview_cancel_and_undo() {
    for (id, t, near, far, expected) in [
        ("Slider_CamFar", 0.0, 30.0, 100.0, (30.0, 30.01)),
        ("Slider_CamNear", 1.0, 0.1, 1.0, (0.99, 1.0)),
        ("Slider_CamFar", 0.0, 1e7, 2e7, (1e7, 1e7_f32.next_up())),
    ] {
        let original = Camera3D { near, far, ..Default::default() };
        let (mut state, mut app, owner) = fixture(original);
        let count = history(&app);
        for apply in [false, true] {
            prefab_input::begin(&mut state, &mut app);
            assert!(apply_inspector_slider(id, t, &mut state, &mut app));
            let camera = read(&app, owner);
            assert_eq!((camera.near, camera.far), expected);
            assert!(prefab_input::finish(&mut app, &mut state, apply));
            assert_eq!(history(&app), count + usize::from(apply));
            if apply {
                assert_eq!(read(&app, owner), camera);
                state.undo(&mut app).unwrap();
            }
            assert_eq!(read(&app, owner), original);
        }
    }
}

#[test]
fn camera_inspector_pixel_settings_survive_toggle_and_virtual_rig_stays_orthographic() {
    let settings = PixelPerfectCamera2D { reference_resolution: [832, 468], assets_pixels_per_unit: 64 };
    let camera = Camera3D { projection: CameraProjection::Orthographic, pixel_perfect_2d: Some(settings), ..Default::default() };
    let (mut state, mut app, owner) = fixture(camera);
    let count = history(&app);
    command(&mut state, &mut app, "CamPixelPerfectToggle");
    assert_eq!(read(&app, owner).pixel_perfect_2d, None);
    command(&mut state, &mut app, "CamPixelPerfectToggle");
    assert_eq!(read(&app, owner), camera);
    state.undo(&mut app).unwrap();
    assert_eq!(read(&app, owner).pixel_perfect_2d, None);
    state.redo(&mut app).unwrap();
    assert_eq!(read(&app, owner), camera);
    app.world.entity_mut(owner).insert((CameraStack2D::default(), VirtualCameraRig2D::default()));
    command(&mut state, &mut app, "CamProjPickBtn");
    command(&mut state, &mut app, "CanvasPick_CamProjPickBtn_0");
    assert_eq!(read(&app, owner), camera);
    assert_eq!(history(&app), count + 2);
    let candidate = app.world.spawn((LocalTransform::IDENTITY, VirtualCamera2D::default())).id();
    state.select_entity(Some(candidate), &app);
    command(&mut state, &mut app, "CamActiveToggle");
    assert!(app.world.get::<Camera3D>(candidate).is_none());
    assert_eq!(history(&app), count + 2);
}

#[test]
fn camera_inspector_prefab_drag_creates_one_independent_override() {
    let (mut state, mut app, owner) = fixture(Camera3D::default());
    let scene = me_scene::capture_scene_document(&mut app.world, "Camera");
    let source = scene.entities.into_iter().find(|row| row.stable_id == 916).unwrap();
    let prefab = me_scene::PrefabAsset { schema_version: me_scene::SCENE_SCHEMA_VERSION, name: "Camera".into(), entities: vec![source] };
    let source_ref = me_scene::PrefabSourceRef { guid: None, path: "assets/Camera.prefab.ron".into() };
    let linked = me_scene::instantiate_linked_prefab(&mut app.world, &prefab, source_ref, me_base::Vec3::ZERO).unwrap()[0];
    state.select_entity(Some(linked), &app);
    let count = history(&app);
    prefab_input::begin(&mut state, &mut app);
    for t in [0.25, 0.75] { apply_inspector_slider("Slider_CamFov", t, &mut state, &mut app); }
    assert!(prefab_input::finish(&mut app, &mut state, true));
    assert_eq!(history(&app), count + 1);
    let fields = |app: &App| app.world.get::<PrefabInstanceNode>(linked).unwrap().overridden_fields.clone();
    assert_eq!(fields(&app).into_iter().collect::<Vec<_>>(), ["camera.fov_y_degrees"]);
    assert_eq!(read(&app, linked).fov_y_degrees, 95.0);
    assert_eq!(read(&app, owner), Camera3D::default());
    state.undo(&mut app).unwrap();
    assert!(fields(&app).is_empty());
    assert_eq!(read(&app, linked), Camera3D::default());
    state.redo(&mut app).unwrap();
    assert_eq!(read(&app, linked).fov_y_degrees, 95.0);
    super::super::fields::set(&mut state, &mut app, "Slider_CamNear_Val", 30.0, false);
    prefab_input::begin(&mut state, &mut app);
    apply_inspector_slider("Slider_CamFar", 0.0, &mut state, &mut app);
    assert!(prefab_input::finish(&mut app, &mut state, true));
    assert_eq!(read(&app, linked).far, 30.01);
    assert_eq!(read(&app, linked).near, 30.0);
    assert!(fields(&app).contains("camera.far"));
    state.undo(&mut app).unwrap();
    assert_eq!(read(&app, linked).far, Camera3D::default().far);
    assert!(!fields(&app).contains("camera.far"));
}

#[test]
fn camera_inspector_numeric_and_picker_drafts_do_not_follow_selection() {
    let original = Camera3D { projection: CameraProjection::Orthographic, ..Default::default() };
    let (mut state, mut app, a) = fixture(original);
    let b = app.world.spawn((LocalTransform::IDENTITY, original)).id();
    let count = history(&app);
    command(&mut state, &mut app, "CanvasEdit_CamOrthoSize");
    state.numeric_draft = "7.5".into();
    crate::inspector_2d_actions::commit_field(&mut state, &mut app);
    assert_eq!(read(&app, a).orthographic_size, 7.5);
    state.undo(&mut app).unwrap();
    assert_eq!(read(&app, a), original);
    command(&mut state, &mut app, "CanvasEdit_CamOrthoSize");
    state.numeric_draft = "12".into();
    state.inspector_locked = true;
    state.locked_entity = Some(b);
    crate::inspector_2d_actions::commit_field(&mut state, &mut app);
    command(&mut state, &mut app, "CamClearFlagsPickBtn");
    state.locked_entity = Some(a);
    command(&mut state, &mut app, "CanvasPick_CamClearFlagsPickBtn_1");
    assert_eq!(history(&app), count);
    assert_eq!(read(&app, a), original);
    assert_eq!(read(&app, b), original);

    prefab_input::begin(&mut state, &mut app);
    apply_inspector_slider("Slider_CamNear", 0.35, &mut state, &mut app);
    state.locked_entity = Some(b);
    apply_inspector_slider("Slider_CamNear", 0.75, &mut state, &mut app);
    assert!(prefab_input::finish(&mut app, &mut state, true));
    assert_eq!(read(&app, a), original);
    assert_eq!(read(&app, b), original);
    assert_eq!(history(&app), count);
}

#[test]
fn camera_orthographic_size_clamps_to_supported_range_and_undoes() {
    let original = Camera3D { projection: CameraProjection::Orthographic, orthographic_size: 3.0, ..Default::default() };
    let (mut state, mut app, owner) = fixture(original);
    let count = history(&app);

    command(&mut state, &mut app, "CanvasEdit_CamOrthoSize");
    state.numeric_draft = "0".into();
    crate::inspector_2d_actions::commit_field(&mut state, &mut app);
    assert_eq!(read(&app, owner).orthographic_size, 0.01);
    assert_eq!(history(&app), count + 1);
    state.undo(&mut app).unwrap();
    assert_eq!(read(&app, owner), original);

    command(&mut state, &mut app, "CanvasEdit_CamOrthoSize");
    state.numeric_draft = "20000".into();
    crate::inspector_2d_actions::commit_field(&mut state, &mut app);
    assert_eq!(read(&app, owner).orthographic_size, 10000.0);
    assert_eq!(history(&app), count + 1);
    state.undo(&mut app).unwrap();
    assert_eq!(read(&app, owner), original);
}
