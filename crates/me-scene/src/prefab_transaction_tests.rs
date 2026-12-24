use super::*;
use crate::transaction::{NOOP_TRANSACTION_ID, TransactionBatch, TransactionLog};
use crate::{RectTransform, RuntimeCanvasEntityBinding, SceneName, UiButton, UiCanvas, UiImage, UiText};
use me_base::{ImageFillConfig, ImageFillMethod, Vec3};

fn record(id: u64, name: &str, fields: &str) -> EntityRecord {
    ron::from_str(&format!(r#"(
        stable_id: {id}, name: "{name}", tag: "",
        translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0),
        scale: (1.0, 1.0, 1.0), {fields}
    )"#)).unwrap()
}

fn fixture() -> (World, Vec<Entity>, Vec<Entity>) {
    let source = crate::PrefabSourceRef { guid: None, path: "assets/Test.prefab.ron".into() };
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Prefab".into(), entities: vec![
        record(10, "Source", r#"rect_transform: Some(()), ui_canvas: Some((first_selected: Entity(11))),
            ui_image: Some((fill: (method: Radial360, origin: 1, amount: 0.25, clockwise: true))), ui_text: Some((text: "Source text"))"#),
        record(11, "Peer", "parent_id: Some(10), sibling_index: 1, rect_transform: Some(())"),
        record(12, "Optional peer", "parent_id: Some(10), sibling_index: 2"),
    ] };
    let mut world = World::new();
    let a = crate::instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::NEG_X).unwrap();
    let b = crate::instantiate_linked_prefab(&mut world, &prefab, source, Vec3::X).unwrap();
    (world, a, b)
}

fn batch(ops: Vec<SceneOp>) -> TransactionBatch { TransactionBatch { label: "Prefab edit".into(), ops } }
fn one(log: &mut TransactionLog, world: &mut World, op: SceneOp) -> u64 { log.apply(world, batch(vec![op])).unwrap().0 }
fn keys(world: &World, e: Entity) -> &BTreeSet<String> { &world.get::<PrefabInstanceNode>(e).unwrap().overridden_fields }
fn fill(world: &World, e: Entity) -> ImageFillConfig { world.get::<UiImage>(e).unwrap().fill }
fn canvas_target(world: &World, e: Entity) -> Option<Entity> { world.get::<UiCanvas>(e).unwrap().first_selected.target() }

fn field(entity: Entity, key: &str) -> SceneOp {
    SceneOp::RevertPrefabField { entity_bits: entity.to_bits(), field_key: key.into() }
}

fn component(entity: Entity, key: &str) -> SceneOp {
    SceneOp::RevertPrefabComponent { entity_bits: entity.to_bits(), component_key: key.into() }
}

fn edit(entity: Entity, value: CanvasComponentEdit) -> SceneOp {
    SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(value) }
}

fn name(entity: Entity, value: &str) -> SceneOp { SceneOp::SetName { entity_bits: entity.to_bits(), name: value.into() } }

