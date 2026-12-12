use super::*;
use crate::{control_actions::handle_unity_command, state::CompKind};
use me_ecs::{LocalTransform, SceneRecordId, WorldTransform};
use me_scene::{PrefabInstanceNode, TransactionLog, skinning_3d::{StaticMesh3D, UNRESOLVED_MESH}};

fn command(state: &mut EditorState, app: &mut App, name: &str) {
    assert!(handle_unity_command(name, state, app, None), "{name}");
}

fn read(app: &App, entity: Entity) -> MeshRenderer { *app.world.get::<MeshRenderer>(entity).unwrap() }
fn history(app: &App) -> usize { app.world.resource::<TransactionLog>().undo_len() }

#[test]
fn mesh_edit_flags_round_trip_extraction_history_and_renderer_reset() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let original = MeshRenderer { mesh_id: 3, metallic: 0.72, normal_scale: 1.6, ..Default::default() };
    let entity = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, original)).id();
    state.select_entity(Some(entity), &app);
    let count = history(&app);
    let flags = |app: &App| app.world.resource::<me_render::ExtractedScene>().draws.iter()
        .find(|draw| draw.entity == entity).map(|draw| draw.render_flags);
    state.scene_dirty = false;
    command(&mut state, &mut app, "ShadowMode_1");
    command(&mut state, &mut app, "ShadowMode_9");
    assert!(!state.scene_dirty);
    assert_eq!(history(&app), count);
    command(&mut state, &mut app, "MrEnabledToggle");
    assert!(!read(&app, entity).enabled && flags(&app).is_none() && state.scene_dirty);
    state.undo(&mut app).unwrap();
    assert_eq!(flags(&app).unwrap()[0], 1.0);
    state.redo(&mut app).unwrap();
    assert!(flags(&app).is_none());
    command(&mut state, &mut app, "MrEnabledToggle");
    command(&mut state, &mut app, "MrRecvShadowsToggle");
    for mode in [0_u8, 1, 2, 3] {
        command(&mut state, &mut app, &format!("ShadowMode_{mode}"));
        let draw = flags(&app).unwrap();
        assert_eq!([draw[0], draw[2]], [0.0, mode as f32]);
        assert_eq!(read(&app, entity).cast_shadows, ShadowCastingMode::from_u8(mode));
    }
    assert_eq!(history(&app), count + 7);
    let before_reset = read(&app, entity);
    command(&mut state, &mut app, "CompMenu_MeshRenderer");
    command(&mut state, &mut app, "CompCtx_Reset");
    assert_eq!(read(&app, entity), original);
    assert_eq!(history(&app), count + 8);
    state.undo(&mut app).unwrap();
    assert_eq!(read(&app, entity), before_reset);
    state.redo(&mut app).unwrap();
    assert_eq!(read(&app, entity), original);
}

#[test]
fn mesh_edit_filter_and_renderer_history_keep_unrelated_live_fields() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.project_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/E113/Missing");
    let source = StaticMesh3D { model_guid: None, model_path: "assets/A.glb".into() };
    let mesh = MeshRenderer { mesh_id: UNRESOLVED_MESH, albedo_tex: 17, ..Default::default() };
    let owner = app.world.spawn((LocalTransform::IDENTITY, mesh, source.clone())).id();
    state.select_entity(Some(owner), &app);
    let count = history(&app);
    command(&mut state, &mut app, "MatMesh_5");
    assert!(app.world.get::<StaticMesh3D>(owner).is_none());
    // Simulate an unrelated texture bank refresh. The old binding and the history
    // entry must not restore the renderer snapshot that existed before the refresh.
    app.world.get_mut::<MeshRenderer>(owner).unwrap().albedo_tex = 22;
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<StaticMesh3D>(owner), Some(&source));
    assert_eq!(read(&app, owner).albedo_tex, 22);
    state.redo(&mut app).unwrap();
    for id in 0..6 {
        command(&mut state, &mut app, &format!("MatMesh_{id}"));
        assert_eq!(read(&app, owner).mesh_id, id);
        assert!(app.world.get::<StaticMesh3D>(owner).is_none());
    }
    assert_eq!(history(&app), count + 7);
    command(&mut state, &mut app, "MrEnabledToggle");
    app.world.get_mut::<MeshRenderer>(owner).unwrap().normal_tex = 31;
    state.undo(&mut app).unwrap();
    assert_eq!(read(&app, owner).normal_tex, 31);
    state.redo(&mut app).unwrap();
    assert_eq!(read(&app, owner).normal_tex, 31);
    assert_eq!(read(&app, owner).albedo_tex, 22);
}

