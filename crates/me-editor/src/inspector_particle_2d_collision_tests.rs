use super::*;

#[test]
fn collision_mask_draft_layer_31_and_sliders_commit_once() {
    let mut editor = Editor::new();
    editor.attach_fixture(ParticleSystem2D::default());
    editor.click("Particle2DFoldCollision");
    assert!(!editor.settings().collision.enabled);
    editor.click("Particle2DCollisionEnabled");
    assert_eq!(editor.history(), (1, 0));

    editor.click("Particle2DCollisionMask");
    editor.key(KeyCode::End);
    editor.key(KeyCode::Escape);
    assert_eq!(editor.history(), (1, 0));
    editor.click("Particle2DCollisionMask");
    editor.click("P2ColPopupNothing");
    editor.key(KeyCode::ArrowDown);
    for _ in 0..29 { editor.key(KeyCode::ArrowDown); }
    editor.click("P2ColPopupLayer_31");
    editor.click("P2ColPopupApply");
    assert_eq!(editor.settings().collision.collides_with, 1u32 << 31);
    assert_eq!(editor.history(), (2, 0));

    editor.click("Particle2DCollisionMask");
    editor.click("P2ColPopupApply");
    assert_eq!(editor.history(), (2, 0));

    editor.type_field("collision.radius_scale", "9");
    editor.key(KeyCode::Enter);
    editor.assert_issue("collision.radius_scale");
    assert_eq!(editor.settings().collision.radius_scale, 1.0);
    editor.key(KeyCode::Escape);
    editor.input("collision.radius_scale", "2.5");
    assert_eq!(editor.settings().collision.radius_scale, 2.5);
    assert_eq!(editor.history(), (3, 0));

    let slider = "Particle2DSlider_collision.radius_scale";
    let mut tree = editor.tree();
    let original = find_rect(&tree, slider).unwrap();
    let body = find_rect(&tree, "InspectorBody").unwrap();
    editor.state.insp_scroll = (editor.state.insp_scroll + original.y - body.y - body.height * 0.5).max(0.0);
    tree = editor.tree();
    let rect = find_rect(&tree, slider).unwrap();
    let y = rect.y + rect.height * 0.5;
    editor.pointer(&tree, [rect.x + rect.width * 0.75, y], ElementState::Pressed);
    editor.key(KeyCode::Escape);
    editor.pointer(&tree, [rect.x + rect.width * 0.5, y], ElementState::Released);
    assert_eq!(editor.settings().collision.radius_scale, 2.5);
    assert_eq!(editor.history(), (3, 0));

    editor.pointer(&tree, [rect.x + rect.width * 0.75, y], ElementState::Pressed);
    for ratio in [0.6, 0.8, 0.75] {
        editor.controls.handle_cursor_moved(rect.x + rect.width * ratio, y, Some(&tree), &mut editor.state, &mut editor.app);
    }
    editor.pointer(&tree, [rect.x + rect.width * 0.75, y], ElementState::Released);
    assert!((editor.settings().collision.radius_scale - 1.5).abs() < 0.001);
    assert_eq!(editor.history(), (4, 0));
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().collision.radius_scale, 2.5);
    editor.state.redo(&mut editor.app).unwrap();
    assert_eq!(editor.history(), (4, 0));
}


#[test]
fn collision_narrow_controls_keep_their_own_hit_area() {
    let mut editor = Editor::new();
    let mut value = ParticleSystem2D::default();
    value.collision.enabled = true;
    let entity = editor.attach_fixture(value);
    editor.state.particle_inspector.folds = FOLDS.map(|group| matches!(group, "Component" | "Collision"));
    let mut tree = UiTree::new();
    let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(200.0), direction: me_ui::FlexDir::Column, ..Default::default() });
    build(&mut tree, &editor.app, &editor.state, root, entity, 200.0);
    tree.set_root(root);
    tree.compute_layout(200.0, 1200.0);
    for name in ["Particle2DCollisionMask", "Particle2DSlider_collision.radius_scale", "Particle2DField_collision.radius_scale",
        "Particle2DField_collision.max_bounces_per_step", "Particle2DField_collision.max_queries_per_step"] {
        let rect = find_rect(&tree, name).unwrap_or_else(|| panic!("missing {name}"));
        assert!(rect.width >= 20.0 && rect.height >= 20.0 && rect.x >= 0.0 && rect.x + rect.width <= 200.01, "{name}: {rect:?}");
        assert_eq!(hover_name(&tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), name);
    }
    let numeric = find_rect(&tree, "Particle2DField_collision.radius_scale").unwrap();
    let slider = find_rect(&tree, "Particle2DSlider_collision.radius_scale").unwrap();
    assert!(slider.y >= numeric.y + numeric.height);
}
