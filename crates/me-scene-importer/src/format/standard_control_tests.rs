use super::*;
use crate::transaction::{CanvasComponentEdit as Edit, CanvasEntityTarget::Spawned, CanvasSpawn, CanvasSpawnParent::Earlier};
use crate::{CanvasBindingError, CanvasBindingSlot as Slot, CanvasEntityBinding as Saved, RuntimeCanvasEntityBinding as Binding,
    SceneOp, TransactionBatch, TransactionLog, capture_scene_subtree, normalize_slider, normalize_state_color};

fn scene() -> SceneAsset {
    let rows = [
        (100, "Canvas", "None", "ui_canvas: Some(()), ui_toggle_group: Some((allow_switch_off: true))"),
        (200, "Controls", "Some(100)", r#"ui_image: Some((color: (0.1, 0.2, 0.3, 0.4))), ui_slider: Some((
            value: 8.0, min_value: -2.0, max_value: 4.0, fill_rect: Entity(300), handle_rect: Entity(999),
            target_graphic: Entity(300), focused_color: (0.1, 0.3, 0.5, 0.7),
            on_value_changed: SetSpriteAlpha(target_name: "Graphic"))),
            ui_toggle: Some((is_on: true, group: Entity(100), graphic: Entity(300), target_graphic: Entity(300),
            on_value_changed: SetEntityActive(target_name: "Graphic", invert: true))),
            ui_dropdown: Some((value: 7, caption_text: Entity(400), caption_image: Entity(300), target_graphic: Entity(200),
            options: [(text: "图标", sprite_guid: Some(((9,9,9,9,9,9,9,9,9,9,9,9,9,9,9,9))),
            sprite_path: "assets/UI/Icons.png", sprite_slice_id: 17, interactable: false)],
            on_value_changed: SyncText(target_name: "Caption", prefix: "")))"#),
        (300, "Graphic", "Some(200)", "ui_image: Some((color: (0.9, 0.8, 0.7, 0.6)))"),
        (400, "Caption", "Some(200)", r#"ui_text: Some((text: "Written by author"))"#),
    ];
    let rows = rows.into_iter().map(|(id, name, parent, fields)| format!(r#"(
        stable_id: {id}, name: "{name}", tag: "", parent_id: {parent}, sibling_index: {id}, rect_transform: Some(()),
        translation: (0.0,0.0,0.0), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0), {fields})"#)).collect::<Vec<_>>();
    ron::from_str(&format!(r#"(schema_version: 14, name: "Standard Controls", entities: [{}])"#, rows.join(","))).unwrap()
}

fn run(log: &mut TransactionLog, world: &mut World, ops: Vec<SceneOp>) -> Vec<Entity> {
    log.apply(world, TransactionBatch { label: "Canvas standard controls".into(), ops }).unwrap().1
}

fn edit(entity: Entity, component: Edit) -> SceneOp {
    SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(component) }
}

#[test]
fn canvas_standard_control_value_boundaries() {
    let reversed = normalize_slider(7.0, 3.0, false, f32::INFINITY, 3.0);
    assert_eq!((reversed.effective_min, reversed.effective_max, reversed.effective_value), (7.0, 7.0, 7.0));
    assert_eq!((reversed.normalized, reversed.effective_step), (0.0, 0.0));
    let fallback = normalize_slider(f32::NAN, f32::INFINITY, false, f32::NAN, f32::NEG_INFINITY);
    assert_eq!((fallback.effective_min, fallback.effective_max, fallback.effective_value, fallback.effective_step), (0.0, 1.0, 0.0, 0.1));
    let wide = normalize_slider(-f32::MAX, f32::MAX, false, -0.0, 0.0);
    assert_eq!(wide.effective_value.to_bits(), 0);
    assert_eq!(wide.normalized, 0.5);
    assert!(wide.effective_step.is_finite() && wide.effective_step > 0.0);
    let whole = normalize_slider(-1.5, 1.5, true, -0.5, 0.1);
    assert_eq!((whole.effective_min, whole.effective_max, whole.effective_value, whole.effective_step), (-2.0, 2.0, -1.0, 1.0));
    let mut dropdown = UiDropdown::default();
    dropdown.max_visible_items = 0;
    dropdown.item_height = f32::NAN;
    dropdown.normalize_values();
    assert_eq!((dropdown.value, dropdown.max_visible_items, dropdown.item_height), (-1, 1, 32.0));
    dropdown.options.resize(1025, crate::DropdownOption::default());
    dropdown.value = i32::MAX;
    dropdown.max_visible_items = 300;
    dropdown.item_height = 1.0;
    dropdown.normalize_values();
    assert_eq!((dropdown.options.len(), dropdown.value, dropdown.max_visible_items, dropdown.item_height), (1024, 1023, 32, 16.0));
    assert_eq!(normalize_state_color([f32::NAN, -1.0, 2.0, f32::INFINITY], dropdown.focused_color), [0.88, 0.0, 1.0, 1.0]);
}

#[test]
fn canvas_standard_controls_round_trip_and_preserve_author_visuals() {
    let source = scene();
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &source);
    let check_bindings = |world: &World, canvas, owner, graphic, caption| {
        assert_eq!(Slot::SliderFill.resolve(world, owner), Ok(graphic));
        assert_eq!(Slot::SliderHandle.resolve(world, owner), Err(CanvasBindingError::Missing(999)));
        assert_eq!(Slot::ToggleGroup.resolve(world, owner), Ok(canvas));
        assert_eq!(Slot::DropdownTargetGraphic.resolve(world, owner), Ok(owner));
        assert_eq!(Slot::DropdownCaptionText.resolve(world, owner), Ok(caption));
        assert_eq!(world.get::<UiImage>(graphic).unwrap().color, [0.9, 0.8, 0.7, 0.6]);
        assert_eq!(world.get::<UiText>(caption).unwrap().text, "Written by author");
        assert!(world.get::<SceneActive>(graphic).unwrap().0);
    };
    check_bindings(&world, ids[&100], ids[&200], ids[&300], ids[&400]);
    let document = capture_scene_document(&mut world, "Standard Controls");
    let snapshot = capture_scene_snapshot(&mut world, "Standard Controls");
    let restored = restore_scene_snapshot(&mut world, &snapshot);
    check_bindings(&world, restored[&ids[&100].to_bits()], restored[&ids[&200].to_bits()],
        restored[&ids[&300].to_bits()], restored[&ids[&400].to_bits()]);

    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask-d3ecf99c").join(format!("scene-{}", std::process::id()));
    let ron = dir.join("Controls.mscene.ron");
    let bin = dir.join("Controls.mscene.bin");
    save_scene_ron(&ron, &source).unwrap();
    save_scene_bin(&bin, &source).unwrap();
    assert!(std::fs::read(&bin).unwrap().starts_with(SCENE_BIN_MAGIC));
    assert_eq!(load_scene_ron(&ron).unwrap(), document);
    assert_eq!(load_scene_bin(&bin).unwrap(), document);
    std::fs::remove_dir_all(dir).unwrap();

    let prefab = PrefabAsset { schema_version: source.schema_version, name: source.name, entities: source.entities };
    let prefab: PrefabAsset = ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap();
    let instance = instantiate_prefab(&mut world, &prefab, Vec3::ZERO, &[]);
    let find = |name| *instance.iter().find(|&&entity| world.get::<SceneName>(entity).unwrap().0 == name).unwrap();
    check_bindings(&world, find("Canvas"), find("Controls"), find("Graphic"), find("Caption"));
    let dropdown = world.get::<UiDropdown>(find("Controls")).unwrap();
    assert_eq!(dropdown.value, 0);
    assert_eq!(dropdown.options[0].sprite_slice_id, 17);
    assert!(!dropdown.options[0].interactable);
}

