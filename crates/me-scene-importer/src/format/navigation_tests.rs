use super::*;
use crate::transaction::CanvasComponentEdit as Edit;
use crate::{ButtonClickBinding, CanvasBindingError, CanvasBindingSlot as Slot, CanvasEntityBinding as Saved,
    NavigationMode, RuntimeCanvasEntityBinding as Binding, SceneOp, TransactionBatch, TransactionLog, capture_scene_subtree};

const DIRECTIONS: [Slot; 4] = [Slot::SelectOnUp, Slot::SelectOnDown, Slot::SelectOnLeft, Slot::SelectOnRight];

fn authored_scene() -> SceneAsset {
    let records = [
        (100, "Canvas", "None", "ui_canvas: Some((first_selected: Entity(300), send_navigation_events: false))"),
        (200, "Owner", "Some(100)", r#"ui_button: Some((focused_color: (0.7, 0.8, 0.9, 1.0),
            on_click: SetButtonInteractable(target_name: "Owner", interactable: false))),
            ui_navigation: Some((mode: Explicit, select_on_up: Entity(300), select_on_down: Missing(300),
                select_on_left: Entity(500), select_on_right: Entity(300), wrap_around: true))"#),
        (300, "Target", "Some(100)", "ui_input_field: Some(())"),
        (400, "Other Canvas", "None", "ui_canvas: Some(())"),
        (500, "External", "Some(400)", "ui_button: Some(())"),
    ];
    let rows: Vec<_> = records.into_iter().map(|(id, name, parent, fields)| format!(
        r#"(stable_id: {id}, name: "{name}", tag: "", parent_id: {parent},
            translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0), {fields})"#
    )).collect();
    ron::from_str(&format!(r#"(schema_version: {SCENE_SCHEMA_VERSION}, name: "Focus", entities: [{}])"#, rows.join(","))).unwrap()
}

fn edit(entity: Entity, component: Edit) -> SceneOp {
    SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(component) }
}

fn run(log: &mut TransactionLog, world: &mut World, label: &str, ops: Vec<SceneOp>) -> Vec<Entity> {
    log.apply(world, TransactionBatch { label: label.into(), ops }).unwrap().1
}

#[test]
fn frozen_v11_archive_matches_legacy_ron_and_preserves_lazy_wake_defaults() {
    // The baseline writer at 3aa4e86 emitted this archive from the adjacent RON.
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures");
    let archive = fixtures.join("canvas-navigation-v11.bin");
    assert!(std::fs::read(&archive).unwrap().starts_with(binary::SCENE_BIN_MAGIC_V11));
    let bundled = load_scene_bin(&archive).unwrap();
    assert_eq!(bundled, load_scene_ron(&fixtures.join("legacy-v11.ron")).unwrap());
    assert_eq!(bundled.schema_version, SCENE_SCHEMA_VERSION);
    let flat = &bundled.entities[1];
    let flat_button = flat.ui_button.as_ref().unwrap();
    assert_eq!(flat_button.focused_color, flat_button.normal_color);
    assert_eq!(flat.scripts[0].slot_id, 7);
    assert_eq!(flat.scripts_next_slot_id, Some(12));
    assert_eq!(bundled.entities[2].ui_button.as_ref().unwrap().focused_color, [0.88, 0.94, 1.0, 1.0]);
    assert!(bundled.entities.iter().all(|record| record.ui_navigation.is_none()));
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &bundled);
    let canvas = world.get::<UiCanvas>(ids[&100]).unwrap();
    assert_eq!(canvas.first_selected, Binding::Unassigned);
    assert!(canvas.send_navigation_events);
    assert_eq!(canvas.camera_binding.resolve(&world), Some(ids[&400]));
    assert_eq!(world.get::<UiButton>(ids[&200]).unwrap(), flat_button);
}

