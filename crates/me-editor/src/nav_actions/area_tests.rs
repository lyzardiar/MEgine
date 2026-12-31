use super::{Tab, finish_field, preview_result, start_polygon_area};
use crate::{control_actions::handle_unity_command, state::EditorState};
use me_app::App;
use me_base::Vec3;
use me_ecs::Entity;
use me_nav::{BakedNavMesh3D, NavMesh3D, NavMeshArchiveV1, NavPoly3D};
use me_scene::{NavAgent3D, NavAreaFilter3D, NavMeshAssetStatus3D, NavMeshRegistry3D, NavMeshSurface3D, NavPathStatus3D, TransactionLog, begin_navigation_play, end_navigation_play, nav_agent_area_filter_3d};
use me_ui::{UiTree, WidgetKind};
use std::{fs, path::Path, sync::Arc};

fn baked_mesh() -> BakedNavMesh3D {
    let mut baked = BakedNavMesh3D::empty(Default::default());
    baked.bounds_max = [3.0, 0.0, 1.0];
    baked.island_count = 1;
    for x in 0..=3 { baked.vertices.extend([[x as f32, 0.0, 0.0], [x as f32, 0.0, 1.0]]); }
    for id in 0u32..3 {
        let x = id as f32;
        let min = [x, 0.0, 0.0];
        let max = [x + 1.0, 0.0, 1.0];
        let [a, b, c, d] = [2 * id, 2 * id + 1, 2 * id + 3, 2 * id + 2];
        baked.polygons.push(NavPoly3D { vertex_indices: vec![a, b, c, d], neighbors: vec![id.checked_sub(1), None, (id < 2).then_some(id + 1), None],
            island_id: 0, area_m2: 1.0, aabb_min: min, aabb_max: max });
        baked.triangles.extend([[a, b, c], [a, c, d]]);
        baked.triangle_poly_ids.extend([id, id]);
    }
    baked
}

fn fixture() -> (App, EditorState) {
    let mut app = crate::build_editor_shell_app(true);
    let mut registry = NavMeshRegistry3D::default();
    registry.loaded_mesh = Some(Arc::new(NavMesh3D::from_baked(baked_mesh())));
    app.world.insert_resource(registry);
    let mut state = EditorState::default();
    state.nav.tab = Tab::PathPreview;
    state.nav.enabled = true;
    state.nav.start = Vec3::new(0.25, 0.0, 0.5);
    state.nav.goal = Vec3::new(2.75, 0.0, 0.5);
    state.nav.options.query_extents = [0.01; 3];
    (app, state)
}

fn command(state: &mut EditorState, app: &mut App, id: &str) {
    assert!(handle_unity_command(id, state, app, None), "{id}");
}

fn input(state: &mut EditorState, app: &mut App, id: &str, value: &str) {
    command(state, app, id);
    assert_eq!(state.numeric_field.as_deref(), Some(id));
    state.numeric_draft = value.into();
    assert!(finish_field(state, app, true));
}

#[test]
fn area_filter_preview_commands_mark_and_exclude_loaded_polygons() {
    let (mut app, mut state) = fixture();
    let history = app.world.resource::<TransactionLog>().undo_len();
    assert_eq!(preview_result(&app, &state).status, NavPathStatus3D::Complete);
    command(&mut state, &mut app, "NavPreviewAreaToggle");
    let start = state.nav.start;
    input(&mut state, &mut app, "NavPreviewStart_X", "1.5");
    input(&mut state, &mut app, "NavPreviewAreaId", "31");
    command(&mut state, &mut app, "NavPreviewAreaMarkStart");
    assert_eq!(start_polygon_area(&app, &state), Some((1, 31)));
    input(&mut state, &mut app, "NavPreviewAreaCost", "2.75");
    assert_eq!(state.nav.area_filter.area_cost(31), Some(2.75));
    input(&mut state, &mut app, "NavPreviewAreaId", "32");
    assert!(state.nav.error.is_some());
    assert_eq!(state.nav.area_id, 31);
    state.nav.start = start;
    command(&mut state, &mut app, "NavPreviewAreaInclude");
    assert_eq!(preview_result(&app, &state).status, NavPathStatus3D::Unreachable);
    let mut tree = UiTree::new();
    crate::nav_panel::build(&mut tree, &app, &state, 240.0, 550.0);
    assert!(tree.iter().any(|(_, node)| node.name == "NavPreviewResultCard" && matches!(&node.kind, WidgetKind::Label { text, .. } if text.contains("Unreachable"))));
    command(&mut state, &mut app, "NavPreviewAllowPartialToggle");
    assert_eq!(preview_result(&app, &state).status, NavPathStatus3D::Partial);
    for id in ["NavPreviewAreaToggle", "NavPreviewAreaCost", "NavPreviewAreaInclude", "NavPreviewAreaScope"] {
        assert!(tree.iter().any(|(_, node)| node.name == id), "{id}");
    }
    command(&mut state, &mut app, "NavPreviewAreaReset");
    assert_eq!(state.nav.area_filter, NavAreaFilter3D::default());
    assert_eq!(preview_result(&app, &state).status, NavPathStatus3D::Complete);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
}

