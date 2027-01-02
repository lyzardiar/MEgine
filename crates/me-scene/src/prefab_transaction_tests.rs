use super::*;
use crate::transaction::{NOOP_TRANSACTION_ID, TransactionBatch, TransactionLog};
use crate::{RectTransform, RuntimeCanvasEntityBinding, SceneName, UiButton, UiCanvas, UiImage, UiText};
use me_base::{ImageFillConfig, ImageFillMethod, Vec3};

#[path = "prefab_transaction_tests/nav_agent.rs"]
mod nav_agent;
#[path = "prefab_transaction_tests/physics.rs"]
mod physics;
#[path = "prefab_transaction_tests/authoring_2d.rs"]
mod authoring_2d;
#[path = "prefab_transaction_tests/line_particles.rs"]
mod line_particles;
#[path = "prefab_transaction_tests/canvas_assets.rs"]
mod canvas_assets;
#[path = "prefab_transaction_tests/sprite_bindings.rs"]
mod sprite_bindings;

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
    instantiate_pair(&prefab, source)
}

fn instantiate_pair(prefab: &PrefabAsset, source: crate::PrefabSourceRef) -> (World, Vec<Entity>, Vec<Entity>) {
    let mut world = World::new();
    let a = crate::instantiate_linked_prefab(&mut world, prefab, source.clone(), Vec3::NEG_X).unwrap();
    let b = crate::instantiate_linked_prefab(&mut world, prefab, source, Vec3::X).unwrap();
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
fn navmesh_surface_binding_and_removal_are_local_prefab_overrides() {
    use crate::NavMeshSurface3D;
    let original = NavMeshSurface3D { asset_guid: Some(me_base::AssetGuid::from_hash(b"old")),
        asset_path: "assets/old.navmesh.bin".into(), ..Default::default() };
    let mut root = record(10, "Surface prefab", "");
    root.navmesh_surface_3d = Some(original.clone());
    let mut child = record(11, "Child surface", "parent_id: Some(10)");
    child.navmesh_surface_3d = Some(original.clone());
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Surface prefab".into(), entities: vec![root, child] };
    let source = crate::PrefabSourceRef { guid: None, path: "assets/Surface.prefab.ron".into() };
    let mut world = World::new();
    let a = crate::instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::NEG_X).unwrap();
    let b = crate::instantiate_linked_prefab(&mut world, &prefab, source, Vec3::X).unwrap();
    let mut log = TransactionLog::default();
    let op = |entity: Entity, surface| SceneOp::SetNavMeshSurface3D { entity_bits: entity.to_bits(), surface };
    let revised = NavMeshSurface3D { asset_guid: Some(me_base::AssetGuid::from_hash(b"new")),
        asset_path: "assets/new.navmesh.bin".into(), ..original.clone() };

    one(&mut log, &mut world, op(a[1], Some(revised.clone())));
    assert_eq!(keys(&world, a[1]), &BTreeSet::from(["navmesh_surface_3d.asset_guid".into(), "navmesh_surface_3d.asset_path".into()]));
    assert_eq!(world.get::<NavMeshSurface3D>(b[1]), Some(&original));
    assert!(matches!(log.apply(&mut world, batch(vec![op(a[1], None)])), Err(TxError::PrefabTopologyLocked(_))));
    log.undo(&mut world).unwrap();
    assert!(keys(&world, a[1]).is_empty());
    assert_eq!(world.get::<NavMeshSurface3D>(a[1]), Some(&original));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<NavMeshSurface3D>(a[1]), Some(&revised));

    one(&mut log, &mut world, op(a[0], None));
    assert!(world.get::<NavMeshSurface3D>(a[0]).is_none());
    assert!(keys(&world, a[0]).contains("navmesh_surface_3d"));
    assert_eq!(world.get::<NavMeshSurface3D>(b[0]), Some(&original));
    log.undo(&mut world).unwrap();
    assert!(keys(&world, a[0]).is_empty());
    assert_eq!(world.get::<NavMeshSurface3D>(a[0]), Some(&original));
}