#[test]
fn prefab_canvas_component_reverts_split_inline_scaler_and_keep_local_references() {
    use crate::{CanvasScaleMode, CanvasScaler};
    let (mut world, a, b) = fixture();
    let root = a[0];
    let mut log = TransactionLog::default();
    let scaler = CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, reference_resolution: [800.0, 600.0], match_width_or_height: 0.25, scale_factor: 3.0 };
    let canvas = UiCanvas { first_selected: RuntimeCanvasEntityBinding::bind_in_world(&world, b[1]), sorting_order: 7, ..Default::default() };
    log.apply(&mut world, batch(vec![edit(root, CanvasComponentEdit::Scaler(Some(scaler))), edit(root, CanvasComponentEdit::Canvas(Some(canvas)))])).unwrap();
    let all = keys(&world, root).clone();
    assert_eq!(all.len(), 6);
    for key in crate::prefab_diff::EMBEDDED_SCALER_FIELDS {
        assert!(all.contains(*key));
        assert_eq!(key.parse::<PrefabFieldId>().unwrap().inspector_component(), Some("canvas_scaler"));
    }
    one(&mut log, &mut world, component(root, "canvas_scaler"));
    assert_eq!(world.get::<CanvasScaler>(root), Some(&CanvasScaler::default()));
    assert_eq!(canvas_target(&world, root), Some(b[1]));
    assert_eq!(keys(&world, root), &BTreeSet::from(["ui_canvas.first_selected".into(), "ui_canvas.sorting_order".into()]));
    log.undo(&mut world).unwrap();
    assert_eq!(keys(&world, root), &all);
    one(&mut log, &mut world, component(root, "ui_canvas"));
    assert_eq!(world.get::<CanvasScaler>(root), Some(&scaler));
    assert_eq!(canvas_target(&world, root), Some(a[1]));
    assert_eq!(keys(&world, root).len(), 4);
    log.undo(&mut world).unwrap();
    assert_eq!(canvas_target(&world, root), Some(b[1]));
    log.redo(&mut world).unwrap();
    assert_eq!(canvas_target(&world, root), Some(a[1]));
    assert_eq!(world.get::<CanvasScaler>(root), Some(&scaler));
    assert!(keys(&world, b[0]).is_empty());
}

#[test]
fn prefab_ordinary_edits_track_for_online_offline_noop_and_rollback() {
    let (mut world, a, b) = fixture();
    let root = a[0];
    let owner = a[1];
    let mut log = TransactionLog::default();
    let tr = *world.get::<LocalTransform>(owner).unwrap();
    let noop = SceneOp::SetTransform { entity_bits: owner.to_bits(), translation: [-0.0, 0.0, 0.0], rotation: tr.rotation, scale: tr.scale };
    assert_eq!(one(&mut log, &mut world, noop), NOOP_TRANSACTION_ID);
    assert_eq!(world.get::<LocalTransform>(owner).unwrap().translation[0].to_bits(), 0);
    assert_eq!(log.undo_len(), 0);

    one(&mut log, &mut world, name(owner, "override"));
    assert_eq!(keys(&world, owner), &BTreeSet::from(["name".into()]));
    one(&mut log, &mut world, name(owner, "Peer"));
    assert!(keys(&world, owner).is_empty());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<SceneName>(owner).unwrap().0, "override");
    assert!(keys(&world, owner).contains("name"));
    assert_eq!(one(&mut log, &mut world, name(owner, "override")), NOOP_TRANSACTION_ID);
    assert_eq!((log.undo_len(), log.redo_len()), (1, 1));
    world.get_mut::<PrefabInstanceNode>(owner).unwrap().source_state = PrefabSourceState::MissingAsset;
    log.redo(&mut world).unwrap();
    assert!(keys(&world, owner).is_empty());
    one(&mut log, &mut world, name(owner, "offline"));
    assert!(keys(&world, owner).contains("name"));
    assert_eq!(world.get::<SceneName>(b[1]).unwrap().0, "Peer");

    let mut image = world.get::<UiImage>(root).unwrap().clone();
    image.fill.amount = f32::NAN;
    let count = log.undo_len();
    let result = log.apply(&mut world, batch(vec![name(owner, "rollback"), edit(root, CanvasComponentEdit::Image(Some(image)))]));
    assert!(matches!(result, Err(TxError::PrefabField(crate::prefab_diff::PrefabDiffError::NonFinite))));
    assert_eq!(world.get::<SceneName>(owner).unwrap().0, "offline");
    assert!(keys(&world, owner).contains("name"));
    assert_eq!(log.undo_len(), count);
}