#[test]
fn mesh_edit_skinned_renderer_redo_keeps_the_new_upload_slot() {
    let mut world = me_ecs::World::new();
    let mut log = TransactionLog::default();
    let mesh = MeshRenderer { mesh_id: 71, ..Default::default() };
    let entity = world.spawn((LocalTransform::IDENTITY, mesh, me_render::SkinnedMesh3D::default())).id();
    let edit = CanvasComponentEdit::mesh_renderer_flags(&MeshRenderer { enabled: false, ..mesh });
    let op = crate::canvas_ops::edit_op(entity, edit);
    log.apply(&mut world, me_scene::TransactionBatch { label: "Disable".into(), ops: vec![op] }).unwrap();
    log.undo(&mut world).unwrap();
    world.get_mut::<MeshRenderer>(entity).unwrap().mesh_id = 88;
    log.redo(&mut world).unwrap();
    assert_eq!(*world.get::<MeshRenderer>(entity).unwrap(), MeshRenderer { mesh_id: 88, enabled: false, ..mesh });
    let replace = CanvasComponentEdit::MeshFilter { mesh_id: 2, binding: None };
    let op = crate::canvas_ops::edit_op(entity, replace);
    assert!(log.apply(&mut world, me_scene::TransactionBatch { label: "Incompatible".into(), ops: vec![op] }).is_err());
    assert_eq!(world.get::<MeshRenderer>(entity).unwrap().mesh_id, 88);
}

#[test]
fn mesh_edit_prefab_filter_revert_and_flags_are_independent() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.project_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/E113/Missing");
    let binding = StaticMesh3D { model_guid: None, model_path: "assets/Linked.glb".into() };
    let mesh = MeshRenderer { mesh_id: UNRESOLVED_MESH, metallic: 0.86, ..Default::default() };
    app.world.spawn((SceneRecordId(1130), LocalTransform::IDENTITY, mesh, binding.clone()));
    let source = me_scene::capture_scene_document(&mut app.world, "Model").entities.into_iter().find(|record| record.stable_id == 1130).unwrap();
    let prefab = me_scene::PrefabAsset { schema_version: me_scene::SCENE_SCHEMA_VERSION, name: "Model".into(), entities: vec![source] };
    let source_ref = me_scene::PrefabSourceRef { guid: None, path: "assets/Model.prefab.ron".into() };
    let linked = me_scene::instantiate_linked_prefab(&mut app.world, &prefab, source_ref, me_base::Vec3::ZERO).unwrap()[0];
    state.select_entity(Some(linked), &app);
    let fields = |app: &App| app.world.get::<PrefabInstanceNode>(linked).unwrap().overridden_fields.clone();
    let count = history(&app);
    command(&mut state, &mut app, "CompMenu_MeshFilter");
    command(&mut state, &mut app, "CompCtx_Reset");
    assert_eq!(read(&app, linked).mesh_id, 0);
    assert!(app.world.get::<StaticMesh3D>(linked).is_none());
    assert_eq!(fields(&app).into_iter().collect::<Vec<_>>(), ["mesh.mesh_id"]);
    for name in ["MrEnabledToggle", "ShadowMode_2", "MrRecvShadowsToggle"] { command(&mut state, &mut app, name); }
    assert_eq!(history(&app), count + 4);
    assert_eq!(fields(&app).into_iter().collect::<Vec<_>>(), ["mesh.cast_shadows", "mesh.enabled", "mesh.mesh_id", "mesh.receive_shadows"]);
    command(&mut state, &mut app, "CompMenu_MeshRenderer");
    command(&mut state, &mut app, "CompCtx_Reset");
    assert_eq!(fields(&app).into_iter().collect::<Vec<_>>(), ["mesh.mesh_id"]);
    assert_eq!(read(&app, linked).metallic, 0.86);
    for _ in 0..5 { state.undo(&mut app).unwrap(); }
    assert_eq!(app.world.get::<StaticMesh3D>(linked), Some(&binding));
    assert!(fields(&app).is_empty());
    state.locked_entities.insert(linked.to_bits());
    for name in ["MrEnabledToggle", "ShadowMode_0", "MrRecvShadowsToggle", "MatMesh_3"] { command(&mut state, &mut app, name); }
    assert_eq!(history(&app), count);
    assert!(fields(&app).is_empty());
}

#[test]
fn mesh_edit_stale_menus_do_not_write_to_another_inspected_entity() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let mesh = MeshRenderer { mesh_id: 3, ..Default::default() };
    let a = app.world.spawn((LocalTransform::IDENTITY, mesh)).id();
    let b = app.world.spawn((LocalTransform::IDENTITY, mesh)).id();
    state.select_entity(Some(b), &app);
    let count = history(&app);
    state.inspector_locked = true;
    state.locked_entity = Some(a);
    command(&mut state, &mut app, "CompMenu_MeshFilter");
    state.locked_entity = Some(b);
    command(&mut state, &mut app, "CompCtx_Reset");
    // The header's right click and overflow button share the target guard.
    for kind in [CompKind::MeshFilter, CompKind::MeshRenderer, CompKind::Material] {
        state.locked_entity = Some(a);
        components::set_context(&mut state, kind);
        assert!(!components::stale_component_menu(&state));
        state.locked_entity = Some(b);
        assert!(components::stale_component_menu(&state));
        command(&mut state, &mut app, "CompCtx_Remove");
        assert_eq!(read(&app, b), mesh);
    }
    for (menu, name) in [(OpenMenu::MeshPick, "MatMesh_2"), (OpenMenu::ShadowModePick, "ShadowMode_0")] {
        state.skin_ui.mesh_menu_owner = Some((menu, a));
        command(&mut state, &mut app, name);
    }
    assert_eq!(read(&app, b), mesh);
    assert_eq!(history(&app), count);
    state.locked_entity = Some(a);
    command(&mut state, &mut app, "MrEnabledToggle");
    assert!(!read(&app, a).enabled && read(&app, b).enabled);
}