#[test]
fn canvas_standard_control_batch_spawn_delete_and_rebind() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let spawn = |name: &str, parent, components| CanvasSpawn { name: name.into(), parent, components, ..Default::default() };
    let bind = |owner, slot, target| SceneOp::BindCanvasControl { owner: Spawned(owner), slot, target: Some(Spawned(target)) };
    let ops = vec![SceneOp::SpawnCanvas(vec![
        spawn("Canvas", None, vec![Edit::Canvas(Some(UiCanvas::default()))]),
        spawn("Host", Some(Earlier(0)), vec![Edit::Image(Some(UiImage::default())), Edit::Slider(Some(UiSlider::default())),
            Edit::Toggle(Some(UiToggle::default())), Edit::Dropdown(Some(UiDropdown::default()))]),
        spawn("Graphic", Some(Earlier(1)), vec![Edit::Image(Some(UiImage::default()))]),
        spawn("Caption", Some(Earlier(1)), vec![Edit::Text(Some(UiText::default()))]),
        spawn("Group", Some(Earlier(0)), vec![Edit::ToggleGroup(Some(UiToggleGroup::default()))]),
    ]), bind(1, Slot::SliderHandle, 2), bind(1, Slot::ToggleGroup, 4), bind(1, Slot::DropdownCaptionText, 3),
        bind(1, Slot::DropdownTargetGraphic, 1)];
    let created = run(&mut log, &mut world, ops);
    assert_eq!(log.undo_len(), 1);
    let [_, owner, graphic, caption, group] = created.try_into().unwrap();
    assert_eq!(Slot::SliderHandle.resolve(&world, owner), Ok(graphic));
    assert_eq!(Slot::DropdownTargetGraphic.resolve(&world, owner), Ok(owner));
    assert!(world.get::<RectTransform>(group).is_none());
    let deleted = [graphic, caption, group].into_iter().map(|entity| SceneOp::Despawn { entity_bits: entity.to_bits() }).collect();
    run(&mut log, &mut world, deleted);
    let assert_missing = |world: &World| {
        for slot in [Slot::SliderHandle, Slot::DropdownCaptionText, Slot::ToggleGroup] {
            assert!(matches!(slot.resolve(world, owner), Err(CanvasBindingError::Missing(_))));
        }
    };
    assert_missing(&world);
    for _ in 0..2 {
        log.undo(&mut world).unwrap();
        for (slot, removed) in [(Slot::SliderHandle, graphic), (Slot::DropdownCaptionText, caption), (Slot::ToggleGroup, group)] {
            assert_ne!(slot.resolve(&world, owner).unwrap(), removed);
        }
        log.redo(&mut world).unwrap();
        assert_missing(&world);
    }
    run(&mut log, &mut world, vec![SceneOp::Despawn { entity_bits: owner.to_bits() }]);
    assert!(world.get_entity(owner).is_err());
    log.undo(&mut world).unwrap();
    let revived = world.query::<(Entity, &UiDropdown)>().single(&world).unwrap().0;
    assert_eq!(Slot::DropdownTargetGraphic.resolve(&world, revived), Ok(revived));
}