#[test]
fn area_filter_preview_applies_to_the_selected_play_agent() {
    let (mut app, mut state) = fixture();
    let agent = app.world.spawn(NavAgent3D::default()).id();
    state.selected = Some(agent);
    begin_navigation_play(&mut app.world, Path::new(""), false);
    state.is_playing = true;
    input(&mut state, &mut app, "NavPreviewAreaCost", "0.25");
    command(&mut state, &mut app, "NavPreviewAreaApplyAgent");
    assert_eq!(nav_agent_area_filter_3d(&app.world, agent), Some(state.nav.area_filter));
    let before = start_polygon_area(&app, &state);
    input(&mut state, &mut app, "NavPreviewAreaId", "7");
    command(&mut state, &mut app, "NavPreviewAreaMarkStart");
    assert_eq!(start_polygon_area(&app, &state), before);
    end_navigation_play(&mut app.world);
    assert_eq!(nav_agent_area_filter_3d(&app.world, agent), Some(NavAreaFilter3D::default()));
}

fn refresh(state: &EditorState, app: &mut App) {
    me_scene::refresh_navmesh_editor_3d(&mut app.world, &state.project_root, |_| None);
}

fn disk_fixture() -> (me_project::StagingDir, App, EditorState, Entity, NavMeshSurface3D) {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let (mut app, mut state) = fixture();
    state.project_root = stage.path().to_owned();
    state.assets_root = stage.path().join("assets");
    fs::create_dir(&state.assets_root).unwrap();
    let surface = NavMeshSurface3D::default();
    let hash = me_scene::navigation::collect_static_nav_geometry_3d(&mut app.world, surface.settings, |_| None).source_geometry_blake3;
    let archive = NavMeshArchiveV1::from_baked(baked_mesh(), hash);
    let (guid, path) = me_asset::navmesh::publish_navmesh_revision(stage.path(), None, "", "AreaTest", "Surface", &archive).unwrap();
    let surface = NavMeshSurface3D { asset_guid: Some(guid), asset_path: path, ..surface };
    let owner = app.world.spawn((me_scene::SceneName("Surface".into()), surface.clone())).id();
    app.tick_edit_only();
    refresh(&state, &mut app);
    assert_eq!(app.world.resource::<NavMeshRegistry3D>().status, NavMeshAssetStatus3D::Ready);
    state.nav.area_open = true;
    (stage, app, state, owner, surface)
}

fn assets(state: &EditorState) -> usize { fs::read_dir(state.assets_root.join("NavMeshes")).unwrap().count() }

#[test]
fn nav_area_persistence_save_binds_new_asset_and_undo_redo_reload() {
    let (_stage, mut app, mut state, owner, old) = disk_fixture();
    let original = state.project_root.join(&old.asset_path);
    let sidecar = me_asset::AssetMeta::sidecar_path(&original);
    let original_bytes = fs::read(&original).unwrap();
    let sidecar_bytes = fs::read(&sidecar).unwrap();
    let history = app.world.resource::<TransactionLog>().undo_len();
    state.nav.area_id = 6;
    assert!(state.nav.area_filter.set_area_cost(6, 2.5));
    command(&mut state, &mut app, "NavPreviewAreaMarkStart");
    assert!(super::areas::dirty(&app));
    assert_eq!(start_polygon_area(&app, &state), Some((0, 6)));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
    assert!(!state.scene_dirty);
    command(&mut state, &mut app, "NavPreviewAreaSave");
    assert!(state.nav.error.is_none(), "{:?}", state.nav.error);
    let saved = app.world.get::<NavMeshSurface3D>(owner).unwrap().clone();
    let saved_full = state.project_root.join(&saved.asset_path);
    assert_ne!(saved.asset_guid, old.asset_guid);
    assert_ne!(saved.asset_path, old.asset_path);
    assert_eq!(fs::read(original).unwrap(), original_bytes);
    assert_eq!(fs::read(sidecar).unwrap(), sidecar_bytes);
    assert!(me_asset::AssetMeta::sidecar_path(&saved_full).is_file());
    assert_eq!(me_nav::decode_navmesh_with_areas(&fs::read(saved_full).unwrap()).unwrap().1, [6, 0, 0]);
    assert_eq!(assets(&state), 4);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history + 1);
    assert_eq!(start_polygon_area(&app, &state), Some((0, 6)));
    assert_eq!(state.nav.area_filter.area_cost(6), Some(2.5));
    assert!(!super::areas::dirty(&app));

    assert!(state.undo(&mut app).is_some());
    refresh(&state, &mut app);
    assert_eq!(app.world.get::<NavMeshSurface3D>(owner), Some(&old));
    assert_eq!(start_polygon_area(&app, &state), Some((0, 0)));
    assert!(state.redo(&mut app).is_some());
    refresh(&state, &mut app);
    assert_eq!(app.world.get::<NavMeshSurface3D>(owner), Some(&saved));
    assert_eq!(start_polygon_area(&app, &state), Some((0, 6)));
    assert!(!super::areas::dirty(&app));
    assert_eq!(assets(&state), 4);
}