#[test]
fn prefab_canvas_component_reverts_split_inline_scaler_and_keep_local_references() {
    use crate::{CanvasScaleMode, CanvasScaler};
    let (mut world, a, b) = fixture();
    let root = a[0];
    let mut log = TransactionLog::default();
    let scaler = CanvasScaler {
        scale_mode: CanvasScaleMode::ConstantPixelSize,
        reference_resolution: [800.0, 600.0],
        match_width_or_height: 0.25,
        scale_factor: 3.0,
        fallback_screen_dpi: 120.0,
        default_sprite_dpi: 144.0,
        reference_pixels_per_unit: 200.0,
    };
    let canvas = UiCanvas { first_selected: RuntimeCanvasEntityBinding::bind_in_world(&world, b[1]), sorting_order: 7, ..Default::default() };
    log.apply(&mut world, batch(vec![edit(root, CanvasComponentEdit::Scaler(Some(scaler))), edit(root, CanvasComponentEdit::Canvas(Some(canvas)))])).unwrap();
    let all = keys(&world, root).clone();
    assert_eq!(all.len(), 9);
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
    assert_eq!(keys(&world, root).len(), 7);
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
fn trail_instance_field_add_and_remove_survive_source_refresh_and_scene_reload() {
    use crate::transaction::TrailEdit;
    use me_render::TrailRenderer2D;
    let source = crate::PrefabSourceRef { guid: None, path: "assets/Trail.prefab.ron".into() };
    let mut prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Trails".into(), entities: vec![
        record(10, "Edited trail", "trail_renderer_2d: Some(())"),
        record(11, "Added trail", "parent_id: Some(10), sibling_index: 0"),
        record(12, "Removed trail", "parent_id: Some(10), sibling_index: 1, trail_renderer_2d: Some(())"),
    ] };
    let mut world = World::new();
    let owners = crate::instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::ZERO).unwrap();
    let peers = crate::instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::X).unwrap();
    let [edited, added, removed] = [owners[0], owners[1], owners[2]];
    let mut log = TransactionLog::default();
    let op = |entity: Entity, edit| SceneOp::EditTrail2D { entity_bits: entity.to_bits(), edit };
    let mut changed = world.get::<TrailRenderer2D>(edited).unwrap().clone();
    changed.head_width = 4.0;
    one(&mut log, &mut world, op(edited, TrailEdit::Replace(Box::new(changed))));
    assert_eq!(keys(&world, edited), &BTreeSet::from(["trail_renderer_2d.head_width".into()]));
    // Reset of a linked instance removes overrides that again match its source.
    one(&mut log, &mut world, op(edited, TrailEdit::Replace(Box::default())));
    assert!(keys(&world, edited).is_empty() && keys(&world, peers[0]).is_empty());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<TrailRenderer2D>(edited).unwrap().head_width, 4.0);
    assert_eq!(keys(&world, edited), &BTreeSet::from(["trail_renderer_2d.head_width".into()]));
    one(&mut log, &mut world, op(added, TrailEdit::Attach));
    one(&mut log, &mut world, op(removed, TrailEdit::Remove));
    assert!(keys(&world, added).contains("trail_renderer_2d") && keys(&world, removed).contains("trail_renderer_2d"));
    log.undo(&mut world).unwrap();
    assert!(keys(&world, removed).is_empty() && world.get::<TrailRenderer2D>(removed).is_some());
    log.redo(&mut world).unwrap();

    let saved = crate::capture_scene_document(&mut world, "Trail scene");
    let ids = [edited, added, removed, peers[0]].map(|entity| crate::scene_record_id(&world, entity).unwrap());
    let mut document = ron::from_str(&ron::to_string(&saved).unwrap()).unwrap();
    let mut registry = world.remove_resource::<crate::PrefabSourceRegistry>().unwrap();
    let source_state = registry.get(&source).unwrap().state.clone();
    let defaults = prefab.entities[0].trail_renderer_2d.as_mut().unwrap();
    defaults.tail_width = 2.0;
    defaults.head_width = 3.0;
    registry.remember(source, source_state, prefab);
    crate::prefab_diff::reconcile_scene_prefabs(&mut document, &mut registry).unwrap();
    let mut reopened = World::new();
    let entities = crate::format::try_restore_scene_snapshot(&mut reopened, &document).unwrap();
    let [edited, added, removed, peer] = ids.map(|id| entities[&id]);
    let edited_value = reopened.get::<TrailRenderer2D>(edited).unwrap();
    assert_eq!((edited_value.head_width, edited_value.tail_width), (4.0, 2.0));
    assert!(reopened.get::<TrailRenderer2D>(added).is_some() && reopened.get::<TrailRenderer2D>(removed).is_none());
    assert_eq!(reopened.get::<TrailRenderer2D>(peer).unwrap().head_width, 3.0);
    assert!(keys(&reopened, edited).contains("trail_renderer_2d.head_width") && keys(&reopened, peer).is_empty());
}

