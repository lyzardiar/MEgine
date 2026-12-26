use super::*;
use me_audio::AudioSource;
use me_ecs::ParentEntity;
use me_physics::{Collider3D, RigidBody2D, RigidBody3D};
use me_scene::{MaterialMaps, SceneActive, SceneLayer, SceneStatic, SceneTag, TextureReference};

fn world_pose(p: &Probe, e: Entity) -> [f32; 16] {
    p.app.world.get::<me_ecs::WorldTransform>(e).unwrap().matrix
}

fn drag_row(p: &mut Probe, from: Entity, to: Entity, fraction: f32) {
    let tree = p.tree();
    let row = |e: Entity| rect(&tree, &format!("EntityRow_{}", e.to_bits()));
    p.input.cursor_px = center(row(from));
    p.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut p.state, &mut p.app, None);
    let dest = row(to);
    p.input.handle_cursor_moved(center(dest)[0], dest.y + dest.height * fraction, Some(&tree), &mut p.state, &mut p.app);
    assert_eq!(p.state.hier_drag_entity, Some(from));
}

#[test]
fn hierarchy_drag_preserves_selection_nested_world_pose_and_undo() {
    let (mut p, [a, b, c, child, root]) = Probe::hierarchy(320.0);
    p.app.world.entity_mut(child).insert(ParentEntity(a));
    p.app.world.entity_mut(root).insert(LocalTransform::from_translation(me_base::Vec3::X * 7.0));
    p.app.tick_edit_only();
    let original = [a, c, child].map(|e| world_pose(&p, e));
    p.pick(c, ModifiersState::empty());
    p.pick(a, ModifiersState::CONTROL);
    p.pick(child, ModifiersState::CONTROL);
    let selected = [c, a, child];
    for cancel in 0..5 {
        drag_row(&mut p, c, root, 0.5);
        assert_eq!(p.state.selected_entities(), &selected);
        assert!(!p.state.hier_drop_invalid);
        assert!(text(&p.tree(), "HierDragOverlay::PreviewBubble").contains("Move 2 GameObjects into"));
        match cancel {
            0 => p.tap(KeyCode::Escape),
            1 => p.input.handle_window_focus_lost(&mut p.state, &mut p.app),
            2 => { p.state.locked_entities.insert(child.to_bits()); }
            3 => p.state.select_entity(Some(b), &p.app),
            _ => break,
        }
        p.release();
        assert_eq!(p.history(), (0, 0));
        assert_eq!(p.parent(a), None);
        assert_eq!(p.parent(c), None);
        p.state.locked_entities.clear();
        p.state.select_entities(crate::selection::Selection::group(selected.to_vec()), &p.app);
    }
    p.release();
    assert_eq!(p.history(), (1, 0));
    for _ in 0..2 {
        assert_eq!(p.state.selected_entities(), &selected);
        assert_eq!(crate::canvas_ops::siblings(&p.app.world, Some(root)), [a, c]);
        assert_eq!(p.parent(child), Some(a));
        for (e, expected) in [a, c, child].into_iter().zip(original) { near(expected, world_pose(&p, e)); }
        p.undo();
        assert_eq!(p.parent(a), None);
        assert_eq!(p.parent(c), None);
        p.redo();
    }
    p.state.select_entities(crate::selection::Selection::group(vec![a, c, child, b]), &p.app);
    p.command("UnparentBtn");
    assert_eq!(p.history(), (2, 0));
    assert_eq!(p.parent(a), None);
    assert_eq!(p.parent(c), None);
    assert_eq!(p.parent(child), Some(a));
    p.undo();
    assert_eq!(p.parent(a), Some(root));
    assert_eq!(p.parent(c), Some(root));
    p.pick(a, ModifiersState::empty());
    assert_eq!(p.state.selected_entities(), &[a]);
}

