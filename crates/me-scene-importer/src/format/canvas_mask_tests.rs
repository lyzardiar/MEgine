use super::*;
use crate::{CanvasComponentEdit as Edit, MAX_UI_MASK_DEPTH, SceneOp, TransactionBatch, TransactionLog, scene_record_id};
use crate::transaction::{CanvasSpawn, CanvasSpawnParent};

const V30_RON: &str = include_str!("../../../me-scene/src/format/fixtures/canvas_effects_v30.ron");
const LEGACY_CANVAS: &str = include_str!("../../../me-scene/src/format/fixtures/image_fill_v21.ron");
const AUTHORED_MASK: UiMask = UiMask { enabled: false, show_mask_graphic: false, alpha_cutoff: 1.25 };

fn batch(ops: Vec<SceneOp>) -> TransactionBatch { TransactionBatch { label: "Canvas image mask".into(), ops } }

fn edit(entity: Entity, value: Option<UiMask>) -> SceneOp {
    SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(Edit::UiMask(value)) }
}

fn mask_subtree(world: &mut World, log: &mut TransactionLog) -> (Entity, Entity) {
    let (_, entities) = log.apply(world, batch(vec![SceneOp::SpawnCanvas(vec![
        CanvasSpawn { name: "Mask".into(), components: vec![Edit::Image(Some(UiImage::default())), Edit::UiMask(Some(UiMask::default()))], ..Default::default() },
        CanvasSpawn { name: "Child".into(), parent: Some(CanvasSpawnParent::Earlier(0)), components: vec![Edit::RectMask2D(Some(RectMask2D::default()))], ..Default::default() },
    ])])).unwrap();
    (entities[0], entities[1])
}

#[test]
fn canvas_mask_reads_original_v30_and_v31_and_defaults_old_ron() {
    let v30 = include_bytes!("../../../me-scene/src/format/fixtures/canvas_effects_v30.bin");
    // Encoded by encode_scene_bin at 42cfd2c, before introducing UiMask.
    let v31 = include_bytes!("../../../me-scene/src/format/fixtures/canvas_mask_v31.bin");
    assert_eq!(&v30[..8], b"MSCENE30");
    assert_eq!(&v31[..8], b"MSCENE31");
    let previous = binary::decode_scene_bin(v30).unwrap();
    assert_eq!(previous, decode_scene_ron(V30_RON).unwrap());
    let mut expected = previous;
    assert!(expected.entities.iter().all(|row| row.ui_mask.is_none()));
    expected.entities[1].ui_shadow = Some(UiShadow { enabled: false, offset: [-7.0, 12.0], ..Default::default() });
    expected.entities[1].ui_outline = Some(UiOutline { width: 3.5, ..Default::default() });
    for row in &mut expected.entities {
        if let Some(link) = &mut row.prefab_link {
            link.overridden_fields.remove("@components-before-95.30");
            link.overridden_fields.insert("@components-before-95.31".into());
        }
    }
    assert_eq!(binary::decode_scene_bin(v31).unwrap(), expected);
    assert_eq!(expected.schema_version, SCENE_SCHEMA_VERSION);
    assert!(!ron::to_string(&expected).unwrap().contains("ui_mask"));

    let legacy_canvas = decode_scene_ron(LEGACY_CANVAS).unwrap();
    assert!(legacy_canvas.entities.iter().any(|row| row.ui_image.as_ref().is_some_and(|image| image.clip_children)));
    assert!(legacy_canvas.entities.iter().all(|row| row.ui_mask.is_none()));
    let legacy_prefab: PrefabAsset = ron::from_str(V30_RON).unwrap();
    assert!(crate::upgrade_prefab(legacy_prefab).unwrap().entities.iter().all(|row| row.ui_mask.is_none()));
}

#[test]
fn canvas_mask_reads_particle_writer_v31_with_all_collision_fields() {
    let bytes = include_bytes!("../../../me-scene/src/format/fixtures/particle_collision_v31.bin");
    assert_eq!(&bytes[..8], b"MSCENE31");
    let scene = binary::decode_scene_bin(bytes).unwrap();
    let authored = decode_scene_ron(include_str!("../../../../assets/particles-2d-collision/scenes/SweepAndFilter.mscene.ron")).unwrap();
    assert_eq!(scene, authored);
    for (id, layers, radius, loss) in [(10, u32::MAX, 0.5, 0.0), (20, 2, 0.0, 1.0)] {
        let emitter = scene.entities.iter().find(|entity| entity.stable_id == id).unwrap();
        assert_eq!(emitter.particle_system_2d.as_ref().unwrap().collision, me_vfx::ParticleCollision2D {
            enabled: true, collides_with: layers, radius_scale: radius, restitution: 0.5, dampen: 0.0,
            lifetime_loss: loss, max_bounces_per_step: 2, max_queries_per_step: 64,
        });
    }
    assert!(scene.entities.iter().all(|entity| entity.ui_shadow.is_none() && entity.ui_outline.is_none() && entity.ui_mask.is_none()));
}

