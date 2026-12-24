use super::*;

mod cut_animation;
mod document;

#[test]
fn hierarchy_path_copies_all_ancestors_and_preserves_last_success_on_failure() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let root = app.world.spawn(SceneName("世界".into())).id();
    let mut leaf = root;
    let mut expected = String::from("世界");
    for n in 1..=48 {
        let name = format!("Child {n}");
        expected.push('/');
        expected.push_str(&name);
        leaf = app.world.spawn((SceneName(name), ParentEntity(leaf))).id();
    }
    state.selected = Some(leaf);
    let mut written = String::new();
    state.copy_hierarchy_path_with(&app, |text| { written.push_str(text); true });
    assert_eq!(written, expected);
    assert_eq!(state.clipboard_text, expected);

    state.selected = Some(root);
    state.copy_hierarchy_path_with(&app, |_| false);
    assert_eq!(state.console_logs.back().unwrap().level, "WARN");
    assert_eq!(state.clipboard_text, expected);
    app.world.entity_mut(root).insert(ParentEntity(leaf));
    state.copy_hierarchy_path_with(&app, |_| panic!("cycle must not reach clipboard"));
    app.world.despawn(leaf);
    state.copy_hierarchy_path_with(&app, |_| panic!("broken link must not reach clipboard"));
    assert_eq!(state.clipboard_text, expected);
}
use me_scene::{PrefabInstanceNode, PrefabSourceState, RectTransform, RuntimeCanvasEntityBinding as Binding,
    SceneStatic, SceneTag, TransientSceneEntity, UiCanvas, UiDragSource, UiImage, UiInputField, UiText};
use me_script::{ScriptComponents, ScriptEntityRef, ScriptFieldEntry, ScriptFieldValue, ScriptSlot};

fn local() -> LocalTransform {
    LocalTransform { translation: [3.0, 4.0, 5.0], rotation: [0.0, 0.0, 1.0, 0.0], scale: [2.0, 3.0, 1.0], ..LocalTransform::IDENTITY }
}

fn fixture() -> (EditorState, App, Entity, Entity, Entity) {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let parent = app.world.spawn((SceneName("Canvas".into()), UiCanvas::default(), LocalTransform::IDENTITY)).id();
    let root = app.world.spawn((SceneName("Panel".into()), SceneTag("Widget".into()), SceneStatic(true), SceneActive(false),
        ParentEntity(parent), local(), UiImage::default(), RectTransform { size_delta: [211.0, 83.0], ..Default::default() })).id();
    let input = app.world.spawn((SceneName("Input".into()), ParentEntity(root), UiInputField::default())).id();
    let text = app.world.spawn((SceneName("Label".into()), ParentEntity(input), UiText::default())).id();
    app.world.get_mut::<UiInputField>(input).unwrap().text_entity = Binding::bind(text);
    let mut scripts = ScriptComponents::default();
    scripts.add_slot(ScriptSlot {
        enabled: false, execution_priority: -4, script_path: "assets/panel.js".into(),
        fields: vec![("label", text), ("canvas", parent)].into_iter().map(|(name, entity)| ScriptFieldEntry {
            name: name.into(), value: ScriptFieldValue::EntityRef(ScriptEntityRef::bind(entity)),
        }).collect(),
        ..Default::default()
    }).unwrap();
    app.world.entity_mut(root).insert((scripts, UiDragSource { preview_entity: Binding::bind(parent), ..Default::default() }));
    state.select_entity(Some(root), &app);
    (state, app, parent, root, text)
}

fn named(app: &mut App, name: &str) -> Entity {
    app.world.query::<(Entity, &SceneName)>().iter(&app.world).find(|(_, n)| n.0 == name).unwrap().0
}

fn assert_tree(app: &App, root: Entity, parent: Option<Entity>, external: Entity, dx: f32) -> Entity {
    let world = &app.world;
    assert_eq!(world.get::<ParentEntity>(root).map(|p| p.0), parent);
    let mut expected = local();
    expected.translation[0] += dx;
    assert_eq!(world.get::<LocalTransform>(root), Some(&expected));
    assert_eq!(world.get::<SceneActive>(root), Some(&SceneActive(false)));
    assert_eq!(world.get::<SceneStatic>(root), Some(&SceneStatic(true)));
    assert_eq!(world.get::<SceneTag>(root).unwrap().0, "Widget");
    assert_eq!(world.get::<RectTransform>(root).unwrap().size_delta, [211.0, 83.0]);
    assert!(world.get::<UiImage>(root).is_some());
    assert_eq!(world.get::<UiDragSource>(root).unwrap().preview_entity.resolve(world), Some(external));
    let slot = &world.get::<ScriptComponents>(root).unwrap().slots[0];
    assert!(!slot.enabled);
    assert_eq!(slot.execution_priority, -4);
    let target = |i: usize| {
        let ScriptFieldValue::EntityRef(reference) = slot.fields[i].value else { panic!("missing entity field") };
        reference.target(world).unwrap()
    };
    assert_eq!(target(1), external);
    let text = target(0);
    assert!(world.get::<UiText>(text).is_some());
    let input = world.get::<ParentEntity>(text).unwrap().0;
    assert_eq!(world.get::<ParentEntity>(input).unwrap().0, root);
    assert_eq!(world.get::<UiInputField>(input).unwrap().text_entity.resolve(world), Some(text));
    text
}

