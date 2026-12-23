use super::*;
use me_audio::AudioSource;
use me_ecs::ParentEntity;
use me_physics::{Collider3D, RigidBody2D, RigidBody3D};
use me_scene::{MaterialMaps, SceneActive, SceneLayer, SceneStatic, SceneTag, TextureReference};

impl Probe {
    fn shortcut(&mut self, code: KeyCode) { self.key(code, ModifiersState::CONTROL, None); }
    fn object_name(&self, e: Entity) -> &str { &self.app.world.get::<SceneName>(e).unwrap().0 }
    fn parent(&self, e: Entity) -> Option<Entity> { self.app.world.get::<ParentEntity>(e).map(|p| p.0) }
    fn named(&mut self, name: &str) -> Entity {
        let mut query = self.app.world.query::<(Entity, &SceneName)>();
        let items: Vec<_> = query.iter(&self.app.world).filter(|(_, n)| n.0 == name).map(|(e, _)| e).collect();
        assert_eq!(items.len(), 1, "{name}");
        items[0]
    }
    fn children_of(&mut self, e: Entity) -> Vec<Entity> {
        self.app.world.query::<(Entity, &ParentEntity)>().iter(&self.app.world).filter_map(|(child, p)| (p.0 == e).then_some(child)).collect()
    }
}

#[test]
fn duplicate_preserves_hierarchy_components_exact_position_and_selection_order() {
    let (mut p, [a, b, child, left, right]) = Probe::hierarchy(320.0);
    p.pick(b, ModifiersState::empty());
    p.pick(child, ModifiersState::CONTROL);
    p.pick(a, ModifiersState::CONTROL);
    let pose = LocalTransform { translation: [1.25, -2.0, 4.0], scale: [2.0, 1.0, 0.5], ..LocalTransform::IDENTITY };
    let maps = MaterialMaps { normal: Some(Box::new(TextureReference { path: "assets/Example.png".into(), guid: None })), ..Default::default() };
    let mesh = MeshRenderer { mesh_id: 1, double_sided: true, receive_shadows: false, metallic: 0.625, ..Default::default() };
    p.app.world.entity_mut(a).insert((ParentEntity(left), pose, mesh, maps.clone(), SceneTag("Player".into()), SceneLayer(5), SceneStatic(true)));
    p.app.world.entity_mut(b).insert((ParentEntity(right), SceneActive(false), Camera3D::default()));
    p.app.world.entity_mut(child).insert((ParentEntity(a), RigidBody3D::default(), Collider3D::default(),
        AudioSource { volume: 0.25, pitch: 1.25, play_requested: true, ..Default::default() }));
    p.shortcut(KeyCode::KeyD);
    let [second, first] = *p.state.selected_entities() else { panic!("expected two roots") };
    assert_eq!(p.object_name(first), "Pick Test 0 (1)");
    assert_eq!(p.object_name(second), "Pick Test 1 (1)");
    assert_eq!(p.parent(first), Some(left));
    assert_eq!(p.parent(second), Some(right));
    assert_eq!(p.transform(first), pose);
    assert_eq!(p.app.world.get::<MaterialMaps>(first), Some(&maps));
    let m = p.app.world.get::<MeshRenderer>(first).unwrap();
    assert!(m.double_sided && !m.receive_shadows && m.metallic == 0.625);
    assert_eq!(p.app.world.get::<SceneTag>(first).unwrap().0, "Player");
    assert_eq!(p.app.world.get::<SceneLayer>(first).unwrap().0, 5);
    assert!(p.app.world.get::<SceneStatic>(first).unwrap().0);
    assert!(!p.app.world.get::<SceneActive>(second).unwrap().0);
    assert!(p.app.world.get::<Camera3D>(second).is_some());
    let children = p.children_of(first);
    assert_eq!(children.len(), 1);
    let cloned_child = children[0];
    assert_ne!(cloned_child, child);
    assert_eq!(p.object_name(cloned_child), "Pick Test 2");
    assert!(p.app.world.get::<RigidBody3D>(cloned_child).is_some());
    assert!(p.app.world.get::<Collider3D>(cloned_child).is_some());
    let source = p.app.world.get::<AudioSource>(cloned_child).unwrap();
    assert_eq!((source.volume, source.pitch, source.play_requested), (0.25, 1.25, false));
    assert_eq!(p.history(), (1, 0));
    p.undo();
    for e in [first, second, cloned_child] { assert!(p.app.world.get_entity(e).is_err()); }
    assert_eq!(p.state.selected_entities(), &[b, child, a]);
    assert_eq!(p.children_of(a), [child]);
    p.redo();
    let new_a = p.named("Pick Test 0 (1)");
    let new_b = p.named("Pick Test 1 (1)");
    assert_eq!(p.state.selected_entities(), &[new_b, new_a]);
    assert_eq!(p.parent(new_a), Some(left));
    assert_eq!(p.children_of(new_a).len(), 1);
    p.save_reload("Pick Test 0 (1)");
    assert_eq!(p.app.world.get::<MaterialMaps>(p.entity), Some(&maps));
    let child = p.children_of(p.entity)[0];
    assert_eq!(p.app.world.get::<AudioSource>(child).unwrap().volume, 0.25);
}

