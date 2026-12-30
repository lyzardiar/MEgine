use super::*;
use crate::{menu_engine::MenuEntry, state::PreviewMode, viewport_scene::build_preview_scene};
use me_scene::skinning_3d::StaticMesh3D;

fn static_triangle(root: &Path, name: &str) -> PathBuf {
    let path = model(root, name, 1.0);
    let mut doc: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    doc.as_object_mut().unwrap().remove("skins");
    doc["nodes"][0] = json!({"mesh":0});
    doc["meshes"][0]["primitives"][0]["attributes"] = json!({"POSITION":0});
    fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
    path
}

fn history(app: &App) -> (usize, usize) {
    let log = app.world.resource::<TransactionLog>();
    (log.undo_len(), log.redo_len())
}

#[test]
fn mesh_sections_in_project_preview_do_not_change_the_scene_slot() {
    let project = stage();
    let path = static_triangle(project.path(), "Sections");
    let mut doc: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    doc["materials"].as_array_mut().unwrap().push(json!({"name":"Second"}));
    let first = doc["meshes"][0]["primitives"][0].clone();
    let mut second = first.clone();
    second["material"] = json!(1);
    doc["meshes"][0]["primitives"] = json!([first, second, first]);
    fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();

    let mut state = EditorState::for_project(project.path().to_owned(), project.path().join("assets"));
    state.focus_panel = FocusPanel::Project;
    state.selected_asset = Some(path.clone());
    state.show_material_preview = true;
    let pending = metadata(&state, &path).unwrap();
    assert_eq!((pending.mesh_id, pending.submesh_count), (skinning_3d::UNRESOLVED_MESH, 3));
    let mut gpu = renderer();
    sync_preview(&state, &mut gpu);
    let preview = metadata(&state, &path).unwrap();
    assert_eq!((preview.vertex_count, preview.triangle_count, preview.submesh_count), (9, 3, 3));
    assert_eq!(gpu.mesh_metadata(preview.mesh_id).unwrap().submesh_count, 1);
    let app = crate::build_editor_app(true);
    let tree = inspector(&app, &state, 460.0, 720.0);
    assert!(tree.iter().any(|(_, node)| node.name.starts_with("GlbMetaCard::counts::")
        && matches!(&node.kind, WidgetKind::Label { text, .. } if text.contains("3 mesh sections"))));
}

#[test]
fn audit_route_project_model_clicks_switch_geometry_and_refresh_external_buffer() {
    use me_ui::dock::{DockNode, DockTab, SplitAxis};
    let project = stage();
    let rig = model(project.path(), "Arm", 1.0);
    let prop = static_triangle(project.path(), "Prop");
    let assets = project.path().join("assets");
    let mut state = EditorState::for_project(project.path().to_owned(), assets.clone());
    let tabs = |id, name| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, name, true)], active: 0 });
    state.dock.main = DockNode::Split {
        axis: SplitAxis::Horizontal, ratio: 0.6,
        first: tabs("project", "Project"), second: tabs("inspector", "Inspector"),
    };
    state.dock.maximized = None;
    state.show_material_preview = true;
    state.project_zoom = crate::project_panel::ZOOM_MIN;
    state.open_folder(assets);
    let mut app = crate::build_editor_app(true);
    let mut input = EditorInputController::default();
    let mut gpu = renderer();
    let mut ids = Vec::new();
    for path in [&rig, &prop, &rig] {
        let tree = crate::workspace::layout_published_workspace(&mut app, &state, 1280.0, 850.0);
        let index = state.project_items().iter().position(|e| e.path == *path).unwrap();
        click(&tree, &mut input, &mut state, &mut app, &format!("ProjItem_{index}"), 0.5);
        assert_eq!(selected_model(&state), Some(path.as_path()));
        sync_preview(&state, &mut gpu);
        let tree = inspector(&app, &state, 360.0, 720.0);
        assert!(find_rect(&tree, "GlbTab_0").is_some());
        assert!(find_rect(&tree, "PreviewMode_Mat").is_none());
        let id = metadata(&state, path).unwrap().mesh_id;
        assert_eq!(gpu.mesh_skin_joint_count(id).is_some(), path == &rig);
        assert_eq!(build_preview_scene(&app, &state, 1.0).draws[0].mesh_id, id);
        ids.push(id);
    }
    assert_ne!(ids[0], ids[1]);
    assert_eq!(ids[0], ids[2]);
    let buffer = rig.with_extension("bin");
    let mut bytes = fs::read(&buffer).unwrap();
    bytes[12..16].copy_from_slice(&0.75_f32.to_le_bytes());
    fs::write(buffer, bytes).unwrap();
    state.refresh_assets();
    sync_preview(&state, &mut gpu);
    let changed = build_preview_scene(&app, &state, 1.0).draws[0].mesh_id;
    assert_ne!(changed, ids[0]);
    assert_eq!(gpu.mesh_metadata(changed).unwrap().local_size()[0], 0.75);
    assert_eq!(history(&app), (0, 0));
}

