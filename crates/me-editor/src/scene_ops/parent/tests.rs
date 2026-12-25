use super::*;
use me_base::{Quat, Vec3};
use me_ecs::{SiblingOrdinal, WorldTransform};
use me_scene::{PrefabInstanceNode, PrefabSourceState, SceneActive, TransactionLog};

fn parent(app: &App, node: Entity) -> Option<Entity> {
    app.world.get::<ParentEntity>(node).map(|p| p.0)
}

fn undo_len(app: &App) -> usize {
    app.world.resource::<TransactionLog>().undo_len()
}

#[test]
fn wrapper_preserves_affine_pose_and_sibling_slot_across_history() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let base = LocalTransform::from_trs(Vec3::new(3.0, 4.0, 5.0), Quat::from_rotation_z(0.7), Vec3::new(3.0, 2.0, 1.0));
    let local = LocalTransform::from_trs(Vec3::new(7.0, -1.0, 9.0), Quat::from_rotation_x(0.3), Vec3::new(2.0, 0.5, 3.0));
    let owner = app.world.spawn((base, WorldTransform::IDENTITY)).id();
    let mut node = |index, trs| app.world.spawn((ParentEntity(owner), SiblingIndex(4), SiblingOrdinal(index), trs, WorldTransform::IDENTITY)).id();
    let right = node(2, LocalTransform::IDENTITY);
    let child = node(1, local);
    let left = node(0, LocalTransform::IDENTITY);
    state.select_entity(Some(child), &app);
    let before = WorldTransform::from_affine(base.to_affine() * local.to_affine());
    let check = |app: &App, wrapper| {
        assert_eq!(parent(app, wrapper), Some(owner));
        assert_eq!(parent(app, child), Some(wrapper));
        assert_eq!(canvas_ops::siblings(&app.world, Some(owner)), [left, wrapper, right]);
        let wrapper_trs = *app.world.get::<LocalTransform>(wrapper).unwrap();
        let child_trs = *app.world.get::<LocalTransform>(child).unwrap();
        assert_eq!(wrapper_trs, LocalTransform { translation: local.translation, ..LocalTransform::IDENTITY });
        assert_eq!(child_trs, LocalTransform { translation: [0.0; 3], ..local });
        let pose = WorldTransform::from_affine(base.to_affine() * wrapper_trs.to_affine() * child_trs.to_affine());
        assert!(pose.matrix.iter().zip(before.matrix).all(|(a, b)| (a - b).abs() < 1e-4));
    };
    state.create_empty_parent_selected(&mut app);
    let first = state.selected.unwrap();
    check(&app, first);
    assert_eq!(undo_len(&app), 1);
    assert_eq!(state.undo(&mut app).as_deref(), Some("create_empty_parent"));
    assert!(app.world.get_entity(first).is_err());
    assert_eq!(parent(&app, child), Some(owner));
    assert_eq!(app.world.get::<LocalTransform>(child), Some(&local));
    assert_eq!(canvas_ops::siblings(&app.world, Some(owner)), [left, child, right]);
    for node in [left, child, right] { assert_eq!(app.world.get::<SiblingIndex>(node), Some(&SiblingIndex(4))); }
    assert!(state.redo(&mut app).is_some());
    let second = parent(&app, child).unwrap();
    assert_ne!(first, second);
    check(&app, second);
}

#[test]
fn empty_child_and_root_wrapper_rebind_after_two_undos() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.spawn_gameobject("child", None, &mut app);
    assert_eq!(undo_len(&app), 0);
    let child = app.world.spawn((SceneName("Child".into()), LocalTransform::IDENTITY)).id();
    state.select_entity(Some(child), &app);
    state.create_empty_parent_selected(&mut app);
    let wrapper = parent(&app, child).unwrap();
    assert_eq!(parent(&app, wrapper), None);
    state.spawn_gameobject("child", Some(wrapper), &mut app);
    let extra = state.selected.unwrap();
    assert_eq!(parent(&app, extra), Some(wrapper));
    assert_eq!(app.world.get::<LocalTransform>(extra), Some(&LocalTransform::IDENTITY));
    assert_eq!(app.world.get::<SceneTag>(extra).unwrap().0, "Untagged");
    assert_eq!(undo_len(&app), 2);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Create GameObject"));
    assert!(app.world.get_entity(extra).is_err());
    assert_eq!(parent(&app, child), Some(wrapper));
    assert!(state.undo(&mut app).is_some());
    assert_eq!(parent(&app, child), None);
    assert!(state.redo(&mut app).is_some());
    assert!(state.redo(&mut app).is_some());
    let replacement = parent(&app, child).unwrap();
    assert_ne!(replacement, wrapper);
    let children = canvas_ops::siblings(&app.world, Some(replacement));
    assert_eq!(children.len(), 2);
    assert_eq!(children[0], child);
    assert_ne!(children[1], extra);
    assert_eq!(parent(&app, children[1]), Some(replacement));
    assert_eq!(app.world.get::<LocalTransform>(children[1]), Some(&LocalTransform::IDENTITY));
    assert_eq!(app.world.get::<SceneTag>(children[1]).unwrap().0, "Untagged");
    assert_eq!(app.world.get::<SceneName>(children[1]).unwrap().0, "GameObject");
}

