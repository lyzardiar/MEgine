use super::*;
use crate::transaction::{CanvasComponentEdit as Edit, CanvasEntityTarget as Target, CanvasSpawn, CanvasSpawnParent};
use crate::{CanvasBindingError as BindingError, CanvasBindingSlot as Slot, CanvasEntityBinding, InputContentType, InputLineType, InputTextBinding,
    SceneOp, ScrollMovementType, TransactionBatch, TransactionLog, capture_scene_subtree};

fn run(log: &mut TransactionLog, world: &mut World, ops: Vec<SceneOp>) -> Vec<Entity> {
    log.apply(world, TransactionBatch { label: "Canvas controls".into(), ops }).unwrap().1
}

fn edit(entity: Entity, component: Edit) -> SceneOp {
    SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(component) }
}

fn bind(owner: Target, slot: Slot, target: Target) -> SceneOp {
    SceneOp::BindCanvasControl { owner, slot, target: Some(target) }
}

fn authored_scene() -> SceneAsset {
    let records = [
        (100, "Canvas", "None", "ui_canvas: Some(())"),
        (200, "Scroll", "Some(100)", "ui_scroll_rect: Some((viewport: Entity(300), content: Entity(400), horizontal: true, movement_type: Unrestricted, scroll_sensitivity: 32.0, normalized_position: (0.25, 0.75)))"),
        (300, "Viewport", "Some(200)", "ui_rect_mask_2d: Some((padding: (12.0,-3.0,4.0,5.0), softness: (1,1024)))"),
        (400, "Content", "Some(300)", "layout_group: Some((kind: Grid((constraint: FixedColumnCount(2)))))"),
        (500, "Input", "Some(400)", r#"ui_input_field: Some((text: "Hero张三丰李", character_limit: 6, read_only: true, line_type: MultiLineSubmit, content_type: Password,
            text_entity: Entity(600), placeholder_entity: Entity(700),
            on_value_changed: SyncText(target_name: "Echo", prefix: "Val:"), on_submit: ScriptCallback(fn_name: "submit"))),
            animation_player_2d: Some((bindings: [(slot: 1, target: Entity(600))]))"#),
        (600, "Text", "Some(500)", "ui_text: Some(()), layout_element: Some((preferred_width: Some(120.0)))"),
        (700, "Placeholder", "Some(500)", "ui_text: Some(())"),
    ];
    let entities = records.into_iter().map(|(id, name, parent, fields)| {
        format!(r#"(stable_id: {id}, name: "{name}", tag: "", parent_id: {parent}, sibling_index: {id},
            translation: (0.0,0.0,0.0), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0), {fields})"#)
    }).collect::<Vec<_>>();
    let mut scene: SceneAsset = ron::from_str(&format!(r#"(schema_version: {SCENE_SCHEMA_VERSION}, name: "Controls", entities: [{}])"#, entities.join(","))).unwrap();
    // Pin the serialized RectTransform fields that required components synthesize.
    for entity in &mut scene.entities { entity.rect_transform = Some(RectTransform::default()); }
    scene
}

#[test]
fn frozen_v10_preserves_canvas_controls_and_defaults_scripts() {
    // Emitted by the v10 writer at f144555 from the Canvas controls fixture.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let archived = load_scene_bin(&root.join("../me-scene/tests/fixtures/legacy-v10.bin")).unwrap();
    let authored = load_scene_ron(&root.join("../../assets/canvas-mask-scroll-input/scenes/Main.mscene.ron")).unwrap();
    assert_eq!(archived, authored);
    let field = authored.entities.iter().find_map(|record| record.ui_input_field.as_ref()).unwrap();
    assert_eq!(field.focused_color, [0.12, 0.16, 0.24, 1.0]);
    assert!(archived.entities.iter().any(|record| record.ui_rect_mask_2d.is_some()));
    assert!(archived.entities.iter().any(|record| record.ui_scroll_rect.is_some()));
    assert!(archived.entities.iter().any(|record| record.ui_input_field.is_some()));
    assert!(archived.entities.iter().all(|record| !record.has_scripts()));
}

#[test]
fn control_defaults_include_approved_ue_colors_and_rect_requirement() {
    let mask: RectMask2D = ron::from_str("()").unwrap();
    assert_eq!((mask.enabled, mask.padding, mask.softness), (true, [0.0; 4], [0; 2]));
    let scroll: SerializedScrollRect = ron::from_str("()").unwrap();
    assert_eq!((scroll.enabled, scroll.horizontal, scroll.vertical, scroll.movement_type), (true, false, true, ScrollMovementType::Clamped));
    assert_eq!((scroll.viewport, scroll.content), (CanvasEntityBinding::Unassigned, CanvasEntityBinding::Unassigned));
    assert_eq!((scroll.scroll_sensitivity, scroll.drag_threshold_px, scroll.normalized_position), (24.0, 6.0, [0.0, 1.0]));
    let input: SerializedUiInputField = ron::from_str("()").unwrap();
    assert_eq!((input.normal_color, input.focused_color, input.disabled_color), ([0.08, 0.09, 0.11, 0.95], [0.88, 0.94, 1.0, 1.0], [0.09, 0.10, 0.12, 0.45]));
    assert!(input.interactable && !input.read_only && input.text.is_empty());
    assert_eq!((input.character_limit, input.line_type, input.content_type), (0, InputLineType::SingleLine, InputContentType::Standard));
    assert_eq!((input.text_entity, input.placeholder_entity), (CanvasEntityBinding::Unassigned, CanvasEntityBinding::Unassigned));
    assert_eq!((input.on_value_changed, input.on_submit), (InputTextBinding::None, InputTextBinding::None));
    let mut world = World::new();
    for entity in [world.spawn(mask).id(), world.spawn(ScrollRect::default()).id(), world.spawn(UiInputField::default()).id()] {
        assert_eq!(world.get::<RectTransform>(entity), Some(&RectTransform::default()));
    }
}

#[test]
fn frozen_v5_matches_old_ron_including_rotated_rects_and_camera_bindings() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures");
    let archived = load_scene_bin(&fixtures.join("legacy-v5.bin")).unwrap();
    let authored = load_scene_ron(&fixtures.join("legacy-v5.ron")).unwrap();
    assert_eq!(archived, authored);
    assert_eq!(archived.entities.len(), 19);
    assert!(archived.entities.iter().any(|record| record.rect_transform.is_some_and(|rect| rect.rotation_degrees == 45.0)));
    assert!(archived.entities.iter().any(|record| record.ui_canvas.is_some_and(|canvas| matches!(canvas.camera_binding, crate::CanvasCameraBinding::Entity(_)))));
    assert!(archived.entities.iter().all(|record| record.ui_rect_mask_2d.is_none() && record.ui_scroll_rect.is_none() && record.ui_input_field.is_none()));
}

