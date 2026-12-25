use super::*;
use me_ecs::{HierarchyOrder, LocalTransform, SceneActive, SceneRecordId, WorldTransform};
use me_scene::{PrefabInstanceNode, SceneName, TransactionLog};
use me_ui::{UiStyle, WidgetKind};

fn controls(state: &EditorState, app: &App, base: Entity) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("Inspector", WidgetKind::Panel, UiStyle::default());
    tree.set_root(root);
    clear_layout(state);
    build(&mut tree, app, state, root, base, 240.0);
    tree.compute_layout(240.0, 1100.0);
    tree
}

fn click(tree: &UiTree, id: &str, state: &mut EditorState, app: &mut App) {
    let rect = find_rect(tree, id).unwrap();
    assert!(rect.width > 0.0 && rect.height > 0.0);
    assert!(pointer(tree, [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5],
        MouseButton::Left, ElementState::Pressed, state, app));
}

#[test]
fn camera_stack_remove_button_preserves_camera_and_restores_order_masks_and_missing_rows() {
    let mut state = EditorState::default();
    let mut app = crate::build_editor_shell_app(true);
    let camera = Camera3D { projection: CameraProjection::Orthographic, ..Default::default() };
    let overlay = app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(792), camera)).id();
    let stack = CameraStack2D {
        enabled: false, base_layer_mask: 31, overlays: vec![
            CameraStackOverlay2D { camera: RuntimeEntityBinding::Missing(701), layer_mask: 12 },
            CameraStackOverlay2D { camera: RuntimeEntityBinding::Entity { entity: overlay, stable_id: 792 }, layer_mask: 33 },
        ],
    };
    let base = app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(791), camera, stack.clone())).id();
    let other = app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(793), camera, CameraStack2D::default())).id();
    state.select_entity(Some(base), &app);
    let id = format!("{REMOVE_STACK}{}", base.to_bits());
    let history = |app: &App| app.world.resource::<TransactionLog>().undo_len();
    let count = history(&app);
    state.scene_dirty = false;
    let tree = controls(&state, &app, base);
    assert!(state.camera_stack.order.borrow().contains(&id));
    state.select_entity(Some(other), &app);
    click(&tree, &id, &mut state, &mut app);
    assert_eq!(app.world.get::<CameraStack2D>(other), Some(&CameraStack2D::default()));
    state.select_entity(Some(base), &app);
    state.locked_entities.insert(base.to_bits());
    let tree = controls(&state, &app, base);
    assert!(!state.camera_stack.order.borrow().contains(&id));
    command(&id, &mut state, &mut app);
    state.locked_entities.remove(&base.to_bits());
    state.is_paused = true;
    command(&id, &mut state, &mut app);
    state.is_paused = false;
    state.is_playing = true;
    command(&id, &mut state, &mut app);
    state.is_playing = false;
    assert!(find_rect(&tree, &id).is_some());
    assert_eq!(history(&app), count);
    assert!(!state.scene_dirty);
    assert_eq!(app.world.get::<CameraStack2D>(base), Some(&stack));

    let tree = controls(&state, &app, base);
    click(&tree, &id, &mut state, &mut app);
    assert!(app.world.get::<CameraStack2D>(base).is_none());
    assert_eq!(history(&app), count + 1);
    assert!(state.scene_dirty);
    assert_eq!(app.world.get::<Camera3D>(base), Some(&camera));
    assert_eq!(app.world.get::<Camera3D>(overlay), Some(&camera));
    assert!(find_rect(&controls(&state, &app, base), ADD).is_some());
    state.scene_dirty = false;
    command(&id, &mut state, &mut app);
    assert!(!state.scene_dirty && history(&app) == count + 1);
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<CameraStack2D>(base), Some(&stack));
    state.redo(&mut app).unwrap();
    assert!(app.world.get::<CameraStack2D>(base).is_none());
}