#[test]
fn clipboard_paste_and_duplicate_keep_nested_ui_scripts_and_independent_references() {
    let (mut state, mut app, parent, root, text) = fixture();
    state.copy_selected_entity(&mut app);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
    state.duplicate_selected(&mut app);
    let duplicate = state.selected.unwrap();
    assert_ne!(duplicate, root);
    assert_eq!(app.world.get::<SceneName>(duplicate).unwrap().0, "Panel (1)");
    let duplicate_text = assert_tree(&app, duplicate, Some(parent), parent, 0.0);
    assert_ne!(duplicate_text, text);
    state.paste_entity(false, &mut app);
    let pasted = state.selected.unwrap();
    assert_eq!(app.world.get::<SceneName>(pasted).unwrap().0, "Panel (2)");
    let pasted_text = assert_tree(&app, pasted, Some(parent), parent, 0.0);
    assert_ne!(pasted_text, text);
    assert_ne!(pasted_text, duplicate_text);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 2);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Paste"));
    assert!(app.world.get_entity(pasted_text).is_err());
    assert_eq!(state.undo(&mut app).as_deref(), Some("Duplicate Entity"));
    assert!(app.world.get_entity(duplicate_text).is_err());
    assert_eq!(assert_tree(&app, root, Some(parent), parent, 0.0), text);
}

#[test]
fn cut_then_paste_as_child_uses_one_undo_step_per_command_and_replays_both() {
    let (mut state, mut app, parent, root, text) = fixture();
    let destination = app.world.spawn((ParentEntity(parent), RectTransform::default())).id();
    state.cut_selected_entity(&mut app);
    assert!(app.world.get_entity(root).is_err() && app.world.get_entity(text).is_err());
    state.paste_entity(true, &mut app);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
    state.select_entity(Some(destination), &app);
    state.collapsed_nodes.insert(destination.to_bits());
    state.paste_entity(true, &mut app);
    let pasted = state.selected.unwrap();
    assert!(!state.collapsed_nodes.contains(&destination.to_bits()));
    assert_eq!(state.script_ui.reveal_hierarchy.get(), Some(pasted));
    let pasted_text = assert_tree(&app, pasted, Some(destination), parent, 0.0);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 2);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Paste As Child"));
    assert!(app.world.get_entity(pasted).is_err() && app.world.get_entity(pasted_text).is_err());
    assert_eq!(state.undo(&mut app).as_deref(), Some("delete_entity"));
    let restored = named(&mut app, "Panel");
    assert_tree(&app, restored, Some(parent), parent, 0.0);
    state.redo(&mut app).unwrap();
    assert!(app.world.get_entity(restored).is_err());
    state.redo(&mut app).unwrap();
    let replayed = named(&mut app, "Panel");
    assert_tree(&app, replayed, Some(destination), parent, 0.0);
}

#[test]
fn failed_cut_preserves_previous_clipboard_and_rejects_partial_or_unpasteable_records() {
    let (mut state, mut app, _, root, _) = fixture();
    state.copy_selected_entity(&mut app);
    let unrecorded = app.world.spawn_empty().id();
    state.selected = Some(unrecorded);
    state.cut_selected_entity(&mut app);
    assert!(app.world.get_entity(unrecorded).is_ok());
    let other = app.world.spawn(LocalTransform::IDENTITY).id();
    let excluded = app.world.spawn((ParentEntity(other), LocalTransform::IDENTITY, TransientSceneEntity)).id();
    state.selected = Some(other);
    state.cut_selected_entity(&mut app);
    assert!(state.status_message.contains("complete hierarchy"));
    assert!(app.world.get_entity(other).is_ok() && app.world.get_entity(excluded).is_ok());
    app.world.entity_mut(excluded).remove::<TransientSceneEntity>().insert(me_render::LineRenderer2D { width: -1.0, ..Default::default() });
    state.cut_selected_entity(&mut app);
    assert!(state.status_message.contains("Cannot copy"));
    assert!(app.world.get_entity(other).is_ok() && app.world.get_entity(excluded).is_ok());
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
    app.world.entity_mut(excluded).remove::<me_render::LineRenderer2D>();
    app.world.remove_resource::<TransactionLog>().unwrap();
    state.cut_selected_entity(&mut app);
    assert!(app.world.get_entity(other).is_ok() && app.world.get_entity(excluded).is_ok());
    assert_eq!(state.copied_entity.as_ref().unwrap().source_entities().next(), Some(root));
}