#[test]
fn frozen_v13_archive_preserves_focus_and_upgrades_without_particles() {
    // The pre-particle Editor's --verify-canvas-focus produced this Main roundtrip.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let archive = root.join("../me-scene/tests/fixtures/canvas-navigation-v13.bin");
    let bytes = std::fs::read(&archive).unwrap();
    assert!(bytes.starts_with(binary::SCENE_BIN_MAGIC_V13));
    let scene = load_scene_bin(&archive).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert!(scene.entities.iter().all(|record| record.particle_system_2d.is_none()));
    let source = load_scene_ron(&root.join("../../assets/canvas-focus-navigation/scenes/Main.mscene.ron")).unwrap();
    for name in ["Canvas", "ExplicitA_Btn", "SelfDisable"] {
        let record = scene.entities.iter().find(|record| record.name == name).unwrap();
        let expected = source.entities.iter().find(|record| record.name == name).unwrap();
        assert_eq!(record.ui_canvas, expected.ui_canvas);
        assert_eq!(record.ui_navigation, expected.ui_navigation);
        assert_eq!(record.ui_button, expected.ui_button);
    }
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &scene);
    let canvas = scene.entities.iter().find(|record| record.name == "Canvas").unwrap();
    assert_eq!(Slot::FirstSelected.resolve(&world, ids[&canvas.stable_id]), Ok(ids[&11]));
    assert_eq!(std::fs::read(&archive).unwrap(), bytes);
}

#[test]
fn focus_configuration_roundtrips_in_ron_and_binary() {
    let mut world = World::new();
    let scene = authored_scene();
    let ids = restore_scene_snapshot(&mut world, &scene);
    assert_eq!(Slot::FirstSelected.resolve(&world, ids[&100]), Ok(ids[&300]));
    assert_eq!(Slot::SelectOnLeft.resolve(&world, ids[&200]), Ok(ids[&500]));
    assert_eq!(Slot::SelectOnDown.resolve(&world, ids[&200]), Err(CanvasBindingError::Missing(300)));
    assert_eq!(Slot::FirstSelected.validate_target(&world, ids[&100], ids[&500]), Err(CanvasBindingError::InvalidTarget));
    assert_eq!(Slot::SelectOnUp.validate_target(&world, ids[&200], ids[&200]), Err(CanvasBindingError::InvalidTarget));
    let authored = capture_scene_document(&mut world, "Focus");
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask-c7c9e581");
    let stem = format!("focus-{}", std::process::id());
    let ron_path = directory.join(format!("{stem}.mscene.ron"));
    let bin_path = directory.join(format!("{stem}.mscene.bin"));
    save_scene_ron(&ron_path, &authored).unwrap();
    save_scene_bin(&bin_path, &authored).unwrap();
    assert!(std::fs::read(&bin_path).unwrap().starts_with(SCENE_BIN_MAGIC));
    for (path, loaded) in [(&ron_path, load_scene_ron(&ron_path)), (&bin_path, load_scene_bin(&bin_path))] {
        let loaded = loaded.unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(loaded, authored);
        let reopened = restore_scene_snapshot(&mut world, &loaded);
        assert_ne!(reopened[&300], ids[&300]);
        let canvas = world.get::<UiCanvas>(reopened[&100]).unwrap();
        assert!(!canvas.send_navigation_events);
        assert_eq!(canvas.first_selected, Binding::Entity { entity: reopened[&300], stable_id: 300 });
        let button = world.get::<UiButton>(reopened[&200]).unwrap();
        assert_eq!(button.focused_color, [0.7, 0.8, 0.9, 1.0]);
        assert_eq!(button.on_click, ButtonClickBinding::SetButtonInteractable { target_name: "Owner".into(), interactable: false });
    }
}

#[test]
fn navigation_attachment_and_mode_changes_preserve_all_authored_slots() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let ids = restore_scene_snapshot(&mut world, &authored_scene());
    let owner = ids[&200];
    let explicit = *world.get::<UiNavigation>(owner).unwrap();
    let horizontal = UiNavigation { mode: NavigationMode::Horizontal, ..explicit };
    run(&mut log, &mut world, "Change Navigation Mode", vec![edit(owner, Edit::Navigation(Some(horizontal)))]);
    assert_eq!(world.get::<UiNavigation>(owner), Some(&horizontal));
    assert_eq!(log.undo(&mut world).unwrap(), "Change Navigation Mode");
    assert_eq!(world.get::<UiNavigation>(owner), Some(&explicit));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<UiNavigation>(owner), Some(&horizontal));

    let blank = world.spawn(LocalTransform::IDENTITY).id();
    run(&mut log, &mut world, "Add UI Navigation", vec![edit(blank, Edit::Navigation(Some(UiNavigation::default())))]);
    assert_eq!(world.get::<UiNavigation>(blank), Some(&UiNavigation {
        mode: NavigationMode::Automatic, wrap_around: false, select_on_up: Binding::Unassigned,
        select_on_down: Binding::Unassigned, select_on_left: Binding::Unassigned, select_on_right: Binding::Unassigned,
    }));
    assert!(world.get::<RectTransform>(blank).is_some());
    log.undo(&mut world).unwrap();
    assert!(world.get::<UiNavigation>(blank).is_none() && world.get::<RectTransform>(blank).is_none());
    log.redo(&mut world).unwrap();
    assert!(world.get::<UiNavigation>(blank).is_some() && world.get::<RectTransform>(blank).is_some());
}