#[test]
fn canvas_standard_control_subtree_and_history_use_new_entity_handles() {
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &scene());
    let owner = ids[&200];
    let mut log = TransactionLog::default();
    let slider = world.get::<UiSlider>(owner).unwrap().clone();
    let updated = UiSlider { value: 3.0, ..slider.clone() };
    run(&mut log, &mut world, vec![edit(owner, Edit::Slider(Some(updated)))]);
    let snapshot = capture_scene_document(&mut world, "Before play");
    let revived = restore_scene_snapshot(&mut world, &snapshot);
    log.rebind_scene_entities(&ids.iter().map(|(id, entity)| (entity.to_bits(), revived[id])).collect());
    let owner = revived[&200];
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiSlider>(owner).unwrap().value, slider.value);
    assert_eq!(Slot::SliderFill.resolve(&world, owner), Ok(revived[&300]));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<UiSlider>(owner).unwrap().value, 3.0);

    let subtree = capture_scene_subtree(&mut world, owner).unwrap();
    let paste = |parent| SceneOp::PasteSubtree { subtree: Box::new(subtree.clone()), parent, root_offset: [0.0; 3] };
    let same = run(&mut log, &mut world, vec![paste(Some(revived[&100]))]);
    assert_eq!(Slot::ToggleGroup.resolve(&world, same[0]), Ok(revived[&100]));
    assert_eq!(Slot::DropdownTargetGraphic.resolve(&world, same[0]), Ok(same[0]));
    let mut other = World::new();
    let unrelated_ids = restore_scene_snapshot(&mut other, &scene());
    let cross = run(&mut TransactionLog::default(), &mut other, vec![paste(Some(unrelated_ids[&100]))]);
    assert_eq!(Slot::ToggleGroup.binding(&other, cross[0]), Some(Binding::Missing(100)));
    let record = capture_scene_document(&mut other, "Other");
    let tracked = record.entities.iter().find(|record| record.stable_id == record_id(&other, cross[0])).unwrap();
    assert_eq!(tracked.ui_toggle.as_ref().unwrap().group, Saved::Missing(100));
}
