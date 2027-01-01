use super::*;
use crate::{control_actions::handle_unity_command, menu_engine::MenuEntry, state::OpenMenu};
use me_ecs::SceneRecordId;
use me_render::{CameraStackOverlay2D, RuntimeEntityBinding};
use me_scene::{CameraTargetTexture, TransactionLog};

mod clipboard;
mod lightmenu;
mod mesh_textures;
mod camera_paste;
mod stack_projection;

fn press(state: &mut EditorState, app: &mut App, id: &str) {
    assert!(handle_unity_command(id, state, app, None), "{id}");
}

fn command(state: &mut EditorState, app: &mut App, kind: CompKind, id: &str) {
    set_context(state, kind);
    state.open_menu = OpenMenu::CompContext;
    press(state, app, id);
}

fn history(app: &App) -> usize { app.world.resource::<TransactionLog>().undo_len() }

#[test]
fn camera_reset_with_2d_dependencies_and_pixel_perfect_is_one_reversible_edit() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let original = Camera3D {
        projection: CameraProjection::Orthographic, far: 875.0, active: false,
        pixel_perfect_2d: Some(me_render::PixelPerfectCamera2D { reference_resolution: [960, 540], assets_pixels_per_unit: 48 }),
        ..Default::default()
    };
    let reset = Camera3D { active: false, projection: CameraProjection::Orthographic, ..Default::default() };
    let rig = app.world.spawn((LocalTransform::IDENTITY, original, me_render::VirtualCameraRig2D::default())).id();
    let base = app.world.spawn((LocalTransform::IDENTITY, original, CameraStack2D::default())).id();
    let follow = app.world.spawn((LocalTransform::IDENTITY, original, CameraFollow2D::default())).id();
    for owner in [rig, base, follow] {
        state.select_entity(Some(owner), &app);
        let count = history(&app);
        state.locked_entities.insert(owner.to_bits());
        state.scene_dirty = false;
        command(&mut state, &mut app, CompKind::Camera, "CompCtx_Reset");
        assert!(!state.scene_dirty && history(&app) == count);
        assert_eq!(app.world.get::<Camera3D>(owner), Some(&original));
        state.locked_entities.remove(&owner.to_bits());
        command(&mut state, &mut app, CompKind::Camera, "CompCtx_Reset");
        assert!(state.scene_dirty && history(&app) == count + 1);
        assert_eq!(app.world.get::<Camera3D>(owner), Some(&reset));
        state.scene_dirty = false;
        command(&mut state, &mut app, CompKind::Camera, "CompCtx_Reset");
        assert!(!state.scene_dirty && history(&app) == count + 1);
        state.undo(&mut app).unwrap();
        assert_eq!(app.world.get::<Camera3D>(owner), Some(&original));
        state.redo(&mut app).unwrap();
        assert_eq!(app.world.get::<Camera3D>(owner), Some(&reset));
    }
    assert!(app.world.get::<me_render::VirtualCameraRig2D>(rig).is_some());
    assert_eq!(app.world.get::<CameraStack2D>(base), Some(&CameraStack2D::default()));
    assert!(app.world.get::<CameraFollow2D>(follow).is_some());

    let overlay_camera = Camera3D { active: true, pixel_perfect_2d: None, ..original };
    let overlay = app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(795), overlay_camera)).id();
    let row = CameraStackOverlay2D { camera: RuntimeEntityBinding::Entity { entity: overlay, stable_id: 795 }, layer_mask: 9 };
    app.world.get_mut::<CameraStack2D>(base).unwrap().overlays.push(row);
    state.select_entity(Some(overlay), &app);
    command(&mut state, &mut app, CompKind::Camera, "CompCtx_Reset");
    assert_eq!(app.world.get::<Camera3D>(overlay), Some(&Camera3D { active: true, ..reset }));
    assert_eq!(app.world.get::<CameraStack2D>(base).unwrap().overlays, [row]);
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<Camera3D>(overlay), Some(&overlay_camera));

    let standalone = app.world.spawn((LocalTransform::IDENTITY, original)).id();
    state.select_entity(Some(standalone), &app);
    command(&mut state, &mut app, CompKind::Camera, "CompCtx_Reset");
    assert_eq!(app.world.get::<Camera3D>(standalone), Some(&Camera3D { active: original.active, ..Default::default() }));
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<Camera3D>(standalone), Some(&original));
}