#[test]
fn trail_reset_uses_component_defaults_without_changing_prefab_source_or_peer() {
    use crate::transaction::TrailEdit;
    use me_render::TrailRenderer2D;
    let source = crate::PrefabSourceRef { guid: None, path: "assets/StyledTrail.prefab.ron".into() };
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Styled trail".into(),
        entities: vec![record(10, "Trail", "trail_renderer_2d: Some((head_width: 3.0))")] };
    let mut world = World::new();
    let owner = crate::instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::ZERO).unwrap()[0];
    let peer = crate::instantiate_linked_prefab(&mut world, &prefab, source, Vec3::X).unwrap()[0];
    let mut log = TransactionLog::default();
    one(&mut log, &mut world, SceneOp::EditTrail2D { entity_bits: owner.to_bits(), edit: TrailEdit::Replace(Box::default()) });
    assert_eq!(world.get::<TrailRenderer2D>(owner), Some(&TrailRenderer2D::default()));
    assert_eq!(keys(&world, owner), &BTreeSet::from(["trail_renderer_2d.head_width".into()]));
    assert_eq!(world.get::<TrailRenderer2D>(peer).unwrap().head_width, 3.0);
    assert!(keys(&world, peer).is_empty());
    log.undo(&mut world).unwrap();
    assert!(keys(&world, owner).is_empty());
    assert_eq!(world.get::<TrailRenderer2D>(owner).unwrap().head_width, 3.0);
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<TrailRenderer2D>(owner), Some(&TrailRenderer2D::default()));
}