#[test]
fn camera_stack_rechecks_rig_dependency_after_layout_and_allows_explicit_unlink() {
    let mut state = EditorState::default();
    let mut app = crate::build_editor_shell_app(true);
    let camera = Camera3D { projection: CameraProjection::Orthographic, ..Default::default() };
    let base = app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(797), camera, CameraStack2D::default())).id();
    state.select_entity(Some(base), &app);
    let id = format!("{REMOVE_STACK}{}", base.to_bits());
    let prior = controls(&state, &app, base);
    let rig = me_render::VirtualCameraRig2D { enabled: false, ..Default::default() };
    state.commit_tx(&mut app, TransactionBatch::set_virtual_camera_2d(base, None, Some(rig))).unwrap();
    let history = |app: &App| app.world.resource::<TransactionLog>().undo_len();
    let before = history(&app);
    state.scene_dirty = false;
    click(&prior, &id, &mut state, &mut app);
    assert_eq!(history(&app), before);
    assert!(!state.scene_dirty);
    controls(&state, &app, base);
    assert!(!state.camera_stack.order.borrow().contains(&id));
    assert_eq!(app.world.get::<CameraStack2D>(base), Some(&CameraStack2D::default()));
    state.commit_tx(&mut app, TransactionBatch::set_virtual_camera_2d(base, None, None)).unwrap();
    let tree = controls(&state, &app, base);
    click(&tree, &id, &mut state, &mut app);
    assert_eq!(history(&app), before + 2);
    assert!(app.world.get::<CameraStack2D>(base).is_none());
    state.undo(&mut app).unwrap();
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<CameraStack2D>(base), Some(&CameraStack2D::default()));
    assert_eq!(app.world.get::<me_render::VirtualCameraRig2D>(base), Some(&rig));
}

#[test]
fn camera_stack_remove_on_linked_prefab_tracks_only_instance_presence_override() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let camera = Camera3D { projection: CameraProjection::Orthographic, far: 912.0, ..Default::default() };
    let stack = CameraStack2D { enabled: false, base_layer_mask: 7, ..Default::default() };
    let original = app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(794), camera, stack.clone())).id();
    let record = me_scene::capture_scene_document(&mut app.world, "Stack").entities.into_iter()
        .find(|record| record.stable_id == 794).unwrap();
    let prefab = me_scene::PrefabAsset { schema_version: me_scene::SCENE_SCHEMA_VERSION, name: "Stack".into(), entities: vec![record] };
    let source = me_scene::PrefabSourceRef { guid: None, path: "assets/Stack.prefab.ron".into() };
    let linked = me_scene::instantiate_linked_prefab(&mut app.world, &prefab, source, me_base::Vec3::ZERO).unwrap()[0];
    state.select_entity(Some(linked), &app);
    assert!(crate::control_actions::handle_unity_command("CompMenu_Camera", &mut state, &mut app, None));
    assert!(crate::control_actions::handle_unity_command("CompCtx_Reset", &mut state, &mut app, None));
    state.close_menus();
    let fields = |app: &App| app.world.get::<PrefabInstanceNode>(linked).unwrap().overridden_fields.clone();
    let camera_fields = fields(&app);
    assert!(camera_fields.contains("camera.far"));
    command(&format!("{REMOVE_STACK}{}", linked.to_bits()), &mut state, &mut app);
    let mut removed_fields = camera_fields.clone();
    removed_fields.insert("camera_stack_2d".into());
    assert_eq!(fields(&app), removed_fields);
    assert!(app.world.get::<CameraStack2D>(linked).is_none());
    assert_eq!(app.world.get::<CameraStack2D>(original), Some(&stack));
    assert_eq!(app.world.get::<Camera3D>(original), Some(&camera));
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<CameraStack2D>(linked), Some(&stack));
    assert_eq!(fields(&app), camera_fields);
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<Camera3D>(linked), Some(&camera));
    assert!(fields(&app).is_empty());
    state.redo(&mut app).unwrap();
    state.redo(&mut app).unwrap();
    assert_eq!(fields(&app), removed_fields);
}

#[test]
fn camera_stack_locate_winner_and_overlay_reveals_live_targets_without_editing_stack() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let camera = Camera3D { projection: CameraProjection::Orthographic, ..Default::default() };
    let make_camera = |world: &mut App, id: u64, order: u32, stack: CameraStack2D, name: &str| {
        world.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, SceneActive(true), SceneRecordId(id),
            SceneName(name.into()), HierarchyOrder(order), camera, stack)).id()
    };
    let overlay = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, SceneActive(true), SceneRecordId(804),
        SceneName("Overlay Target".into()), HierarchyOrder(3), camera)).id();
    let base_stack = CameraStack2D { overlays: vec![CameraStackOverlay2D {
        camera: RuntimeEntityBinding::Entity { entity: overlay, stable_id: 804 }, layer_mask: 8,
    }], ..Default::default() };
    let winner = make_camera(&mut app, 801, 1, base_stack.clone(), "Winning Base");
    let loser_stack = CameraStack2D { enabled: true, base_layer_mask: 15, ..Default::default() };
    let loser = make_camera(&mut app, 802, 2, loser_stack.clone(), "Losing Base");

    let presentation = me_ui_bridge::CanvasScreenPresentation::build(
        &mut app.world, &me_render::ExtractedScene::default(), me_render::CameraStackTarget2D {
            size: [320, 180], max_texture_side: 4096, has_depth: true,
        },
    ).expect("screen camera stack presentation");
    assert!(presentation.plan.diagnostics().iter().any(|row| row.base.entity == loser
        && matches!(row.issue, me_render::CameraStackIssue2D::BaseConflict(identity) if identity.entity == winner)));
    app.world.insert_resource(crate::game_input::GameScreenPlan(Some(presentation)));
    let history = app.world.resource::<TransactionLog>().undo_len();

    state.select_entity(Some(loser), &app);
    state.hierarchy_search = "winning".into();
    command(WINNER, &mut state, &mut app);
    assert_eq!(state.script_ui.reveal_hierarchy.get(), Some(winner));
    assert!(state.hierarchy_search.is_empty());
    assert_eq!(app.world.get::<CameraStack2D>(loser), Some(&loser_stack));
    assert_eq!(app.world.get::<CameraStack2D>(winner), Some(&base_stack));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);

    state.select_entity(Some(winner), &app);
    state.hierarchy_search = "missing".into();
    command(&format!("{LOCATE}0"), &mut state, &mut app);
    assert_eq!(state.script_ui.reveal_hierarchy.get(), Some(overlay));
    assert!(state.hierarchy_search.is_empty());
    assert_eq!(app.world.get::<CameraStack2D>(winner), Some(&base_stack));
    assert_eq!(app.world.get::<CameraStack2D>(loser), Some(&loser_stack));
    assert!(app.world.get::<Camera3D>(overlay).unwrap().active);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
}

