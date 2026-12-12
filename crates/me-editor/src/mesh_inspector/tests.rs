use super::*;
use crate::control_actions::handle_unity_command;
use me_scene::SceneName;
use me_scene::{SceneAsset, TransactionLog, capture_scene_document, prefab_diff::{PrefabFieldId, read_prefab_field}};

#[test]
fn dynamic_occlusion_edits_round_trip_history_scene_and_prefab_fields() {
    let mut app = crate::build_editor_app(true);
    app.world.insert_resource(TransactionLog::default());
    let mut state = EditorState::default();
    let field: PrefabFieldId = "mesh.dynamic_occlusion".parse().unwrap();
    let on = app.world.spawn((MeshRenderer { dynamic_occlusion: true, ..Default::default() },
        me_ecs::LocalTransform::default(), WorldTransform::IDENTITY, SceneName("Retained On".into()))).id();
    let off = app.world.spawn((MeshRenderer { dynamic_occlusion: false, ..Default::default() },
        me_ecs::LocalTransform::default(), WorldTransform::IDENTITY, SceneName("Retained Off".into()))).id();

    for (entity, width, expected) in [(on, 200.0, true), (off, 320.0, false)] {
        state.select_entity(Some(entity), &app);
        state.scene_dirty = false;
        let mut tree = UiTree::new();
        let content = tree.spawn("MeshInspector", WidgetKind::Panel, UiStyle { width: Some(width), ..Default::default() });
        let mesh = app.world.get::<MeshRenderer>(entity).unwrap();
        build_unity_mesh_sections(&mut tree, &app, &state, content, entity, mesh);
        tree.set_root(content);
        tree.compute_layout(width, 600.0);
        let (_, toggle) = tree.iter().find(|(_, node)| node.name == "MrDynOccToggle").unwrap();
        assert!(matches!(toggle.kind, WidgetKind::Button { .. }));
        assert_eq!(tree.iter().any(|(_, node)| node.name == "MrDynOccToggle::ck"), expected);
        assert!(toggle.computed_rect.width > 0.0 && toggle.computed_rect.x + toggle.computed_rect.width <= width);
        let undo = app.world.resource::<TransactionLog>().undo_len();
        assert!(handle_unity_command("MrDynOccToggle", &mut state, &mut app, None));
        assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().dynamic_occlusion, !expected);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), undo + 1);
        assert!(state.scene_dirty);
        state.undo(&mut app).unwrap();
        assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().dynamic_occlusion, expected);
        state.redo(&mut app).unwrap();
        assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().dynamic_occlusion, !expected);
    }

    app.tick_edit_only();
    let extracted = &app.world.resource::<me_render::ExtractedScene>().draws;
    assert!(!extracted.iter().find(|draw| draw.entity == on).unwrap().dynamic_occlusion);
    assert!(extracted.iter().find(|draw| draw.entity == off).unwrap().dynamic_occlusion);
    app.world.entity_mut(off).insert(me_scene::SceneStatic(true));
    app.tick_edit_only();
    assert!(!app.world.resource::<me_render::ExtractedScene>().draws.iter().find(|draw| draw.entity == off).unwrap().dynamic_occlusion);

    let saved = capture_scene_document(&mut app.world, "Dynamic Occlusion Compatibility");
    let encoded = ron::to_string(&saved).unwrap();
    let decoded: SceneAsset = ron::from_str(&encoded).unwrap();
    for (name, expected) in [("Retained On", false), ("Retained Off", true)] {
        let record = decoded.entities.iter().find(|record| record.name == name).unwrap();
        assert_eq!(record.mesh.as_ref().unwrap().dynamic_occlusion, expected);
        let saved_prefab_field = read_prefab_field(record, &field).unwrap().unwrap();
        assert_eq!(saved_prefab_field.decode::<bool>().unwrap(), expected);
    }
}
