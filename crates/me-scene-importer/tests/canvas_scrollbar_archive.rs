use me_scene_importer::{load_scene_bin, load_scene_ron};
use me_scene_importer::format::save_scene_ron;
use bevy_ecs::prelude::*;
use me_scene::format::{instantiate_prefab_with_map, try_restore_scene_snapshot};
use me_scene::transaction::CanvasEntityTarget::Existing;
use me_scene::{
    CanvasBindingError,
    CanvasBindingSlot::{ScrollbarHandle, ScrollbarScrollRect},
    CanvasEntityBinding as Saved, CanvasRenderMode, CanvasScaleMode, EntityRecord, PrefabSourceRef, PrefabSourceRegistry, RuntimeCanvasEntityBinding as Live,
    SceneAsset, SceneName, SceneOp, ScrollMovementType, ScrollRect, ScrollbarAxis, SerializedUiScrollbar, TransactionBatch, TransactionLog, UiScrollbar,
    capture_scene_document, capture_scene_snapshot, capture_scene_subtree, save_prefab_subtree, save_scene_bin,
    scene_record_id,
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const CANVAS: u64 = 10;
const SCROLL: u64 = 20;
const VIEWPORT: u64 = 21;
const CONTENT: u64 = 22;
const HORIZONTAL: u64 = 30;
const VERTICAL: u64 = 40;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        let path = artifacts.join(format!("canvas-scrollbar-archive-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-scrollbar/assets/scenes").join(name)
}

fn record(records: &[EntityRecord], id: u64) -> &EntityRecord {
    records.iter().find(|record| record.stable_id == id).unwrap_or_else(|| panic!("missing record {id}"))
}

fn restore(world: &mut World, asset: &SceneAsset) -> HashMap<u64, Entity> {
    try_restore_scene_snapshot(world, asset).unwrap()
}

fn fixture_world() -> (World, HashMap<u64, Entity>) {
    let mut world = World::new();
    let scene = load_scene_ron(&fixture("Main.mscene.ron")).unwrap();
    let ids = restore(&mut world, &scene);
    (world, ids)
}

fn apply(log: &mut TransactionLog, world: &mut World, op: SceneOp) -> Vec<Entity> {
    log.apply(world, TransactionBatch { label: "Scrollbar archive".into(), ops: vec![op] }).unwrap().1
}

fn assert_saved_bar(records: &[EntityRecord], id: u64, axis: ScrollbarAxis, target: Saved) {
    let bar: &SerializedUiScrollbar = record(records, id).ui_scrollbar.as_ref().unwrap();
    assert_eq!(bar.axis, axis);
    assert_eq!(bar.handle_rect, Saved::Entity(id + 1));
    assert_eq!(bar.scroll_rect, target);
    assert!(bar.interactable);
    assert_eq!((bar.value, bar.size), (0.25, 0.4));
}

fn assert_live_bar(world: &World, owner: Entity, handle: Entity, axis: ScrollbarAxis, target: Option<Entity>) {
    let bar = world.get::<UiScrollbar>(owner).unwrap();
    assert_eq!(bar.axis, axis);
    assert!(bar.interactable);
    assert_eq!((bar.value, bar.size), (0.25, 0.4));
    assert_eq!(ScrollbarHandle.resolve(world, owner), Ok(handle));
    assert_eq!(ScrollbarScrollRect.resolve(world, owner), target.ok_or(CanvasBindingError::Unassigned));
}

fn assert_scroll(world: &World, target: Entity, viewport: Entity, content: Entity, normalized: [f32; 2]) {
    let scroll = world.get::<ScrollRect>(target).unwrap();
    assert_eq!(scroll.viewport.resolve(world), Some(viewport));
    assert_eq!(scroll.content.resolve(world), Some(content));
    assert!(scroll.enabled && scroll.horizontal && scroll.vertical);
    assert_eq!(scroll.movement_type, ScrollMovementType::Clamped);
    assert_eq!(scroll.scroll_sensitivity, 24.0);
    assert_eq!(scroll.normalized_position, normalized);
}

fn assert_legacy_scene(scene: &SceneAsset) {
    let main = load_scene_ron(&fixture("Main.mscene.ron")).unwrap();
    assert_eq!(scene.entities.len(), 6);
    assert!(scene.entities.iter().all(|record| record.ui_scrollbar.is_none()));
    for legacy in &scene.entities {
        assert_eq!(legacy, record(&main.entities, legacy.stable_id));
    }
    let mut world = World::new();
    let ids = restore(&mut world, scene);
    assert_eq!(world.query::<&UiScrollbar>().iter(&world).count(), 0);
    assert_scroll(&world, ids[&SCROLL], ids[&VIEWPORT], ids[&CONTENT], [0.0, 1.0]);
}

#[test]
fn sb08_legacy_ron_preserves_scroll_rect_without_rewriting_the_source() {
    let scratch = Scratch::new();
    let ron = scratch.path("Legacy39.mscene.ron");
    let ron_bytes = fs::read(fixture("Legacy39.mscene.ron")).unwrap();
    assert!(!String::from_utf8_lossy(&ron_bytes).contains("ui_scrollbar"));
    fs::write(&ron, &ron_bytes).unwrap();
    assert_legacy_scene(&load_scene_ron(&ron).unwrap());
    assert_eq!(fs::read(ron).unwrap(), ron_bytes);
}

#[test]
fn sb08_legacy_mscene39_preserves_scroll_rect_without_rewriting_the_source() {
    let scratch = Scratch::new();
    let bin = scratch.path("Legacy39.mscene.bin");
    let bin_bytes = fs::read(fixture("Legacy39.mscene.bin")).expect("MSCENE39 fixture required; see assets/canvas-scrollbar/encode-legacy39.ps1");
    assert!(bin_bytes.starts_with(b"MSCENE39"));
    fs::write(&bin, &bin_bytes).unwrap();
    let bin_scene = load_scene_bin(&bin).unwrap();
    assert_eq!(bin_scene, load_scene_ron(&fixture("Legacy39.mscene.ron")).unwrap());
    assert_legacy_scene(&bin_scene);
    assert_eq!(fs::read(bin).unwrap(), bin_bytes);
}

#[test]
fn sb08_shared_fixture_geometry_and_new_ron_bin_and_prefab_round_trip() {
    let scratch = Scratch::new();
    let (mut world, ids) = fixture_world();
    let source = capture_scene_document(&mut world, "Canvas Scrollbar");
    let canvas = record(&source.entities, CANVAS).ui_canvas.unwrap();
    assert_eq!(canvas.render_mode, CanvasRenderMode::ScreenSpaceOverlay);
    assert_eq!(canvas.scale_mode, CanvasScaleMode::ConstantPixelSize);
    assert_eq!(canvas.reference_resolution, [400.0, 300.0]);
    assert_eq!(canvas.scale_factor, 1.0);
    for (id, parent, position, size) in [
        (SCROLL, CANVAS, [40.0, -40.0], [100.0, 100.0]),
        (VIEWPORT, SCROLL, [0.0, 0.0], [100.0, 100.0]),
        (CONTENT, VIEWPORT, [0.0, 0.0], [400.0, 400.0]),
        (HORIZONTAL, CANVAS, [40.0, -160.0], [200.0, 24.0]),
        (HORIZONTAL + 1, HORIZONTAL, [0.0, 0.0], [50.0, 24.0]),
        (VERTICAL, CANVAS, [260.0, -40.0], [24.0, 200.0]),
        (VERTICAL + 1, VERTICAL, [0.0, 0.0], [24.0, 50.0]),
    ] {
        let entity = record(&source.entities, id);
        let rect = entity.rect_transform.as_ref().unwrap();
        assert_eq!(entity.parent_id, Some(parent));
        assert_eq!((rect.anchor_min, rect.anchor_max, rect.pivot), ([0.0, 1.0], [0.0, 1.0], [0.0, 1.0]));
        assert_eq!((rect.anchored_position, rect.size_delta), (position, size));
    }
    assert_scroll(&world, ids[&SCROLL], ids[&VIEWPORT], ids[&CONTENT], [0.0, 1.0]);

    let ron = scratch.path("roundtrip.mscene.ron");
    let bin = scratch.path("roundtrip.mscene.bin");
    fs::create_dir(scratch.path("assets")).unwrap();
    for (prefab_path, saved_target, live_target) in
        [("assets/Bound.prefab.ron", Saved::Entity(SCROLL), Some(ids[&SCROLL])), ("assets/Independent.prefab.ron", Saved::Unassigned, None)]
    {
        apply(
            &mut TransactionLog::default(),
            &mut world,
            SceneOp::BindCanvasControl { owner: Existing(ids[&HORIZONTAL]), slot: ScrollbarScrollRect, target: live_target.map(Existing) },
        );
        let document = capture_scene_document(&mut world, "Canvas Scrollbar");
        save_scene_ron(&ron, &document).unwrap();
        save_scene_bin(&bin, &document).unwrap();
        assert!(!fs::read(&bin).unwrap().starts_with(b"MSCENE39"));
        for reopened in [load_scene_ron(&ron).unwrap(), load_scene_bin(&bin).unwrap()] {
            assert_saved_bar(&reopened.entities, HORIZONTAL, ScrollbarAxis::Horizontal, saved_target);
            assert_saved_bar(&reopened.entities, VERTICAL, ScrollbarAxis::Vertical, Saved::Entity(SCROLL));
            let mut reopened_world = World::new();
            let map = restore(&mut reopened_world, &reopened);
            assert_live_bar(&reopened_world, map[&HORIZONTAL], map[&(HORIZONTAL + 1)], ScrollbarAxis::Horizontal, live_target.map(|_| map[&SCROLL]));
            assert_live_bar(&reopened_world, map[&VERTICAL], map[&(VERTICAL + 1)], ScrollbarAxis::Vertical, Some(map[&SCROLL]));
        }

        let saved = save_prefab_subtree(&mut world, ids[&CANVAS], &scratch.0, prefab_path).unwrap();
        let mut sources = PrefabSourceRegistry::scan(&scratch.0).unwrap();
        let reopened = sources.register(&PrefabSourceRef::from(&saved.asset)).template.as_ref().unwrap();
        assert_saved_bar(&reopened.entities, HORIZONTAL, ScrollbarAxis::Horizontal, saved_target);
        assert_saved_bar(&reopened.entities, VERTICAL, ScrollbarAxis::Vertical, Saved::Entity(SCROLL));
        let mut prefab_world = World::new();
        let map = instantiate_prefab_with_map(&mut prefab_world, reopened, me_base::Vec3::ZERO, &[]);
        assert_live_bar(&prefab_world, map[&HORIZONTAL], map[&(HORIZONTAL + 1)], ScrollbarAxis::Horizontal, live_target.map(|_| map[&SCROLL]));
        assert_live_bar(&prefab_world, map[&VERTICAL], map[&(VERTICAL + 1)], ScrollbarAxis::Vertical, Some(map[&SCROLL]));
    }
}

#[test]
fn sb08_play_snapshot_restores_author_values_bindings_and_undo_history() {
    let (mut world, ids) = fixture_world();
    let vertical = ids[&VERTICAL];
    let mut log = TransactionLog::default();
    apply(&mut log, &mut world, SceneOp::SetName { entity_bits: vertical.to_bits(), name: "Author Vertical".into() });
    let snapshot = capture_scene_snapshot(&mut world, "Before Play");

    let mut bar = world.get_mut::<UiScrollbar>(vertical).unwrap();
    bar.value = 0.875;
    bar.size = 0.1;
    bar.axis = ScrollbarAxis::Horizontal;
    bar.interactable = false;
    bar.handle_rect = Live::Unassigned;
    bar.scroll_rect = Live::Unassigned;
    world.get_mut::<ScrollRect>(ids[&SCROLL]).unwrap().normalized_position = [0.6, 0.2];

    let remap = restore(&mut world, &snapshot);
    log.rebind_scene_entities(&remap);
    let new = |id| remap[&ids[&id].to_bits()];
    assert_ne!(vertical, new(VERTICAL));
    assert_live_bar(&world, new(VERTICAL), new(VERTICAL + 1), ScrollbarAxis::Vertical, Some(new(SCROLL)));
    assert_scroll(&world, new(SCROLL), new(VIEWPORT), new(CONTENT), [0.0, 1.0]);
    let authored = capture_scene_document(&mut world, "After Stop");
    assert_saved_bar(&authored.entities, VERTICAL, ScrollbarAxis::Vertical, Saved::Entity(SCROLL));
    assert_eq!((log.undo_len(), log.redo_len()), (1, 0));
    assert_eq!(world.get::<SceneName>(new(VERTICAL)).unwrap().0, "Author Vertical");
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<SceneName>(new(VERTICAL)).unwrap().0, "Vertical Scrollbar");
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<SceneName>(new(VERTICAL)).unwrap().0, "Author Vertical");
}

