use super::*;
use crate::{controls::EditorInputController, workspace::find_rect};
use me_asset::AssetMeta;
use me_project::StagingDir;
use me_scene::{PrefabAsset, PrefabInstanceNode, SceneName, TransactionLog};
use me_ui::WidgetKind;
use std::fs;
use winit::{event::{ElementState, MouseButton}, keyboard::ModifiersState};

const FIXTURE: &str = "assets/prefab-nested-instances";
const PARENT: &str = "assets/prefab-nested-instances/Prefabs/P.prefab.ron";
const CHILD: &str = "assets/prefab-nested-instances/Prefabs/C.prefab.ron";
const SCENE: &str = "assets/prefab-nested-instances/scenes/TwoInstances.mscene.ron";

fn staged() -> (StagingDir, EditorState, App) {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let artifacts = repo.join("tmp/docs-artifacts/subtask_96422176");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = StagingDir::new(&artifacts).unwrap();
    let mut state = EditorState::default();
    state.project_root = stage.path().canonicalize().unwrap();
    state.assets_root = state.project_root.join("assets");
    state.current_dir = state.assets_root.clone();
    crate::headless_canvas::copy_fixture(&repo.join(FIXTURE), &state.project_root.join(FIXTURE)).unwrap();
    let app = crate::build_editor_app(true);
    (stage, state, app)
}

fn inspect(state: &mut EditorState, path: &str) {
    state.focus_panel = FocusPanel::Project;
    let path = state.project_root.join(path);
    crate::control_actions::inspect_asset(state, path);
}

fn layout(state: &EditorState, app: &App) -> UiTree {
    prefab::clear_frame(state);
    let mut tree = UiTree::new();
    let panel = crate::inspector_panel::build_inspector(&mut tree, app, state, 200.0, 300.0);
    tree.set_root(panel);
    tree.compute_layout(200.0, 300.0);
    if place_focus(&mut tree, state) { tree.compute_layout(200.0, 300.0); }
    tree
}

fn pointer(tree: &UiTree, id: &str, state: &mut EditorState, app: &mut App) {
    let rect = find_rect(tree, id).unwrap_or_else(|| panic!("Missing {id}"));
    let point = [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0];
    assert_eq!(crate::controls_ctx::hover_name(tree, point[0], point[1]), id);
    let mut input = EditorInputController::default();
    input.cursor_px = point;
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, tree, state, app, None);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, tree, state, app, None);
}

fn press(id: &str, state: &mut EditorState, app: &mut App) {
    state.focus_panel = FocusPanel::Inspector;
    state.prefab_asset_focus = true;
    prefab::focus(state, id.to_owned());
    let tree = layout(state, app);
    assert!(state.prefab_ui.tab_order.borrow().iter().any(|entry| entry == id), "Disabled {id}");
    assert_eq!(find_rect(&tree, ANCHOR).unwrap().width, 200.0);
    pointer(&tree, id, state, app);
}

fn history_key(code: KeyCode, modifiers: ModifiersState, state: &mut EditorState, app: &mut App) {
    let mut input = EditorInputController::default();
    input.modifiers = modifiers;
    input.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, state, app, None);
}

fn record(asset: &PrefabAsset, member: u64) -> &EntityRecord {
    asset.entities.iter().find(|record| record.stable_id == member).unwrap()
}

fn payload(path: &Path) -> PrefabAsset { ron::from_str(&fs::read_to_string(path).unwrap()).unwrap() }

fn scene_colors(app: &mut App) -> [[f32; 4]; 4] {
    let mut query = app.world.query::<(me_ecs::Entity, &me_scene::UiImage)>();
    let colors: BTreeMap<_, _> = query.iter(&app.world).filter_map(|(entity, image)| Some((me_scene::scene_record_id(&app.world, entity)?, image.color))).collect();
    [121, 131, 221, 231].map(|member| colors[&member])
}