#[test]
fn prefab_each_fill_key_and_local_reference_revert_is_atomic() {
    let (mut world, a, b) = fixture();
    let root = a[0];
    let source = fill(&world, root);
    let target = ImageFillConfig { method: ImageFillMethod::Radial180, origin: 2, amount: 0.5, clockwise: false };
    let mut image = world.get::<UiImage>(root).unwrap().clone();
    image.fill = target;
    let mut log = TransactionLog::default();
    one(&mut log, &mut world, edit(root, CanvasComponentEdit::Image(Some(image))));
    assert_eq!(keys(&world, root).len(), 4);
    for (key, expected) in [
        ("ui_image.fill.method", ImageFillConfig { method: source.method, ..target }),
        ("ui_image.fill.origin", ImageFillConfig { origin: source.origin, ..target }),
        ("ui_image.fill.amount", ImageFillConfig { amount: source.amount, ..target }),
        ("ui_image.fill.clockwise", ImageFillConfig { clockwise: source.clockwise, ..target }),
    ] {
        one(&mut log, &mut world, field(root, key));
        assert_eq!(fill(&world, root), expected);
        assert!(!keys(&world, root).contains(key));
        assert_eq!(keys(&world, root).len(), 3);
        assert_eq!(fill(&world, b[0]), source);
        log.undo(&mut world).unwrap();
        assert_eq!(fill(&world, root), target);
        assert!(keys(&world, root).contains(key));
        log.redo(&mut world).unwrap();
        assert_eq!(fill(&world, root), expected);
        log.undo(&mut world).unwrap();
    }
    let mut canvas = *world.get::<UiCanvas>(root).unwrap();
    canvas.first_selected = RuntimeCanvasEntityBinding::bind_in_world(&world, b[1]);
    one(&mut log, &mut world, edit(root, CanvasComponentEdit::Canvas(Some(canvas))));
    assert_eq!(canvas_target(&world, root), Some(b[1]));
    one(&mut log, &mut world, field(root, "ui_canvas.first_selected"));
    assert_eq!(canvas_target(&world, root), Some(a[1]));
    log.undo(&mut world).unwrap();
    assert_eq!(canvas_target(&world, root), Some(b[1]));
    assert!(keys(&world, root).contains("ui_canvas.first_selected"));
    world.get_mut::<PrefabInstanceNode>(root).unwrap().source_state = PrefabSourceState::MissingAsset;
    log.redo(&mut world).unwrap();
    assert_eq!(canvas_target(&world, root), Some(a[1]));
    assert!(!keys(&world, root).contains("ui_canvas.first_selected"));
}

#[test]
fn prefab_component_revert_handles_all_three_states_and_root_placement() {
    let (mut world, a, b) = fixture();
    let root = a[0];
    let mut log = TransactionLog::default();
    let mut image = world.get::<UiImage>(root).unwrap().clone();
    image.fill.amount = 0.9;
    let mut rect = *world.get::<RectTransform>(root).unwrap();
    rect.anchored_position = [30.0, 20.0];
    rect.size_delta = [79.0, 39.0];
    log.apply(&mut world, batch(vec![edit(root, CanvasComponentEdit::Image(Some(image))), edit(root, CanvasComponentEdit::Text(None)),
        edit(root, CanvasComponentEdit::Button(Some(UiButton::default()))), edit(root, CanvasComponentEdit::Rect(Some(rect)))])).unwrap();
    assert!(keys(&world, root).contains("ui_button"));
    assert!(keys(&world, root).contains("ui_text"));
    assert!(!keys(&world, root).contains("rect_transform.anchored_position"));

    one(&mut log, &mut world, component(root, "ui_image"));
    assert_eq!(fill(&world, root), fill(&world, b[0]));
    one(&mut log, &mut world, component(root, "ui_text"));
    assert_eq!(world.get::<UiText>(root).unwrap().text, "Source text");
    one(&mut log, &mut world, component(root, "ui_button"));
    assert!(world.get::<UiButton>(root).is_none());
    log.undo(&mut world).unwrap();
    assert!(world.get::<UiButton>(root).is_some() && keys(&world, root).contains("ui_button"));
    log.redo(&mut world).unwrap();
    one(&mut log, &mut world, component(root, "rect_transform"));
    let live = world.get::<RectTransform>(root).unwrap();
    assert_eq!(live.anchored_position, [30.0, 20.0]);
    assert_eq!(live.size_delta, world.get::<RectTransform>(b[0]).unwrap().size_delta);
    assert!(keys(&world, root).is_empty());
}