#[test]
fn hierarchy_drag_edges_and_alt_arrows_keep_blocks_ordered_and_ignore_noops() {
    let (mut p, [a, b, c, d, root]) = Probe::hierarchy(320.0);
    for (i, e) in [a, b, c, d].into_iter().enumerate() {
        p.app.world.entity_mut(e).insert((ParentEntity(root), me_ecs::SiblingIndex(3 * i as u32)));
    }
    p.pick(c, ModifiersState::empty());
    p.pick(a, ModifiersState::CONTROL);
    let order = |p: &Probe| crate::canvas_ops::siblings(&p.app.world, Some(root));
    for (fraction, result) in [(0.1, [b, a, c, d]), (0.9, [b, d, a, c])] {
        drag_row(&mut p, c, d, fraction);
        p.release();
        assert_eq!(order(&p), result);
        drag_row(&mut p, c, d, fraction);
        p.release();
        assert_eq!(p.history(), (1, 0));
        p.undo();
        assert_eq!(order(&p), [a, b, c, d]);
        assert_eq!(p.app.world.get::<me_ecs::SiblingIndex>(d).unwrap().0, 9);
    }
    p.state.focus_panel = FocusPanel::Hierarchy;
    p.key(KeyCode::ArrowDown, ModifiersState::ALT, None);
    assert_eq!(order(&p), [b, a, d, c]);
    p.undo();
    p.command("HierMoveUpBtn");
    assert_eq!(order(&p), [a, c, b, d]);
    p.command("HierMoveUpBtn");
    assert_eq!(p.history(), (1, 0));
    p.command("HierMoveDownBtn");
    assert_eq!(order(&p), [b, a, c, d]);
    p.undo();
    p.undo();
    assert_eq!(order(&p), [a, b, c, d]);
}

#[test]
fn hierarchy_drag_rejects_descendants_of_other_roots_and_locked_targets() {
    let (mut p, [a, b, c, child, root]) = Probe::hierarchy(320.0);
    p.app.world.entity_mut(child).insert(ParentEntity(a));
    p.state.locked_entities.insert(root.to_bits());
    p.state.select_entities(crate::selection::Selection::group(vec![a, b]), &p.app);
    for (to, fraction) in [(child, 0.1), (child, 0.5), (child, 0.9), (root, 0.5)] {
        drag_row(&mut p, b, to, fraction);
        assert!(p.state.hier_drop_invalid);
        p.release();
        assert_eq!(p.history(), (0, 0));
    }
    p.state.locked_entities.insert(child.to_bits());
    drag_row(&mut p, a, c, 0.5);
    assert!(p.state.hier_drop_invalid);
    p.release();
    assert_eq!(p.history(), (0, 0));
}

fn near<const N: usize>(expected: [f32; N], actual: [f32; N]) {
    for (a, b) in expected.into_iter().zip(actual) { assert!((a - b).abs() < 0.001, "{a} != {b}"); }
}

#[test]
fn group_selection_preserves_order_pose_overlap_history_and_scene() {
    use me_base::{Quat, Vec3};
    let (mut p, [a, b, c, child, root]) = Probe::hierarchy(320.0);
    p.app.world.entity_mut(root).insert(LocalTransform::from_trs(Vec3::Y, Quat::from_rotation_z(0.4), Vec3::new(2.0, -1.0, 3.0)));
    for (i, e) in [a, b, c].into_iter().enumerate() {
        let local = LocalTransform::from_trs(Vec3::X * (2.0 + i as f32), Quat::from_rotation_y(0.7), Vec3::new(-1.0, 0.5, 2.0));
        p.app.world.entity_mut(e).insert((ParentEntity(root), local, me_ecs::SiblingIndex(4 * i as u32)));
    }
    p.app.world.entity_mut(child).insert((ParentEntity(a), LocalTransform::from_translation(Vec3::Y)));
    p.app.tick_edit_only();
    let original = [a, c, child].map(|e| world_pose(&p, e));
    p.state.select_entities(crate::selection::Selection::group(vec![c, child, a]), &p.app);
    p.state.locked_entities.insert(child.to_bits());
    p.command("CreateParentBtn");
    assert_eq!(p.history(), (0, 0));
    p.state.locked_entities.clear();
    p.key(KeyCode::KeyG, ModifiersState::CONTROL | ModifiersState::SHIFT, None);
    for i in 0..2 {
        if i > 0 { p.redo(); }
        let wrapper = p.state.selected.unwrap();
        assert_eq!(p.object_name(wrapper), "GameObject");
        assert_eq!(p.transform(wrapper).translation, [3.0, 0.0, 0.0]);
        assert_eq!(crate::canvas_ops::siblings(&p.app.world, Some(root)), [wrapper, b]);
        assert_eq!(crate::canvas_ops::siblings(&p.app.world, Some(wrapper)), [a, c]);
        assert_eq!(p.parent(child), Some(a));
        for (pose, e) in original.into_iter().zip([a, c, child]) { near(pose, world_pose(&p, e)); }
        assert_eq!(p.history(), (1, 0));
        p.undo();
        assert_eq!(p.state.selected_entities(), &[c, child, a]);
        assert_eq!(crate::canvas_ops::siblings(&p.app.world, Some(root)), [a, b, c]);
        assert_eq!(p.transform(a).translation, [2.0, 0.0, 0.0]);
        assert_eq!(p.transform(c).translation, [4.0, 0.0, 0.0]);
        assert_eq!(p.app.world.get::<me_ecs::SiblingIndex>(c).unwrap().0, 8);
    }
    p.redo();
    p.save_reload("Pick Test 2");
    let wrapper = p.parent(p.entity).unwrap();
    assert_eq!(p.object_name(wrapper), "GameObject");
    assert_eq!(p.object_name(p.parent(wrapper).unwrap()), "Pick Test 4");
    assert_eq!(p.children_of(wrapper).len(), 2);
}