#[test]
fn prefab_nested_asset_passive_inspector_previews_selected_source_until_workspace_opens() {
    let (_stage, mut state, mut app) = staged();
    inspect(&mut state, CHILD);
    let path = state.project_root.join(CHILD);
    let preview = |tree: &UiTree| {
        tree.iter().filter_map(|(_, n)| match &n.kind {
            WidgetKind::ViewportSlot { view_id, title }
                if *view_id == crate::project_panel::thumbnails::INSPECTOR_PREVIEW => Some(PathBuf::from(title)),
            _ => None,
        }).collect::<Vec<_>>()
    };
    let tree = layout(&state, &app);
    assert_eq!(preview(&tree), [path]);
    let rect = find_rect(&tree, "AssetInspectorPreview").unwrap();
    assert!(rect.width > 100.0 && rect.height >= 48.0);
    assert!(rect.y >= find_rect(&tree, OPEN).unwrap().y + 20.0);
    state.focus_panel = FocusPanel::Inspector;
    state.prefab_asset_focus = true;
    pointer(&layout(&state, &app), "AssetPreviewMagnify", &mut state, &mut app);
    let tree = layout(&state, &app);
    assert!(tree.iter().any(|(_, node)| node.accessible_label.as_deref() == Some("Fit entire preview")));
    pointer(&tree, OPEN, &mut state, &mut app);
    assert!(session(&state).is_some());
    assert!(preview(&layout(&state, &app)).is_empty());
}

#[test]
fn prefab_nested_asset_visit_child_and_return_keeps_parent_draft_and_undo() {
    let (_stage, mut state, mut app) = staged();
    let (p, c) = (state.project_root.join(PARENT), state.project_root.join(CHILD));
    let original = [fs::read(&p).unwrap(), fs::read(&c).unwrap()];
    inspect(&mut state, PARENT);
    press(OPEN, &mut state, &mut app);
    let before = session(&state).unwrap().workspace.authored().clone();
    press("PrefabNestedAssetRevertField_21/ui_image.color", &mut state, &mut app);
    let draft = session(&state).unwrap().workspace.authored().clone();
    assert_ne!(draft, before);
    press(&format!("{LOCATE}20"), &mut state, &mut app);
    assert_eq!(state.selected_asset.as_deref(), Some(c.as_path()));
    assert!(session(&state).is_none());
    press(RETURN, &mut state, &mut app);
    assert_eq!(state.selected_asset.as_deref(), Some(p.as_path()));
    assert_eq!(session(&state).unwrap().workspace.authored(), &draft);
    // No intervening redraw. The tab order still describes the child view.
    history_key(KeyCode::KeyZ, ModifiersState::CONTROL, &mut state, &mut app);
    assert_eq!(session(&state).unwrap().workspace.authored(), &before);
    history_key(KeyCode::KeyY, ModifiersState::CONTROL, &mut state, &mut app);
    assert_eq!(session(&state).unwrap().workspace.authored(), &draft);
    press(INSERT, &mut state, &mut app);
    assert!(session(&state).unwrap().form.is_some());
    history_key(KeyCode::KeyZ, ModifiersState::CONTROL, &mut state, &mut app);
    history_key(KeyCode::KeyS, ModifiersState::CONTROL, &mut state, &mut app);
    assert_eq!(session(&state).unwrap().workspace.authored(), &draft);
    assert_eq!([fs::read(&p).unwrap(), fs::read(&c).unwrap()], original);
}