#[test]
fn canvas_mask_reads_original_v32_without_collision() {
    let bytes = include_bytes!("../../../me-scene/src/format/fixtures/canvas_mask_v32.bin");
    assert_eq!(&bytes[..8], b"MSCENE32");
    let mut expected = decode_scene_ron(V30_RON).unwrap();
    expected.entities[1].ui_mask = Some(UiMask { enabled: false, show_mask_graphic: false, alpha_cutoff: 0.625 });
    for row in &mut expected.entities {
        if let Some(link) = &mut row.prefab_link {
            link.overridden_fields.remove("@components-before-95.30");
            link.overridden_fields.insert("@components-before-95.32".into());
        }
    }
    assert_eq!(binary::decode_scene_bin(bytes).unwrap(), expected);
}

#[test]
fn canvas_mask_roundtrips_new_scene_and_prefab_without_normalizing_author_values() {
    assert_eq!(MAX_UI_MASK_DEPTH, 8);
    assert_eq!(ron::from_str::<SerializedUiMask>("()").unwrap(), UiMask { enabled: true, show_mask_graphic: true, alpha_cutoff: 0.05 });
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let (mask, _) = mask_subtree(&mut world, &mut log);
    log.apply(&mut world, batch(vec![edit(mask, Some(AUTHORED_MASK))])).unwrap();
    let shadow = UiShadow { offset: [-7.0, 12.0], ..Default::default() };
    let outline = UiOutline { width: 3.5, ..Default::default() };
    let particle = SerializedParticleSystem2D { collision: me_vfx::ParticleCollision2D { enabled: true, collides_with: 2,
        restitution: 0.25, max_queries_per_step: 64, ..Default::default() }, ..Default::default() };
    world.entity_mut(mask).insert((shadow, outline, particle.clone()));
    let scene = capture_scene_document(&mut world, "Canvas mask");
    let id = scene_record_id(&world, mask).unwrap();
    let bytes = encode_scene_bin(&scene).unwrap();
    assert_eq!(&bytes[..8], binary::SCENE_BIN_MAGIC);
    let decoded = binary::decode_scene_bin(&bytes).unwrap();
    assert_eq!(decoded, scene);
    assert_eq!(decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), scene);
    let restored = restore_scene_snapshot(&mut world, &decoded)[&id];
    assert_eq!(world.get::<UiMask>(restored), Some(&AUTHORED_MASK));
    assert_eq!(world.get::<UiShadow>(restored), Some(&shadow));
    assert_eq!(world.get::<UiOutline>(restored), Some(&outline));
    assert_eq!(world.get::<SerializedParticleSystem2D>(restored), Some(&particle));
    assert!(world.get::<UiImage>(restored).is_some());
    let prefab = crate::capture_prefab_subtree(&mut world, restored).unwrap().prefab;
    let decoded_prefab = crate::upgrade_prefab(ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap()).unwrap();
    let copy = instantiate_prefab_with_map(&mut world, &decoded_prefab, Vec3::ZERO, &[])[&id];
    assert_eq!(world.get::<UiMask>(copy), Some(&AUTHORED_MASK));

    for cutoff in [-0.0, f32::NEG_INFINITY, f32::from_bits(0x7fc0_0145)] {
        world.get_mut::<UiMask>(copy).unwrap().alpha_cutoff = cutoff;
        let snapshot = capture_scene_snapshot(&mut world, "Raw author cutoff");
        let raw_bin = binary::decode_scene_bin(&encode_scene_bin(&snapshot).unwrap()).unwrap();
        let record = raw_bin.entities.iter().find(|row| row.stable_id == copy.to_bits()).unwrap();
        assert_eq!(record.ui_mask.unwrap().alpha_cutoff.to_bits(), cutoff.to_bits());
    }
}

#[test]
fn canvas_mask_component_undo_redo_preserves_image_and_hierarchy() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let mask = world.spawn(LocalTransform::IDENTITY).id();
    log.apply(&mut world, batch(vec![edit(mask, Some(UiMask::default()))])).unwrap();
    assert!(world.get::<RectTransform>(mask).is_some());
    log.undo(&mut world).unwrap();
    assert!(world.get::<UiMask>(mask).is_none() && world.get::<RectTransform>(mask).is_none());
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<UiMask>(mask), Some(&UiMask::default()));
    assert!(world.get::<RectTransform>(mask).is_some());

    world.entity_mut(mask).insert(UiImage::default());
    let child = world.spawn((LocalTransform::IDENTITY, ParentEntity(mask))).id();
    log.apply(&mut world, batch(vec![edit(mask, Some(AUTHORED_MASK))])).unwrap();
    log.apply(&mut world, batch(vec![edit(mask, None)])).unwrap();
    assert!(world.get::<UiMask>(mask).is_none());
    assert!(world.get::<UiImage>(mask).is_some() && world.get::<RectTransform>(mask).is_some());
    assert_eq!(world.get::<ParentEntity>(child).unwrap().0, mask);
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiMask>(mask), Some(&AUTHORED_MASK));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiMask>(mask), Some(&UiMask::default()));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<UiMask>(mask), Some(&AUTHORED_MASK));
    log.redo(&mut world).unwrap();
    assert!(world.get::<UiMask>(mask).is_none() && world.get::<UiImage>(mask).is_some());
    assert_eq!(world.get::<ParentEntity>(child).unwrap().0, mask);
}