#[test]
fn camera_mask_survives_cancelled_exit_and_applies_once() {
    use crate::{scene_leave, state::ActiveModal};
    let mut state = EditorState::default();
    let mut app = crate::build_editor_shell_app(true);
    let camera = Camera3D { projection: CameraProjection::Orthographic, ..Default::default() };
    let stack = CameraStack2D { base_layer_mask: 1 << 31, ..Default::default() };
    let base = app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(1101), camera, stack.clone())).id();
    state.select_entity(Some(base), &app);
    let depth = app.world.resource::<TransactionLog>().undo_len();
    command(MASK_BASE, &mut state, &mut app);
    assert!(!mask_changed(&state));
    assert!(popup::press("CameraStack2D_MaskLayer_31", &mut state, &mut app));
    scene_leave::request(scene_leave::Action::Exit, &mut state, &mut app, None);
    assert_eq!(state.active_modal, ActiveModal::SceneLeave);
    assert!(state.window_action.is_none());
    scene_leave::command("SceneLeaveCancel", &mut state, &mut app, None);
    assert!(mask_changed(&state));
    assert_eq!(app.world.get::<CameraStack2D>(base), Some(&stack));
    assert!(popup::press("CameraStack2D_MaskApply", &mut state, &mut app));
    assert_eq!(app.world.get::<CameraStack2D>(base).unwrap().base_layer_mask, 0);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth + 1);
}

#[test]
fn project_layer_name_in_camera_stack_popup_keeps_bit_31_and_undo() {
    use crate::state::tag_layers;
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = stage.path().canonicalize().unwrap();
    let mut state = EditorState::for_project(root.clone(), root);
    tag_layers::open(&mut state);
    assert!(tag_layers::command(&mut state, "TagManagerPrevLayer"));
    assert!(tag_layers::command(&mut state, "TagManagerLayer"));
    assert!(tag_layers::insert(&mut state, "Glow"));
    assert!(tag_layers::command(&mut state, "TagManagerSaveLayer"));
    state.active_modal = crate::state::ActiveModal::None;
    let mut app = crate::build_editor_shell_app(true);
    let camera = Camera3D { projection: CameraProjection::Orthographic, ..Default::default() };
    let stack = CameraStack2D { base_layer_mask: 1 << 31, ..Default::default() };
    let base = app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(1101), camera, stack.clone())).id();
    state.select_entity(Some(base), &app);
    let mut tree = controls(&state, &app, base);
    let root = tree.iter().find(|(_, n)| n.name == "Inspector").unwrap().0;
    popup::open_mask(&mut state, base, None, stack.clone());
    popup::attach(&mut tree, root, &state, &mut app, [600.0, 900.0]);
    assert!(tree.iter().any(|(_, n)| n.name == "CameraStack2D_MaskLayer_31::lbl"
        && matches!(&n.kind, WidgetKind::Label { text, .. } if text == "Glow (31)")));
    assert!(popup::press("CameraStack2D_MaskLayer_31", &mut state, &mut app));
    assert_eq!(app.world.get::<CameraStack2D>(base), Some(&stack));
    assert!(popup::press("CameraStack2D_MaskApply", &mut state, &mut app));
    assert_eq!(app.world.get::<CameraStack2D>(base).unwrap().base_layer_mask, 0);
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<CameraStack2D>(base), Some(&stack));
}