#[test]
fn prefab_audio_transactions_revert_refresh_and_reopen_are_instance_local() {
    use crate::{SerializedAudioListener, SerializedAudioSource};
    use me_audio::{AudioListener, AudioSource};
    let source = crate::PrefabSourceRef { guid: None, path: "assets/Audio.prefab.ron".into() };
    let mut prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Audio".into(), entities: vec![
        record(10, "Edited", "audio_source: Some((volume: 0.75, pitch: 1.0)), audio_listener: Some((enabled: true))"),
        record(11, "Added", "parent_id: Some(10), sibling_index: 0"),
        record(12, "Removed", "parent_id: Some(10), sibling_index: 1, audio_source: Some(()), audio_listener: Some(())"),
    ] };
    let mut world = World::new();
    let owners = crate::instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::ZERO).unwrap();
    let peer = crate::instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::X).unwrap()[0];
    let [edited, added, removed] = [owners[0], owners[1], owners[2]];
    let mut log = TransactionLog::default();
    let sound = |entity: Entity, value| SceneOp::SetAudioSource { entity_bits: entity.to_bits(), value };
    let listener = |entity: Entity, present| SceneOp::SetAudioListener { entity_bits: entity.to_bits(), present };
    let custom = SerializedAudioSource { volume: 0.25, ..prefab.entities[0].audio_source.clone().unwrap() };
    log.apply(&mut world, batch(vec![
        sound(edited, Some(custom.clone())),
        SceneOp::SetAudioListenerState { entity_bits: edited.to_bits(), value: Some(SerializedAudioListener { enabled: false }) },
        sound(added, Some(custom.clone())), listener(added, true),
        sound(removed, None), listener(removed, false),
    ])).unwrap();
    let fields: BTreeSet<String> = BTreeSet::from(["audio_source.volume".into(), "audio_listener.enabled".into()]);
    let presence: BTreeSet<String> = BTreeSet::from(["audio_source".into(), "audio_listener".into()]);
    assert_eq!(keys(&world, edited), &fields);
    assert_eq!(keys(&world, added), &presence);
    assert_eq!(keys(&world, removed), &presence);
    assert!(keys(&world, peer).is_empty());
    assert_eq!(world.get::<AudioSource>(peer).unwrap().volume, 0.75);
    assert!(world.get::<AudioListener>(peer).unwrap().enabled);
    log.undo(&mut world).unwrap();
    assert!([edited, added, removed].iter().all(|&e| keys(&world, e).is_empty()));
    assert_eq!(world.get::<AudioSource>(edited).unwrap().volume, 0.75);
    assert!(world.get::<AudioListener>(edited).unwrap().enabled);
    assert!(world.get::<AudioSource>(added).is_none() && world.get::<AudioListener>(removed).is_some());
    log.redo(&mut world).unwrap();
    assert_eq!(keys(&world, edited), &fields);

    log.apply(&mut world, batch(vec![field(edited, "audio_source.volume"), component(removed, "audio_listener"),
        component(added, "audio_source")])).unwrap();
    assert_eq!(world.get::<AudioSource>(edited).unwrap().volume, 0.75);
    assert!(world.get::<AudioListener>(removed).is_some() && world.get::<AudioSource>(added).is_none());
    log.undo(&mut world).unwrap();
    one(&mut log, &mut world, SceneOp::RevertPrefabInstance { instance_root_bits: edited.to_bits() });
    assert_eq!(world.get::<AudioSource>(edited).unwrap().volume, 0.75);
    assert!(world.get::<AudioListener>(edited).unwrap().enabled && keys(&world, edited).is_empty());
    log.undo(&mut world).unwrap();

    // A runtime voice and pending play must never enter the authored override payload.
    let mut live = world.get_mut::<AudioSource>(edited).unwrap();
    live.clip_id = "runtime-only".into();
    live.play_requested = true;
    let saved = crate::capture_scene_document(&mut world, "Linked audio");
    let ids = [edited, added, removed, peer].map(|entity| crate::scene_record_id(&world, entity).unwrap());
    let text = ron::to_string(&saved).unwrap();
    assert!(!text.contains("runtime-only") && !text.contains("play_requested"));
    let mut document = ron::from_str(&text).unwrap();
    let mut registry = world.remove_resource::<crate::PrefabSourceRegistry>().unwrap();
    let state = registry.get(&source).unwrap().state.clone();
    let upstream = prefab.entities[0].audio_source.as_mut().unwrap();
    upstream.volume = 0.5;
    upstream.pitch = 1.5;
    registry.remember(source, state, prefab);
    crate::prefab_diff::reconcile_scene_prefabs(&mut document, &mut registry).unwrap();
    let mut reopened = World::new();
    let entities = crate::format::try_restore_scene_snapshot(&mut reopened, &document).unwrap();
    let [edited, added, removed, peer] = ids.map(|id| entities[&id]);
    let value = reopened.get::<AudioSource>(edited).unwrap();
    assert_eq!((value.volume, value.pitch), (0.25, 1.5));
    assert!(value.clip_id.is_empty() && !value.play_requested);
    assert!(!reopened.get::<AudioListener>(edited).unwrap().enabled);
    assert_eq!(keys(&reopened, edited), &fields);
    assert_eq!(keys(&reopened, added), &presence);
    assert_eq!(keys(&reopened, removed), &presence);
    assert_eq!(reopened.get::<AudioSource>(added).map(SerializedAudioSource::from), Some(custom));
    assert!(reopened.get::<AudioListener>(added).unwrap().enabled);
    assert!(reopened.get::<AudioSource>(removed).is_none() && reopened.get::<AudioListener>(removed).is_none());
    assert_eq!(reopened.get::<AudioSource>(peer).unwrap().volume, 0.5);
    assert_eq!(reopened.get::<AudioSource>(peer).unwrap().pitch, 1.5);
    assert!(keys(&reopened, peer).is_empty());
}