#[test]
fn canvas_mask_linked_prefab_revert_is_an_undoable_field_change() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let (mask, _) = mask_subtree(&mut world, &mut log);
    let prefab = crate::capture_prefab_subtree(&mut world, mask).unwrap().prefab;
    let source = crate::PrefabSourceRef { guid: None, path: "assets/Mask.prefab.ron".into() };
    let owner = crate::instantiate_linked_prefab(&mut world, &prefab, source, Vec3::ZERO).unwrap()[0];
    log.apply(&mut world, batch(vec![edit(owner, Some(AUTHORED_MASK))])).unwrap();
    let fields = &world.get::<crate::PrefabInstanceNode>(owner).unwrap().overridden_fields;
    assert_eq!(fields.iter().map(String::as_str).collect::<Vec<_>>(), ["ui_mask.alpha_cutoff", "ui_mask.enabled", "ui_mask.show_mask_graphic"]);
    let revert = SceneOp::RevertPrefabField { entity_bits: owner.to_bits(), field_key: "ui_mask.alpha_cutoff".into() };
    log.apply(&mut world, batch(vec![revert])).unwrap();
    assert_eq!(world.get::<UiMask>(owner), Some(&UiMask { alpha_cutoff: UiMask::default().alpha_cutoff, ..AUTHORED_MASK }));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiMask>(owner), Some(&AUTHORED_MASK));
}

#[test]
fn canvas_mask_subtree_delete_undo_redo_restores_record_ids() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let (mask, child) = mask_subtree(&mut world, &mut log);
    log.apply(&mut world, batch(vec![edit(mask, Some(AUTHORED_MASK))])).unwrap();
    let expected = capture_scene_document(&mut world, "Subtree");
    let mask_id = scene_record_id(&world, mask).unwrap();
    let child_id = scene_record_id(&world, child).unwrap();
    log.apply(&mut world, batch(vec![SceneOp::Despawn { entity_bits: child.to_bits() }, SceneOp::Despawn { entity_bits: mask.to_bits() }])).unwrap();
    assert!(capture_scene_document(&mut world, "Subtree").entities.is_empty());
    let (_, restored) = log.undo_with_restored(&mut world).unwrap();
    let mask = *restored.iter().find(|&&entity| scene_record_id(&world, entity) == Some(mask_id)).unwrap();
    let child = *restored.iter().find(|&&entity| scene_record_id(&world, entity) == Some(child_id)).unwrap();
    assert_eq!(world.get::<ParentEntity>(child).unwrap().0, mask);
    assert_eq!(capture_scene_document(&mut world, "Subtree"), expected);
    log.redo(&mut world).unwrap();
    assert!(world.get_entity(mask).is_err() && world.get_entity(child).is_err());
}

#[test]
fn canvas_mask_author_snapshot_restores_transform_ids_and_both_history_stacks() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    mask_subtree(&mut world, &mut log);
    let mut scene = capture_scene_document(&mut world, "Author");
    for row in &mut scene.entities {
        row.stable_id += 500;
        row.parent_id = row.parent_id.map(|id| id + 500);
    }
    let mask_id = scene.entities.iter().find(|row| row.name == "Mask").unwrap().stable_id;
    let child_id = scene.entities.iter().find(|row| row.name == "Child").unwrap().stable_id;
    let ids = restore_scene_snapshot(&mut world, &scene);
    let (mask, child) = (ids[&mask_id], ids[&child_id]);
    let mut log = TransactionLog::default();
    log.apply(&mut world, batch(vec![edit(mask, Some(AUTHORED_MASK))])).unwrap();
    log.apply(&mut world, batch(vec![edit(mask, None)])).unwrap();
    log.undo(&mut world).unwrap();
    let snapshot = capture_scene_snapshot(&mut world, "Before Play");
    let expected = capture_scene_document(&mut world, "Author");
    world.get_mut::<UiMask>(mask).unwrap().alpha_cutoff = 0.9;
    let mut rect = world.get_mut::<RectTransform>(mask).unwrap();
    rect.anchored_position = [100.0, 24.0];
    rect.rotation_degrees = 45.0;
    let remap = restore_scene_snapshot(&mut world, &snapshot);
    log.rebind_scene_entities(&remap);
    let (mask, child) = (remap[&mask.to_bits()], remap[&child.to_bits()]);
    assert_eq!(scene_record_id(&world, mask), Some(mask_id));
    assert_eq!(scene_record_id(&world, child), Some(child_id));
    assert_eq!(world.get::<ParentEntity>(child).unwrap().0, mask);
    assert_eq!(capture_scene_document(&mut world, "Author"), expected);
    assert_eq!((log.undo_len(), log.redo_len()), (1, 1));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiMask>(mask), Some(&UiMask::default()));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<UiMask>(mask), Some(&AUTHORED_MASK));
    log.redo(&mut world).unwrap();
    assert!(world.get::<UiMask>(mask).is_none());
}