#[test]
fn play_snapshot_rebinds_canvas_navigation_edits_in_both_directions() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let ids = restore_scene_snapshot(&mut world, &authored_scene());
    let canvas = ids[&100];
    let before = *world.get::<UiCanvas>(canvas).unwrap();
    let after = UiCanvas { first_selected: Binding::bind_in_world(&world, ids[&200]), send_navigation_events: true, ..before };
    run(&mut log, &mut world, "Edit Canvas Navigation", vec![edit(canvas, Edit::Canvas(Some(after)))]);
    let snapshot = capture_scene_document(&mut world, "Edit snapshot");
    let restored = restore_scene_snapshot(&mut world, &snapshot);
    log.rebind_scene_entities(&ids.into_iter().map(|(id, entity)| (entity.to_bits(), restored[&id])).collect());
    let canvas = restored[&100];

    assert_eq!(log.undo(&mut world).unwrap(), "Edit Canvas Navigation");
    assert_eq!(Slot::FirstSelected.resolve(&world, canvas), Ok(restored[&300]));
    assert!(!world.get::<UiCanvas>(canvas).unwrap().send_navigation_events);
    assert_eq!(log.redo(&mut world).unwrap(), "Edit Canvas Navigation");
    assert_eq!(Slot::FirstSelected.resolve(&world, canvas), Ok(restored[&200]));
    assert!(world.get::<UiCanvas>(canvas).unwrap().send_navigation_events);
}

#[test]
fn deletion_and_play_restore_rebind_only_the_affected_slots_and_history() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let ids = restore_scene_snapshot(&mut world, &authored_scene());
    let (canvas, owner, target) = (ids[&100], ids[&200], ids[&300]);
    let before = *world.get::<UiNavigation>(owner).unwrap();
    let bound = Binding::bind_in_world(&world, target);
    let hidden = UiNavigation { mode: NavigationMode::Automatic, select_on_left: bound, ..before };
    run(&mut log, &mut world, "Change Navigation Mode", vec![edit(owner, Edit::Navigation(Some(hidden)))]);
    let self_reference = UiNavigation { select_on_up: bound, ..Default::default() };
    world.entity_mut(target).insert(self_reference);

    run(&mut log, &mut world, "Delete Target", vec![SceneOp::Despawn { entity_bits: target.to_bits() }]);
    let snapshot = capture_scene_document(&mut world, "Edit snapshot");
    let saved_canvas = snapshot.entities.iter().find(|record| record.stable_id == 100).unwrap().ui_canvas.unwrap();
    assert_eq!(saved_canvas.first_selected, Saved::Missing(300));

    world.get_mut::<UiButton>(owner).unwrap().interactable = false;
    world.get_mut::<UiCanvas>(canvas).unwrap().first_selected = Binding::Unassigned;
    let restored = restore_scene_snapshot(&mut world, &snapshot);
    log.rebind_scene_entities(&HashMap::from([(canvas.to_bits(), restored[&100]), (owner.to_bits(), restored[&200]), (ids[&500].to_bits(), restored[&500])]));
    let (canvas, owner) = (restored[&100], restored[&200]);
    assert!(world.get::<UiButton>(owner).unwrap().interactable);
    assert_eq!(log.undo_len(), 2);
    let assert_missing = |world: &World| {
        assert_eq!(Slot::FirstSelected.binding(world, canvas), Some(Binding::Missing(300)));
        for slot in DIRECTIONS { assert_eq!(slot.binding(world, owner), Some(Binding::Missing(300))); }
    };
    assert_missing(&world);
    for _ in 0..2 {
        assert_eq!(log.undo(&mut world).unwrap(), "Delete Target");
        let revived = Slot::FirstSelected.resolve(&world, canvas).unwrap();
        assert_ne!(revived, target);
        assert_eq!(world.get::<UiNavigation>(revived).unwrap().select_on_up.resolve(&world), Some(revived));
        for slot in [Slot::SelectOnUp, Slot::SelectOnLeft, Slot::SelectOnRight] {
            assert_eq!(slot.binding(&world, owner), Some(Binding::Entity { entity: revived, stable_id: 300 }));
        }
        assert_eq!(Slot::SelectOnDown.binding(&world, owner), Some(Binding::Missing(300)));
        assert_eq!(log.undo(&mut world).unwrap(), "Change Navigation Mode");
        assert_eq!(Slot::SelectOnLeft.resolve(&world, owner), Ok(restored[&500]));
        log.redo(&mut world).unwrap();
        assert_eq!(Slot::SelectOnLeft.resolve(&world, owner), Ok(revived));
        log.redo(&mut world).unwrap();
        assert_missing(&world);
    }
}