#[test]
fn prefab_audio_fresh_instances_follow_source_legacy_values_require_explicit_revert() {
    use crate::{SerializedAudioListener, SerializedAudioSource};
    use me_audio::{AudioListener, AudioSource};
    let source = crate::PrefabSourceRef { guid: None, path: "assets/OldAudio.prefab.ron".into() };
    let mut prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Audio".into(),
        entities: vec![record(10, "Sound", "audio_source: Some((volume: 0.5))")] };
    let mut world = World::new();
    let fresh = crate::instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::ZERO).unwrap()[0];
    let old = crate::instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::X).unwrap()[0];
    // A pre-88 scene could contain this local change with no override key.
    world.get_mut::<PrefabInstanceNode>(old).unwrap().audio_tracked = false;
    world.get_mut::<AudioSource>(old).unwrap().volume = 0.125;
    let state = world.resource::<PrefabSourceRegistry>().get(&source).unwrap().state.clone();
    prefab.entities[0].audio_source = None;
    prefab.entities[0].audio_listener = Some(SerializedAudioListener { enabled: false });
    world.resource_mut::<PrefabSourceRegistry>().remember(source.clone(), state.clone(), prefab.clone());
    assert!(reconcile_live_prefabs(&mut world).unwrap().has_effective_change);
    assert!(world.get::<AudioSource>(fresh).is_none() && !world.get::<AudioListener>(fresh).unwrap().enabled);
    assert_eq!(world.get::<AudioSource>(old).unwrap().volume, 0.125);
    assert!(world.get::<AudioListener>(old).is_none());

    let mut log = TransactionLog::default();
    one(&mut log, &mut world, SceneOp::RevertPrefabInstance { instance_root_bits: old.to_bits() });
    assert!(world.get::<AudioSource>(old).is_none() && !world.get::<AudioListener>(old).unwrap().enabled);
    assert!(world.get::<PrefabInstanceNode>(old).unwrap().audio_tracked);
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<AudioSource>(old).unwrap().volume, 0.125);
    assert!(!world.get::<PrefabInstanceNode>(old).unwrap().audio_tracked);
    log.redo(&mut world).unwrap();
    prefab.entities[0].audio_source = Some(SerializedAudioSource { volume: 0.75, ..Default::default() });
    prefab.entities[0].audio_listener = None;
    world.resource_mut::<PrefabSourceRegistry>().remember(source, state, prefab);
    reconcile_live_prefabs(&mut world).unwrap();
    for entity in [fresh, old] {
        assert!(keys(&world, entity).is_empty());
        assert_eq!(world.get::<AudioSource>(entity).unwrap().volume, 0.75);
        assert!(world.get::<AudioListener>(entity).is_none());
    }
}

