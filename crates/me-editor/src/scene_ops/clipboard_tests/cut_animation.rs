use super::*;
use me_ecs::SceneRecordId;
use me_scene::{AnimationPlayer2D, RuntimeAnimationTarget2D as Target};

fn player(rows: &[(u32, Target)]) -> AnimationPlayer2D {
    let mut player = AnimationPlayer2D::default();
    for &(slot, target) in rows { player.set_binding(slot, Some(target)); }
    player
}

fn slot(app: &App, owner: Entity, index: u32) -> Option<Target> {
    app.world.get::<AnimationPlayer2D>(owner).unwrap().bindings().get(&index).copied()
}

fn assert_bound(app: &App, owner: Entity, index: u32, entity: Entity) -> u64 {
    let stable_id = scene_record_id(&app.world, entity).unwrap();
    assert_eq!(slot(app, owner, index), Some(Target::Entity { entity, stable_id }));
    stable_id
}

#[test]
fn cut_paste_moves_only_incoming_slots_and_replays_the_original_missing_values() {
    let (mut state, mut app, parent, root, text) = fixture();
    app.world.entity_mut(root).insert(SceneRecordId(530));
    app.world.entity_mut(text).insert(SceneRecordId(531));
    let root_binding = Target::Entity { entity: root, stable_id: 530 };
    let leaf_binding = Target::Entity { entity: text, stable_id: 531 };
    let owner = app.world.spawn(player(&[(1, root_binding), (2, leaf_binding), (3, Target::Missing(531))])).id();
    let destination = app.world.spawn((ParentEntity(parent), RectTransform::default(), player(&[(9, leaf_binding)]))).id();
    app.world.entity_mut(root).insert(player(&[(4, leaf_binding), (5, Target::bind(owner))]));
    state.cut_selected_entity(&mut app);
    assert_eq!(slot(&app, owner, 1), Some(Target::Missing(530)));
    assert_eq!(slot(&app, owner, 2), Some(Target::Missing(531)));
    state.paste_entity(true, &mut app); // no selected parent, must not consume the cut
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
    state.select_entity(Some(destination), &app);
    state.paste_entity(true, &mut app);
    let check = |app: &App, pasted| {
        let leaf = assert_tree(app, pasted, Some(destination), parent, 0.0);
        let ids = (assert_bound(app, owner, 1, pasted), assert_bound(app, owner, 2, leaf));
        assert_bound(app, destination, 9, leaf);
        assert_eq!(slot(app, owner, 3), Some(Target::Missing(531)));
        assert_eq!(slot(app, pasted, 4).unwrap().target(&app.world), Some(leaf));
        assert_eq!(slot(app, pasted, 5).unwrap().target(&app.world), Some(owner));
        ids
    };
    let pasted = state.selected.unwrap();
    let ids = check(&app, pasted);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 2);
    assert_eq!(state.undo(&mut app).as_deref(), Some("paste_entity"));
    assert_eq!(slot(&app, owner, 1), Some(Target::Missing(530)));
    assert_eq!(slot(&app, owner, 2), Some(Target::Missing(531)));
    assert_eq!(slot(&app, destination, 9), Some(Target::Missing(531)));
    assert_eq!(state.undo(&mut app).as_deref(), Some("delete_entity"));
    let restored = named(&mut app, "Panel");
    let leaf = assert_tree(&app, restored, Some(parent), parent, 0.0);
    assert_bound(&app, owner, 1, restored);
    assert_bound(&app, owner, 2, leaf);
    assert_eq!(state.redo(&mut app).as_deref(), Some("delete_entity"));
    assert_eq!(state.redo(&mut app).as_deref(), Some("paste_entity"));
    let replayed = named(&mut app, "Panel_Paste");
    assert_ne!(pasted, replayed);
    assert_eq!(check(&app, replayed), ids);
    state.paste_entity(false, &mut app);
    assert_ne!(state.selected, Some(replayed));
    check(&app, replayed);
    state.undo(&mut app).unwrap();
    state.undo(&mut app).unwrap();
    state.paste_entity(false, &mut app); // even after undo paste, a new paste is a copy
    assert_eq!(slot(&app, owner, 1), Some(Target::Missing(530)));
    assert_eq!(slot(&app, destination, 9), Some(Target::Missing(531)));
}

