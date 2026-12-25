use super::*;
use me_render::{PixelPerfectCamera2D, VirtualCameraRig2D};
use me_scene::PrefabInstanceNode;

fn open_camera_menu(state: &mut EditorState, app: &mut App, owner: Entity) {
    state.select_entity(Some(owner), app);
    press(state, app, "CompMenu_Camera");
    assert_eq!(current_owner(state, app), Some(owner));
}

fn copy_camera(state: &mut EditorState, app: &mut App, source: Entity) {
    open_camera_menu(state, app, source);
    press(state, app, "CompCtx_Copy");
    state.close_menus();
}

fn paste_camera(state: &mut EditorState, app: &mut App, target: Entity) {
    open_camera_menu(state, app, target);
    press(state, app, "CompCtx_Paste");
    state.close_menus();
}

#[test]
fn clipboard_batch_validates_every_camera_role_before_pasting() {
    use crate::selection::Selection;
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let initial = Camera3D { active: true, projection: CameraProjection::Orthographic, ..Default::default() };
    let value = Camera3D { orthographic_size: 7.25, far: 257.0, ..initial };
    let free = app.world.spawn((LocalTransform::IDENTITY, initial)).id();
    let follow = app.world.spawn((LocalTransform::IDENTITY, initial, CameraFollow2D::default())).id();
    let rig = app.world.spawn((LocalTransform::IDENTITY, initial, VirtualCameraRig2D::default())).id();
    let base = app.world.spawn((LocalTransform::IDENTITY, initial, CameraStack2D::default())).id();
    let before = history(&app);
    for (other, invalid) in [
        (follow, Camera3D { projection: CameraProjection::Perspective, ..value }),
        (rig, Camera3D { projection: CameraProjection::Perspective, ..value }),
        (base, Camera3D { near: 8.0, far: 3.0, ..value }),
        (base, Camera3D { orthographic_size: 0.0, ..value }),
        (base, Camera3D { active: false, ..value }),
    ] {
        let source = app.world.spawn((LocalTransform::IDENTITY, invalid)).id();
        copy_camera(&mut state, &mut app, source);
        state.select_entities(Selection::group(vec![free, other]), &app);
        state.scene_dirty = false;
        command(&mut state, &mut app, CompKind::Camera, "CompCtx_Paste");
        assert_eq!(history(&app), before, "{invalid:?}");
        assert!(!state.scene_dirty);
        for e in [free, other] { assert_eq!(app.world.get::<Camera3D>(e), Some(&initial)); }
    }
    let source = app.world.spawn((LocalTransform::IDENTITY, value)).id();
    copy_camera(&mut state, &mut app, source);
    let group = [free, follow, rig, base];
    state.select_entities(Selection::group(group.to_vec()), &app);
    state.locked_entities.insert(base.to_bits());
    command(&mut state, &mut app, CompKind::Camera, "CompCtx_Paste");
    state.locked_entities.clear();
    assert_eq!(history(&app), before);
    for _ in 0..2 { command(&mut state, &mut app, CompKind::Camera, "CompCtx_Paste"); }
    assert_eq!(history(&app), before + 1);
    for e in group { assert_eq!(app.world.get::<Camera3D>(e), Some(&value)); }
    state.undo(&mut app).unwrap();
    for e in group { assert_eq!(app.world.get::<Camera3D>(e), Some(&initial)); }
    state.redo(&mut app).unwrap();
    for e in group { assert_eq!(app.world.get::<Camera3D>(e), Some(&value)); }
}