#[test]
fn paste_as_child_is_atomic_reusable_and_preserves_the_original_clipboard() {
    let (mut p, [a, b, c, ..]) = Probe::hierarchy(200.0);
    p.app.world.get_mut::<LocalTransform>(a).unwrap().translation = [4.0, 0.0, -2.0];
    p.pick(a, ModifiersState::empty());
    p.pick(b, ModifiersState::CONTROL);
    p.shortcut(KeyCode::KeyC);
    assert_eq!(p.history(), (0, 0));
    p.pick(c, ModifiersState::empty());
    p.state.collapsed_nodes.insert(c.to_bits());
    let child = ModifiersState::CONTROL | ModifiersState::SHIFT;
    p.state.locked_entities.insert(c.to_bits());
    p.key(KeyCode::KeyV, child, None);
    assert!(p.children_of(c).is_empty());
    assert_eq!(p.history(), (0, 0));
    p.state.locked_entities.clear();
    p.key(KeyCode::KeyV, child, None);
    assert!(!p.state.collapsed_nodes.contains(&c.to_bits()));
    let [x, y] = *p.state.selected_entities() else { panic!() };
    assert_eq!(p.parent(x), Some(c));
    assert_eq!(p.parent(y), Some(c));
    assert_eq!(p.transform(x), p.transform(a));
    assert_eq!(p.object_name(y), "Pick Test 1");
    assert_eq!(p.history(), (1, 0));
    p.undo();
    assert!(p.children_of(c).is_empty());
    p.redo();
    assert_eq!(p.children_of(c).len(), 2);
    p.shortcut(KeyCode::KeyV);
    let x = p.state.selected_entities()[0];
    assert_eq!(p.object_name(x), "Pick Test 0 (1)");
    assert_eq!(p.parent(x), None);
    p.shortcut(KeyCode::KeyD);
    assert_eq!(p.object_name(p.state.selected_entities()[0]), "Pick Test 0 (2)");
    p.shortcut(KeyCode::KeyV);
    assert_eq!(p.object_name(p.state.selected_entities()[0]), "Pick Test 0 (3)");
}