fn remove_blocked(state: &mut EditorState, app: &mut App, kind: CompKind, reason: &str) {
    set_context(state, kind);
    state.open_menu = OpenMenu::CompContext;
    assert!(crate::context_menus::build_component_context_menu(state, app).iter().any(|entry|
        matches!(entry, MenuEntry::Item { id, enabled: false, shortcut, .. } if id == "CompCtx_Remove" && shortcut == reason)
    ), "{reason}");
    let before = history(app);
    state.scene_dirty = false;
    press(state, app, "CompCtx_Remove");
    assert_eq!(history(app), before);
    assert!(!state.scene_dirty);
}

#[test]
fn camera_removal_requires_explicit_unlink_and_preserves_undo_steps() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let camera = Camera3D { projection: CameraProjection::Orthographic, far: 345.0, ..Default::default() };
    let target = CameraTargetTexture { target_path: "assets/Test.rendertexture.ron".into(), ..Default::default() };
    let overlay = app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(14100), camera)).id();
    let row = CameraStackOverlay2D { camera: RuntimeEntityBinding::Entity { entity: overlay, stable_id: 14100 }, layer_mask: 17 };
    let extra = CameraStackOverlay2D { camera: RuntimeEntityBinding::Missing(999), layer_mask: 12 };
    let stack = CameraStack2D { overlays: vec![extra, row], ..Default::default() };
    let base = app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(14101), camera, stack.clone())).id();
    state.select_entity(Some(overlay), &app);
    state.locked_entities.insert(base.to_bits());
    let before = history(&app);
    remove_blocked(&mut state, &mut app, CompKind::Camera, "Camera Stack uses this camera");
    state.locked_entities.remove(&base.to_bits());
    remove_blocked(&mut state, &mut app, CompKind::Camera, "Camera Stack uses this camera");
    assert_eq!(app.world.get::<Camera3D>(overlay), Some(&camera));
    assert_eq!(app.world.get::<CameraStack2D>(base), Some(&stack));
    let unlinked = CameraStack2D { overlays: vec![extra], ..stack.clone() };
    state.commit_tx(&mut app, TransactionBatch::set_camera_stack_2d(base, Some(unlinked.clone()))).unwrap();
    command(&mut state, &mut app, CompKind::Camera, "CompCtx_Remove");
    assert_eq!(history(&app), before + 2);
    assert!(app.world.get::<Camera3D>(overlay).is_none());
    assert_eq!(app.world.get::<CameraStack2D>(base), Some(&unlinked));
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<Camera3D>(overlay), Some(&camera));
    assert_eq!(app.world.get::<CameraStack2D>(base), Some(&unlinked));
    state.redo(&mut app).unwrap();
    assert!(app.world.get::<Camera3D>(overlay).is_none());
    state.undo(&mut app).unwrap();
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<CameraStack2D>(base), Some(&stack));

    state.select_entity(Some(base), &app);
    app.world.entity_mut(base).insert(target.clone());
    remove_blocked(&mut state, &mut app, CompKind::Camera, "Switch to Main Display first");
    assert_eq!(app.world.get::<CameraTargetTexture>(base), Some(&target));
    command(&mut state, &mut app, CompKind::Camera, crate::render_texture_actions::CAMERA_MENU_MAIN_DISPLAY);
    assert!(app.world.get::<CameraTargetTexture>(base).is_none());
    remove_blocked(&mut state, &mut app, CompKind::Camera, "Camera Stack uses this camera");
    let empty = CameraStack2D { overlays: Vec::new(), ..stack.clone() };
    state.commit_tx(&mut app, TransactionBatch::set_camera_stack_2d(base, Some(empty.clone()))).unwrap();
    command(&mut state, &mut app, CompKind::Camera, "CompCtx_Remove");
    assert_eq!(history(&app), before + 3);
    assert!(app.world.get::<Camera3D>(base).is_none() && app.world.get::<CameraStack2D>(base).is_none());
    let document = me_scene::capture_scene_document(&mut app.world, "Removed");
    let record = document.entities.iter().find(|r| r.stable_id == 14101).unwrap();
    assert!(record.camera.is_none() && record.camera_stack_2d.is_none() && record.camera_target_texture.is_none());
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<Camera3D>(base), Some(&camera));
    assert_eq!(app.world.get::<CameraStack2D>(base), Some(&empty));
    assert!(app.world.get::<CameraTargetTexture>(base).is_none());
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<CameraStack2D>(base), Some(&stack));
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<CameraTargetTexture>(base), Some(&target));
    assert_eq!(history(&app), before);
}

