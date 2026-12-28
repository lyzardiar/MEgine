use super::*;
use crate::{CanvasComponentEdit, SceneOp, TransactionBatch, TransactionLog, capture_scene_subtree, transaction::NOOP_TRANSACTION_ID};
use me_base::{AssetGuid, FontAssetRef, MAX_FALLBACK_FONTS};
use std::{fs, path::PathBuf};

struct Scratch(PathBuf);

impl Scratch {
    fn new(case: &str) -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        let path = root.join(format!("canvas-font-{case}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self, name: &str) -> PathBuf { self.0.join(name) }
}

impl Drop for Scratch {
    fn drop(&mut self) { fs::remove_dir_all(&self.0).unwrap(); }
}

fn reference(guid: Option<AssetGuid>, path: &str) -> FontAssetRef {
    FontAssetRef { guid, path: path.into() }
}

fn authored_text() -> UiText {
    let guid = AssetGuid::from_bytes([4; 16]);
    UiText {
        text: "Author label".into(),
        font: Some(reference(Some(guid), "assets/moved/primary.ttf")),
        fallback_fonts: vec![
            reference(None, "assets/fonts/legible.otf"),
            reference(Some(guid), "assets/missing/old-primary.ttf"),
            reference(Some(AssetGuid::from_bytes([5; 16])), ""),
        ],
        ..UiText::default()
    }
}

fn edit_text(text: UiText, entity: Entity) -> TransactionBatch {
    TransactionBatch {
        label: "Edit Text".into(),
        ops: vec![SceneOp::SetCanvasComponent {
            entity_bits: entity.to_bits(),
            component: Box::new(CanvasComponentEdit::Text(Some(text))),
        }],
    }
}

#[test]
fn legacy_canvas_font_archives_keep_witnesses_and_reads_are_clean() {
    use me_render::{CameraProjection, SceneEntityBinding};
    use me_vfx::ParticleFlipbookMode2D;
    use crate::{UiTextAlignH, UiTextAlignV};

    let scratch = Scratch::new("legacy");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/src/format/fixtures");
    for (version, name) in [(22, "camera_follow_v22"), (23, "camera_follow_v23"), (24, "canvas_font_v24")] {
        let archive = fs::read(fixtures.join(format!("{name}.bin"))).unwrap();
        let text = fs::read(fixtures.join(format!("{name}.ron"))).unwrap();
        assert!(archive.starts_with(format!("MSCENE{version}").as_bytes()));
        let bin = scratch.path("old.mscene.bin");
        let ron = scratch.path("old.mscene.ron");
        fs::write(&bin, &archive).unwrap();
        fs::write(&ron, &text).unwrap();
        let before_modified = [fs::metadata(&bin).unwrap().modified().unwrap(), fs::metadata(&ron).unwrap().modified().unwrap()];

        let scene = load_scene_bin(&bin).unwrap();
        assert_eq!(scene, load_scene_ron(&ron).unwrap());
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        let mut world = World::new();
        let map = try_restore_scene_snapshot(&mut world, &scene).unwrap();
        for text in scene.entities.iter().filter_map(|record| record.ui_text.as_ref()) {
            assert!(text.font.is_none());
            assert!(text.fallback_fonts.is_empty());
        }
        match version {
            22 => assert_eq!(world.get::<crate::CanvasGroup>(map[&11]).unwrap().alpha, 0.625),
            23 => {
                let particle = scene.entities.iter().find(|entity| entity.stable_id == 17).unwrap().particle_system_2d.as_ref().unwrap();
                assert_eq!(particle.flipbook.frames.len(), 2);
                assert_eq!(particle.flipbook.mode, ParticleFlipbookMode2D::FixedFps { fps: 24.0 });
            }
            24 => {
                let camera = world.get::<Camera3D>(map[&10]).unwrap();
                assert_eq!((camera.projection, camera.orthographic_size), (CameraProjection::Orthographic, 7.25));
                let follow = scene.entities.iter().find(|entity| entity.stable_id == 10).unwrap().camera_follow_2d.as_ref().unwrap();
                assert_eq!((follow.target, follow.offset), (SceneEntityBinding::Entity(23), [1.25, -2.5]));
                let label = world.get::<UiText>(map[&23]).unwrap();
                assert_eq!((label.text.as_str(), label.font_size, label.line_height_scale), ("Legacy Canvas label", 17.0, 1.25));
                assert_eq!((label.h_align, label.v_align), (UiTextAlignH::Center, UiTextAlignV::Bottom));
                assert_eq!(label.color, [0.125, 0.25, 0.5, 1.0]);
                assert!(!label.wrap && label.raycast_target && label.font.is_none() && label.fallback_fonts.is_empty());
            }
            _ => unreachable!(),
        }
        assert_eq!(fs::read(&bin).unwrap(), archive);
        assert_eq!(fs::read(&ron).unwrap(), text);
        assert_eq!([fs::metadata(&bin).unwrap().modified().unwrap(), fs::metadata(&ron).unwrap().modified().unwrap()], before_modified);
        assert!(!scratch.path("ProjectSettings/FontSettings.ron").exists());
        assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 2);
        let serialized = ron::to_string(&scene).unwrap();
        assert!(!serialized.contains("font:") && !serialized.contains("fallback_fonts:"));
    }
}

#[test]
fn canvas_fonts_round_trip_scene_prefab_and_cross_world_paste() {
    let mut world = World::new();
    let text = authored_text();
    let root = world.spawn((LocalTransform::IDENTITY, text.clone())).id();
    let plain = world.spawn((LocalTransform::IDENTITY, UiText::default())).id();
    let doc = capture_scene_document(&mut world, "Fonts");
    let id = record_id(&world, root);
    let plain_id = record_id(&world, plain);
    let scratch = Scratch::new("round-trip");
    let ron = scratch.path("new.mscene.ron");
    let bin = scratch.path("new.mscene.bin");
    save_scene_ron(&ron, &doc).unwrap();
    save_scene_bin(&bin, &doc).unwrap();
    assert!(fs::read(&bin).unwrap().starts_with(SCENE_BIN_MAGIC));
    let output = fs::read_to_string(&ron).unwrap();
    assert_eq!(output.matches("font:").count(), 1);
    assert_eq!(output.matches("fallback_fonts:").count(), 1);
    for scene in [load_scene_ron(&ron).unwrap(), load_scene_bin(&bin).unwrap()] {
        let mut reopened = World::new();
        let map = try_restore_scene_snapshot(&mut reopened, &scene).unwrap();
        assert_eq!(reopened.get::<UiText>(map[&id]), Some(&text));
        assert_eq!(reopened.get::<UiText>(map[&plain_id]), Some(&UiText::default()));
    }

    let prefab = PrefabAsset { schema_version: doc.schema_version, name: doc.name, entities: doc.entities };
    let prefab: PrefabAsset = ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap();
    assert_eq!(prefab.entities.iter().find(|record| record.stable_id == id).unwrap().ui_text.as_ref(), Some(&text));
    let mut target = World::new();
    let instances = instantiate_prefab_with_map(&mut target, &prefab, Vec3::ZERO, &[]);
    assert_eq!(target.get::<UiText>(instances[&id]), Some(&text));

    let subtree = capture_scene_subtree(&mut world, root).unwrap();
    let mut log = TransactionLog::default();
    let pasted = TransactionBatch {
        label: "Paste".into(),
        ops: vec![SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [0.0; 3] }],
    };
    let (_, entities) = log.apply(&mut target, pasted).unwrap();
    assert_eq!(target.get::<UiText>(entities[0]), Some(&text));
}

