use super::*;

#[test]
fn particle_prefab_collision_menu_reverts_and_applies_only_collision() {
    let (mut editor, asset, _project) = flipbook_sprite();
    let mut authored = ParticleSystem2D { prewarm: true, ..Default::default() };
    authored.collision.enabled = true;
    authored.collision.restitution = 0.75;
    let emitter = editor.attach_fixture(authored.clone());
    let scene = me_scene::capture_scene_document(&mut editor.app.world, "Collision");
    let mut record = scene.entities.into_iter().find(|row| row.particle_system_2d.is_some()).unwrap();
    let id = record.stable_id;
    record.particle_system_2d = Some(ParticleSystem2D::default());
    let prefab = me_scene::PrefabAsset { schema_version: scene.schema_version, name: scene.name, entities: vec![record] };
    let path = asset.with_file_name("collision.prefab.ron");
    std::fs::write(&path, ron::to_string(&prefab).unwrap()).unwrap();
    editor.state.particle_inspector.prefab.register(&path, &prefab, &[(id, emitter)].into());
    let picker = crate::particle_prefab::PICKER;
    editor.click(picker);
    editor.click(&format!("CanvasPick_{picker}_RevertCollision"));
    assert_eq!(editor.settings().collision, Default::default());
    assert!(editor.settings().prewarm);
    assert_eq!(editor.history(), (1, 0));
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.settings(), &authored);
    editor.click(picker);
    editor.click(&format!("CanvasPick_{picker}_ApplyCollision"));
    let applied: me_scene::PrefabAsset = ron::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let source = applied.entities[0].particle_system_2d.as_ref().unwrap();
    assert_eq!(source.collision, authored.collision);
    assert!(!source.prewarm);
    assert_eq!(editor.history(), (0, 1));
}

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
fn collision_controls_follow_inspector_width_and_keep_separate_hits() {
    let mut editor = Editor::new();
    let mut value = ParticleSystem2D::default();
    value.collision.enabled = true;
    let entity = editor.attach_fixture(value);
    editor.state.particle_inspector.folds = FOLDS.map(|group| matches!(group, "Component" | "Collision"));
    for width in [200.0, 259.0, 260.0, 299.0, 300.0, 360.0] {
        let mut tree = UiTree::new();
        let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(width), direction: me_ui::FlexDir::Column, ..Default::default() });
        build(&mut tree, &editor.app, &editor.state, root, entity, width);
        tree.set_root(root);
        tree.compute_layout(width, 1200.0);
        let inside = |name: &str| {
            let rect = find_rect(&tree, name).unwrap_or_else(|| panic!("missing {name}"));
            assert!(rect.x >= 0.0 && rect.x + rect.width <= width + 0.01, "{width} px {name}: {rect:?}");
            rect
        };
        let hit = |name: &str| {
            let rect = inside(name);
            assert!(rect.width >= 20.0 && rect.height >= 20.0, "{width} px {name}: {rect:?}");
            assert_eq!(hover_name(&tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), name);
            rect
        };
        hit("Particle2DCollisionMask");
        for key in ["radius_scale", "restitution", "dampen", "lifetime_loss"] {
            let label = inside(&format!("Particle2DField_collision.{key}::label"));
            let slider_id = format!("Particle2DSlider_collision.{key}");
            let slider = hit(&slider_id);
            assert_eq!(inside(&format!("{slider_id}::track")).height, 18.0);
            let input = hit(&format!("Particle2DField_collision.{key}"));
            if width < 260.0 {
                assert!(label.y + label.height <= slider.y && slider.y + slider.height <= input.y);
                assert!(input.width >= 168.0 && slider.x == input.x && slider.width == input.width);
            } else {
                assert_eq!(input.width, 58.0);
                assert!(slider.x + slider.width <= input.x && slider.y >= input.y && slider.y + slider.height <= input.y + input.height);
                if width < 300.0 { assert!(label.y + label.height <= slider.y); }
                else { assert!(label.x + label.width <= slider.x && label.y >= input.y); }
            }
        }
        for key in ["max_bounces_per_step", "max_queries_per_step"] {
            let input = hit(&format!("Particle2DField_collision.{key}"));
            if width < 260.0 {
                let label = inside(&format!("Particle2DField_collision.{key}::label"));
                assert!(input.width >= 168.0 && label.y + label.height <= input.y);
            }
        }
    }
}

#[test]
fn collision_drag_belongs_to_locked_emitter_and_commits_only_its_field() {
    let mut editor = Editor::new();
    let mut config = ParticleSystem2D::default();
    config.collision.enabled = true;
    let owner = editor.attach_fixture(config.clone());
    config.collision.collides_with = 0x8000_0000;
    let other = editor.app.world.spawn((me_ecs::LocalTransform::IDENTITY, config.clone())).id();
    editor.state.inspector_locked = true;
    editor.state.locked_entity = Some(owner);
    editor.state.select_entity(Some(other), &editor.app);
    editor.state.particle_inspector.folds = FOLDS.map(|group| matches!(group, "Component" | "Collision"));
    let tree = editor.tree();
    let id = "Particle2DSlider_collision.restitution";
    let rect = find_rect(&tree, id).unwrap();
    let x = rect.x + rect.width * 0.75;
    assert!(collision::begin_drag(&mut editor.state, &mut editor.app, &tree, id, x));
    assert!(collision::preview_override(&editor.state, other, config.collision).is_none());
    let preview = collision::preview_override(&editor.state, owner, editor.settings().collision).unwrap();
    assert!((preview.restitution - 0.75).abs() < 0.001);
    editor.app.world.get_mut::<ParticleSystem2D>(owner).unwrap().collision.collides_with = 4;
    assert!(collision::end_drag(&mut editor.state, &mut editor.app, false));
    assert_eq!(editor.settings().collision.collides_with, 4);
    assert!((editor.settings().collision.restitution - 0.75).abs() < 0.001);
    assert_eq!(editor.history(), (1, 0));

    assert!(collision::begin_drag(&mut editor.state, &mut editor.app, &tree, id, rect.x));
    editor.state.inspector_locked = false;
    assert!(collision::preview_override(&editor.state, owner, preview).is_none());
    assert!(collision::end_drag(&mut editor.state, &mut editor.app, false));
    assert_eq!(editor.app.world.get::<ParticleSystem2D>(other), Some(&config));
    assert_eq!(editor.history(), (1, 0));
}