#[test]
fn virtual_camera_roles_protect_single_and_group_camera_edits() {
    use crate::selection::Selection;
    use me_render::{VirtualCamera2D, VirtualCameraRig2D};
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let camera = Camera3D { projection: CameraProjection::Orthographic, ..Default::default() };
    let base = app.world.spawn((LocalTransform::IDENTITY, camera, CameraStack2D::default(), VirtualCameraRig2D::default())).id();
    let plain = app.world.spawn((LocalTransform::IDENTITY, camera)).id();
    let before = history(&app);
    for targets in [vec![base], vec![plain, base]] {
        state.select_entities(Selection::group(targets), &app);
        remove_blocked(&mut state, &mut app, CompKind::Camera, "Remove Virtual Camera Rig 2D first");
        assert_eq!(app.world.get::<Camera3D>(plain), Some(&camera));
        assert_eq!(app.world.get::<Camera3D>(base), Some(&camera));
        assert!(app.world.get::<CameraStack2D>(base).is_some());
    }
    let candidate = app.world.spawn((LocalTransform::IDENTITY, VirtualCamera2D::default())).id();
    let free = app.world.spawn(LocalTransform::IDENTITY).id();
    for targets in [vec![candidate], vec![free, candidate]] {
        state.select_entities(Selection::group(targets), &app);
        state.open_menu = OpenMenu::AddComponent;
        press(&mut state, &mut app, "AddComp_Camera");
        assert_eq!(history(&app), before);
        assert!(app.world.get::<Camera3D>(candidate).is_none() && app.world.get::<Camera3D>(free).is_none());
    }
}

#[test]
fn add_respects_inspector_owner_existing_components_and_follow_dependency() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let a = app.world.spawn(LocalTransform::IDENTITY).id();
    let b = app.world.spawn(LocalTransform::IDENTITY).id();
    state.select_entity(Some(b), &app);
    state.inspector_locked = true;
    state.locked_entity = Some(a);
    state.open_menu = OpenMenu::AddComponent;
    press(&mut state, &mut app, "AddComp_Camera");
    assert!(app.world.get::<Camera3D>(b).is_none());
    assert!(!app.world.get::<Camera3D>(a).unwrap().active);
    state.undo(&mut app).unwrap();
    assert!(app.world.get::<Camera3D>(a).is_none());
    state.redo(&mut app).unwrap();
    let original = Camera3D { projection: CameraProjection::Orthographic, orthographic_size: 4.125, ..Default::default() };
    app.world.entity_mut(a).insert((original, CameraFollow2D::default()));
    state.scene_dirty = false;
    let count = history(&app);
    state.open_menu = OpenMenu::AddComponent;
    press(&mut state, &mut app, "AddComp_Camera");
    command(&mut state, &mut app, CompKind::Camera, "CompCtx_Remove");
    assert_eq!(history(&app), count);
    assert!(!state.scene_dirty);
    assert_eq!(app.world.get::<Camera3D>(a), Some(&original));
    command(&mut state, &mut app, CompKind::Camera, "CompCtx_Reset");
    let reset = app.world.get::<Camera3D>(a).unwrap();
    assert_eq!(reset.projection, CameraProjection::Orthographic);
    assert_eq!(reset.orthographic_size, Camera3D::default().orthographic_size);
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<Camera3D>(a), Some(&original));
    state.open_menu = OpenMenu::Component;
    press(&mut state, &mut app, "AddComp_Camera");
    assert!(app.world.get::<Camera3D>(b).is_some());
    state.open_menu = OpenMenu::AddComponent;
    press(&mut state, &mut app, "AddComp_Light");
    assert!(app.world.get::<PointLight>(a).is_some());
    let count = history(&app);
    press(&mut state, &mut app, "AddComp_DirLight");
    assert_eq!(history(&app), count);
    assert!(app.world.get::<DirectionalLight>(a).is_none());
    command(&mut state, &mut app, CompKind::PointLight, "CompCtx_Remove");
    assert!(app.world.get::<PointLight>(a).is_none());
    state.undo(&mut app).unwrap();
    assert!(app.world.get::<PointLight>(a).is_some());
}