#[test]
fn prefab_instance_revert_repairs_members_and_redoes_the_same_plan() {
    let (mut world, a, b) = fixture();
    let root = a[0];
    let mut log = TransactionLog::default();
    one(&mut log, &mut world, name(root, "Left"));
    one(&mut log, &mut world, name(a[1], "Child override"));
    one(&mut log, &mut world, name(b[1], "Untouched"));
    let ordinary = world.spawn((LocalTransform::IDENTITY, ParentEntity(a[1]), SceneName("Attachment".into()))).id();
    world.despawn(a[2]); // A document with a missing source member.
    let (_, created) = log.apply(&mut world, batch(vec![SceneOp::RevertPrefabInstance { instance_root_bits: root.to_bits() }])).unwrap();
    assert_eq!(created.len(), 1);
    let restored_id = record_id(&world, created[0]);
    assert_eq!(world.get::<PrefabInstanceNode>(created[0]).unwrap().source_entity_id, 12);
    assert_eq!(world.get::<ParentEntity>(ordinary).unwrap().0, a[1]);
    assert_eq!(world.get::<SceneName>(a[1]).unwrap().0, "Peer");
    assert_eq!(world.get::<SceneName>(root).unwrap().0, "Left");
    assert_eq!(world.get::<SceneName>(b[1]).unwrap().0, "Untouched");
    assert_eq!(world.get::<LocalTransform>(root).unwrap().translation, [-1.0, 0.0, 0.0]);
    assert!(keys(&world, root).is_empty());
    log.undo(&mut world).unwrap();
    assert!(world.get_entity(created[0]).is_err());
    assert_eq!(world.get::<SceneName>(a[1]).unwrap().0, "Child override");
    assert!(keys(&world, a[1]).contains("name"));
    world.get_mut::<PrefabInstanceNode>(root).unwrap().source_state = PrefabSourceState::MissingAsset;
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<SceneName>(a[1]).unwrap().0, "Peer");
    let id = live_ids(&mut world)[&restored_id];
    assert_eq!(world.get::<PrefabInstanceNode>(id).unwrap().source_entity_id, 12);
}

#[test]
fn prefab_locks_topology_and_rebinds_entire_history_after_root_delete() {
    let (mut world, a, b) = fixture();
    let mut log = TransactionLog::default();
    let child = a[1].to_bits();
    for op in [SceneOp::Despawn { entity_bits: child }, SceneOp::SetParent { entity_bits: child, parent_bits: None },
        edit(a[1], CanvasComponentEdit::Sibling(Some(8)))] {
        assert!(!log.dry_run(&world, &batch(vec![op.clone()])).valid);
        assert!(log.apply(&mut world, batch(vec![name(b[0], "blocked"), op])).is_err());
        assert_eq!(world.get::<SceneName>(b[0]).unwrap().0, "Source");
    }
    one(&mut log, &mut world, name(a[1], "Previous history"));
    let root_id = record_id(&world, a[0]);
    let child_id = record_id(&world, a[1]);
    let attached = world.spawn((LocalTransform::IDENTITY, ParentEntity(a[1]))).id();
    let op = SceneOp::Despawn { entity_bits: a[0].to_bits() };
    assert_eq!(log.dry_run(&world, &batch(vec![op.clone()])).despawns, 3);
    one(&mut log, &mut world, op);
    assert!(a.iter().all(|&entity| world.get_entity(entity).is_err()));
    assert!(world.get::<ParentEntity>(attached).is_none());
    assert!(b.iter().all(|&entity| world.get_entity(entity).is_ok()));
    log.undo(&mut world).unwrap();
    let ids = live_ids(&mut world);
    let (root, child) = (ids[&root_id], ids[&child_id]);
    assert_ne!(root, a[0]);
    assert_eq!(world.get::<ParentEntity>(attached).unwrap().0, child);
    assert_eq!(canvas_target(&world, root), Some(child));
    assert_eq!(world.get::<PrefabInstanceNode>(child).unwrap().instance_root, root);
    let snapshot = crate::capture_scene_snapshot(&mut world, "");
    let remap = crate::restore_scene_snapshot(&mut world, &snapshot);
    log.rebind_scene_entities(&remap);
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<SceneName>(remap[&child.to_bits()]).unwrap().0, "Peer");
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<SceneName>(remap[&child.to_bits()]).unwrap().0, "Previous history");
    log.redo(&mut world).unwrap();
    assert!(world.get_entity(remap[&root.to_bits()]).is_err());
    log.undo(&mut world).unwrap();
    let ids = live_ids(&mut world);
    let root = ids[&root_id];
    world.get_mut::<PrefabInstanceNode>(root).unwrap().source_state = PrefabSourceState::InvalidAsset { reason: "bad source".into() };
    let unpack = SceneOp::UnpackPrefabInstance { instance_root_bits: root.to_bits() };
    assert!(log.dry_run(&world, &batch(vec![unpack.clone()])).valid);
    one(&mut log, &mut world, unpack);
    assert!(world.get::<PrefabInstanceNode>(ids[&child_id]).is_none());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<PrefabInstanceNode>(ids[&child_id]).unwrap().instance_root, root);
}

