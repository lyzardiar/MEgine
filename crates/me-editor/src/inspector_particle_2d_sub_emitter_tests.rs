use super::*;
use me_ecs::{LocalTransform, SceneRecordId};
use me_scene::{SceneName, scene_record_id, transaction::{SceneOp, TransactionBatch}};
use me_vfx::{ParticleSubEmitterSlot2D as Binding, ParticleSubEmitterTarget2D as Target};

const COLLISION: &str = "Particle2DSubCollision";
const LIFETIME: &str = "Particle2DSubLifetime";
const COLLISION_COUNT: &str = "sub_emitters.on_collision.count";
const LIFETIME_COUNT: &str = "sub_emitters.on_lifetime_end.count";
const TRIGGER_ONLY: &str = "Particle2DTriggerOnly";

fn target(editor: &mut Editor, id: Option<u64>, name: &str, config: ParticleSystem2D) -> Entity {
    let mut entity = editor.app.world.spawn((LocalTransform::IDENTITY, SceneName(name.into()), config));
    if let Some(id) = id { entity.insert(SceneRecordId(id)); }
    entity.id()
}

fn trigger_only() -> ParticleSystem2D { ParticleSystem2D { trigger_only: true, ..Default::default() } }

fn row(slot: &str, source: Entity, target: Entity) -> String { format!("CanvasPick_{slot}_{:x}-{:x}", source.to_bits(), target.to_bits()) }

#[test]
fn sub_emitter_inspector_edits_are_independent_and_undoable() {
    let mut editor = Editor::new();
    let source = editor.attach_fixture(ParticleSystem2D::default());
    let first = target(&mut editor, None, "Child", trigger_only());
    let second = target(&mut editor, Some(90), "Child", trigger_only());
    editor.click("Particle2DFoldSubEmitters");
    editor.click(COLLISION);
    editor.key(KeyCode::Escape);
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    assert_eq!(scene_record_id(&editor.app.world, first), None);
    assert_eq!(editor.history(), (0, 0));

    editor.click(COLLISION);
    editor.click(&row(COLLISION, source, first));
    let first_id = scene_record_id(&editor.app.world, first).unwrap();
    assert_eq!(editor.settings().sub_emitters.on_collision, Some(Binding::new(Target::Entity(first_id))));
    assert_eq!(editor.history(), (1, 0));
    editor.click(COLLISION);
    editor.click(&row(COLLISION, source, first));
    editor.input(COLLISION_COUNT, "1");
    editor.type_field(COLLISION_COUNT, "12");
    editor.key(KeyCode::Escape);
    assert_eq!(editor.history(), (1, 0));
    editor.input(COLLISION_COUNT, "65");
    editor.assert_issue(COLLISION_COUNT);
    editor.key(KeyCode::Escape);
    editor.input(COLLISION_COUNT, "64");
    assert_eq!(editor.history(), (2, 0));

    editor.click(LIFETIME);
    editor.click(&row(LIFETIME, source, first));
    editor.click(COLLISION);
    editor.click(&row(COLLISION, source, second));
    let rebind = editor.settings().sub_emitters;
    assert_eq!(rebind.on_collision, Some(Binding { target: Target::Entity(90), count: 64 }));
    assert_eq!(rebind.on_lifetime_end, Some(Binding::new(Target::Entity(first_id))));
    assert_eq!(editor.history(), (4, 0));
    editor.click(TRIGGER_ONLY);
    assert!(!editor.settings().trigger_only);
    editor.assert_issue("trigger_only");
    assert_eq!(editor.history(), (4, 0));

    editor.click("Particle2DSubCollisionClear");
    assert_eq!(editor.settings().sub_emitters.on_collision, None);
    assert_eq!(editor.settings().sub_emitters.on_lifetime_end, rebind.on_lifetime_end);
    assert_eq!(editor.history(), (5, 0));
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().sub_emitters, rebind);
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().sub_emitters.on_collision, Some(Binding { target: Target::Entity(first_id), count: 64 }));
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().sub_emitters.on_lifetime_end, None);
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().sub_emitters.on_collision, Some(Binding::new(Target::Entity(first_id))));
    editor.state.undo(&mut editor.app).unwrap();
    assert!(editor.settings().sub_emitters.is_empty());
    for _ in 0..4 { editor.state.redo(&mut editor.app).unwrap(); }
    assert_eq!(editor.settings().sub_emitters, rebind);
    editor.state.redo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().sub_emitters.on_collision, None);
    assert_eq!(editor.settings().sub_emitters.on_lifetime_end, rebind.on_lifetime_end);
    editor.state.undo(&mut editor.app).unwrap();
    editor.click("Particle2DSubCollisionLocate");
    assert_eq!(editor.state.selected, Some(second));
    assert_eq!(editor.history(), (4, 1));
    editor.click(TRIGGER_ONLY);
    assert!(!editor.settings().trigger_only);
    assert_eq!(editor.history(), (5, 0));
    editor.state.undo(&mut editor.app).unwrap();
    assert!(editor.settings().trigger_only);
    editor.state.redo(&mut editor.app).unwrap();
    assert!(!editor.settings().trigger_only);
    editor.click(TRIGGER_ONLY);
    assert!(editor.settings().trigger_only);
    assert_eq!(editor.history(), (6, 0));
}

fn label(tree: &UiTree, id: &str) -> String {
    tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == id => Some(text.clone()),
        _ => None,
    }).unwrap()
}