#[test]
fn legacy_animation_add_menus_share_guards_and_route_pinned_targets() {
    fn enabled(rows: &[MenuEntry], command: &str) -> bool {
        rows.iter().any(|row| match row {
            MenuEntry::Item { id, enabled, .. } => id == command && *enabled,
            MenuEntry::Submenu { children, .. } => enabled(children, command),
            MenuEntry::Separator => false,
        })
    }

    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let pinned = app.world.spawn(LocalTransform::IDENTITY).id();
    let selected = app.world.spawn(LocalTransform::IDENTITY).id();
    state.select_entity(Some(selected), &app);
    state.inspector_locked = true;
    state.locked_entity = Some(pinned);
    for (menu, owner, other) in [(OpenMenu::Component, selected, pinned), (OpenMenu::AddComponent, pinned, selected)] {
        for id in ["AddComp_Timeline", "AddComp_Animator"] {
            let has = |app: &App, entity| if id == "AddComp_Timeline" {
                app.world.get::<me_anim::TimelinePlayer>(entity).is_some()
            } else {
                app.world.get::<me_anim::AnimatorController>(entity).is_some()
            };
            let available = |state: &EditorState, app: &App| {
                let rows = if menu == OpenMenu::Component {
                    crate::menus::build_component_menu_tree(state, app, true)
                } else {
                    crate::menus::add_component_entries(state, app)
                };
                enabled(&rows, id)
            };
            for (playing, paused, locked) in [(true, false, false), (false, true, false), (false, false, true)] {
                state.open_menu = menu;
                state.is_playing = playing;
                state.is_paused = paused;
                if locked { state.locked_entities.insert(owner.to_bits()); }
                let before = history(&app);
                state.scene_dirty = false;
                assert!(!available(&state, &app));
                press(&mut state, &mut app, id);
                assert_eq!(history(&app), before);
                assert!(!has(&app, owner) && !has(&app, other) && !state.scene_dirty);
                state.locked_entities.remove(&owner.to_bits());
            }
            state.is_playing = false;
            state.is_paused = false;
            state.open_menu = menu;
            assert!(available(&state, &app));
            press(&mut state, &mut app, id);
            assert!(has(&app, owner) && !has(&app, other));
            if id == "AddComp_Animator" {
                assert_eq!(app.world.get::<me_anim::AnimatorController>(owner), Some(&me_anim::AnimatorController::idle()));
            }
            state.open_menu = menu;
            assert!(!available(&state, &app));
            let before = history(&app);
            press(&mut state, &mut app, id);
            assert_eq!(history(&app), before);
            state.undo(&mut app).unwrap();
            assert!(!has(&app, owner));
        }
    }
}

#[test]
fn material_and_renderer_use_separate_fields_and_copy_is_read_only() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let from = MeshRenderer { mesh_id: 2, metallic: 0.72, normal_tex: 4, ..Default::default() };
    let to = MeshRenderer { mesh_id: 3, enabled: false, receive_shadows: false, dynamic_occlusion: false,
        metallic: 0.25, normal_tex: 7, ..Default::default() };
    let source = app.world.spawn((LocalTransform::IDENTITY, from)).id();
    let target = app.world.spawn((LocalTransform::IDENTITY, to)).id();
    state.select_entity(Some(source), &app);
    let count = history(&app);
    state.scene_dirty = false;
    command(&mut state, &mut app, CompKind::Material, "CompCtx_Copy");
    assert_eq!(history(&app), count);
    assert!(!state.scene_dirty);
    state.inspector_locked = true;
    state.locked_entity = Some(target);
    state.open_menu = OpenMenu::AddComponent;
    press(&mut state, &mut app, "AddComp_Mesh");
    assert_eq!(history(&app), count);
    command(&mut state, &mut app, CompKind::MeshFilter, "CompCtx_Remove");
    assert_eq!(app.world.get::<MeshRenderer>(target), Some(&to));
    command(&mut state, &mut app, CompKind::Material, "CompCtx_Paste");
    assert_eq!(app.world.get::<MeshRenderer>(target), Some(&MeshRenderer { metallic: from.metallic, normal_tex: from.normal_tex, ..to }));
    assert_eq!(app.world.get::<MeshRenderer>(source), Some(&from));
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<MeshRenderer>(target), Some(&to));
    command(&mut state, &mut app, CompKind::MeshRenderer, "CompCtx_Reset");
    assert_eq!(app.world.get::<MeshRenderer>(target), Some(&MeshRenderer { enabled: true, receive_shadows: true, dynamic_occlusion: true, ..to }));
    state.undo(&mut app).unwrap();
    command(&mut state, &mut app, CompKind::MeshRenderer, "CompCtx_Remove");
    assert!(app.world.get::<MeshRenderer>(target).is_none());
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<MeshRenderer>(target), Some(&to));
}