#[test]
fn play_mode_and_locked_prefab_members_block_hierarchy_mutations() {
    let (mut state, mut app, parent, root, _) = fixture();
    state.copy_selected_entity(&mut app);
    state.is_playing = true;
    state.duplicate_selected(&mut app);
    state.paste_entity(false, &mut app);
    state.cut_selected_entity(&mut app);
    assert_eq!(state.selected, Some(root));
    state.is_playing = false;
    app.world.entity_mut(root).insert(PrefabInstanceNode {
        source: Default::default(), instance_root: parent, instance_root_id: 1, source_entity_id: 2,
        source_state: PrefabSourceState::MissingAsset, overridden_fields: Default::default(), audio_tracked: false,
    });
    state.cut_selected_entity(&mut app);
    state.paste_entity(true, &mut app);
    state.duplicate_selected(&mut app);
    assert!(state.prefab_ui.lock_notice.is_some());
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
    assert!(app.world.get_entity(root).is_ok());
}

#[test]
fn duplicate_keeps_a_live_external_3d_joint_target() {
    use me_physics::{FixedJoint3D, RigidBody3D, RuntimeBodyBinding};
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let target = app.world.spawn((LocalTransform::IDENTITY, RigidBody3D::default())).id();
    let binding = RuntimeBodyBinding::Entity { entity: target, stable_id: target.to_bits() };
    let owner = app.world.spawn((LocalTransform::IDENTITY, RigidBody3D::default(),
        FixedJoint3D { connected_body: binding, ..Default::default() })).id();
    state.select_entity(Some(owner), &app);
    state.duplicate_selected(&mut app);
    let copy = state.selected.unwrap();
    assert_ne!(copy, owner);
    assert_eq!(app.world.get::<FixedJoint3D>(copy).unwrap().connected_body, binding);
}

#[test]
fn clipboard_history_undo_delete_reconnects_external_script_and_drag_references() {
    let (mut state, mut app, parent, root, _) = fixture();
    let slot_id = app.world.get::<ScriptComponents>(root).unwrap().slots[0].slot_id;
    state.copy_selected_entity(&mut app);
    state.select_entity(Some(parent), &app);
    state.delete_selected(&mut app);
    assert!(app.world.get_entity(parent).is_err());
    assert_eq!(state.undo(&mut app).as_deref(), Some("delete_entity"));
    let restored = named(&mut app, "Canvas");
    assert_ne!(restored, parent);
    // A second restore must follow the first remap, not the original stale handle.
    state.redo(&mut app).unwrap();
    state.undo(&mut app).unwrap();
    let restored_again = named(&mut app, "Canvas");
    assert_ne!(restored_again, restored);
    state.select_entity(Some(restored_again), &app);
    state.paste_entity(true, &mut app);
    let pasted = state.selected.unwrap();
    assert_eq!(app.world.get::<SceneName>(pasted).unwrap().0, "Panel (1)");
    assert_eq!(app.world.get::<ScriptComponents>(pasted).unwrap().slots[0].slot_id, slot_id);
    assert_tree(&app, pasted, Some(restored_again), restored_again, 0.0);
}

#[test]
fn clipboard_history_redo_spawn_reconnects_the_exact_external_parent() {
    let (mut state, mut app, parent, _, _) = fixture();
    state.select_entity(Some(parent), &app);
    state.duplicate_selected(&mut app);
    let duplicate = state.selected.unwrap();
    assert_ne!(duplicate, parent);
    let panel = app.world.query::<(Entity, &ParentEntity)>().iter(&app.world)
        .find_map(|(entity, link)| (link.0 == duplicate).then_some(entity)).unwrap();
    state.select_entity(Some(panel), &app);
    state.copy_selected_entity(&mut app);
    state.undo(&mut app).unwrap();
    assert!(app.world.get_entity(duplicate).is_err());
    state.redo(&mut app).unwrap();
    let restored = named(&mut app, "Canvas (1)");
    assert_ne!(restored, duplicate);
    state.select_entity(Some(restored), &app);
    state.paste_entity(true, &mut app);
    let pasted = state.selected.unwrap();
    assert_eq!(app.world.get::<SceneName>(pasted).unwrap().0, "Panel (1)");
    assert_tree(&app, pasted, Some(restored), restored, 0.0);
}