#[test]
fn legacy_password_text_mirror_is_cleared_even_when_target_was_reparented() {
    let mut scene = authored_scene();
    let field = scene.entities.iter().find(|record| record.stable_id == 500).unwrap();
    let value = field.ui_input_field.as_ref().unwrap().text.clone();
    let target = scene.entities.iter_mut().find(|record| record.stable_id == 600).unwrap();
    target.parent_id = Some(100);
    target.ui_text.as_mut().unwrap().text.clone_from(&value);
    let unrelated = scene.entities.iter_mut().find(|record| record.stable_id == 700).unwrap();
    unrelated.ui_text.as_mut().unwrap().text = "Prompt".into();

    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &scene);
    assert!(Slot::InputText.resolve(&world, ids[&500]).is_err());
    assert!(world.get::<UiText>(ids[&600]).unwrap().text.is_empty());
    assert_eq!(world.get::<UiText>(ids[&700]).unwrap().text, "Prompt");
    assert_eq!(world.get::<UiInputField>(ids[&500]).unwrap().text, value);

    world.get_mut::<UiText>(ids[&600]).unwrap().text.clone_from(&value);
    let scene = capture_scene_document(&mut world, "Legacy password");
    let ron = ron::to_string(&scene).unwrap();
    assert_eq!(ron.matches(&value).count(), 1);
}