#[test]
fn ui_wrapper_keeps_the_original_anchor_space() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let canvas = app.world.spawn((LocalTransform::IDENTITY, me_scene::UiCanvas::default())).id();
    let rect = RectTransform { anchor_min: [0.1, 0.2], anchor_max: [0.8, 0.9], anchored_position: [13.0, 7.0], ..Default::default() };
    let child = app.world.spawn((LocalTransform::IDENTITY, ParentEntity(canvas), rect)).id();
    state.select_entity(Some(child), &app);
    state.create_empty_parent_selected(&mut app);
    let wrapper = parent(&app, child).unwrap();
    assert_ne!(wrapper, canvas);
    assert_eq!(app.world.get::<RectTransform>(wrapper), Some(&canvas_ops::stretch_rect()));
    assert_eq!(app.world.get::<RectTransform>(child), Some(&rect));
    assert!(state.undo(&mut app).is_some());
    assert_eq!(parent(&app, child), Some(canvas));
    assert_eq!(app.world.get::<RectTransform>(child), Some(&rect));
}

#[test]
fn failed_wrapper_rolls_back_spawn_and_leaves_history_clean() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let child = app.world.spawn(LocalTransform::IDENTITY).id();
    let count = app.world.entities().len();
    let spawn = empty_node("Invalid".into(), "Untagged", LocalTransform::IDENTITY, None, 0, false);
    let wrap = SceneOp::WrapWithSpawnedParent { entity_bits: child.to_bits(), parent_index: 1, new_local: LocalTransform::IDENTITY };
    let batch = TransactionBatch { label: "invalid wrapper".into(), ops: vec![spawn, wrap] };
    assert!(!app.world.resource::<TransactionLog>().dry_run(&app.world, &batch).valid);
    assert!(state.commit_tx(&mut app, batch).is_none());
    assert_eq!(app.world.entities().len(), count);
    assert_eq!(parent(&app, child), None);
    assert_eq!(undo_len(&app), 0);
}

#[test]
fn active_inherits_beyond_64_levels_and_undo_restores_absent_flag() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let root = app.world.spawn(LocalTransform::IDENTITY).id();
    let leaf = (0..80).fold(root, |p, _| app.world.spawn((ParentEntity(p), LocalTransform::IDENTITY)).id());
    state.select_entity(Some(root), &app);
    state.toggle_active_selected(&mut app);
    assert!(!EditorState::is_entity_active(&app, leaf));
    assert_eq!(undo_len(&app), 1);
    assert!(state.undo(&mut app).is_some());
    assert!(app.world.get::<SceneActive>(root).is_none());
    assert!(EditorState::is_entity_active(&app, leaf));
    assert!(state.redo(&mut app).is_some());
    assert!(!EditorState::is_entity_active(&app, leaf));
    state.toggle_active_selected(&mut app);
    assert!(EditorState::is_entity_active(&app, leaf));
    app.world.entity_mut(root).insert(ParentEntity(leaf));
    assert!(!EditorState::is_entity_active(&app, leaf));
}

#[test]
fn play_and_prefab_members_cannot_be_restructured() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let root = app.world.spawn(LocalTransform::IDENTITY).id();
    let child = app.world.spawn((LocalTransform::IDENTITY, ParentEntity(root))).id();
    state.select_entity(Some(child), &app);
    let count = app.world.entities().len();
    state.is_playing = true;
    state.toggle_active_selected(&mut app);
    state.create_empty_parent_selected(&mut app);
    state.spawn_gameobject("child", Some(child), &mut app);
    assert!(app.world.get::<SceneActive>(child).is_none());
    assert_eq!(app.world.entities().len(), count);
    state.is_playing = false;
    app.world.entity_mut(child).insert(PrefabInstanceNode {
        source: Default::default(), instance_root: root, instance_root_id: 1, source_entity_id: 2,
        source_state: PrefabSourceState::MissingAsset, overridden_fields: Default::default(), audio_tracked: false,
    });
    state.create_empty_parent_selected(&mut app);
    state.spawn_gameobject("child", Some(child), &mut app);
    assert_eq!(parent(&app, child), Some(root));
    assert!(state.prefab_ui.lock_notice.is_some());
    assert_eq!(app.world.entities().len(), count);
    assert_eq!(undo_len(&app), 0);
}