#[test]
fn prefab_and_subtree_scope_focus_references_to_their_own_records() {
    let scene = authored_scene();
    let mut source = World::new();
    let ids = restore_scene_snapshot(&mut source, &scene);
    let subtree = capture_scene_subtree(&mut source, ids[&100]).unwrap();
    let paste = || SceneOp::PasteSubtree { subtree: Box::new(subtree.clone()), parent: None, root_offset: [0.0; 3] };
    let mut log = TransactionLog::default();
    let same = run(&mut log, &mut source, "Duplicate Canvas", vec![paste()]);
    assert_eq!(Slot::FirstSelected.resolve(&source, same[0]), Ok(same[2]));
    assert_eq!(Slot::SelectOnUp.resolve(&source, same[1]), Ok(same[2]));
    assert_eq!(Slot::SelectOnLeft.resolve(&source, same[1]), Ok(ids[&500]));

    let mut other = World::new();
    let existing = restore_scene_snapshot(&mut other, &scene);
    let cross = run(&mut TransactionLog::default(), &mut other, "Paste Canvas", vec![paste()]);
    assert_eq!(Slot::FirstSelected.resolve(&other, cross[0]), Ok(cross[2]));
    assert_eq!(Slot::SelectOnUp.resolve(&other, cross[1]), Ok(cross[2]));
    assert_eq!(Slot::SelectOnLeft.binding(&other, cross[1]), Some(Binding::Missing(500)));

    source.despawn(ids[&500]);
    let stale = run(&mut log, &mut source, "Paste with stale target", vec![paste()]);
    assert_eq!(Slot::SelectOnLeft.binding(&source, stale[1]), Some(Binding::Missing(500)));

    let prefab = PrefabAsset { schema_version: scene.schema_version, name: scene.name, entities: scene.entities.into_iter().take(3).collect() };
    let mut previous = existing[&300];
    for _ in 0..2 {
        let instance = instantiate_prefab(&mut other, &prefab, Vec3::ZERO, &[]);
        let find = |name: &str| instance.iter().copied().find(|&entity| other.get::<SceneName>(entity).unwrap().0 == name).unwrap();
        let (canvas, owner, target) = (find("Canvas"), find("Owner"), find("Target"));
        assert_ne!(target, previous);
        assert_eq!(Slot::FirstSelected.resolve(&other, canvas), Ok(target));
        assert_eq!(Slot::SelectOnUp.resolve(&other, owner), Ok(target));
        assert_eq!(Slot::SelectOnDown.binding(&other, owner), Some(Binding::Missing(300)));
        assert_eq!(Slot::SelectOnLeft.binding(&other, owner), Some(Binding::Missing(500)));
        previous = target;
    }
}

#[test]
fn missing_focus_ids_are_reserved_when_allocating_document_ids() {
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &authored_scene());
    let newcomer = world.spawn((UiButton::default(), ParentEntity(ids[&100]))).id();
    let reserved = newcomer.to_bits();
    let binding = Binding::Missing(reserved);
    world.get_mut::<UiCanvas>(ids[&100]).unwrap().first_selected = binding;
    world.get_mut::<UiNavigation>(ids[&200]).unwrap().select_on_right = binding;
    let document = capture_scene_document(&mut world, "Missing focus target");
    assert_ne!(crate::scene_record_id(&world, newcomer), Some(reserved));

    let ids = restore_scene_snapshot(&mut world, &document);
    assert_eq!(Slot::FirstSelected.resolve(&world, ids[&100]), Err(CanvasBindingError::Missing(reserved)));
    assert_eq!(Slot::SelectOnRight.resolve(&world, ids[&200]), Err(CanvasBindingError::Missing(reserved)));
}