#[test]
fn controls_roundtrip_preserves_authored_ids_and_text_in_ron_and_binary() {
    let original = authored_scene();
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &original);
    assert_eq!(Slot::ScrollViewport.resolve(&world, ids[&200]), Ok(ids[&300]));
    assert_eq!(Slot::ScrollContent.resolve(&world, ids[&200]), Ok(ids[&400]));
    assert_eq!(Slot::InputText.resolve(&world, ids[&500]), Ok(ids[&600]));
    assert_eq!(Slot::InputPlaceholder.resolve(&world, ids[&500]), Ok(ids[&700]));
    let edited = capture_scene_document(&mut world, "Controls");
    assert_eq!(original, edited);
    let artifact_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/canvas-mask-scroll-input/scene");
    let path = artifact_dir.join(format!("canvas-controls-{}.mscene.ron", std::process::id()));
    save_scene_ron(&path, &edited).unwrap();
    assert_eq!(load_scene_ron(&path).unwrap(), original);
    std::fs::remove_file(&path).unwrap();
    let path = path.with_extension("bin");
    save_scene_bin(&path, &edited).unwrap();
    assert!(std::fs::read(&path).unwrap().starts_with(SCENE_BIN_MAGIC));
    let restored = load_scene_bin(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(restored, original);
    let reopened = restore_scene_snapshot(&mut world, &restored);
    assert_ne!(reopened[&600], ids[&600]);
    assert_eq!(Slot::InputText.binding(&world, reopened[&500]), Some(RuntimeCanvasEntityBinding::Entity { entity: reopened[&600], stable_id: 600 }));
    assert_eq!(capture_scene_document(&mut world, "Controls"), original);
}

#[test]
fn each_deleted_target_keeps_id_and_reconnects_after_one_undo_and_redo() {
    for (slot, owner_id, target_id) in [(Slot::ScrollViewport, 200, 300), (Slot::ScrollContent, 200, 400),
        (Slot::InputText, 500, 600), (Slot::InputPlaceholder, 500, 700)] {
        let mut world = World::new();
        let mut log = TransactionLog::default();
        let ids = restore_scene_snapshot(&mut world, &authored_scene());
        let (owner, target) = (ids[&owner_id], ids[&target_id]);
        let already_missing = world.spawn((ParentEntity(ids[&100]), UiInputField { text_entity: RuntimeCanvasEntityBinding::Missing(target_id), ..Default::default() })).id();
        run(&mut log, &mut world, vec![SceneOp::Despawn { entity_bits: target.to_bits() }]);
        assert_eq!(slot.resolve(&world, owner), Err(BindingError::Missing(target_id)));
        let document = capture_scene_document(&mut world, "Deletion");
        let mut reopened = World::new();
        let reopened_ids = restore_scene_snapshot(&mut reopened, &document);
        assert_eq!(slot.resolve(&reopened, reopened_ids[&owner_id]), Err(BindingError::Missing(target_id)));

        let snapshot = capture_scene_snapshot(&mut world, "Play snapshot");
        let map = restore_scene_snapshot(&mut world, &snapshot);
        log.rebind_scene_entities(&map);
        let (owner, already_missing) = (map[&owner.to_bits()], map[&already_missing.to_bits()]);
        for _ in 0..2 {
            log.undo(&mut world).unwrap();
            let restored = slot.resolve(&world, owner).unwrap();
            assert_ne!(restored, target);
            assert_eq!(slot.binding(&world, owner), Some(RuntimeCanvasEntityBinding::Entity { entity: restored, stable_id: target_id }));
            assert_eq!(Slot::InputText.binding(&world, already_missing), Some(RuntimeCanvasEntityBinding::Missing(target_id)));
            log.redo(&mut world).unwrap();
            assert_eq!(slot.resolve(&world, owner), Err(BindingError::Missing(target_id)));
        }
    }
}