#[test]
fn sub_emitter_inspector_preserves_invalid_records_and_revalidates_choices() {
    let mut editor = Editor::new();
    let mut config = ParticleSystem2D::default();
    config.sub_emitters.on_collision = Some(Binding { target: Target::Missing(70), count: 5 });
    config.sub_emitters.on_lifetime_end = Some(Binding::new(Target::Entity(60)));
    let source = editor.attach_fixture(config.clone());
    editor.app.world.entity_mut(source).insert(SceneRecordId(60));
    let namesake = target(&mut editor, Some(71), "Child", trigger_only());
    let normal = target(&mut editor, Some(72), "Normal", ParticleSystem2D::default());
    let mut nested_config = trigger_only();
    nested_config.sub_emitters.on_collision = Some(Binding::new(Target::Entity(71)));
    let nested = target(&mut editor, Some(73), "Nested", nested_config);

    editor.click("Particle2DFoldSubEmitters");
    let tree = editor.tree();
    assert_eq!(label(&tree, "Particle2DSubCollision::lbl"), "Record #70");
    assert_eq!(label(&tree, "Particle2DSubLifetime::lbl"), "Record #60");
    assert!(label(&tree, "Particle2D::note-Particle2DSubCollision::text-0").contains("SubEmitterTargetMissing"));
    assert!(label(&tree, "Particle2D::note-Particle2DSubLifetime::text-0").contains("SubEmitterSelfReference"));
    editor.click(COLLISION);
    let menu = editor.tree();
    assert!(find_rect(&menu, &row(COLLISION, source, namesake)).is_some());
    for invalid in [source, normal, nested] { assert!(find_rect(&menu, &row(COLLISION, source, invalid)).is_none()); }

    let stale = row(COLLISION, source, namesake);
    editor.app.world.entity_mut(namesake).insert(ParticleSystem2D::default());
    let rect = find_rect(&menu, &stale).unwrap();
    let xy = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    editor.pointer(&menu, xy, ElementState::Pressed);
    editor.pointer(&menu, xy, ElementState::Released);
    assert!(editor.state.status_message.contains("SubEmitterTargetIneligible"));
    assert_eq!(editor.settings(), &config);
    assert_eq!(editor.history(), (0, 0));
    assert!(handle(&row(LIFETIME, source, source), &mut editor.state, &mut editor.app));
    assert!(editor.state.status_message.contains("SubEmitterSelfReference"));
    assert_eq!(editor.history(), (0, 0));

    let restored = target(&mut editor, Some(70), "Child", trigger_only());
    let restored_tree = editor.tree();
    assert_eq!(label(&restored_tree, "Particle2DSubCollision::lbl"), "Child");
    assert!(find_rect(&restored_tree, "Particle2D::note-Particle2DSubCollision::text-0").is_none());
    editor.click(COLLISION);
    editor.click(&row(COLLISION, source, restored));
    assert_eq!(editor.settings().sub_emitters, config.sub_emitters);
    assert_eq!(editor.history(), (0, 0));

    let op = SceneOp::Despawn { entity_bits: restored.to_bits() };
    editor.state.commit_tx(&mut editor.app, TransactionBatch { label: "Delete target".into(), ops: vec![op] }).unwrap();
    assert_eq!(label(&editor.tree(), "Particle2DSubCollision::lbl"), "Record #70");
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(label(&editor.tree(), "Particle2DSubCollision::lbl"), "Child");
    editor.click("Particle2DSubCollisionLocate");
    assert_eq!(editor.state.selected.and_then(|entity| scene_record_id(&editor.app.world, entity)), Some(70));
}

#[test]
fn sub_emitter_inspector_200_px_hit_targets_and_play_lock() {
    let mut editor = Editor::new();
    let config = trigger_only();
    let child = target(&mut editor, Some(70), "Child", config);
    let mut source_config = ParticleSystem2D::default();
    source_config.sub_emitters.on_collision = Some(Binding::new(Target::Entity(70)));
    source_config.sub_emitters.on_lifetime_end = Some(Binding { target: Target::Entity(70), count: 4 });
    let source = editor.attach_fixture(source_config.clone());
    editor.state.particle_inspector.folds = FOLDS.map(|group| matches!(group, "Component" | "SubEmitters"));
    let count = |field| format!("{}{field}", fields::PREFIX);
    let controls = [COLLISION, &count(COLLISION_COUNT), "Particle2DSubCollisionLocate", "Particle2DSubCollisionClear",
        LIFETIME, &count(LIFETIME_COUNT), "Particle2DSubLifetimeLocate", "Particle2DSubLifetimeClear", TRIGGER_ONLY];
    for playing in [false, true] {
        editor.state.is_playing = playing;
        let mut tree = UiTree::new();
        let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(200.0), direction: me_ui::FlexDir::Column, ..Default::default() });
        build(&mut tree, &editor.app, &editor.state, root, source, 200.0);
        tree.set_root(root);
        tree.compute_layout(200.0, 700.0);
        for name in controls {
            let rect = find_rect(&tree, name).unwrap();
            assert!(rect.width >= 16.0 && rect.height >= 16.0 && rect.x >= 0.0 && rect.x + rect.width <= 200.01, "{name}: {rect:?}");
            let node = tree.iter().find_map(|(_, node)| (node.name == name).then_some(node)).unwrap();
            assert_eq!(matches!(node.kind, WidgetKind::Button { .. }), !playing, "{name}");
            let point = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
            if playing {
                editor.pointer(&tree, point, ElementState::Pressed);
                editor.pointer(&tree, point, ElementState::Released);
            } else { assert_eq!(hover_name(&tree, point[0], point[1]), name); }
        }
        let first = find_rect(&tree, "Particle2DSubCollisionClear").unwrap();
        let second = find_rect(&tree, LIFETIME).unwrap();
        assert!(second.y >= first.y + first.height);
    }
    assert!(handle(&row(COLLISION, source, child), &mut editor.state, &mut editor.app));
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    assert_eq!(editor.state.selected, Some(source));
    assert_eq!(editor.settings(), &source_config);
    assert_eq!(editor.history(), (0, 0));
}