#[test]
fn canvas_font_inputs_normalize_empty_zero_slashes_and_truncate_in_order() {
    let mut raw = authored_text();
    raw.font = Some(reference(Some(AssetGuid::ZERO), ""));
    raw.fallback_fonts = (0..MAX_FALLBACK_FONTS + 3)
        .map(|index| reference(Some(AssetGuid::ZERO), &format!("assets\\fonts\\{index}.ttf"))).collect();
    raw.fallback_fonts[1].path.clear();

    let mut expected = raw.clone();
    expected.font = None;
    expected.fallback_fonts.truncate(MAX_FALLBACK_FONTS);
    for entry in &mut expected.fallback_fonts {
        entry.guid = None;
        entry.path = entry.path.replace('\\', "/");
    }

    let mut world = World::new();
    let entity = world.spawn((LocalTransform::IDENTITY, UiText::default())).id();
    let mut doc = capture_scene_document(&mut world, "Normalize fonts");
    doc.entities[0].ui_text = Some(raw.clone());
    let scratch = Scratch::new("normalize");
    let ron = scratch.path("authored.mscene.ron");
    let bin = scratch.path("authored.mscene.bin");
    fs::write(&ron, ron::to_string(&doc).unwrap()).unwrap();
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&doc).unwrap();
    fs::write(&bin, [SCENE_BIN_MAGIC.as_slice(), &bytes].concat()).unwrap();
    for loaded in [load_scene_ron(&ron).unwrap(), load_scene_bin(&bin).unwrap()] {
        assert_eq!(loaded.entities[0].ui_text.as_ref(), Some(&expected));
    }
    save_scene_ron(&ron, &doc).unwrap();
    save_scene_bin(&bin, &doc).unwrap();
    assert!(!fs::read_to_string(&ron).unwrap().contains("font:"));
    for loaded in [load_scene_ron(&ron).unwrap(), load_scene_bin(&bin).unwrap()] {
        assert_eq!(loaded.entities[0].ui_text.as_ref(), Some(&expected));
    }

    let prefab = PrefabAsset { schema_version: doc.schema_version, name: doc.name, entities: doc.entities };
    let prefab_ron: PrefabAsset = ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap();
    assert_eq!(prefab_ron.entities[0].ui_text.as_ref(), Some(&expected));
    for prefab in [&prefab, &prefab_ron] {
        let spawned = instantiate_prefab(&mut world, prefab, Vec3::ZERO, &[]);
        assert_eq!(world.get::<UiText>(spawned[0]), Some(&expected));
    }

    let mut log = TransactionLog::default();
    log.apply(&mut world, edit_text(raw, entity)).unwrap();
    assert_eq!(world.get::<UiText>(entity), Some(&expected));
    let primary: UiText = ron::from_str(r#"(font: Some((path: "assets\\fonts\\primary.ttf")))"#).unwrap();
    assert_eq!(primary.font, Some(reference(None, "assets/fonts/primary.ttf")));
}