fn control_pose(p: &mut Probe, e: Entity) -> ([f32; 9], [f32; 2]) {
    let viewport = p.state.canvas_reference(&mut p.app.world);
    let frame = me_ui_bridge::layout_frame(&mut p.app.world, me_ui_bridge::CanvasView::new(2, viewport, None));
    let node = frame.node(e).unwrap();
    (node.plane_from_local.to_cols_array(), node.local_rect.size().to_array())
}

#[test]
fn group_across_rotated_ui_parents_preserves_canvas_geometry() {
    use me_scene::RectTransform;
    let (mut p, [a, b, left, right, root]) = Probe::hierarchy(320.0);
    p.app.world.entity_mut(root).insert((me_scene::UiCanvas::default(), crate::canvas_ops::stretch_rect()));
    let rect = RectTransform { anchor_min: [0.1, 0.2], anchor_max: [0.8, 0.9], pivot: [0.2, 0.8], anchored_position: [12.0, -13.0],
        size_delta: [-16.0, 7.0], rotation_degrees: 35.0 };
    for (i, (entity, container)) in [(a, left), (b, right)].into_iter().enumerate() {
        let container_rect = RectTransform { anchored_position: [i as f32 * 210.0, 20.0], size_delta: [160.0, 124.0],
            rotation_degrees: 30.0 - i as f32 * 55.0, ..Default::default() };
        p.app.world.entity_mut(container).insert((ParentEntity(root), container_rect));
        p.app.world.entity_mut(entity).insert((ParentEntity(container), rect));
    }
    let before = [a, b].map(|e| control_pose(&mut p, e));
    p.state.select_entities(crate::selection::Selection::group(vec![b, a]), &p.app);
    drag_row(&mut p, b, left, 0.5);
    p.release();
    assert_eq!(crate::canvas_ops::siblings(&p.app.world, Some(left)), [a, b]);
    assert_eq!(p.history(), (1, 0));
    for ((matrix, size), e) in before.into_iter().zip([a, b]) {
        let (actual, actual_size) = control_pose(&mut p, e);
        near(matrix, actual);
        near(size, actual_size);
    }
    p.undo();
    assert_eq!(p.parent(b), Some(right));
    assert_eq!(p.app.world.get::<RectTransform>(b), Some(&rect));
    p.command("CreateParentBtn");
    for i in 0..2 {
        if i == 1 { p.redo(); }
        let wrapper = p.state.selected.unwrap();
        assert_eq!(p.parent(wrapper), Some(root));
        assert_eq!(p.app.world.get::<RectTransform>(wrapper), Some(&crate::canvas_ops::stretch_rect()));
        for ((matrix, size), e) in before.into_iter().zip([a, b]) {
            assert_eq!(p.parent(e), Some(wrapper));
            let (actual, actual_size) = control_pose(&mut p, e);
            near(matrix, actual);
            near(size, actual_size);
        }
        assert_eq!(p.history(), (1, 0));
        p.undo();
        assert_eq!(p.parent(a), Some(left));
        assert_eq!(p.parent(b), Some(right));
        for e in [a, b] { assert_eq!(p.app.world.get::<RectTransform>(e), Some(&rect)); }
    }
}