#[test]
fn direct_despawn_cannot_bind_recycled_entity_generation() {
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &authored_scene());
    let input = ids[&500];
    let text = ids[&600];
    let recycled = world.despawn_no_free(text).unwrap();
    world.spawn_at(recycled, (UiText::default(), ParentEntity(input))).unwrap();
    assert_eq!(recycled.index_u32(), text.index_u32());
    assert_ne!(recycled, text);
    assert_eq!(Slot::InputText.resolve(&world, input), Err(BindingError::Missing(600)));
    let saved = capture_scene_document(&mut world, "Missing");
    let input = saved.entities.iter().find(|record| record.stable_id == 500).unwrap();
    assert_eq!(input.ui_input_field.as_ref().unwrap().text_entity, CanvasEntityBinding::Missing(600));
    assert!(!saved.entities.iter().any(|record| record.stable_id == 600));
}

#[test]
fn new_bound_record_gets_an_id_even_if_its_handle_collides_with_a_loaded_id() {
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &authored_scene());
    let input = ids[&500];
    let text = world.spawn((UiText::default(), ParentEntity(input))).id();
    let handle_bits = text.to_bits();
    world.entity_mut(ids[&600]).insert(SceneRecordId(handle_bits));
    world.get_mut::<UiInputField>(input).unwrap().text_entity = RuntimeCanvasEntityBinding::bind(text);
    let mut log = TransactionLog::default();
    run(&mut log, &mut world, vec![SceneOp::Despawn { entity_bits: text.to_bits() }]);
    let Err(BindingError::Missing(id)) = Slot::InputText.resolve(&world, input) else { panic!("text became unbound") };
    assert_ne!(id, handle_bits);
    log.undo(&mut world).unwrap();
    let restored = Slot::InputText.resolve(&world, input).unwrap();
    assert_ne!(restored, text);
    assert_eq!(crate::scene_record_id(&world, restored), Some(id));
    let doc = capture_scene_document(&mut world, "Rebound");
    let record = doc.entities.iter().find(|record| record.stable_id == 500).unwrap();
    assert_eq!(record.ui_input_field.as_ref().unwrap().text_entity, CanvasEntityBinding::Entity(id));
}

#[test]
fn subtree_paste_remaps_internal_controls_and_never_binds_cross_world_external_ids() {
    let mut source = World::new();
    let ids = restore_scene_snapshot(&mut source, &authored_scene());
    let subtree = capture_scene_subtree(&mut source, ids[&200]).unwrap();
    let paste = |parent| SceneOp::PasteSubtree { subtree: Box::new(subtree.clone()), parent: Some(parent), root_offset: [0.0; 3] };
    let mut log = TransactionLog::default();
    let cloned = run(&mut log, &mut source, vec![paste(ids[&100])]);
    assert_eq!(Slot::ScrollViewport.resolve(&source, cloned[0]), Ok(cloned[1]));
    assert_eq!(Slot::ScrollContent.resolve(&source, cloned[0]), Ok(cloned[2]));
    assert_eq!(Slot::InputText.resolve(&source, cloned[3]), Ok(cloned[4]));
    assert_eq!(Slot::InputPlaceholder.resolve(&source, cloned[3]), Ok(cloned[5]));
    assert_ne!(Slot::InputText.resolve(&source, cloned[3]), Ok(ids[&600]));
    log.undo(&mut source).unwrap();
    assert!(cloned.into_iter().all(|entity| source.get_entity(entity).is_err()));
    log.redo(&mut source).unwrap();

    let external = RuntimeCanvasEntityBinding::bind_in_world(&source, ids[&700]);
    source.get_mut::<UiInputField>(ids[&500]).unwrap().text_entity = external;
    // An existing target outside the copied subtree is retained only in the source world.
    source.entity_mut(ids[&700]).insert(ParentEntity(ids[&100]));
    let record = capture_scene_subtree(&mut source, ids[&500]).unwrap();
    let mut destination = World::new();
    let other = restore_scene_snapshot(&mut destination, &authored_scene());
    let op = |subtree, parent| SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: Some(parent), root_offset: [0.0; 3] };
    let same = run(&mut log, &mut source, vec![op(record.clone(), ids[&400])]);
    assert_eq!(Slot::InputText.binding(&source, same[0]), Some(external));
    let cross = run(&mut TransactionLog::default(), &mut destination, vec![op(record, other[&400])]);
    assert_eq!(Slot::InputText.resolve(&destination, cross[0]), Err(BindingError::Missing(700)));
}