#[test]
fn cut_and_delete_protect_entire_subtrees_and_keep_the_prior_clipboard_on_failure() {
    let (mut p, [a, b, child, previous, ..]) = Probe::hierarchy(320.0);
    p.pick(previous, ModifiersState::empty());
    p.shortcut(KeyCode::KeyC);
    p.pick(a, ModifiersState::empty());
    p.pick(b, ModifiersState::CONTROL);
    p.app.world.entity_mut(child).insert((ParentEntity(a), RigidBody2D::default()));
    p.state.locked_entities.insert(child.to_bits());
    p.state.audio.preview_cursor = 123;
    p.shortcut(KeyCode::KeyX);
    p.tap(KeyCode::Delete);
    assert_eq!(p.state.audio.preview_cursor, 123);
    assert_eq!(p.history(), (0, 0));
    assert_eq!(p.state.selected_entities(), &[a, b]);
    assert!(!p.state.scene_dirty);
    p.state.locked_entities.clear();
    p.state.is_playing = true;
    p.state.delete_selected(&mut p.app);
    p.state.is_playing = false;
    assert_eq!(p.history(), (0, 0));
    p.shortcut(KeyCode::KeyV);
    assert_eq!(p.object_name(p.state.selected.unwrap()), "Pick Test 3 (1)");
    p.state.select_entities(crate::selection::Selection::group(vec![a, child, b]), &p.app);
    p.shortcut(KeyCode::KeyX);
    for e in [a, b, child] { assert!(p.app.world.get_entity(e).is_err()); }
    assert!(p.state.selected_entities().is_empty());
    assert_eq!(p.history(), (2, 0));
    assert_eq!(p.state.audio.preview_cursor, 0);
    p.shortcut(KeyCode::KeyV);
    assert_eq!(p.history(), (3, 0));
    let [x, y] = *p.state.selected_entities() else { panic!() };
    assert_eq!(p.object_name(x), "Pick Test 0");
    assert_eq!(p.object_name(y), "Pick Test 1");
    let nested = p.children_of(x);
    assert_eq!(nested.len(), 1);
    assert!(p.app.world.get::<RigidBody2D>(nested[0]).is_some());
    p.undo();
    p.undo();
    let original = p.named("Pick Test 0");
    let nested = p.named("Pick Test 2");
    let other = p.named("Pick Test 1");
    assert_eq!(p.state.selected_entities(), &[original, nested, other]);
    assert_eq!(p.parent(nested), Some(original));
    p.redo();
    assert!(p.app.world.get_entity(original).is_err());
    assert!(p.app.world.get_entity(nested).is_err());
    assert!(p.state.selected_entities().is_empty());
}

#[test]
fn clipboard_and_history_follow_reallocated_parents_and_joint_targets_through_play_and_undo() {
    use me_physics::{FixedJoint3D, RuntimeBodyBinding};
    let (mut p, [a, b, _, parent, _]) = Probe::hierarchy(440.0);
    p.app.world.entity_mut(b).insert(RigidBody3D::default());
    p.app.world.entity_mut(a).insert((ParentEntity(parent), RigidBody3D::default()));
    me_scene::capture_scene_document(&mut p.app.world, "IDs");
    let connected_body = RuntimeBodyBinding::Entity { entity: b, stable_id: me_scene::scene_record_id(&p.app.world, b).unwrap() };
    p.app.world.entity_mut(a).insert(FixedJoint3D { connected_body, ..Default::default() });
    p.state.select_entity(Some(a), &p.app);
    p.state.focus_panel = FocusPanel::Hierarchy;
    p.shortcut(KeyCode::KeyC);
    p.state.select_entities(crate::selection::Selection::group(vec![b, parent]), &p.app);
    p.tap(KeyCode::Delete);
    assert!(p.state.selected_entities().is_empty());
    p.shortcut(KeyCode::KeyZ);
    let restored = p.named("Pick Test 3");
    let target = p.named("Pick Test 1");
    assert_eq!(p.state.selected_entities(), &[target, restored]);
    assert_ne!(restored, parent);
    p.shortcut(KeyCode::KeyY);
    assert!(p.state.selected_entities().is_empty());
    p.shortcut(KeyCode::KeyZ);
    p.state.enter_play_mode(&mut p.app);
    p.state.exit_play_mode(&mut p.app);
    let parent = p.named("Pick Test 3");
    let target = p.named("Pick Test 1");
    assert_eq!(p.state.selected_entities(), &[target, parent]);
    p.state.focus_panel = FocusPanel::Hierarchy;
    p.shortcut(KeyCode::KeyV);
    let pasted = p.state.selected.unwrap();
    assert_eq!(p.parent(pasted), Some(parent));
    assert!(matches!(p.app.world.get::<FixedJoint3D>(pasted).unwrap().connected_body,
        RuntimeBodyBinding::Entity { entity, .. } if entity == target));
    p.undo();
    assert_eq!(p.state.selected_entities(), &[target, parent]);
    p.redo();
    let next = p.state.selected.unwrap();
    assert_ne!(next, pasted);
    assert_eq!(p.parent(next), Some(parent));
    assert!(matches!(p.app.world.get::<FixedJoint3D>(next).unwrap().connected_body,
        RuntimeBodyBinding::Entity { entity, .. } if entity == target));
}