#[test]
fn prefab_nested_asset_replays_parent_revert_scopes_and_independent_history() {
    let (_stage, mut state, mut app) = staged();
    let p = state.project_root.join(PARENT);
    let c = state.project_root.join(CHILD);
    let scene = state.project_root.join(SCENE);
    state.open_scene_document(&scene, &mut app).unwrap();
    let red = [1., 0., 0., 1.];
    let green = [0., 1., 0., 1.];
    let blue_color = [0., 0., 1., 1.];
    let yellow = [1., 1., 0., 1.];
    assert_eq!(scene_colors(&mut app), [green, red, yellow, red]);
    let guid = fs::read(AssetMeta::sidecar_path(&p)).unwrap();
    let child_meta = fs::read(AssetMeta::sidecar_path(&c)).unwrap();
    let c_before = fs::read(&c).unwrap();
    let mut blue = payload(&c);
    blue.entities.iter_mut().find(|record| record.stable_id == 11).unwrap().ui_image.as_mut().unwrap().color = blue_color;
    fs::write(&c, ron::to_string(&blue).unwrap()).unwrap();
    let blue_bytes = fs::read(&c).unwrap();
    assert_ne!(blue_bytes, c_before);
    let original = fs::read(&p).unwrap();
    let original_asset = payload(&p);
    let scene_history = app.world.resource::<TransactionLog>().undo_labels();

    inspect(&mut state, PARENT);
    press(OPEN, &mut state, &mut app);
    let opened = session(&state).unwrap().workspace.authored().clone();
    let tree = layout(&state, &app);
    assert!(tree.iter().filter(|(_, node)| node.name.starts_with("PrefabNestedAsset::Source20::")).count() > 1);
    press(RESCAN, &mut state, &mut app);
    assert_eq!(scene_colors(&mut app), [green, blue_color, yellow, blue_color]);
    press("PrefabNestedAssetRevertField_21/ui_image.color", &mut state, &mut app);
    assert!(record(session(&state).unwrap().workspace.authored(), 21).prefab_link.as_ref().unwrap().overridden_fields.is_empty());
    history_key(KeyCode::KeyZ, ModifiersState::CONTROL, &mut state, &mut app);
    assert_eq!(session(&state).unwrap().workspace.authored(), &opened);
    history_key(KeyCode::KeyZ, ModifiersState::CONTROL | ModifiersState::SHIFT, &mut state, &mut app);
    assert_ne!(session(&state).unwrap().workspace.authored(), &opened);
    press(CANCEL, &mut state, &mut app);
    assert_eq!(fs::read(&p).unwrap(), original);

    press(OPEN, &mut state, &mut app);
    press("PrefabNestedAssetRevertComponent_21/ui_image", &mut state, &mut app);
    press(UNDO, &mut state, &mut app);
    press("PrefabNestedAssetRevertPosition_20", &mut state, &mut app);
    press(SAVE, &mut state, &mut app);
    assert_eq!(scene_colors(&mut app), [blue_color, blue_color, yellow, blue_color]);
    let saved = payload(&p);
    assert_eq!(record(&saved, 21).ui_image.as_ref().unwrap().color, blue_color);
    assert_eq!(record(&saved, 31).prefab_link, record(&original_asset, 31).prefab_link);
    assert_eq!(record(&saved, 30).rect_transform, record(&original_asset, 30).rect_transform);
    assert_eq!(record(&saved, 20).rect_transform, record(&original_asset, 20).rect_transform);
    assert_eq!(record(&saved, 22).ui_slider, record(&original_asset, 22).ui_slider);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&p)).unwrap(), guid);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&c)).unwrap(), child_meta);
    assert_eq!(fs::read(&c).unwrap(), blue_bytes);
    let bytes = fs::read(&p).unwrap();
    press(CANCEL, &mut state, &mut app);
    press(OPEN, &mut state, &mut app);
    press(SAVE, &mut state, &mut app);
    assert_eq!(fs::read(&p).unwrap(), bytes);
    assert_eq!(app.world.resource::<TransactionLog>().undo_labels(), scene_history);
}

fn save_button(state: &mut EditorState, app: &mut App) {
    state.focus_panel = FocusPanel::Hierarchy;
    state.open_menu = OpenMenu::HierContext;
    state.context_pos = [20.0, 20.0];
    let mut tree = UiTree::new();
    let root = tree.spawn("TestWindow", WidgetKind::Panel, UiStyle { width: Some(880.0), height: Some(640.0), ..Default::default() });
    tree.set_root(root);
    tree.compute_layout(880.0, 640.0);
    crate::menus::attach_active_popover(&mut tree, root, app, state, 880.0, 640.0);
    tree.compute_layout(880.0, 640.0);
    pointer(&tree, "SavePrefabBtn", state, app);
}