#[test]
fn creation_replays_each_hierarchy_preset_with_its_parent_and_layer() {
    let (mut p, [a, parent, ..]) = Probe::hierarchy(320.0);
    p.app.world.entity_mut(parent).insert(SceneLayer(7));
    p.pick(a, ModifiersState::empty());
    p.pick(parent, ModifiersState::CONTROL);
    let commands = ["CreateEmptyBtn", "CreateCubeBtn", "CreateSphereBtn", "CreatePlaneBtn", "CreateCapsuleBtn", "CreateCylinderBtn", "CreateQuadBtn",
        "CreateDirLightBtn", "CreateLightBtn", "CreateSpotLightBtn", "CreateCameraBtn", "CreateAudioBtn", "CreateAudioListenerBtn", "CreateTimelineDirectorBtn", "physics_box"];
    for command in commands {
        let expected_parent = (!matches!(command, "CreateEmptyBtn" | "CreateTimelineDirectorBtn")).then_some(parent);
        p.state.open_menu = OpenMenu::HierContext;
        p.state.collapsed_nodes.insert(parent.to_bits());
        if command == "physics_box" { p.state.spawn_gameobject(command, Some(parent), &mut p.app); }
        else { p.command(command); }
        p.state.close_menus();
        let e = p.state.selected.unwrap();
        assert_ne!(e, parent, "{command}");
        assert_eq!(p.history(), (1, 0), "{command}");
        assert_eq!(p.parent(e), expected_parent, "{command}");
        assert_eq!(p.state.collapsed_nodes.contains(&parent.to_bits()), expected_parent.is_none(), "{command}");
        let name = p.object_name(e).to_owned();
        p.undo();
        assert_eq!(p.state.selected_entities(), &[a, parent]);
        assert!(p.children_of(parent).is_empty());
        p.redo();
        let e = p.state.selected.unwrap();
        assert_eq!(p.object_name(e), name);
        assert_eq!(p.parent(e), expected_parent, "{command}");
        let position = if expected_parent.is_some() { [0.0; 3] } else { p.state.cam_target.to_array() };
        assert_eq!(p.transform(e).translation, position, "{command}");
        assert_eq!(p.app.world.get::<SceneLayer>(e).unwrap().0, if expected_parent.is_some() { 7 } else { 0 }, "{command}");
        let world = &p.app.world;
        match command {
            "CreateEmptyBtn" => assert!(world.get::<MeshRenderer>(e).is_none()),
            "CreateDirLightBtn" => assert!(world.get::<DirectionalLight>(e).is_some()),
            "CreateLightBtn" => assert_eq!(world.get::<PointLight>(e).unwrap().range, 14.0),
            "CreateSpotLightBtn" => {
                assert!(world.get::<SpotLight>(e).is_some());
                assert!((p.transform(e).rotation_quat() * me_base::Vec3::NEG_Z).distance(me_base::Vec3::NEG_Y) < 1e-5);
            }
            "CreateCameraBtn" => assert!(!world.get::<Camera3D>(e).unwrap().active),
            "CreateAudioBtn" => assert!(world.get::<AudioSource>(e).is_some()),
            "CreateAudioListenerBtn" => assert!(world.get::<me_audio::AudioListener>(e).is_some()),
            "CreateTimelineDirectorBtn" => assert_eq!(world.get::<me_anim::TimelinePlayer>(e).unwrap().duration, 5.0),
            _ => {
                let id = world.get::<MeshRenderer>(e).unwrap().mesh_id;
                let shape = world.get::<Collider3D>(e).unwrap().shape;
                assert!(shape.is_valid());
                assert_eq!(world.get::<RigidBody3D>(e).is_some(), command == "physics_box");
                if id == 1 { assert_eq!(shape, me_physics::ColliderShape3D::Ball { radius: 0.5 }); }
            }
        }
        p.undo();
    }
}

#[test]
fn creation_respects_locks_names_context_and_roundtrip() {
    let (mut p, [parent, ..]) = Probe::hierarchy(200.0);
    p.pick(parent, ModifiersState::empty());
    p.state.locked_entities.insert(parent.to_bits());
    p.command("CreateChildBtn");
    assert_eq!(p.history(), (0, 0));
    p.state.locked_entities.clear();
    for name in ["GameObject", "GameObject (1)"] {
        p.state.select_entity(Some(parent), &p.app);
        p.key(KeyCode::KeyN, ModifiersState::ALT | ModifiersState::SHIFT, None);
        let child = p.state.selected.unwrap();
        assert_eq!(p.object_name(child), name);
        assert_eq!(p.parent(child), Some(parent));
        assert_eq!(p.transform(child), LocalTransform::IDENTITY);
    }
    p.state.scene_ctx_hit = Some((parent, me_base::Vec3::new(5.0, 1.0, 2.0)));
    p.state.open_menu = OpenMenu::SceneContext;
    p.command("CreateCapsuleBtn");
    p.state.close_menus();
    let e = p.state.selected.unwrap();
    assert_eq!(p.parent(e), None);
    assert_eq!(p.transform(e).translation, [5.0, 2.0, 2.0]);
    assert!(p.state.scene_ctx_hit.is_none());
    assert_eq!(p.history(), (3, 0));
    p.save_reload("GameObject (1)");
    assert_eq!(p.object_name(p.parent(p.entity).unwrap()), "Pick Test 0");
    let e = p.named("Capsule");
    assert_eq!(p.app.world.get::<MeshRenderer>(e).unwrap().mesh_id, 3);
    assert_eq!(p.app.world.get::<Collider3D>(e).unwrap().shape, me_physics::ColliderShape3D::CapsuleY { half_height: 0.5, radius: 0.5 });
}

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
    let maps = MaterialMaps { normal: Some(TextureReference { path: "assets/Example.png".into(), guid: None }), ..Default::default() };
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