#[test]
fn legacy_animation_prefab_readd_and_upstream_removal_preserve_local_tracks_and_graph() {
    use crate::format::{SerializedAnimatorController, SerializedTimelinePlayer, decode_scene_bin, encode_scene_bin};
    use me_anim::{AnimatorController, TimelinePlayer};

    let source = crate::PrefabSourceRef { guid: None, path: "assets/Animated.prefab.ron".into() };
    let mut root = record(10, "Animated", "");
    let mut timeline = SerializedTimelinePlayer::from(&TimelinePlayer { duration: 4.0, looping: true, ..Default::default() });
    let mut graph = SerializedAnimatorController::from(&AnimatorController::default_locomotion());
    root.timeline_player = Some(timeline.clone());
    root.animator_controller = Some(graph.clone());
    let mut prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Animated".into(), entities: vec![root] };
    let mut world = World::new();
    let owner = crate::instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::ZERO).unwrap()[0];
    let peer = crate::instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::X).unwrap()[0];
    let entity_bits = owner.to_bits();
    let mut log = TransactionLog::default();
    log.apply(&mut world, batch(vec![
        SceneOp::SetTimelinePlayer { entity_bits, player: None },
        SceneOp::SetAnimatorController { entity_bits, controller: None },
    ])).unwrap();
    let presence = BTreeSet::from(["animator_controller".to_owned(), "timeline_player".to_owned()]);
    assert_eq!(keys(&world, owner), &presence);
    timeline.translation_keys = vec![(0.5, [3.0, 2.0, 1.0])];
    graph.states[0].motion = "Local.anim".into();
    log.apply(&mut world, batch(vec![
        SceneOp::SetTimelinePlayer { entity_bits, player: Some(Box::new(timeline.clone())) },
        SceneOp::SetAnimatorController { entity_bits, controller: Some(Box::new(graph.clone())) },
    ])).unwrap();
    let overrides = BTreeSet::from(["animator_controller.states".to_owned(), "timeline_player.translation_keys".to_owned()]);
    assert_eq!(keys(&world, owner), &overrides);
    log.undo(&mut world).unwrap();
    assert_eq!(keys(&world, owner), &presence);
    log.redo(&mut world).unwrap();
    assert_eq!(keys(&world, owner), &overrides);

    let saved = capture_scene_document(&mut world, "Scene");
    let mut document = decode_scene_bin(&encode_scene_bin(&saved).unwrap()).unwrap();
    let owner_id = crate::scene_record_id(&world, owner).unwrap();
    let state = world.resource::<PrefabSourceRegistry>().get(&source).unwrap().state.clone();
    prefab.entities[0].animator_controller.as_mut().unwrap().controller_name = "Updated".into();
    prefab.entities[0].timeline_player.as_mut().unwrap().duration = 8.0;
    let mut registry = world.resource_mut::<PrefabSourceRegistry>();
    registry.remember(source.clone(), state.clone(), prefab.clone());
    reconcile_scene_prefabs(&mut document, &mut registry).unwrap();
    let reopened = document.entities.iter().find(|record| record.stable_id == owner_id).unwrap();
    graph.controller_name = "Updated".into();
    timeline.duration = 8.0;
    assert_eq!(reopened.animator_controller.as_ref(), Some(&graph));
    assert_eq!(reopened.timeline_player.as_ref(), Some(&timeline));

    prefab.entities[0].timeline_player = None;
    prefab.entities[0].animator_controller = None;
    registry.remember(source, state, prefab);
    reconcile_live_prefabs(&mut world).unwrap();
    assert_eq!(keys(&world, owner), &presence);
    assert_eq!(world.get::<AnimatorController>(owner).unwrap().states[0].motion, "Local.anim");
    assert_eq!(world.get::<TimelinePlayer>(owner).unwrap().translation_keys[0].1.x, 3.0);
    assert!(world.get::<AnimatorController>(peer).is_none() && world.get::<TimelinePlayer>(peer).is_none());
}