#[test]
fn audit_route_imported_mesh_material_orbit_and_skin_picker_undo() {
    let project = stage();
    let first = model(project.path(), "Original", 1.0);
    let replacement = model(project.path(), "Replacement", 1.0);
    let mut gpu = renderer();
    let (mut state, mut app, entity) = instantiate(project.path(), &first, &mut gpu);
    state.select_entity(Some(entity), &app);
    state.focus_panel = FocusPanel::Hierarchy;
    state.mesh_registry_snapshot = gpu.all_meshes().to_vec();
    state.preview_mode = PreviewMode::Mesh;
    state.show_material_preview = true;
    let before = history(&app);
    let original = app.world.get::<MeshRenderer>(entity).unwrap().mesh_id;
    let meta = gpu.mesh_metadata(original).unwrap();
    assert_eq!((meta.vertex_count, meta.triangle_count), (3, 1));
    assert!(gpu.mesh_skin_joint_count(original).is_some());
    let mut input = EditorInputController::default();
    state.preview_yaw = -0.9;
    state.preview_pitch = 0.47;
    state.preview_zoom = 1.7;
    for (button, expected) in [
        ("PreviewMode_Mat", 1), ("PreviewMode_Mesh", original), ("PrevResetOrbitBtn", original),
    ] {
        let tree = inspector(&app, &state, 360.0, 720.0);
        click(&tree, &mut input, &mut state, &mut app, button, 0.5);
        let scene = build_preview_scene(&app, &state, 1.0);
        assert_eq!(scene.draws[0].mesh_id, expected);
        assert_eq!(scene.draws[0].skin.is_some(), expected == original);
        let label = if expected == 1 { "Material sphere" } else { "3v · 1t" };
        assert!(inspector(&app, &state, 360.0, 720.0).iter().any(|(_, node)|
            node.name == "PreviewFooter::lbl" && matches!(&node.kind, WidgetKind::Label { text, .. } if text.contains(label))));
    }
    assert_eq!([state.preview_yaw, state.preview_pitch, state.preview_zoom], EditorState::PREVIEW_ORBIT);
    assert_eq!(history(&app), before);
    let binding = |app: &App| SerializedSkinnedMesh3D::from(app.world.get::<SkinnedMesh3D>(entity).unwrap());
    let old = binding(&app);
    assert!(crate::skinning_3d::command("Slot_Skin3dModel", &mut state, &mut app, None));
    let (_, rows) = crate::skinning_3d::picker_entries(&state, &app, 720.0).unwrap();
    let row = rows.into_iter().find_map(|row| match row {
        MenuEntry::Item { id, label, .. } if label == state.rel_path(&replacement) => Some(id),
        _ => None,
    }).unwrap();
    assert!(crate::skinning_3d::command(&row, &mut state, &mut app, Some(&mut gpu)));
    let new = binding(&app);
    assert_eq!(new.model_path, "assets/Replacement.gltf");
    let next = app.world.get::<MeshRenderer>(entity).unwrap().mesh_id;
    assert_ne!(next, original);
    assert!(gpu.mesh_skin_joint_count(next).is_some());
    assert_eq!(history(&app), (before.0 + 1, 0));
    state.undo(&mut app).unwrap();
    state.sync_skinning_3d(&mut app, Some(&mut gpu));
    assert_eq!(binding(&app), old);
    assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().mesh_id, original);
    state.redo(&mut app).unwrap();
    state.sync_skinning_3d(&mut app, Some(&mut gpu));
    assert_eq!(binding(&app), new);
    assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().mesh_id, next);
}

#[test]
#[ignore = "requires exclusive use of the test GPU vertex arena to exercise rollback"]
fn audit_route_project_mesh_rejects_skin_and_preserves_binding_on_gpu_exhaustion() {
    let project = stage();
    let first = static_triangle(project.path(), "First");
    let second = static_triangle(project.path(), "Second");
    let rig = model(project.path(), "Arm", 1.0);
    let mut gpu = renderer();
    let (mut state, mut app, entity) = instantiate(project.path(), &first, &mut gpu);
    state.select_entity(Some(entity), &app);
    state.focus_panel = FocusPanel::Hierarchy;
    let original = app.world.get::<MeshRenderer>(entity).unwrap().mesh_id;
    let binding = app.world.get::<StaticMesh3D>(entity).unwrap().clone();
    let before = history(&app);
    let row = |path: &Path| crate::skinning_3d::static_mesh::entries(&state, &app, 720.0)
        .into_iter().find_map(|row| match row {
            MenuEntry::Item { id, label, .. } if label == state.rel_path(path) => Some(id),
            _ => None,
        }).unwrap();
    let skin = row(&rig);
    let replacement = row(&second);
    assert!(crate::skinning_3d::command(&skin, &mut state, &mut app, Some(&mut gpu)));
    assert!(state.status_message.contains("requires Skinned Mesh"), "{}", state.status_message);
    assert_eq!(history(&app), before);
    assert_eq!(app.world.get::<StaticMesh3D>(entity), Some(&binding));

    // Fill the renderer's real vertex arena in progressively smaller chunks.
    // Keep indices small so the final failure is independent of wireframe allocation.
    let mut mesh = me_render::create_sphere_mesh(0.5, 3, 3);
    mesh.indices = vec![0, 1, 2];
    mesh.vertices.resize(196_608, mesh.vertices[0]);
    let mut uploads = 0;
    while mesh.vertices.len() >= 3 {
        while gpu.upload_mesh(&mesh).is_some() {
            uploads += 1;
            assert!(uploads < 256, "unexpected vertex arena growth");
        }
        mesh.vertices.truncate(mesh.vertices.len() / 2);
    }
    assert!(uploads > 0);
    let slots = gpu.all_meshes().len();
    assert!(crate::skinning_3d::command(&replacement, &mut state, &mut app, Some(&mut gpu)));
    assert!(state.status_message.contains("MegaBuffer full"), "{}", state.status_message);
    assert_eq!(gpu.all_meshes().len(), slots);
    assert_eq!(app.world.get::<StaticMesh3D>(entity), Some(&binding));
    assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().mesh_id, original);
    assert_eq!(history(&app), before);
    assert!(crate::skinning_3d::command("MatMesh_1", &mut state, &mut app, Some(&mut gpu)));
    assert!(app.world.get::<StaticMesh3D>(entity).is_none());
    assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().mesh_id, 1);
    assert_eq!(history(&app), (before.0 + 1, 0));
}