fn linked_prefab_pair(p: &mut Probe) -> (Entity, Entity) {
    let tpl_root = p.object("PrefabRoot");
    let tpl_child = p.object("PrefabChild");
    p.app.world.entity_mut(tpl_child).insert(ParentEntity(tpl_root));
    let scene = me_scene::capture_scene_document(&mut p.app.world, "Template");
    let entities = [tpl_root, tpl_child].map(|e| {
        let id = me_scene::scene_record_id(&p.app.world, e).unwrap();
        scene.entities.iter().find(|record| record.stable_id == id).unwrap().clone()
    });
    p.app.world.despawn(tpl_child);
    p.app.world.despawn(tpl_root);
    let prefab = me_scene::PrefabAsset { schema_version: me_scene::SCENE_SCHEMA_VERSION, name: "Template".into(), entities: entities.to_vec() };
    let source = me_scene::PrefabSourceRef { guid: None, path: "assets/Test.prefab.ron".into() };
    let nodes = me_scene::instantiate_linked_prefab(&mut p.app.world, &prefab, source, me_base::Vec3::ZERO).unwrap();
    (nodes[0], nodes[1])
}

#[test]
fn delete_key_allows_deleting_prefab_with_child_active_and_blocks_child_alone() {
    let mut p = Probe::empty(320.0);
    let (root, child) = linked_prefab_pair(&mut p);
    p.state.focus_panel = FocusPanel::Hierarchy;
    p.state.select_entities(crate::selection::Selection::group(vec![root, child]), &p.app);
    assert_eq!(p.state.selected, Some(child));
    p.tap(KeyCode::Delete);
    assert!(p.app.world.get_entity(root).is_err());
    assert!(p.app.world.get_entity(child).is_err());
    assert_eq!(p.history(), (1, 0));
    p.undo();
    let root = p.named("PrefabRoot");
    let child = p.named("PrefabChild");
    p.state.prefab_ui.lock_notice = None;
    p.state.select_entity(Some(child), &p.app);
    p.tap(KeyCode::Delete);
    assert!(p.app.world.get_entity(root).is_ok());
    assert!(p.app.world.get_entity(child).is_ok());
    assert_eq!(p.state.prefab_ui.lock_notice.map(|(e, _)| e), Some(child));
    assert_eq!(p.history(), (0, 1));
}

#[test]
fn paste_and_duplicate_respect_prefab_child_topology_lock() {
    let mut p = Probe::empty(320.0);
    let (root, child) = linked_prefab_pair(&mut p);
    let source = p.object("Source");
    let attached = p.object("Attached");
    p.app.world.entity_mut(attached).insert(ParentEntity(child));
    p.state.focus_panel = FocusPanel::Hierarchy;
    p.state.select_entity(Some(source), &p.app);
    p.shortcut(KeyCode::KeyC);
    p.state.prefab_ui.lock_notice = None;
    p.state.select_entity(Some(child), &p.app);
    p.key(KeyCode::KeyV, ModifiersState::CONTROL | ModifiersState::SHIFT, None);
    assert_eq!(p.state.prefab_ui.lock_notice.map(|(e, _)| e), Some(child));
    assert_eq!(p.history(), (0, 0));
    assert_eq!(p.children_of(child), [attached]);
    p.state.prefab_ui.lock_notice = None;
    p.state.select_entity(Some(attached), &p.app);
    p.shortcut(KeyCode::KeyD);
    assert_eq!(p.state.prefab_ui.lock_notice.map(|(e, _)| e), Some(child));
    assert_eq!(p.history(), (0, 0));
    assert_eq!(p.children_of(child), [attached]);
    p.state.prefab_ui.lock_notice = None;
    p.state.select_entity(Some(root), &p.app);
    p.key(KeyCode::KeyV, ModifiersState::CONTROL | ModifiersState::SHIFT, None);
    let pasted = p.state.selected.unwrap();
    assert_eq!(p.parent(pasted), Some(root));
    assert_eq!(p.object_name(pasted), "Source");
    assert_eq!(p.history(), (1, 0));
    assert!(p.state.prefab_ui.lock_notice.is_none());
}