#[test]
fn canvas_font_text_edit_is_atomic_noop_preserves_redo_and_stop_restores_history() {
    let mut world = World::new();
    let author = authored_text();
    let entity = world.spawn((LocalTransform::IDENTITY, author.clone())).id();
    let mut reordered = author.clone();
    reordered.fallback_fonts.swap(0, 1);

    let mut log = TransactionLog::default();
    assert_ne!(log.apply(&mut world, edit_text(reordered.clone(), entity)).unwrap().0, NOOP_TRANSACTION_ID);
    assert_eq!(world.get::<UiText>(entity), Some(&reordered));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiText>(entity), Some(&author));

    let mut equivalent = author.clone();
    equivalent.fallback_fonts[0].path = "assets\\fonts\\legible.otf".into();
    assert_eq!(log.apply(&mut world, edit_text(equivalent, entity)).unwrap().0, NOOP_TRANSACTION_ID);
    assert_eq!((log.undo_len(), log.redo_len()), (0, 1));

    let edit_snapshot = capture_scene_snapshot(&mut world, "Before Play");
    world.get_mut::<UiText>(entity).unwrap().font = None;
    world.get_mut::<UiText>(entity).unwrap().fallback_fonts.clear();
    let map = try_restore_scene_snapshot(&mut world, &edit_snapshot).unwrap();
    log.rebind_scene_entities(&map);
    let restored = map[&entity.to_bits()];
    assert_eq!(world.get::<UiText>(restored), Some(&author));
    assert_eq!((log.undo_len(), log.redo_len()), (0, 1));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<UiText>(restored), Some(&reordered));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiText>(restored), Some(&author));

    let mut broken_batch = edit_text(reordered, restored);
    broken_batch.ops.push(SceneOp::SetCanvasComponent {
        entity_bits: entity.to_bits(),
        component: Box::new(CanvasComponentEdit::Text(None)),
    });
    assert_ne!(restored, entity);
    assert!(log.apply(&mut world, broken_batch).is_err());
    assert_eq!(world.get::<UiText>(restored), Some(&author));
    assert_eq!((log.undo_len(), log.redo_len()), (0, 1));
}