#[test]
fn nav_area_persistence_revert_and_no_changes_preserve_assets_and_history() {
    let (_stage, mut app, mut state, owner, old) = disk_fixture();
    let history = app.world.resource::<TransactionLog>().undo_len();
    let enabled = |tree: &UiTree, name| tree.iter().any(|(_, node)| node.name == name && matches!(node.kind, WidgetKind::Button { .. }));
    let build = |app: &App, state: &EditorState| {
        let mut tree = UiTree::new();
        let root = crate::nav_panel::build(&mut tree, app, state, 180.0, 800.0);
        tree.set_root(root);
        tree.compute_layout(180.0, 800.0);
        tree
    };
    let before = build(&app, &state);
    assert!(!enabled(&before, "NavPreviewAreaSave") && !enabled(&before, "NavPreviewAreaRevert"));
    command(&mut state, &mut app, "NavPreviewAreaSave");
    command(&mut state, &mut app, "NavPreviewAreaRevert");
    assert!(state.nav.error.is_none());
    state.nav.area_id = 3;
    assert!(state.nav.area_filter.set_area_cost(3, 0.75));
    command(&mut state, &mut app, "NavPreviewAreaMarkStart");
    let unsaved = build(&app, &state);
    assert!(enabled(&unsaved, "NavPreviewAreaSave") && enabled(&unsaved, "NavPreviewAreaRevert"));
    assert!(unsaved.iter().any(|(_, node)| node.name == "NavPreviewAreasUnsaved"));
    let find = |id| crate::controls_ctx::find_named_rect(&unsaved, id).unwrap();
    let save = find("NavPreviewAreaSave");
    let revert = find("NavPreviewAreaRevert");
    assert!(save.width > 0.0 && save.x + save.width <= 180.0 && save.y + save.height <= revert.y);
    command(&mut state, &mut app, "NavPreviewAreaRevert");
    assert!(state.nav.error.is_none() && !super::areas::dirty(&app));
    assert_eq!(start_polygon_area(&app, &state), Some((0, 0)));
    assert_eq!(state.nav.area_filter.area_cost(3), Some(0.75));
    assert_eq!(app.world.get::<NavMeshSurface3D>(owner), Some(&old));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
    assert!(!state.scene_dirty);
    assert_eq!(assets(&state), 2);
}

#[test]
fn nav_area_persistence_blocks_locked_read_only_play_inactive_and_external_edits() {
    let (_stage, mut app, mut state, owner, old) = disk_fixture();
    let history = app.world.resource::<TransactionLog>().undo_len();
    state.nav.area_id = 7;
    command(&mut state, &mut app, "NavPreviewAreaMarkStart");
    state.locked_entities.insert(owner.to_bits());
    command(&mut state, &mut app, "NavPreviewAreaSave");
    assert_eq!(state.nav.error.as_deref(), Some("Object is locked"));
    state.locked_entities.remove(&owner.to_bits());

    let scene = state.assets_root.join("AreaTest.mscene.ron");
    fs::write(&scene, b"fixture scene").unwrap();
    state.active_scene_path = Some(scene.clone());
    let permissions = fs::metadata(&scene).unwrap().permissions();
    let mut read_only = permissions.clone();
    read_only.set_readonly(true);
    fs::set_permissions(&scene, read_only).unwrap();
    command(&mut state, &mut app, "NavPreviewAreaSave");
    fs::set_permissions(scene, permissions).unwrap();
    assert_eq!(state.nav.error.as_deref(), Some("The scene file is read-only"));

    state.is_playing = true;
    command(&mut state, &mut app, "NavPreviewAreaSave");
    command(&mut state, &mut app, "NavPreviewAreaRevert");
    assert_eq!(start_polygon_area(&app, &state), Some((0, 7)));
    assert_eq!(assets(&state), 2);
    state.is_playing = false;

    app.world.get_mut::<NavMeshSurface3D>(owner).unwrap().enabled = false;
    command(&mut state, &mut app, "NavPreviewAreaSave");
    assert!(state.nav.error.as_deref().unwrap().contains("must be ready"));
    app.world.get_mut::<NavMeshSurface3D>(owner).unwrap().enabled = true;

    let original = state.project_root.join(&old.asset_path);
    let (archive, _) = me_nav::decode_navmesh_with_areas(&fs::read(&original).unwrap()).unwrap();
    let edited = me_nav::encode_navmesh_with_areas(&archive, &[0, 0, 2]).unwrap();
    fs::write(&original, &edited).unwrap();
    command(&mut state, &mut app, "NavPreviewAreaSave");
    assert!(state.nav.error.is_some());
    assert_eq!(fs::read(original).unwrap(), edited);
    assert_eq!(app.world.get::<NavMeshSurface3D>(owner), Some(&old));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
    assert!(!state.scene_dirty);
    assert_eq!(assets(&state), 2);
}