#[test]
fn prefab_preview_and_explicit_origin_reset_are_distinct_transactions() {
    let (mut world, a, _) = fixture();
    let root = a[0];
    let mut log = TransactionLog::default();
    let key = "ui_image.fill.amount".parse().unwrap();
    let baseline = read_live_prefab_field(&mut world, root, &key).unwrap();
    let end = PrefabFieldValue::new(&0.7_f32).unwrap();
    for amount in [0.5_f32, 0.7] {
        preview_live_prefab_field(&mut world, root, &key, Some(&PrefabFieldValue::new(&amount).unwrap())).unwrap();
        assert_eq!(fill(&world, root).amount, amount);
        assert!(keys(&world, root).is_empty());
        assert_eq!(log.undo_len(), 0);
    }
    preview_live_prefab_field(&mut world, root, &key, baseline.as_ref()).unwrap();
    one(&mut log, &mut world, SceneOp::SetPrefabField { entity_bits: root.to_bits(), field_key: key.to_string(), value: Some(end) });
    assert_eq!(log.undo_len(), 1);
    assert!(keys(&world, root).contains(key.as_str()));
    one(&mut log, &mut world, name(root, "Placed"));
    let mut rect = *world.get::<RectTransform>(root).unwrap();
    rect.anchored_position = [125.0, -33.0];
    one(&mut log, &mut world, edit(root, CanvasComponentEdit::Rect(Some(rect))));
    let parent = world.spawn(LocalTransform::IDENTITY).id();
    one(&mut log, &mut world, SceneOp::SetParent { entity_bits: root.to_bits(), parent_bits: Some(parent.to_bits()) });
    one(&mut log, &mut world, edit(root, CanvasComponentEdit::Sibling(Some(6))));
    one(&mut log, &mut world, SceneOp::RevertPrefabInstanceWithOrigin { instance_root_bits: root.to_bits() });
    assert_eq!(world.get::<SceneName>(root).unwrap().0, "Source");
    assert_eq!(world.get::<LocalTransform>(root).unwrap().translation, [0.0; 3]);
    assert_eq!(world.get::<RectTransform>(root).unwrap().anchored_position, [0.0; 2]);
    assert_eq!(world.get::<ParentEntity>(root).unwrap().0, parent);
    assert_eq!(world.get::<SiblingIndex>(root).unwrap().0, 6);
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<SceneName>(root).unwrap().0, "Placed");
    assert_eq!(world.get::<RectTransform>(root).unwrap().anchored_position, [125.0, -33.0]);
    assert_eq!(fill(&world, root).amount, 0.7);
}