#[test]
fn atomic_template_binding_and_topology_repair_support_undo_redo() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let canvas = world.spawn(UiCanvas::default()).id();
    let spawn = SceneOp::SpawnCanvas(vec![
        CanvasSpawn { name: "Scroll".into(), parent: Some(CanvasSpawnParent::Existing(canvas)), components: vec![Edit::ScrollRect(Some(ScrollRect::default()))], ..Default::default() },
        CanvasSpawn { name: "Viewport".into(), parent: Some(CanvasSpawnParent::Earlier(0)), components: vec![Edit::RectMask2D(Some(RectMask2D::default()))], ..Default::default() },
        CanvasSpawn { name: "Content".into(), parent: Some(CanvasSpawnParent::Earlier(1)), components: vec![Edit::Rect(Some(RectTransform::default()))], ..Default::default() },
    ]);
    let template = vec![spawn, bind(Target::Spawned(0), Slot::ScrollViewport, Target::Spawned(1)),
        bind(Target::Spawned(0), Slot::ScrollContent, Target::Spawned(2))];
    let created = run(&mut log, &mut world, template);
    assert_eq!(log.undo_len(), 1);
    assert_eq!(Slot::ScrollContent.resolve(&world, created[0]), Ok(created[2]));
    log.undo(&mut world).unwrap();
    assert!(created.iter().all(|&entity| world.get_entity(entity).is_err()));
    log.redo(&mut world).unwrap();
    let scroll = world.query_filtered::<Entity, With<ScrollRect>>().single(&world).unwrap();
    let viewport = Slot::ScrollViewport.resolve(&world, scroll).unwrap();
    let content = Slot::ScrollContent.resolve(&world, scroll).unwrap();
    assert_ne!(content, created[2]);
    let nested_viewport = world.spawn((ParentEntity(content), RectTransform::default())).id();
    assert_eq!(Slot::ScrollViewport.validate_target(&world, scroll, nested_viewport), Err(BindingError::InvalidTarget));

    let sibling = world.spawn((ParentEntity(scroll), RectTransform { size_delta: [0.0, 300.0], ..Default::default() })).id();
    assert_eq!(Slot::ScrollContent.validate_target(&world, scroll, sibling), Err(BindingError::InvalidTarget));
    run(&mut log, &mut world, vec![SceneOp::SetParent { entity_bits: sibling.to_bits(), parent_bits: Some(viewport.to_bits()) },
        bind(Target::Existing(scroll), Slot::ScrollContent, Target::Existing(sibling))]);
    assert_eq!(Slot::ScrollContent.resolve(&world, scroll), Ok(sibling));
    assert_eq!(world.get::<RectTransform>(sibling).unwrap().size_delta, [0.0, 300.0]);
    log.undo(&mut world).unwrap();
    assert_eq!(Slot::ScrollContent.resolve(&world, scroll), Ok(content));
    assert_eq!(world.get::<ParentEntity>(sibling).unwrap().0, scroll);
    log.redo(&mut world).unwrap();
    assert_eq!(Slot::ScrollContent.resolve(&world, scroll), Ok(sibling));
    assert_eq!(world.get::<ParentEntity>(sibling).unwrap().0, viewport);

    let bad = TransactionBatch { label: "Invalid target".into(), ops: vec![
        SceneOp::SpawnCanvas(vec![CanvasSpawn { components: vec![Edit::Rect(Some(RectTransform::default()))], ..Default::default() }]),
        bind(Target::Existing(scroll), Slot::ScrollContent, Target::Spawned(0)),
    ] };
    let before = world.entities().len();
    assert!(log.apply(&mut world, bad).is_err());
    assert_eq!(world.entities().len(), before);
    assert_eq!(Slot::ScrollContent.resolve(&world, scroll), Ok(sibling));
}