#[test]
fn prefab_nested_asset_save_button_preserves_links_and_rejects_partial_capture() {
    let (_stage, mut state, mut app) = staged();
    let child_path = state.project_root.join(CHILD);
    let source = state.prefab_workspace_source(&child_path).unwrap();
    let child = payload(&child_path);
    let owner = app.world.spawn((SceneName("CapturedParent".into()), me_ecs::LocalTransform::IDENTITY)).id();
    let l = me_scene::instantiate_linked_prefab(&mut app.world, &child, source.clone(), me_base::Vec3::X).unwrap();
    let r = me_scene::instantiate_linked_prefab(&mut app.world, &child, source, me_base::Vec3::Y).unwrap();
    for root in [l[0], r[0]] { app.world.entity_mut(root).insert(me_ecs::ParentEntity(owner)); }
    let output = state.assets_root.join("Prefabs/CapturedParent.prefab.ron");
    state.select_entity(Some(l[0]), &mut app);
    save_button(&mut state, &mut app);
    assert!(!state.assets_root.join("Prefabs/NestedUnit.prefab.ron").exists());
    state.select_entity(Some(owner), &mut app);
    app.world.entity_mut(l[1]).remove::<me_ecs::ParentEntity>();
    save_button(&mut state, &mut app);
    assert!(!output.exists());
    app.world.entity_mut(l[1]).insert(me_ecs::ParentEntity(l[0]));
    let attachment = app.world.spawn((SceneName("Attached".into()), me_ecs::LocalTransform::IDENTITY, me_ecs::ParentEntity(r[0]))).id();
    save_button(&mut state, &mut app);
    assert!(!output.exists());
    app.world.despawn(attachment);

    save_button(&mut state, &mut app);
    assert_eq!(state.selected_asset.as_deref(), Some(output.as_path()));
    let asset = payload(&output);
    let ids = [l, r].map(|position| <[_; 3]>::try_from(position).unwrap().map(|member| me_scene::scene_record_id(&app.world, member).unwrap()));
    for [root, image, control] in ids {
        assert_eq!(record(&asset, image).prefab_link.as_ref().unwrap().instance_root_id, root);
        assert_eq!(record(&asset, control).ui_slider.as_ref().unwrap().target_graphic, me_scene::CanvasEntityBinding::Entity(image));
    }
    assert_ne!(ids[0][0], ids[1][0]);
    assert!(app.world.get::<PrefabInstanceNode>(owner).is_some());
    let before = fs::read(&output).unwrap();
    press(OPEN, &mut state, &mut app);
    press(SAVE, &mut state, &mut app);
    assert_eq!(fs::read(&output).unwrap(), before);
}

fn enter(index: usize, value: &str, state: &mut EditorState, app: &mut App) {
    press(&format!("{INPUT}{index}"), state, app);
    EditorInputController::default().handle_ime_commit(value, state);
}

#[test]
fn prefab_nested_blank_reference_repair_clears_only_selected_binding_before_removal() {
    let (_stage, mut state, mut app) = staged();
    let path = state.project_root.join(PARENT);
    let child_path = state.project_root.join(CHILD);
    let child_before = fs::read(&child_path).unwrap();
    let mut parent = payload(&path);
    parent.entities[0].ui_navigation = Some(me_scene::SerializedUiNavigation {
        mode: me_scene::NavigationMode::Explicit,
        select_on_right: me_scene::CanvasEntityBinding::Entity(21),
        select_on_left: me_scene::CanvasEntityBinding::Entity(31),
        ..Default::default()
    });
    fs::write(&path, ron::to_string(&parent).unwrap()).unwrap();
    let parent_before = fs::read(&path).unwrap();
    inspect(&mut state, PARENT);
    press(OPEN, &mut state, &mut app);
    press(&format!("{REMOVE}20"), &mut state, &mut app);
    layout(&state, &app);
    assert!(!state.prefab_ui.tab_order.borrow().iter().any(|id| id == CONFIRM));
    press(&format!("{REPAIR}0"), &mut state, &mut app);
    press(ACCEPT, &mut state, &mut app);
    let session = session(&state).unwrap();
    assert!(session.form.is_none());
    assert!(session.removal.as_ref().unwrap().1.inbound_references.is_empty());
    assert_eq!(fs::read(&path).unwrap(), parent_before);
    press(CONFIRM, &mut state, &mut app);
    press(SAVE, &mut state, &mut app);
    let saved = payload(&path);
    assert!(saved.entities.iter().all(|record| record.stable_id != 21));
    let nav = saved.entities[0].ui_navigation.unwrap();
    assert_eq!(nav.select_on_right, me_scene::CanvasEntityBinding::Unassigned);
    assert_eq!(nav.select_on_left, me_scene::CanvasEntityBinding::Entity(31));
    assert_eq!(fs::read(&child_path).unwrap(), child_before);
}

