use super::*;
use crate::{BoolValueBinding, ButtonClickBinding, CanvasBindingError, CanvasBindingSlot, CanvasComponentEdit,
    FloatValueBinding, HierarchyOrder, SceneOp, TransactionBatch, TransactionLog, apply_canvas_group_overrides,
    capture_scene_subtree, resolve_canvas_group_target};
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/src/format/fixtures").join(name)
}

#[test]
fn canvas_group_frozen_mscene17_preserves_fitter_controls_and_bindings() {
    // canvas_group_v17.bin was written with save_scene_bin from a0e12e4,
    // using the adjacent v17 RON as input. No current or migration type writes it.
    let old_ron = fixture("canvas_group_v17.ron");
    let old_bin = fixture("canvas_group_v17.bin");
    assert!(std::fs::read(&old_bin).unwrap().starts_with(binary::SCENE_BIN_MAGIC_V17));
    let migrated = load_scene_bin(&old_bin).unwrap();
    let expected = load_scene_ron(&old_ron).unwrap();
    assert_eq!(migrated.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(migrated.entities.len(), 6);
    assert_eq!(migrated, expected);
    assert!(migrated.entities.iter().all(|record| record.ui_canvas_group.is_none()));
    assert_eq!(migrated.entities[1].rect_transform.unwrap().rotation_degrees, 35.0);

    let prefab: PrefabAsset = ron::from_str(&std::fs::read_to_string(old_ron).unwrap()).unwrap();
    assert_eq!(prefab.schema_version, 17);
    let mut world = World::new();
    let instances = instantiate_prefab(&mut world, &prefab, Vec3::ZERO, &[]);
    assert_eq!(instances.len(), 6);
    assert!(instances.iter().all(|&entity| world.get::<CanvasGroup>(entity).is_none()));
    let find = |name| instances.iter().copied().find(|&entity| world.get::<SceneName>(entity).unwrap().0 == name).unwrap();
    let controls = find("Controls");
    assert_eq!(CanvasBindingSlot::SliderFill.resolve(&world, controls), Ok(find("Graphic")));
    assert_eq!(CanvasBindingSlot::SliderHandle.resolve(&world, controls), Err(CanvasBindingError::Missing(999)));
    assert_eq!(CanvasBindingSlot::ToggleGroup.resolve(&world, controls), Ok(find("Canvas")));
    assert_eq!(CanvasBindingSlot::DropdownCaptionText.resolve(&world, controls), Ok(find("Caption")));
}

#[test]
fn canvas_group_ron_bin_prefab_and_revert_preserve_author_values() {
    let mut scene = load_scene_ron(&fixture("canvas_group_v17.ron")).unwrap();
    scene.entities[0].ui_canvas_group = Some(CanvasGroup::default());
    scene.entities[1].ui_canvas_group = Some(CanvasGroup { alpha: -0.0, interactable: false, blocks_raycasts: false, ignore_parent_groups: true });
    scene.entities[2].ui_canvas_group = Some(CanvasGroup { alpha: f32::NAN, ..CanvasGroup::default() });
    scene.entities[1].ui_button.as_mut().unwrap().on_click = ButtonClickBinding::SetCanvasGroupState {
        target_name: "Controls".into(), alpha: Some(0.25), interactable: None, blocks_raycasts: Some(true), ignore_parent_groups: None,
    };
    scene.entities[1].ui_slider.as_mut().unwrap().on_value_changed = FloatValueBinding::SetCanvasGroupAlpha { target_name: "Controls".into() };
    scene.entities[1].ui_toggle.as_mut().unwrap().on_value_changed = BoolValueBinding::SetCanvasGroupInteractable { target_name: "Controls".into(), invert: true };
    scene.entities[2].ui_toggle.as_mut().unwrap().on_value_changed = BoolValueBinding::SetCanvasGroupBlocksRaycasts { target_name: "Controls".into(), invert: false };
    let canonical = upgrade_scene(scene.clone()).unwrap();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask-fa48351a");
    let ron = dir.join("CanvasGroup.mscene.ron");
    let bin = dir.join("CanvasGroup.mscene.bin");
    save_scene_ron(&ron, &scene).unwrap();
    save_scene_bin(&bin, &scene).unwrap();
    let text = std::fs::read_to_string(&ron).unwrap();
    assert_eq!(text.matches("ui_canvas_group:").count(), 3);
    assert!(std::fs::read(&bin).unwrap().starts_with(SCENE_BIN_MAGIC));
    for loaded in [load_scene_ron(&ron).unwrap(), load_scene_bin(&bin).unwrap()] {
        assert_eq!(loaded, canonical);
        assert_eq!(loaded.entities[1].ui_canvas_group.unwrap().alpha.to_bits(), 0);
        assert_eq!(loaded.entities[2].ui_canvas_group, Some(CanvasGroup::default()));
        assert_eq!(loaded.entities[3].ui_canvas_group, None);
    }
    assert_eq!(scene.entities[1].ui_canvas_group.unwrap().alpha.to_bits(), (-0.0_f32).to_bits());
    assert!(scene.entities[2].ui_canvas_group.unwrap().alpha.is_nan());

    let prefab: PrefabAsset = ron::from_str(&text).unwrap();
    let mut world = World::new();
    let instances = instantiate_prefab(&mut world, &prefab, Vec3::ZERO, &[]);
    assert_eq!(instances.len(), scene.entities.len());
    for entity in instances {
        let ordinal = world.get::<SiblingOrdinal>(entity).unwrap().0;
        assert_eq!(world.get::<CanvasGroup>(entity).copied(), canonical.entities[ordinal].ui_canvas_group);
    }
    let ids = restore_scene_snapshot(&mut world, &load_scene_ron(&ron).unwrap());
    let authored = canonical.entities[1].ui_canvas_group.unwrap();
    world.entity_mut(ids[&22]).insert(CanvasGroup::default());
    let reverted = restore_scene_snapshot(&mut world, &load_scene_ron(&ron).unwrap());
    assert_eq!(world.get::<CanvasGroup>(reverted[&22]), Some(&authored));
    std::fs::remove_file(ron).unwrap();
    std::fs::remove_file(bin).unwrap();
}

#[test]
fn canvas_group_transaction_restores_dependencies_subtree_and_play_snapshot() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let root = world.spawn((SceneName("Group".into()), LocalTransform::IDENTITY, SiblingIndex(7))).id();
    let child = world.spawn((LocalTransform::IDENTITY, ParentEntity(root))).id();
    let edit = |entity: Entity, value| SceneOp::SetCanvasComponent {
        entity_bits: entity.to_bits(), component: Box::new(CanvasComponentEdit::CanvasGroup(value)),
    };
    let apply = |log: &mut TransactionLog, world: &mut World, label: &str, op| {
        log.apply(world, TransactionBatch { label: label.into(), ops: vec![op] }).unwrap().1
    };
    let raw = CanvasGroup { alpha: -0.0, interactable: false, blocks_raycasts: false, ignore_parent_groups: true };
    let group = raw.normalized();
    apply(&mut log, &mut world, "Add Canvas Group", edit(root, Some(raw)));
    assert_eq!(log.undo_len(), 1);
    assert_eq!(world.get::<CanvasGroup>(root).unwrap().alpha.to_bits(), 0);
    assert_eq!(world.get::<RectTransform>(root), Some(&RectTransform::default()));
    log.undo(&mut world).unwrap();
    assert!(world.get::<CanvasGroup>(root).is_none());
    assert!(world.get::<RectTransform>(root).is_none());
    log.redo(&mut world).unwrap();
    let rect = RectTransform { rotation_degrees: 35.0, ..RectTransform::default() };
    world.entity_mut(root).insert(rect);
    apply(&mut log, &mut world, "Remove Canvas Group", edit(root, None));
    assert!(world.get::<CanvasGroup>(root).is_none());
    assert_eq!(world.get::<RectTransform>(root), Some(&rect));
    assert_eq!(world.get::<ParentEntity>(child).unwrap().0, root);
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<CanvasGroup>(root), Some(&group));

    apply(&mut log, &mut world, "Delete Canvas Group owner", SceneOp::Despawn { entity_bits: root.to_bits() });
    let (_, restored) = log.undo_with_restored(&mut world).unwrap();
    let root = restored[0];
    assert_eq!(world.get::<CanvasGroup>(root), Some(&group));
    assert_eq!(world.get::<RectTransform>(root), Some(&rect));
    assert_eq!(world.get::<SiblingIndex>(root), Some(&SiblingIndex(7)));
    assert_eq!(world.get::<ParentEntity>(child).unwrap().0, root);

    let before_play = CanvasGroup::default();
    apply(&mut log, &mut world, "Reset Canvas Group", edit(root, Some(before_play)));
    let undo_len = log.undo_len();
    let snapshot = capture_scene_snapshot(&mut world, "Before Play");
    assert!(apply_canvas_group_overrides(&mut world, "Group", Some(0.75), Some(true), None, Some(false)));
    let restored = restore_scene_snapshot(&mut world, &snapshot);
    log.rebind_scene_entities(&restored);
    let root = restored[&root.to_bits()];
    assert_eq!(world.get::<CanvasGroup>(root), Some(&before_play));
    assert_eq!(world.get::<ParentEntity>(restored[&child.to_bits()]).unwrap().0, root);
    assert_eq!(log.undo_len(), undo_len);
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<CanvasGroup>(root), Some(&group));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<CanvasGroup>(root), Some(&before_play));

    let subtree = capture_scene_subtree(&mut world, root).unwrap();
    let created = apply(&mut log, &mut world, "Paste Canvas Group", SceneOp::PasteSubtree {
        subtree: Box::new(subtree), parent: None, root_offset: [0.0; 3],
    });
    assert_eq!(world.get::<CanvasGroup>(created[0]), Some(&before_play));
    assert_eq!(world.get::<ParentEntity>(created[1]).unwrap().0, created[0]);
}