#[test]
fn prefab_tile_paint_and_root_delete_undo_in_one_batch() {
    use me_ecs::tilemap::{CellCoord, TileCellEdit, TileRef};
    let mut world = World::new();
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Grid".into(), entities: vec![
        record(1, "Grid", "grid_2d: Some(())"),
        record(2, "Layer", "parent_id: Some(1), tilemap: Some(())"),
    ] };
    let members = crate::instantiate_linked_prefab(&mut world, &prefab, crate::PrefabSourceRef::default(), Vec3::ZERO).unwrap();
    let layer_id = record_id(&world, members[1]);
    let mut log = TransactionLog::default();
    let coords = CellCoord { x: 0, y: 0 };
    let tile = TileRef { tile_guid: me_base::AssetGuid::from_hash(b"paint"), tile_path: String::new() };
    log.apply(&mut world, batch(vec![
        SceneOp::PatchTileCells { entity_bits: members[1].to_bits(), edits: vec![TileCellEdit { coord: coords, before: None, after: Some(tile) }] },
        SceneOp::Despawn { entity_bits: members[0].to_bits() },
    ])).unwrap();
    assert!(world.get_entity(members[0]).is_err());
    log.undo(&mut world).unwrap();
    let layer = live_ids(&mut world)[&layer_id];
    assert!(world.get::<Tilemap>(layer).unwrap().tile_at(coords).is_none());
    assert!(world.get::<PrefabInstanceNode>(layer).is_some());
    log.redo(&mut world).unwrap();
    assert!(world.get_entity(layer).is_err());
}

#[test]
fn prefab_grid_layout_and_invalid_size_repair_track_and_undo() {
    use me_ecs::tilemap::{Grid2D, GridLayout2D};
    let mut world = World::new();
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Grid".into(), entities: vec![
        record(1, "Grid", "grid_2d: Some((cell_size: (2.0, 3.0)))"),
    ] };
    let grid = crate::instantiate_linked_prefab(&mut world, &prefab, crate::PrefabSourceRef::default(), Vec3::ZERO).unwrap()[0];
    let mut log = TransactionLog::default();
    let entity_bits = grid.to_bits();
    let iso = GridLayout2D::Isometric;
    let change = SceneOp::SetGridLayout { entity_bits, layout: iso };
    assert!(log.dry_run(&world, &batch(vec![change.clone()])).valid);
    one(&mut log, &mut world, change);
    assert_eq!(world.get::<Grid2D>(grid).unwrap().cell_size, [2.0, 3.0]);
    assert_eq!(keys(&world, grid), &BTreeSet::from(["grid_2d.layout".into()]));
    log.undo(&mut world).unwrap();
    assert!(keys(&world, grid).is_empty());
    log.redo(&mut world).unwrap();

    let broken = [f32::NAN, 0.0];
    world.get_mut::<Grid2D>(grid).unwrap().cell_size = broken;
    let invalid = batch(vec![SceneOp::SetGridLayout { entity_bits, layout: GridLayout2D::Rectangular }]);
    assert!(!log.dry_run(&world, &invalid).valid);
    assert!(log.apply(&mut world, invalid).is_err());
    assert!(!log.dry_run(&world, &batch(vec![SceneOp::SetGridCellSize { entity_bits, cell_size: [0.0001, 1.0] }])).valid);
    assert_eq!(log.undo_len(), 1);
    one(&mut log, &mut world, SceneOp::SetGridCellSize { entity_bits, cell_size: iso.preset_cell_size() });
    assert_eq!(keys(&world, grid), &BTreeSet::from(["grid_2d.cell_size".into(), "grid_2d.layout".into()]));
    assert_eq!(log.undo_len(), 2);
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<Grid2D>(grid).unwrap().cell_size.map(f32::to_bits), broken.map(f32::to_bits));
    assert_eq!(keys(&world, grid), &BTreeSet::from(["grid_2d.layout".into()]));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<Grid2D>(grid).unwrap().cell_size, [1.0, 0.5]);
}

