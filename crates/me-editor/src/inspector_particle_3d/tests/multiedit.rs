use super::*;

#[test]
fn particle_3d_base_multiedit_uses_control_values_and_one_undo_per_edit() {
    let mut editor = Editor::new(EditorState::default());
    let first = editor.state.selected.unwrap();
    let original = [
        ParticleSystem3D { rate_per_second: 4.0, seed: 9, simulation_space: ParticleSimulationSpace::Local, ..Default::default() },
        ParticleSystem3D { rate_per_second: 14.0, enabled: false, seed: 25, simulation_space: ParticleSimulationSpace::World, ..Default::default() },
    ];
    editor.app.world.entity_mut(first).insert(original[0].clone());
    let second = editor.app.world.spawn((me_ecs::LocalTransform::IDENTITY, me_ecs::WorldTransform::IDENTITY, original[1].clone())).id();
    editor.state.pick_object(&mut editor.app, Some(second), FocusPanel::Hierarchy, true, false);
    let read = |editor: &Editor| [first, second].map(|entity| editor.app.world.get::<ParticleSystem3D>(entity).unwrap().clone());
    let rate = format!("{}{}::value", fields::PREFIX, fields::SHARED_RATE);
    let tree = editor.tree();
    assert!(find_rect(&tree, &format!("{SHARED_ENABLED}::mixed")).is_some());
    assert!(tree.iter().any(|(_, node)| node.name == rate && matches!(&node.kind, me_ui::WidgetKind::Label { text, .. } if text == "—")));
    let before = editor.history();

    editor.group(&[(fields::SHARED_RATE, "-1")]);
    assert!(editor.state.particle_3d_inspector.issue.is_some());
    assert_eq!(read(&editor), original);
    editor.key(KeyCode::Escape);
    let id = format!("{}{}", fields::PREFIX, fields::SHARED_RATE);
    editor.click(&id);
    editor.input.handle_ime_commit("11", &mut editor.state);
    editor.key(KeyCode::Escape);
    assert_eq!(editor.history(), before);
    assert_eq!(read(&editor), original);

    editor.group(&[(fields::SHARED_RATE, "7")]);
    let rated = original.clone().map(|value| ParticleSystem3D { rate_per_second: 7.0, ..value });
    assert_eq!(read(&editor), rated);
    assert_eq!(editor.history(), (before.0 + 1, 0));
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(read(&editor), original);
    editor.state.redo(&mut editor.app).unwrap();
    assert_eq!(read(&editor), rated);

    editor.click(SHARED_ENABLED);
    let enabled = rated.clone().map(|value| ParticleSystem3D { enabled: true, ..value });
    assert_eq!(read(&editor), enabled);
    editor.click(SHARED_SPACE);
    editor.click(&format!("CanvasPick_{SHARED_SPACE}_0"));
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    let changed = enabled.clone().map(|value| ParticleSystem3D { simulation_space: ParticleSimulationSpace::World, ..value });
    assert_eq!(read(&editor), changed);
    assert_eq!(editor.history(), (before.0 + 3, 0));
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(read(&editor), enabled);
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(read(&editor), rated);
}

#[test]
fn particle_3d_base_multiedit_disregards_stale_input_and_locked_targets() {
    let mut editor = Editor::new(EditorState::default());
    let first = editor.state.selected.unwrap();
    editor.app.world.entity_mut(first).insert(ParticleSystem3D::default());
    let second = editor.app.world.spawn((me_ecs::LocalTransform::IDENTITY, me_ecs::WorldTransform::IDENTITY, ParticleSystem3D::default())).id();
    let third = editor.app.world.spawn((me_ecs::LocalTransform::IDENTITY, me_ecs::WorldTransform::IDENTITY, ParticleSystem3D::default())).id();
    editor.state.pick_object(&mut editor.app, Some(second), FocusPanel::Hierarchy, true, false);
    let read = |editor: &Editor| [first, second, third].map(|entity| editor.app.world.get::<ParticleSystem3D>(entity).unwrap().clone());
    let original = read(&editor);
    let before = editor.history();
    editor.click(&format!("{}{}", fields::PREFIX, fields::SHARED_RATE));
    editor.input.handle_ime_commit("13", &mut editor.state);
    editor.state.locked_entities.insert(first.to_bits());
    editor.key(KeyCode::Enter);
    assert_eq!(read(&editor), original);
    assert_eq!(editor.history(), before);
    editor.state.locked_entities.clear();

    editor.click(SHARED_SPACE);
    editor.state.pick_object(&mut editor.app, Some(third), FocusPanel::Hierarchy, false, false);
    editor.state.pick_object(&mut editor.app, Some(second), FocusPanel::Hierarchy, true, false);
    editor.command(&format!("CanvasPick_{SHARED_SPACE}_1"));
    assert_eq!(read(&editor), original);
    assert_eq!(editor.history(), before);

    editor.app.world.entity_mut(third).remove::<ParticleSystem3D>();
    assert!(find_rect(&editor.tree(), SHARED_ENABLED).is_none());
}