#[test]
fn canvas_group_named_overrides_pick_live_group_by_hierarchy_then_entity() {
    let mut world = World::new();
    let name = || SceneName("Duplicate".into());
    let default = CanvasGroup::default();
    let unranked = world.spawn((name(), default)).id();
    assert_eq!(resolve_canvas_group_target(&world, "Duplicate"), Some(unranked));
    let name_only = world.spawn((name(), HierarchyOrder(0))).id();
    let later = world.spawn((name(), default, HierarchyOrder(90))).id();
    let first = world.spawn((name(), default, HierarchyOrder(5))).id();
    let tied = world.spawn((name(), default, HierarchyOrder(5))).id();
    let stale = world.spawn((name(), default, HierarchyOrder(0))).id();
    world.despawn(stale);
    let expected = [first, tied].into_iter().min_by_key(|entity| entity.to_bits()).unwrap();
    assert_eq!(resolve_canvas_group_target(&world, "Duplicate"), Some(expected));
    assert!(apply_canvas_group_overrides(&mut world, "Duplicate", Some(-0.0), None, Some(false), Some(true)));
    assert!(!apply_canvas_group_overrides(&mut world, "Duplicate", Some(-0.5), None, Some(false), Some(true)));
    assert!(!apply_canvas_group_overrides(&mut world, "", Some(0.75), None, None, None));
    assert!(!apply_canvas_group_overrides(&mut world, "Missing", Some(0.75), None, None, None));
    let updated = world.get::<CanvasGroup>(expected).unwrap();
    assert_eq!(updated.alpha.to_bits(), 0);
    assert_eq!(*updated, CanvasGroup { alpha: 0.0, blocks_raycasts: false, ignore_parent_groups: true, ..default });
    assert_eq!(world.get::<CanvasGroup>(later), Some(&default));
    assert!(world.get::<CanvasGroup>(name_only).is_none());
}