#[test]
fn prefab_mesh_material_maps_sync_on_override_revert_undo_redo_and_reconcile() {
    let source = crate::PrefabSourceRef { guid: None, path: "assets/Mesh.prefab.ron".into() };
    let state = PrefabSourceState::Resolved {
        resolved_guid: None,
        resolved_path: source.path.clone(),
        source_schema_version: SCENE_SCHEMA_VERSION,
    };
    let mesh = me_render::MeshRenderer { albedo_tex: 5, normal_tex: 6, orm_tex: 7, emissive_tex: 8, ..Default::default() };
    let mut root_record = record(1, "Mesh", "");
    root_record.mesh = Some(crate::format::SerializedMeshRenderer::from(&mesh));
    let mut prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "MeshPrefab".into(), entities: vec![root_record] };
    let mut world = World::new();
    let entity = crate::instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::ZERO).unwrap()[0];
    let mut log = TransactionLog::default();

    assert!(world.get::<crate::MaterialMaps>(entity).is_none());
    assert_eq!(world.get::<me_render::MeshRenderer>(entity).unwrap().normal_tex, 6);

    let normal_ref = crate::TextureReference { path: "assets/normal.png".into(), guid: Some(me_base::AssetGuid([2; 16])) };
    let orm_ref = crate::TextureReference { path: "assets/orm.png".into(), guid: Some(me_base::AssetGuid([4; 16])) };
    let emission_ref = crate::TextureReference { path: "assets/emission.png".into(), guid: Some(me_base::AssetGuid([5; 16])) };
    one(&mut log, &mut world, SceneOp::SetPrefabField {
        entity_bits: entity.to_bits(),
        field_key: "mesh.normal_tex".into(),
        value: Some(PrefabFieldValue::new(&normal_ref).unwrap()),
    });
    one(&mut log, &mut world, SceneOp::SetPrefabField {
        entity_bits: entity.to_bits(),
        field_key: "mesh.orm_tex".into(),
        value: Some(PrefabFieldValue::new(&orm_ref).unwrap()),
    });
    one(&mut log, &mut world, SceneOp::SetPrefabField {
        entity_bits: entity.to_bits(),
        field_key: "mesh.emissive_tex".into(),
        value: Some(PrefabFieldValue::new(&emission_ref).unwrap()),
    });
    let maps = world.get::<crate::MaterialMaps>(entity).unwrap();
    assert_eq!(maps.normal.as_ref(), Some(&normal_ref));
    assert_eq!(maps.orm.as_ref(), Some(&orm_ref));
    assert_eq!(maps.emission.as_ref(), Some(&emission_ref));
    let live = world.get::<me_render::MeshRenderer>(entity).unwrap();
    assert_eq!((live.albedo_tex, live.normal_tex, live.orm_tex, live.emissive_tex), (5, 0, 0, 0));
    assert!(keys(&world, entity).contains("mesh.normal_tex"));
    assert!(keys(&world, entity).contains("mesh.orm_tex"));
    assert!(keys(&world, entity).contains("mesh.emissive_tex"));

    for key in ["mesh.normal_tex", "mesh.orm_tex", "mesh.emissive_tex"] {
        one(&mut log, &mut world, field(entity, key));
    }
    assert!(world.get::<crate::MaterialMaps>(entity).is_none());
    let live = world.get::<me_render::MeshRenderer>(entity).unwrap();
    assert_eq!((live.albedo_tex, live.normal_tex, live.orm_tex, live.emissive_tex), (5, 6, 7, 8));
    assert!(keys(&world, entity).is_empty());

    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<crate::MaterialMaps>(entity).and_then(|maps| maps.emission.as_ref()), Some(&emission_ref));
    assert_eq!(world.get::<me_render::MeshRenderer>(entity).unwrap().emissive_tex, 0);

    log.redo(&mut world).unwrap();
    assert!(world.get::<crate::MaterialMaps>(entity).is_none());
    assert_eq!(world.get::<me_render::MeshRenderer>(entity).unwrap().emissive_tex, 8);

    let base_ref = crate::TextureReference { path: "assets/base.png".into(), guid: Some(me_base::AssetGuid([3; 16])) };
    prefab.entities[0].mesh_textures = Some(crate::MaterialMaps { base: Some(base_ref.clone()), ..Default::default() });
    world.resource_mut::<PrefabSourceRegistry>().remember(source.clone(), state.clone(), prefab.clone());
    reconcile_live_prefabs(&mut world).unwrap();
    assert_eq!(world.get::<crate::MaterialMaps>(entity).and_then(|maps| maps.base.as_ref()), Some(&base_ref));
    let live = world.get::<me_render::MeshRenderer>(entity).unwrap();
    assert_eq!((live.albedo_tex, live.normal_tex, live.orm_tex, live.emissive_tex), (0, 6, 7, 8));

    prefab.entities[0].mesh_textures = None;
    world.resource_mut::<PrefabSourceRegistry>().remember(source.clone(), state.clone(), prefab.clone());
    reconcile_live_prefabs(&mut world).unwrap();
    assert!(world.get::<crate::MaterialMaps>(entity).is_none());
    assert_eq!(world.get::<me_render::MeshRenderer>(entity).unwrap().albedo_tex, 5);

    prefab.entities[0].mesh_textures = Some(crate::MaterialMaps { base: Some(base_ref), ..Default::default() });
    world.resource_mut::<PrefabSourceRegistry>().remember(source.clone(), state.clone(), prefab.clone());
    reconcile_live_prefabs(&mut world).unwrap();
    assert!(world.get::<crate::MaterialMaps>(entity).is_some());

    prefab.entities[0].mesh = None;
    prefab.entities[0].mesh_textures = None;
    world.resource_mut::<PrefabSourceRegistry>().remember(source, state, prefab);
    reconcile_live_prefabs(&mut world).unwrap();
    assert!(world.get::<me_render::MeshRenderer>(entity).is_none());
    assert!(world.get::<crate::MaterialMaps>(entity).is_none());
}