#[test]
fn sb05_delete_same_name_save_reopen_undo_and_redo_keep_stable_target_identity() {
    let scratch = Scratch::new();
    let (mut world, ids) = fixture_world();
    let scroll = ids[&SCROLL];
    let vertical = ids[&VERTICAL];
    let horizontal = ids[&HORIZONTAL];
    world.get_mut::<ScrollRect>(scroll).unwrap().normalized_position = [0.2, 0.5];
    let target_copy = capture_scene_subtree(&mut world, scroll).unwrap();
    let mut log = TransactionLog::default();
    apply(&mut log, &mut world, SceneOp::Despawn { entity_bits: scroll.to_bits() });
    assert!(world.get_entity(scroll).is_err());
    for owner in [horizontal, vertical] {
        assert_eq!(ScrollbarScrollRect.binding(&world, owner), Some(Live::Missing(SCROLL)));
    }

    let replacement = apply(
        &mut TransactionLog::default(),
        &mut world,
        SceneOp::PasteSubtree { subtree: Box::new(target_copy), parent: Some(ids[&CANVAS]), root_offset: [0.0; 3] },
    )[0];
    world.get_mut::<ScrollRect>(replacement).unwrap().normalized_position = [0.0, 1.0];
    assert_eq!(world.get::<SceneName>(replacement).unwrap().0, "ScrollRect");
    assert_ne!(replacement, scroll);
    assert_eq!(ScrollbarScrollRect.resolve(&world, vertical), Err(CanvasBindingError::Missing(SCROLL)));

    let document = capture_scene_document(&mut world, "Missing target");
    let replacement_id = scene_record_id(&world, replacement).unwrap();
    assert_ne!(replacement_id, SCROLL);
    let ron = scratch.path("missing.mscene.ron");
    let bin = scratch.path("missing.mscene.bin");
    save_scene_ron(&ron, &document).unwrap();
    save_scene_bin(&bin, &document).unwrap();
    for reopened in [load_scene_ron(&ron).unwrap(), load_scene_bin(&bin).unwrap()] {
        assert_saved_bar(&reopened.entities, HORIZONTAL, ScrollbarAxis::Horizontal, Saved::Missing(SCROLL));
        assert_saved_bar(&reopened.entities, VERTICAL, ScrollbarAxis::Vertical, Saved::Missing(SCROLL));
        let mut reopened_world = World::new();
        let map = restore(&mut reopened_world, &reopened);
        let owner = map[&VERTICAL];
        let same_name = map[&replacement_id];
        assert_eq!(reopened_world.get::<SceneName>(same_name).unwrap().0, "ScrollRect");
        assert_eq!(ScrollbarScrollRect.resolve(&reopened_world, owner), Err(CanvasBindingError::Missing(SCROLL)));
        apply(
            &mut TransactionLog::default(),
            &mut reopened_world,
            SceneOp::BindCanvasControl { owner: Existing(owner), slot: ScrollbarScrollRect, target: Some(Existing(same_name)) },
        );
        assert_live_bar(&reopened_world, owner, map[&(VERTICAL + 1)], ScrollbarAxis::Vertical, Some(same_name));
    }

    log.undo(&mut world).unwrap();
    let restored = ScrollbarScrollRect.resolve(&world, vertical).unwrap();
    assert_ne!(restored, scroll);
    assert_ne!(restored, replacement);
    assert_eq!(scene_record_id(&world, restored), Some(SCROLL));
    assert_eq!(ScrollbarScrollRect.resolve(&world, horizontal), Ok(restored));
    assert_scroll(&world, restored, ids[&VIEWPORT], ids[&CONTENT], [0.2, 0.5]);
    log.redo(&mut world).unwrap();
    assert!(world.get_entity(restored).is_err());
    assert!(world.get_entity(replacement).is_ok());
    for owner in [horizontal, vertical] {
        assert_eq!(ScrollbarScrollRect.binding(&world, owner), Some(Live::Missing(SCROLL)));
    }
}