#[test]
fn adding_a_camera_to_a_linked_instance_only_changes_the_instance() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/E44")
        .join(me_project::unique_id().unwrap());
    std::fs::create_dir_all(root.join("assets")).unwrap();
    let root = root.canonicalize().unwrap();
    let data = r#"(
        schema_version: 25, name: "Component", entities: [(
            stable_id: 10, name: "Component", tag: "", translation: (0.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
        )],
    )"#;
    let source = me_asset::create_prefab_asset(&root, "assets/Component.prefab.ron", data.as_bytes()).unwrap();
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    let mut app = crate::build_editor_app(true);
    state.new_2d_scene(&mut app);
    state.open_asset(&source.path, &mut app, None);
    let entity = state.selected.unwrap();
    let overrides = |app: &App| app.world.get::<me_scene::PrefabInstanceNode>(entity).unwrap().overridden_fields.clone();
    let before = overrides(&app);
    state.open_menu = OpenMenu::AddComponent;
    press(&mut state, &mut app, "AddComp_Camera");
    assert!(app.world.get::<Camera3D>(entity).is_some());
    assert_ne!(overrides(&app), before);
    state.undo(&mut app).unwrap();
    assert_eq!(overrides(&app), before);
    assert!(app.world.get::<Camera3D>(entity).is_none());
    assert_eq!(std::fs::read_to_string(source.path).unwrap(), data);
}

#[test]
fn static_filter_copy_reset_remove_undo_and_skin_protection_use_the_inspector_target() {
    use me_scene::skinning_3d::{StaticMesh3D, UNRESOLVED_MESH};
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.project_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/E57/Missing");
    let binding = StaticMesh3D { model_guid: None, model_path: "assets/Static.glb".into() };
    let source = app.world.spawn((LocalTransform::IDENTITY, binding.clone(), MeshRenderer { mesh_id: 73, ..Default::default() })).id();
    let target = app.world.spawn((LocalTransform::IDENTITY, MeshRenderer { mesh_id: 1, metallic: 0.43, ..Default::default() })).id();
    state.select_entity(Some(source), &app);
    command(&mut state, &mut app, CompKind::MeshFilter, "CompCtx_Copy");
    state.inspector_locked = true;
    state.locked_entity = Some(target);
    command(&mut state, &mut app, CompKind::MeshFilter, "CompCtx_Paste");
    assert_eq!(app.world.get::<StaticMesh3D>(target), Some(&binding));
    assert_eq!(app.world.get::<MeshRenderer>(target).unwrap().mesh_id, UNRESOLVED_MESH);
    assert_eq!(app.world.get::<MeshRenderer>(target).unwrap().metallic, 0.43);
    state.undo(&mut app).unwrap();
    assert!(app.world.get::<StaticMesh3D>(target).is_none());
    assert_eq!(app.world.get::<MeshRenderer>(target).unwrap().mesh_id, 1);
    state.redo(&mut app).unwrap();
    press(&mut state, &mut app, "MatMesh_2");
    assert!(app.world.get::<StaticMesh3D>(target).is_none());
    assert_eq!(app.world.get::<MeshRenderer>(target).unwrap().mesh_id, 2);
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<StaticMesh3D>(target), Some(&binding));
    command(&mut state, &mut app, CompKind::MeshFilter, "CompCtx_Reset");
    assert!(app.world.get::<StaticMesh3D>(target).is_none());
    state.undo(&mut app).unwrap();
    command(&mut state, &mut app, CompKind::MeshRenderer, "CompCtx_Remove");
    assert!(app.world.get::<StaticMesh3D>(target).is_none());
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<StaticMesh3D>(target), Some(&binding));

    let skin = app.world.spawn((LocalTransform::IDENTITY, me_render::SkinnedMesh3D::default(),
        MeshRenderer { mesh_id: 83, ..Default::default() })).id();
    state.locked_entity = Some(skin);
    let before = history(&app);
    press(&mut state, &mut app, "MatMesh_0");
    command(&mut state, &mut app, CompKind::MeshFilter, "CompCtx_Paste");
    command(&mut state, &mut app, CompKind::MeshFilter, "CompCtx_Reset");
    assert_eq!(history(&app), before);
    assert_eq!(app.world.get::<MeshRenderer>(skin).unwrap().mesh_id, 83);
    assert!(app.world.get::<StaticMesh3D>(skin).is_none());
}