#[test]
fn prefab_mesh_material_maps_sync_on_override_revert_undo_redo_and_reconcile() {
    let source = crate::PrefabSourceRef { guid: None, path: "assets/Mesh.prefab.ron".into() };
    let state = PrefabSourceState::Resolved {
        resolved_guid: None,
        resolved_path: source.path.clone(),
        source_schema_version: SCENE_SCHEMA_VERSION,
    };
    let mesh = me_render::MeshRenderer { albedo_tex: 5, normal_tex: 6, orm_tex: 7, ..Default::default() };
    let mut root_record = record(1, "Mesh", "");
    root_record.mesh = Some(crate::format::SerializedMeshRenderer::from(&mesh));
    let mut prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "MeshPrefab".into(), entities: vec![root_record] };
    let mut world = World::new();
    let entity = crate::instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::ZERO).unwrap()[0];
    let mut log = TransactionLog::default();

    assert!(world.get::<crate::MaterialMaps>(entity).is_none());
    assert_eq!(world.get::<me_render::MeshRenderer>(entity).unwrap().normal_tex, 6);

    let normal_ref = crate::TextureReference { path: "assets/normal.png".into(), guid: Some(me_base::AssetGuid([2; 16])) };
    one(&mut log, &mut world, SceneOp::SetPrefabField {
        entity_bits: entity.to_bits(),
        field_key: "mesh.normal_tex".into(),
        value: Some(PrefabFieldValue::new(&normal_ref).unwrap()),
    });
    assert_eq!(world.get::<crate::MaterialMaps>(entity).and_then(|maps| maps.normal.as_deref()), Some(&normal_ref));
    let live = world.get::<me_render::MeshRenderer>(entity).unwrap();
    assert_eq!((live.albedo_tex, live.normal_tex, live.orm_tex), (5, 0, 7));
    assert!(keys(&world, entity).contains("mesh.normal_tex"));

    one(&mut log, &mut world, field(entity, "mesh.normal_tex"));
    assert!(world.get::<crate::MaterialMaps>(entity).is_none());
    let live = world.get::<me_render::MeshRenderer>(entity).unwrap();
    assert_eq!((live.albedo_tex, live.normal_tex, live.orm_tex), (5, 6, 7));
    assert!(keys(&world, entity).is_empty());

    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<crate::MaterialMaps>(entity).and_then(|maps| maps.normal.as_deref()), Some(&normal_ref));
    assert_eq!(world.get::<me_render::MeshRenderer>(entity).unwrap().normal_tex, 0);

    log.redo(&mut world).unwrap();
    assert!(world.get::<crate::MaterialMaps>(entity).is_none());
    assert_eq!(world.get::<me_render::MeshRenderer>(entity).unwrap().normal_tex, 6);

    let base_ref = crate::TextureReference { path: "assets/base.png".into(), guid: Some(me_base::AssetGuid([3; 16])) };
    prefab.entities[0].mesh.as_mut().unwrap().maps.base = Some(Box::new(base_ref.clone()));
    world.resource_mut::<PrefabSourceRegistry>().remember(source.clone(), state.clone(), prefab.clone());
    reconcile_live_prefabs(&mut world).unwrap();
    assert_eq!(world.get::<crate::MaterialMaps>(entity).and_then(|maps| maps.base.as_deref()), Some(&base_ref));
    let live = world.get::<me_render::MeshRenderer>(entity).unwrap();
    assert_eq!((live.albedo_tex, live.normal_tex, live.orm_tex), (0, 6, 7));

    prefab.entities[0].mesh.as_mut().unwrap().maps.base = None;
    world.resource_mut::<PrefabSourceRegistry>().remember(source.clone(), state.clone(), prefab.clone());
    reconcile_live_prefabs(&mut world).unwrap();
    assert!(world.get::<crate::MaterialMaps>(entity).is_none());
    assert_eq!(world.get::<me_render::MeshRenderer>(entity).unwrap().albedo_tex, 5);

    prefab.entities[0].mesh.as_mut().unwrap().maps.base = Some(Box::new(base_ref));
    world.resource_mut::<PrefabSourceRegistry>().remember(source.clone(), state.clone(), prefab.clone());
    reconcile_live_prefabs(&mut world).unwrap();
    assert!(world.get::<crate::MaterialMaps>(entity).is_some());

    prefab.entities[0].mesh = None;
    world.resource_mut::<PrefabSourceRegistry>().remember(source, state, prefab);
    reconcile_live_prefabs(&mut world).unwrap();
    assert!(world.get::<me_render::MeshRenderer>(entity).is_none());
    assert!(world.get::<crate::MaterialMaps>(entity).is_none());
}