#[test]
fn cut_preserves_manual_edits_and_does_not_search_by_recycled_record_ids() {
    let (mut state, mut app, parent, root, _) = fixture();
    app.world.entity_mut(root).insert(SceneRecordId(704));
    let original = Target::Entity { entity: root, stable_id: 704 };
    let owner = app.world.spawn(player(&[(1, original), (2, original), (3, original), (4, original)])).id();
    let other = app.world.spawn((SceneRecordId(705), player(&[(1, original)]))).id();
    state.cut_selected_entity(&mut app);
    app.world.despawn(other);
    let impostor = app.world.spawn((SceneRecordId(705), player(&[(1, Target::Missing(704))]))).id();
    let namesake = app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(704), SceneName("Panel".into()))).id();
    let mut edited = app.world.get_mut::<AnimationPlayer2D>(owner).unwrap();
    edited.set_binding(2, Some(Target::bind(parent)));
    edited.set_binding(3, None);
    edited.set_binding(4, Some(Target::Missing(901)));
    state.paste_entity(false, &mut app);
    let moved = state.selected.unwrap();
    assert_ne!(moved, namesake);
    assert_ne!(assert_bound(&app, owner, 1, moved), 704);
    let check = |app: &App| {
        assert_eq!(slot(app, owner, 2), Some(Target::bind(parent)));
        assert_eq!(slot(app, owner, 3), None);
        assert_eq!(slot(app, owner, 4), Some(Target::Missing(901)));
        assert_eq!(slot(app, impostor, 1), Some(Target::Missing(704)));
    };
    check(&app);
    app.world.get_mut::<AnimationPlayer2D>(owner).unwrap().set_binding(1, Some(Target::bind(namesake)));
    state.undo(&mut app).unwrap();
    check(&app);
    assert_eq!(slot(&app, owner, 1), Some(Target::bind(namesake)));
    state.redo(&mut app).unwrap();
    check(&app);
    assert_eq!(slot(&app, owner, 1), Some(Target::bind(namesake)));
}

#[test]
fn cut_undo_does_not_turn_an_independent_delete_into_a_move() {
    for redo_cut in [false, true] {
        let (mut state, mut app, _, root, _) = fixture();
        let owner = app.world.spawn(player(&[(7, Target::bind(root))])).id();
        state.cut_selected_entity(&mut app);
        state.undo(&mut app).unwrap();
        if redo_cut {
            state.redo(&mut app).unwrap();
        } else {
            let restored = named(&mut app, "Panel");
            state.select_entity(Some(restored), &app);
            state.delete_selected(&mut app);
        }
        assert_eq!(slot(&app, owner, 7), Some(Target::Missing(root.to_bits())));
        state.paste_entity(false, &mut app);
        if redo_cut { assert_bound(&app, owner, 7, state.selected.unwrap()); }
        else { assert_eq!(slot(&app, owner, 7), Some(Target::Missing(root.to_bits()))); }
    }
}

#[test]
fn cut_detaching_the_document_discards_incoming_slots_even_with_a_live_matching_owner() {
    let (mut state, mut app, _, root, _) = fixture();
    let owner = app.world.spawn(player(&[(1, Target::bind(root))])).id();
    state.cut_selected_entity(&mut app);
    // Simulate the strongest possible handle collision: reuse the same World and owner.
    state.copied_entity.as_mut().unwrap().detach_source_scene();
    state.paste_entity(false, &mut app);
    assert!(state.selected.is_some());
    assert_eq!(slot(&app, owner, 1), Some(Target::Missing(root.to_bits())));
}

#[test]
fn cut_in_a_mixed_batch_rolls_back_and_resolves_only_its_own_spawn_range() {
    let (mut state, mut app, _, root, _) = fixture();
    let owner = app.world.spawn(player(&[(1, Target::bind(root))])).id();
    let unrelated = app.world.spawn((SceneName("Unrelated".into()), LocalTransform::IDENTITY)).id();
    let copy = me_scene::capture_scene_subtree(&mut app.world, unrelated).unwrap();
    state.cut_selected_entity(&mut app);
    let cut = state.copied_entity.clone().unwrap();
    let batch = |fail| {
        let mut ops = [copy.clone(), cut.clone()].map(|subtree| SceneOp::PasteSubtree {
            subtree: Box::new(subtree), parent: None, root_offset: [0.0; 3],
        }).to_vec();
        if fail { ops.push(SceneOp::SetName { entity_bits: root.to_bits(), name: "Stale".into() }); }
        TransactionBatch { label: "Mixed paste".into(), ops }
    };
    let before = me_scene::scene_preorder(&mut app.world);
    assert!(state.commit_tx(&mut app, batch(true)).is_none());
    assert_eq!(me_scene::scene_preorder(&mut app.world), before);
    assert_eq!(slot(&app, owner, 1), Some(Target::Missing(root.to_bits())));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
    let created = state.commit_tx(&mut app, batch(false)).unwrap();
    assert_bound(&app, owner, 1, created[1]);
    state.undo(&mut app).unwrap();
    assert_eq!(slot(&app, owner, 1), Some(Target::Missing(root.to_bits())));
    state.redo(&mut app).unwrap();
    let replayed = named(&mut app, "Panel_Paste");
    assert_bound(&app, owner, 1, replayed);
    let document = capture_scene_document(&mut app.world, "Moved");
    let owner_id = scene_record_id(&app.world, owner).unwrap();
    let target_id = scene_record_id(&app.world, replayed).unwrap();
    let restored = restore_scene_snapshot(&mut app.world, &document);
    assert_bound(&app, restored[&owner_id], 1, restored[&target_id]);
}
