use me_scene_importer::{load_scene_bin, load_scene_ron};
use me_scene_importer::format::save_scene_ron;
use bevy_ecs::prelude::*;
use me_ecs::{LocalTransform, ParentEntity};
use me_scene::format::{instantiate_prefab_with_map, try_restore_scene_snapshot};
use me_scene::prefab_diff::PrefabFieldValue;
use me_scene::{
    AspectRatioFitMode as Mode, AspectRatioFitter, CanvasBindingSlot, CanvasComponentEdit, CanvasEntityBinding, ContentFitMode, ContentSizeFitter,
    EntityRecord, PrefabInstanceNode, PrefabSourceRef, PrefabSourceRegistry, RectTransform, SCENE_SCHEMA_VERSION, SceneOp, ScrollRect, ScrollbarAxis,
    TransactionBatch, TransactionLog, TxError, UiScrollbar, capture_scene_document, capture_scene_snapshot, capture_scene_subtree, instantiate_linked_prefab, save_prefab_subtree, save_scene_bin, scene_record_id,
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const CANVAS: u64 = 10;
const SCROLL: u64 = 20;
const VIEWPORT: u64 = 21;
const CONTENT: u64 = 22;
const ASPECT_PARENT: u64 = 50;
const ASPECT_CHILD: u64 = 51;
const RATIO: f32 = 16.0 / 9.0;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/canvas-aspect-ratio-fitter");
        fs::create_dir_all(&root).unwrap();
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = root.join(format!("archive-{}-{stamp}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-aspect-ratio-fitter-history/scenes").join(name)
}

fn record(records: &[EntityRecord], id: u64) -> &EntityRecord {
    records.iter().find(|record| record.stable_id == id).unwrap_or_else(|| panic!("missing record {id}"))
}

fn author_rect() -> RectTransform {
    RectTransform {
        anchor_min: [0.0; 2],
        anchor_max: [0.0; 2],
        pivot: [0.25, 0.75],
        anchored_position: [160.0, 150.0],
        size_delta: [320.0, 90.0],
        rotation_degrees: 17.0,
    }
}

fn fitter(mode: Mode, aspect_ratio: f32) -> AspectRatioFitter {
    AspectRatioFitter { mode, aspect_ratio }
}

fn edit(owner: Entity, value: Option<AspectRatioFitter>) -> SceneOp {
    SceneOp::SetCanvasComponent { entity_bits: owner.to_bits(), component: Box::new(CanvasComponentEdit::AspectRatioFitter(value)) }
}

fn apply(log: &mut TransactionLog, world: &mut World, ops: Vec<SceneOp>) -> Result<Vec<Entity>, TxError> {
    log.apply(world, TransactionBatch { label: "Aspect ratio archive".into(), ops }).map(|(_, entities)| entities)
}

fn open_fixture() -> (World, HashMap<u64, Entity>) {
    let scene = load_scene_ron(&fixture("Legacy40.mscene.ron")).unwrap();
    let mut world = World::new();
    let ids = try_restore_scene_snapshot(&mut world, &scene).unwrap();
    (world, ids)
}

fn assert_author(world: &World, owner: Entity, original_rect: RectTransform, authored: AspectRatioFitter) {
    assert_eq!(world.get::<RectTransform>(owner), Some(&original_rect));
    let actual = world.get::<AspectRatioFitter>(owner).unwrap();
    assert_eq!(actual.mode, authored.mode);
    assert_eq!(actual.aspect_ratio.to_bits(), authored.aspect_ratio.to_bits());
}

#[test]
fn ar08_mscene40_and_old_ron_are_equal_and_keep_the_source_bytes() {
    let scratch = Scratch::new();
    let ron_bytes = fs::read(fixture("Legacy40.mscene.ron")).unwrap();
    let bin_bytes = fs::read(fixture("Legacy40.mscene.bin")).unwrap();
    assert!(!String::from_utf8_lossy(&ron_bytes).contains("aspect_ratio_fitter:"));
    assert!(bin_bytes.starts_with(b"MSCENE40"));
    let ron = scratch.join("old.mscene.ron");
    let bin = scratch.join("old.mscene.bin");
    fs::write(&ron, &ron_bytes).unwrap();
    fs::write(&bin, &bin_bytes).unwrap();

    let text = load_scene_ron(&ron).unwrap();
    let binary = load_scene_bin(&bin).unwrap();
    assert_eq!(text, binary);
    assert_eq!(binary.schema_version, SCENE_SCHEMA_VERSION);
    assert!(binary.entities.iter().all(|record| record.aspect_ratio_fitter.is_none()));
    assert_eq!(record(&binary.entities, ASPECT_CHILD).rect_transform, Some(author_rect()));
    assert!(record(&binary.entities, ASPECT_CHILD).ui_image.as_ref().unwrap().raycast_target);
    assert_eq!(record(&binary.entities, ASPECT_PARENT).rect_transform.unwrap().size_delta, [400.0, 300.0]);
    assert!(record(&binary.entities, ASPECT_PARENT).ui_rect_mask_2d.is_some());
    let content = record(&binary.entities, CONTENT);
    assert_eq!(
        content.content_size_fitter,
        Some(ContentSizeFitter { enabled: true, horizontal_fit: ContentFitMode::Unconstrained, vertical_fit: ContentFitMode::PreferredSize })
    );
    assert_eq!(content.layout_element.unwrap().preferred_height, Some(400.0));

    let mut world = World::new();
    let ids = try_restore_scene_snapshot(&mut world, &binary).unwrap();
    assert_eq!(world.query::<&AspectRatioFitter>().iter(&world).count(), 0);
    assert_eq!(world.get::<RectTransform>(ids[&ASPECT_CHILD]), Some(&author_rect()));
    assert_eq!(world.get::<ContentSizeFitter>(ids[&CONTENT]).copied(), content.content_size_fitter);
    let scroll = world.get::<ScrollRect>(ids[&SCROLL]).unwrap();
    assert_eq!(scroll.normalized_position, [0.0, 1.0]);
    assert_eq!((scroll.viewport.target(), scroll.content.target()), (Some(ids[&VIEWPORT]), Some(ids[&CONTENT])));
    for (id, axis) in [(30, ScrollbarAxis::Horizontal), (40, ScrollbarAxis::Vertical)] {
        let serialized = record(&binary.entities, id).ui_scrollbar.as_ref().unwrap();
        assert_eq!(
            (serialized.axis, serialized.handle_rect, serialized.scroll_rect),
            (axis, CanvasEntityBinding::Entity(id + 1), CanvasEntityBinding::Entity(SCROLL))
        );
        assert_eq!(world.get::<UiScrollbar>(ids[&id]).unwrap().axis, axis);
        assert_eq!(CanvasBindingSlot::ScrollbarHandle.resolve(&world, ids[&id]), Ok(ids[&(id + 1)]));
        assert_eq!(CanvasBindingSlot::ScrollbarScrollRect.resolve(&world, ids[&id]), Ok(ids[&SCROLL]));
    }
    assert_eq!(fs::read(&ron).unwrap(), ron_bytes);
    assert_eq!(fs::read(bin).unwrap(), bin_bytes);

    let migrated = scratch.join("explicit-save.mscene.ron");
    save_scene_ron(&migrated, &binary).unwrap();
    assert!(!fs::read_to_string(&migrated).unwrap().contains("aspect_ratio_fitter:"));
    assert_eq!(load_scene_ron(&migrated).unwrap(), binary);
}

#[test]
fn ar08_new_ron_bin_and_prefab_preserve_authored_modes_ratios_and_rectangles() {
    let scratch = Scratch::new();
    let (mut world, ids) = open_fixture();
    let owner = ids[&ASPECT_CHILD];
    let mut log = TransactionLog::default();
    let ron = scratch.join("fitted.mscene.ron");
    let bin = scratch.join("fitted.mscene.bin");
    let current_magic = format!("MSCENE{SCENE_SCHEMA_VERSION:02}");
    for mode in [Mode::None, Mode::WidthControlsHeight, Mode::HeightControlsWidth, Mode::FitInParent, Mode::EnvelopeParent] {
        let authored = fitter(mode, RATIO);
        apply(&mut log, &mut world, vec![edit(owner, Some(authored))]).unwrap();
        let scene = capture_scene_document(&mut world, "Aspect ratio archive");
        save_scene_ron(&ron, &scene).unwrap();
        save_scene_bin(&bin, &scene).unwrap();
        assert!(fs::read(&bin).unwrap().starts_with(current_magic.as_bytes()));
        for decoded in [load_scene_ron(&ron).unwrap(), load_scene_bin(&bin).unwrap()] {
            assert_eq!(record(&decoded.entities, ASPECT_CHILD).aspect_ratio_fitter, Some(authored));
            assert_eq!(record(&decoded.entities, ASPECT_CHILD).rect_transform, Some(author_rect()));
            let mut reopened = World::new();
            let map = try_restore_scene_snapshot(&mut reopened, &decoded).unwrap();
            assert_author(&reopened, map[&ASPECT_CHILD], author_rect(), authored);
        }
    }

    let authored = fitter(Mode::EnvelopeParent, RATIO);
    let saved = save_prefab_subtree(&mut world, ids[&ASPECT_PARENT], &scratch.0, "assets/Aspect.prefab.ron").unwrap();
    let reference = PrefabSourceRef::from(&saved.asset);
    let mut registry = PrefabSourceRegistry::scan(&scratch.0).unwrap();
    let reopened = registry.register(&reference).template.as_ref().unwrap();
    let mut instance = World::new();
    let map = instantiate_prefab_with_map(&mut instance, reopened, me_base::Vec3::ZERO, &[]);
    assert_author(&instance, map[&ASPECT_CHILD], author_rect(), authored);
    assert_eq!(instance.get::<ParentEntity>(map[&ASPECT_CHILD]).unwrap().0, map[&ASPECT_PARENT]);

    let linked = instantiate_linked_prefab(&mut instance, reopened, reference, me_base::Vec3::ZERO).unwrap();
    let linked_child = linked.into_iter().find(|&entity| instance.get::<PrefabInstanceNode>(entity).unwrap().source_entity_id == ASPECT_CHILD).unwrap();
    let mut instance_log = TransactionLog::default();
    let field_key = "aspect_ratio_fitter.aspect_ratio";
    apply(
        &mut instance_log,
        &mut instance,
        vec![SceneOp::SetPrefabField {
            entity_bits: linked_child.to_bits(),
            field_key: field_key.into(),
            value: Some(PrefabFieldValue::new(&2.0_f32).unwrap()),
        }],
    )
    .unwrap();
    assert_author(&instance, linked_child, author_rect(), fitter(Mode::EnvelopeParent, 2.0));
    assert!(instance.get::<PrefabInstanceNode>(linked_child).unwrap().overridden_fields.contains(field_key));
    instance_log.undo(&mut instance).unwrap();
    assert_author(&instance, linked_child, author_rect(), authored);
}

#[test]
fn ar08_subtree_copy_retains_fitter_and_rect_and_reparents_the_new_child() {
    let (mut world, ids) = open_fixture();
    let child = ids[&ASPECT_CHILD];
    let authored = fitter(Mode::WidthControlsHeight, RATIO);
    world.entity_mut(child).insert(authored);
    let subtree = capture_scene_subtree(&mut world, ids[&ASPECT_PARENT]).unwrap();
    let paste = |parent| SceneOp::PasteSubtree { subtree: Box::new(subtree.clone()), parent, root_offset: [0.0; 3] };
    let mut log = TransactionLog::default();
    let copies = apply(&mut log, &mut world, vec![paste(Some(ids[&CANVAS]))]).unwrap();
    assert_eq!(copies.len(), 2);
    assert_ne!(copies[1], child);
    assert_eq!(world.get::<ParentEntity>(copies[1]).unwrap().0, copies[0]);
    assert_author(&world, copies[1], author_rect(), authored);
    *world.get_mut::<AspectRatioFitter>(copies[1]).unwrap() = fitter(Mode::None, 1.0);
    assert_author(&world, child, author_rect(), authored);

    let mut destination = World::new();
    let copies = apply(&mut TransactionLog::default(), &mut destination, vec![paste(None)]).unwrap();
    assert_eq!(copies.len(), 2);
    assert_eq!(destination.get::<ParentEntity>(copies[1]).unwrap().0, copies[0]);
    assert_author(&destination, copies[1], author_rect(), authored);
}

#[test]
fn ar07_archive_keeps_invalid_ratios_and_author_transaction_can_repair_them() {
    let scratch = Scratch::new();
    let mut scene = load_scene_ron(&fixture("Legacy40.mscene.ron")).unwrap();
    let ron = scratch.join("invalid.mscene.ron");
    let bin = scratch.join("invalid.mscene.bin");
    let repaired = fitter(Mode::WidthControlsHeight, RATIO);
    for raw in [0.0, -2.0, f32::from_bits(0x7fc0_1234), f32::INFINITY, f32::NEG_INFINITY] {
        let invalid = fitter(Mode::WidthControlsHeight, raw);
        scene.entities.iter_mut().find(|record| record.stable_id == ASPECT_CHILD).unwrap().aspect_ratio_fitter = Some(invalid);
        save_scene_ron(&ron, &scene).unwrap();
        save_scene_bin(&bin, &scene).unwrap();
        let text = load_scene_ron(&ron).unwrap();
        let binary = load_scene_bin(&bin).unwrap();
        let text_fitter = record(&text.entities, ASPECT_CHILD).aspect_ratio_fitter.unwrap();
        assert_eq!(text_fitter.mode, invalid.mode);
        if raw.is_nan() {
            assert!(text_fitter.aspect_ratio.is_nan());
        } else {
            assert_eq!(text_fitter.aspect_ratio.to_bits(), raw.to_bits());
        }
        assert_eq!(text_fitter.validated_ratio(), None);
        assert_eq!(record(&text.entities, ASPECT_CHILD).rect_transform, Some(author_rect()));

        let mut world = World::new();
        let owner = try_restore_scene_snapshot(&mut world, &binary).unwrap()[&ASPECT_CHILD];
        assert_author(&world, owner, author_rect(), invalid);
        assert_eq!(world.get::<AspectRatioFitter>(owner).unwrap().validated_ratio(), None);
        let mut log = TransactionLog::default();
        let other_invalid = if raw.to_bits() == 0.0_f32.to_bits() { -2.0 } else { 0.0 };
        assert!(matches!(apply(&mut log, &mut world, vec![edit(owner, Some(fitter(Mode::FitInParent, other_invalid)))]), Err(TxError::InvalidAspectRatio)));
        assert_eq!(log.undo_len(), 0);
        assert_author(&world, owner, author_rect(), invalid);
        // A mode edit may retain an invalid ratio already loaded from an archive.
        apply(&mut log, &mut world, vec![edit(owner, Some(fitter(Mode::FitInParent, raw)))]).unwrap();
        assert_author(&world, owner, author_rect(), fitter(Mode::FitInParent, raw));
        log.undo(&mut world).unwrap();
        assert_author(&world, owner, author_rect(), invalid);

        apply(&mut log, &mut world, vec![edit(owner, Some(repaired))]).unwrap();
        assert_author(&world, owner, author_rect(), repaired);
        log.undo(&mut world).unwrap();
        assert_author(&world, owner, author_rect(), invalid);
        log.redo(&mut world).unwrap();
        assert_author(&world, owner, author_rect(), repaired);
    }
}

#[test]
fn ar07_zero_axes_and_finite_extreme_ratios_stay_authored_in_both_codecs() {
    let scratch = Scratch::new();
    let mut scene = load_scene_ron(&fixture("Legacy40.mscene.ron")).unwrap();
    let ron = scratch.join("extreme.mscene.ron");
    let bin = scratch.join("extreme.mscene.bin");
    for (aspect_ratio, size_delta) in [(f32::MIN_POSITIVE, [320.0, 90.0]), (f32::MAX, [0.0, 90.0])] {
        let original_rect = RectTransform { size_delta, ..author_rect() };
        let authored = fitter(Mode::WidthControlsHeight, aspect_ratio);
        let record = scene.entities.iter_mut().find(|record| record.stable_id == ASPECT_CHILD).unwrap();
        record.aspect_ratio_fitter = Some(authored);
        record.rect_transform = Some(original_rect);
        save_scene_ron(&ron, &scene).unwrap();
        save_scene_bin(&bin, &scene).unwrap();
        for scene in [load_scene_ron(&ron).unwrap(), load_scene_bin(&bin).unwrap()] {
            let mut world = World::new();
            let owner = try_restore_scene_snapshot(&mut world, &scene).unwrap()[&ASPECT_CHILD];
            assert_author(&world, owner, original_rect, authored);
            assert_eq!(world.get::<AspectRatioFitter>(owner).unwrap().validated_ratio(), Some(f64::from(aspect_ratio)));
        }
    }
}

#[test]
fn ar07_failed_batch_rolls_back_the_fitter_and_only_the_rect_it_created() {
    let (mut world, ids) = open_fixture();
    let existing_rect = ids[&ASPECT_CHILD];
    let bare = world.spawn(LocalTransform::IDENTITY).id();
    let mut log = TransactionLog::default();
    let authored = fitter(Mode::HeightControlsWidth, RATIO);
    assert!(matches!(
        apply(
            &mut log,
            &mut world,
            vec![edit(bare, Some(authored)), edit(existing_rect, Some(authored)), edit(existing_rect, Some(fitter(Mode::FitInParent, f32::INFINITY))),]
        ),
        Err(TxError::InvalidAspectRatio)
    ));
    assert_eq!((log.undo_len(), log.redo_len()), (0, 0));
    assert!(world.get::<AspectRatioFitter>(bare).is_none());
    assert!(world.get::<RectTransform>(bare).is_none());
    assert_eq!(world.get::<LocalTransform>(bare), Some(&LocalTransform::IDENTITY));
    assert!(world.get::<AspectRatioFitter>(existing_rect).is_none());
    assert_eq!(world.get::<RectTransform>(existing_rect), Some(&author_rect()));

    apply(&mut log, &mut world, vec![edit(bare, Some(authored)), edit(existing_rect, Some(authored))]).unwrap();
    assert_author(&world, bare, RectTransform::default(), authored);
    assert_author(&world, existing_rect, author_rect(), authored);
    log.undo(&mut world).unwrap();
    assert!(world.get::<RectTransform>(bare).is_none() && world.get::<AspectRatioFitter>(bare).is_none());
    assert!(world.get::<AspectRatioFitter>(existing_rect).is_none());
    assert_eq!(world.get::<RectTransform>(existing_rect), Some(&author_rect()));
    log.redo(&mut world).unwrap();
    assert_author(&world, bare, RectTransform::default(), authored);
    assert_author(&world, existing_rect, author_rect(), authored);
}

#[test]
fn ar08_play_snapshot_restores_mode_ratio_rect_and_author_history() {
    let (mut world, ids) = open_fixture();
    let owner = ids[&ASPECT_CHILD];
    let mut log = TransactionLog::default();
    let fit = fitter(Mode::FitInParent, RATIO);
    let envelope = fitter(Mode::EnvelopeParent, RATIO);
    apply(&mut log, &mut world, vec![edit(owner, Some(fit))]).unwrap();
    apply(&mut log, &mut world, vec![edit(owner, Some(envelope))]).unwrap();
    let snapshot = capture_scene_snapshot(&mut world, "Before Play");
    let authored = record(&snapshot.entities, owner.to_bits());
    assert_eq!(authored.aspect_ratio_fitter, Some(envelope));
    assert_eq!(authored.rect_transform, Some(author_rect()));

    world.entity_mut(owner).insert((fitter(Mode::HeightControlsWidth, 2.25), RectTransform::default()));
    world.get_mut::<ScrollRect>(ids[&SCROLL]).unwrap().normalized_position = [0.3, 0.4];
    let remapped = try_restore_scene_snapshot(&mut world, &snapshot).unwrap();
    log.rebind_scene_entities(&remapped);
    let restored = remapped[&owner.to_bits()];
    assert_ne!(restored, owner);
    assert_eq!(scene_record_id(&world, restored), Some(ASPECT_CHILD));
    assert_author(&world, restored, author_rect(), envelope);
    assert_eq!(world.get::<ScrollRect>(remapped[&ids[&SCROLL].to_bits()]).unwrap().normalized_position, [0.0, 1.0]);
    assert_eq!((log.undo_len(), log.redo_len()), (2, 0));
    log.undo(&mut world).unwrap();
    assert_author(&world, restored, author_rect(), fit);
    log.redo(&mut world).unwrap();
    assert_author(&world, restored, author_rect(), envelope);
}
