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

#[test]
fn mesh_info_reports_uploaded_builtin_geometry_and_omits_unknown_slot_values() {
    let state = EditorState::default();
    let geometry = me_render::create_sphere_mesh(0.5, 24, 32);
    let sphere = resolve_mesh_meta(&state, 1).unwrap();
    assert_eq!(sphere.vertex_count as usize, geometry.vertices.len());
    assert_eq!(sphere.triangle_count as usize, geometry.indices.len() / 3);
    assert_eq!(sphere.aabb_min, geometry.aabb_min);
    assert_eq!(sphere.aabb_max, geometry.aabb_max);
    assert_eq!(sphere.vram_bytes as usize,
        geometry.vertices.len() * std::mem::size_of::<me_asset::CookedVertex>() + geometry.indices.len() * 4);
    assert!(resolve_mesh_meta(&state, 500).is_none());

    let mut tree = UiTree::new();
    let real = build_mesh_telemetry_card(&mut tree, "Real", Some(&sphere));
    let absent = build_mesh_telemetry_card(&mut tree, "Absent", None);
    let labels = |id| tree.get(id).unwrap().children.iter().filter_map(|child| match &tree.get(*child)?.kind {
        WidgetKind::Label { text, .. } => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>();
    let real = labels(real);
    assert!(real.iter().any(|line| line.starts_with("Mesh payload:")));
    assert!(real.iter().all(|line| !line.contains("Submeshes") && !line.contains("R/W") && !line.contains("VRAM")));
    assert_eq!(labels(absent), ["Mesh statistics unavailable"]);
}

#[test]
fn mesh_info_preview_footer_follows_the_actual_entity_material_sphere() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let entity = app.world.spawn(MeshRenderer::default()).id();
    state.select_entity(Some(entity), &app);
    state.show_material_preview = true;
    assert!(handle_unity_command("PreviewMode_Mat", &mut state, &mut app, None));
    assert!(handle_unity_command("PrevShade_Albedo", &mut state, &mut app, None));
    let scene = crate::viewport_scene::build_preview_scene(&app, &state, 1.0);
    assert_eq!(scene.debug_mode, DebugViewMode::Albedo);
    assert_eq!(scene.draws[0].mesh_id, 1);

    let mut tree = UiTree::new();
    let rect = tree.spawn("Inspector", WidgetKind::Panel, UiStyle { width: Some(200.0), ..Default::default() });
    let cube = resolve_mesh_meta(&state, 0).unwrap();
    attach_dual_preview_drawer(&mut tree, rect, &state, Some(&cube), false, 200.0);
    tree.set_root(rect);
    tree.compute_layout(200.0, 360.0);
    for id in ["PreviewMode_Mesh", "PreviewMode_Mat", "PrevShade_Albedo"] {
        let button = crate::workspace::find_rect(&tree, id).unwrap();
        assert!(button.width > 15.0 && button.x + button.width <= 200.0);
    }
    let sphere = resolve_mesh_meta(&state, 1).unwrap();
    let expected = format!("Material sphere │ {}v · {}t", sphere.vertex_count, sphere.triangle_count);
    assert!(tree.iter().any(|(_, node)| node.name == "PreviewFooter::lbl"
        && matches!(&node.kind, WidgetKind::Label { text, .. } if text.starts_with(&expected))));
}