#[test]
fn audit_route_camera_paste_values_preserves_2d_roles_and_rejects_conflicts() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let original = Camera3D {
        projection: CameraProjection::Orthographic,
        orthographic_size: 4.25,
        far: 128.0,
        ..Default::default()
    };
    let pasted = Camera3D {
        orthographic_size: 8.5,
        far: 256.0,
        ..original
    };
    let perspective = Camera3D { projection: CameraProjection::Perspective, ..pasted };
    let inactive = Camera3D { active: false, ..pasted };
    let pixel_perfect = Camera3D {
        pixel_perfect_2d: Some(PixelPerfectCamera2D {
            reference_resolution: [960, 540],
            assets_pixels_per_unit: 48,
        }),
        ..pasted
    };
    let source = app.world.spawn((LocalTransform::IDENTITY, pasted)).id();
    let perspective_source = app.world.spawn((LocalTransform::IDENTITY, perspective)).id();
    let inactive_source = app.world.spawn((LocalTransform::IDENTITY, inactive)).id();
    let pixel_source = app.world.spawn((LocalTransform::IDENTITY, pixel_perfect)).id();
    let target = app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(44401))).id();
    let follow_data = CameraFollow2D {
        target: RuntimeEntityBinding::Entity { entity: target, stable_id: 44401 },
        offset: [2.0, -3.0],
        ..Default::default()
    };
    let follow = app.world.spawn((LocalTransform::IDENTITY, original, follow_data.clone())).id();
    let rig_data = VirtualCameraRig2D { blend_ticks: 21, ..Default::default() };
    let rig = app.world.spawn((LocalTransform::IDENTITY, original, rig_data)).id();
    let overlay = app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(44402), original)).id();
    let stack = CameraStack2D {
        base_layer_mask: 17,
        overlays: vec![
            CameraStackOverlay2D { camera: RuntimeEntityBinding::Missing(44403), layer_mask: 3 },
            CameraStackOverlay2D {
                camera: RuntimeEntityBinding::Entity { entity: overlay, stable_id: 44402 },
                layer_mask: 9,
            },
        ],
        ..Default::default()
    };
    let base = app.world.spawn((LocalTransform::IDENTITY, original, stack.clone())).id();
    let check_routes = |app: &App| {
        assert_eq!(app.world.get::<CameraFollow2D>(follow), Some(&follow_data));
        assert_eq!(app.world.get::<VirtualCameraRig2D>(rig), Some(&rig_data));
        assert_eq!(app.world.get::<CameraStack2D>(base), Some(&stack));
        assert!(app.world.get::<CameraStack2D>(overlay).is_none());
    };
    let destinations = [follow, rig, base, overlay];
    let initial = history(&app);

    for (source, owners) in [
        (perspective_source, destinations.as_slice()),
        (inactive_source, &destinations[3..]),
        (pixel_source, &destinations[3..]),
    ] {
        copy_camera(&mut state, &mut app, source);
        for &owner in owners {
            state.scene_dirty = false;
            let messages = state.console_logs.len();
            paste_camera(&mut state, &mut app, owner);
            assert_eq!(state.console_logs.len(), messages + 1);
            let warning = state.console_logs.back().unwrap();
            assert_eq!(warning.level, "WARN");
            assert!(warning.message.contains("conflict"));
            assert_eq!(state.status_message, warning.message);
            assert_eq!(history(&app), initial);
            assert!(!state.scene_dirty);
            assert_eq!(app.world.get::<Camera3D>(owner), Some(&original));
            check_routes(&app);
        }
    }

    for owner in destinations {
        let before = history(&app);
        copy_camera(&mut state, &mut app, source);
        state.scene_dirty = false;
        paste_camera(&mut state, &mut app, owner);
        assert_eq!(history(&app), before + 1);
        assert!(state.scene_dirty);
        assert_eq!(app.world.get::<Camera3D>(owner), Some(&pasted));
        check_routes(&app);

        state.scene_dirty = false;
        paste_camera(&mut state, &mut app, owner);
        assert!(!state.scene_dirty);
        assert_eq!(history(&app), before + 1);

        press(&mut state, &mut app, "UndoButton");
        assert_eq!(history(&app), before);
        assert_eq!(app.world.get::<Camera3D>(owner), Some(&original));
        check_routes(&app);

        copy_camera(&mut state, &mut app, perspective_source);
        state.scene_dirty = false;
        paste_camera(&mut state, &mut app, owner);
        assert!(!state.scene_dirty);
        assert_eq!(app.world.resource::<TransactionLog>().redo_len(), 1);
        press(&mut state, &mut app, "RedoButton");
        assert_eq!(history(&app), before + 1);
        assert_eq!(app.world.get::<Camera3D>(owner), Some(&pasted));
        check_routes(&app);
    }
    assert_eq!(app.world.get::<Camera3D>(source), Some(&pasted));
}

#[test]
fn audit_route_camera_paste_values_tracks_only_camera_fields_on_linked_base() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let original = Camera3D { projection: CameraProjection::Orthographic, ..Default::default() };
    let pasted = Camera3D { far: 730.0, ..original };
    let stack = CameraStack2D { enabled: false, base_layer_mask: 7, ..Default::default() };
    let base = app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(44410), original, stack.clone())).id();
    let record = me_scene::capture_scene_document(&mut app.world, "Camera base").entities
        .into_iter().find(|record| record.stable_id == 44410).unwrap();
    let prefab = me_scene::PrefabAsset {
        schema_version: me_scene::SCENE_SCHEMA_VERSION,
        name: "Camera base".into(),
        entities: vec![record],
    };
    let source_ref = me_scene::PrefabSourceRef { guid: None, path: "assets/CameraBase.prefab.ron".into() };
    let linked = me_scene::instantiate_linked_prefab(&mut app.world, &prefab, source_ref, me_base::Vec3::ZERO).unwrap()[0];
    let source = app.world.spawn((LocalTransform::IDENTITY, pasted)).id();
    let fields = |app: &App| app.world.get::<PrefabInstanceNode>(linked).unwrap().overridden_fields.clone();
    let before = history(&app);
    assert!(fields(&app).is_empty());
    copy_camera(&mut state, &mut app, source);
    paste_camera(&mut state, &mut app, linked);
    let camera_fields = fields(&app);
    assert_eq!(camera_fields.len(), 1);
    assert!(camera_fields.contains("camera.far"));
    assert_eq!(history(&app), before + 1);
    assert_eq!(app.world.get::<Camera3D>(linked), Some(&pasted));
    assert_eq!(app.world.get::<CameraStack2D>(linked), Some(&stack));
    assert_eq!(app.world.get::<Camera3D>(base), Some(&original));

    press(&mut state, &mut app, "UndoButton");
    assert_eq!(app.world.get::<Camera3D>(linked), Some(&original));
    assert_eq!(app.world.get::<CameraStack2D>(linked), Some(&stack));
    assert!(fields(&app).is_empty());
    press(&mut state, &mut app, "RedoButton");
    assert_eq!(app.world.get::<Camera3D>(linked), Some(&pasted));
    assert_eq!(app.world.get::<CameraStack2D>(linked), Some(&stack));
    assert_eq!(fields(&app), camera_fields);
}
