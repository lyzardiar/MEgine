use super::*;

#[test]
fn directional_shadow_inspector_edits_and_clears_authored_values() {
    use crate::{inspector_actions::light3d::SHADOW_CONTROLS, state::FocusedInput};
    let mut p = Probe::empty(320.0);
    let sun = p.entity;
    p.state.fold_directional_light = false;
    p.app.world.entity_mut(sun).insert(DirectionalLight::default());
    let shadows = |p: &Probe| {
        let light = p.app.world.get::<DirectionalLight>(sun).unwrap();
        [light.shadow_strength, light.shadow_distance, light.shadow_bias, light.shadow_normal_bias]
    };
    let tree = p.tree();
    for control in &SHADOW_CONTROLS {
        assert!(matches!(&node(&tree, &format!("{}::v", control.number)).kind, WidgetKind::Label { text, .. } if text == "Default"));
        assert!(tree.iter().all(|(_, node)| node.name != control.clear));
    }

    let strength = SHADOW_CONTROLS[0].number;
    let point = center(rect(&tree, strength));
    p.click_point(&tree, point, strength);
    assert_eq!(p.state.numeric_field.as_deref(), Some(strength));
    assert_eq!(p.state.numeric_draft, "Default");
    p.replace_number("0.25");
    p.click_point(&tree, point, strength);
    assert_eq!(p.state.numeric_draft, "0.25");
    p.tap(KeyCode::Escape);
    assert_eq!(p.state.focused_input, FocusedInput::None);
    assert_eq!(shadows(&p), [None; 4]);
    assert_eq!(p.history(), (0, 0));

    for (control, text) in SHADOW_CONTROLS.iter().zip(["0", "250", "6e-4", "0.75"]) {
        p.click(control.number);
        p.replace_number(text);
        p.tap(KeyCode::Enter);
    }
    let authored = [Some(0.0), Some(160.0), Some(0.0006), Some(0.75)];
    assert_eq!(shadows(&p), authored);
    assert_eq!(p.history(), (4, 0));

    p.click("DirLightShadowsToggle");
    assert!(!p.app.world.get::<DirectionalLight>(sun).unwrap().cast_shadows);
    assert_eq!(shadows(&p), authored);
    p.click(SHADOW_CONTROLS[1].clear);
    assert_eq!(shadows(&p), [Some(0.0), None, Some(0.0006), Some(0.75)]);
    p.undo();
    assert_eq!(shadows(&p), authored);
    p.redo();
    assert_eq!(shadows(&p), [Some(0.0), None, Some(0.0006), Some(0.75)]);

    let history = p.history();
    p.state.locked_entities.insert(sun.to_bits());
    p.click_point(&tree, point, strength);
    assert_eq!(p.state.focused_input, FocusedInput::None);
    let locked_tree = p.tree();
    assert!(matches!(&node(&locked_tree, strength).kind, WidgetKind::Label { text, .. } if text == "0"));
    assert!(locked_tree.iter().all(|(_, node)| node.name != SHADOW_CONTROLS[0].clear));
    p.command(SHADOW_CONTROLS[0].clear);
    p.state.locked_entities.remove(&sun.to_bits());
    p.state.select_entity(None, &p.app);
    p.click_point(&tree, point, strength);
    assert_eq!(p.state.focused_input, FocusedInput::None);
    assert_eq!(shadows(&p)[0], Some(0.0));
    assert_eq!(p.history(), history);
}

#[test]
fn right_click_hierarchy_commits_directional_shadow_draft_before_switching() {
    use crate::{inspector_actions::light3d::SHADOW_CONTROLS, state::FocusedInput};
    let mut p = Probe::empty(320.0);
    let sun = p.entity;
    let other = p.object("Shadow Draft Other");
    p.app.world.entity_mut(sun).insert((me_scene::SceneName("Shadow Draft Sun".into()), DirectionalLight::default()));
    p.app.world.entity_mut(other).insert(DirectionalLight::default());
    let DockNode::Split { first, .. } = &mut p.state.dock.main else { panic!() };
    **first = DockNode::Tabs { tabs: vec![DockTab::new("hierarchy", "Hierarchy", true)], active: 0 };
    p.state.hierarchy_search = "Shadow Draft".into();
    p.state.fold_directional_light = false;

    let distance = |p: &Probe, entity: Entity| p.app.world.get::<DirectionalLight>(entity).unwrap().shadow_distance;
    let right_click = |p: &mut Probe, entity: Entity| {
        let tree = p.tree();
        let id = format!("EntityRow_{}", entity.to_bits());
        let [x, y] = center(rect(&tree, &id));
        assert_eq!(hover_name(&tree, x, y), id);
        p.input.cursor_px = [x, y];
        for event in [ElementState::Pressed, ElementState::Released] {
            p.input.handle_mouse_button(MouseButton::Right, event, &tree, &mut p.state, &mut p.app, None);
        }
        assert_eq!(p.state.open_menu, OpenMenu::HierContext);
        assert_eq!(p.state.selected, Some(entity));
        p.state.close_menus();
    };
    let field = SHADOW_CONTROLS[1].number;

    p.click(field);
    p.replace_number("80");
    right_click(&mut p, other);
    assert_eq!(p.state.focused_input, FocusedInput::None);
    assert_eq!(distance(&p, sun), Some(80.0));
    assert_eq!(distance(&p, other), None);
    assert_eq!(p.history(), (1, 0));
    p.undo();
    assert_eq!(distance(&p, sun), None);

    right_click(&mut p, sun);
    assert_eq!(p.history(), (0, 1));

    p.click(field);
    p.replace_number("90");
    p.state.locked_entities.insert(sun.to_bits());
    right_click(&mut p, other);
    assert_eq!(p.state.focused_input, FocusedInput::None);
    assert_eq!(distance(&p, sun), None);
    assert_eq!(distance(&p, other), None);
    assert_eq!(p.history(), (0, 1));
}