#[test]
fn sb05_subtree_copy_remaps_internal_handles_and_preserves_only_same_scene_external_targets() {
    let (mut source, ids) = fixture_world();
    let canvas = ids[&CANVAS];
    let scroll = ids[&SCROLL];
    let bar = ids[&VERTICAL];
    let handle = ids[&(VERTICAL + 1)];
    let mut log = TransactionLog::default();

    let whole = capture_scene_subtree(&mut source, canvas).unwrap();
    let copied = apply(&mut log, &mut source, SceneOp::PasteSubtree { subtree: Box::new(whole), parent: None, root_offset: [0.0; 3] });
    let by_name = |name| copied.iter().copied().find(|&entity| source.get::<SceneName>(entity).unwrap().0 == name).unwrap();
    let cloned_target = by_name("ScrollRect");
    let cloned_handle = by_name("Vertical Handle");
    assert_ne!(cloned_target, scroll);
    assert_ne!(cloned_handle, handle);
    assert_live_bar(&source, by_name("Vertical Scrollbar"), cloned_handle, ScrollbarAxis::Vertical, Some(cloned_target));

    let subtree = capture_scene_subtree(&mut source, bar).unwrap();
    let paste = |parent| SceneOp::PasteSubtree { subtree: Box::new(subtree.clone()), parent: Some(parent), root_offset: [0.0; 3] };
    let same = apply(&mut log, &mut source, paste(canvas));
    assert_ne!(same[1], handle);
    assert_live_bar(&source, same[0], same[1], ScrollbarAxis::Vertical, Some(scroll));

    // This destination has a real ScrollRect with the same name and document ID.
    let (mut destination, other_ids) = fixture_world();
    assert_eq!(scene_record_id(&destination, other_ids[&SCROLL]), Some(SCROLL));
    let cross = apply(&mut TransactionLog::default(), &mut destination, paste(other_ids[&CANVAS]));
    assert_eq!(ScrollbarHandle.resolve(&destination, cross[0]), Ok(cross[1]));
    assert_eq!(ScrollbarScrollRect.binding(&destination, cross[0]), Some(Live::Missing(SCROLL)));
    assert_eq!(ScrollbarScrollRect.resolve(&destination, cross[0]), Err(CanvasBindingError::Missing(SCROLL)));
}