#[test]
fn prefab_nested_asset_replays_embed_move_field_repair_and_remove() {
    let (_stage, mut state, mut app) = staged();
    let p = state.project_root.join(PARENT);
    let c = state.project_root.join(CHILD);
    let child_bytes = fs::read(&c).unwrap();
    let mut asset = payload(&p);
    asset.entities[0].ui_navigation = record(&asset, 22).ui_navigation;
    let nav = asset.entities[0].ui_navigation.as_mut().unwrap();
    nav.mode = me_scene::NavigationMode::Explicit;
    nav.select_on_right = me_scene::CanvasEntityBinding::Entity(21);
    fs::write(&p, ron::to_string(&asset).unwrap()).unwrap();

    inspect(&mut state, PARENT);
    press(OPEN, &mut state, &mut app);
    press(INSERT, &mut state, &mut app);
    enter(0, CHILD, &mut state, &mut app);
    press(ACCEPT, &mut state, &mut app);
    let added = session(&state).unwrap().workspace.authored().entities.iter().find(|record| record.stable_id != 20 && record.stable_id != 30
        && record.prefab_link.as_ref().is_some_and(|link| link.instance_root_id == record.stable_id)).unwrap().stable_id;
    press(&format!("{MOVE}{added}"), &mut state, &mut app);
    enter(1, "0", &mut state, &mut app);
    enter(2, "(4.0,5.0,6.0)", &mut state, &mut app);
    enter(3, "(12.0,13.0)", &mut state, &mut app);
    press(ACCEPT, &mut state, &mut app);
    let moved = record(session(&state).unwrap().workspace.authored(), added);
    assert_eq!(moved.sibling_index, 0);
    assert_eq!(moved.translation, [4.0, 5.0, 6.0]);
    assert_eq!(moved.rect_transform.unwrap().anchored_position, [12.0, 13.0]);

    press(&format!("{EDIT}21"), &mut state, &mut app);
    enter(1, "(0.0,0.0,1.0,1.0)", &mut state, &mut app);
    press(ACCEPT, &mut state, &mut app);
    assert_eq!(record(session(&state).unwrap().workspace.authored(), 21).ui_image.as_ref().unwrap().color, [0., 0., 1., 1.]);

    press(&format!("{REMOVE}20"), &mut state, &mut app);
    layout(&state, &app);
    assert!(!state.prefab_ui.tab_order.borrow().iter().any(|id| id == CONFIRM));
    press(&format!("{REPAIR}0"), &mut state, &mut app);
    enter(1, "Entity(31)", &mut state, &mut app);
    press(ACCEPT, &mut state, &mut app);
    press(CONFIRM, &mut state, &mut app);
    press(SAVE, &mut state, &mut app);
    let saved = payload(&p);
    assert!(saved.entities.iter().all(|record| record.prefab_link.as_ref().is_none_or(|link| link.instance_root_id != 20)));
    assert_eq!(saved.entities[0].ui_navigation.unwrap().select_on_right, me_scene::CanvasEntityBinding::Entity(31));
    assert_eq!(fs::read(&c).unwrap(), child_bytes);
}