#[test]
fn component_add_edit_remove_and_undo_restore_rect_and_values() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let entity = world.spawn(LocalTransform::IDENTITY).id();
    run(&mut log, &mut world, vec![edit(entity, Edit::RectMask2D(Some(RectMask2D::default())))]);
    assert!(world.get::<RectTransform>(entity).is_some());
    log.undo(&mut world).unwrap();
    assert!(world.get::<RectTransform>(entity).is_none() && world.get::<RectMask2D>(entity).is_none());
    log.redo(&mut world).unwrap();
    run(&mut log, &mut world, vec![
        edit(entity, Edit::RectMask2D(Some(RectMask2D { padding: [3.0; 4], ..Default::default() }))),
        edit(entity, Edit::ScrollRect(Some(ScrollRect::default()))),
        edit(entity, Edit::InputField(Some(UiInputField { text: "保留".into(), ..Default::default() }))),
    ]);
    run(&mut log, &mut world, vec![edit(entity, Edit::RectMask2D(None)), edit(entity, Edit::ScrollRect(None)), edit(entity, Edit::InputField(None))]);
    assert!(world.get::<RectMask2D>(entity).is_none() && world.get::<ScrollRect>(entity).is_none() && world.get::<UiInputField>(entity).is_none());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<RectMask2D>(entity).unwrap().padding, [3.0; 4]);
    assert!(world.get::<ScrollRect>(entity).is_some());
    assert_eq!(world.get::<UiInputField>(entity).unwrap().text, "保留");
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<RectMask2D>(entity).unwrap().padding, [0.0; 4]);
    assert!(world.get::<ScrollRect>(entity).is_none() && world.get::<UiInputField>(entity).is_none());
}

#[test]
fn input_focus_legacy_ron_only_defaults_omitted_colors() {
    let current = SerializedUiInputField::default().focused_color;
    let legacy = [0.12, 0.16, 0.24, 1.0];
    let custom = [0.2, 0.5, 0.3, 0.9];
    for (version, omitted) in [(10, legacy), (11, legacy), (80, legacy), (81, current), (SCENE_SCHEMA_VERSION, current)] {
        let rows = ["", "focused_color: (0.88, 0.94, 1.0, 1.0)", "focused_color: (0.2, 0.5, 0.3, 0.9)"]
            .iter().enumerate().map(|(index, fields)| format!(r#"(
                stable_id: {}, name: "Field", tag: "", parent_id: None,
                translation: (0.,0.,0.), rotation: (0.,0.,0.,1.), scale: (1.,1.,1.),
                ui_input_field: Some((text: "focused_color: not a property", {fields})),
            )"#, index + 1)).collect::<Vec<_>>().join(",");
        let scene = decode_scene_ron(&format!(r#"(schema_version: {version}, name: "Input", entities: [{rows}])"#)).unwrap();
        let colors = scene.entities.iter().map(|row| row.ui_input_field.as_ref().unwrap().focused_color).collect::<Vec<_>>();
        assert_eq!(colors, [omitted, current, custom], "version {version}");
        assert_eq!(decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), scene);
    }
}
