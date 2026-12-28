//! Regression coverage for the Canvas text link archive and transaction entry points.

use super::*;
use crate::{CanvasComponentEdit as Edit, SceneOp, TextLinkClickBinding, TransactionBatch, TransactionLog, scene_record_id};
use std::path::PathBuf;

const LEGACY_TEXT: &str = r#"<link="legacy">旧版字面量</link> <size=42>raw</size>"#;

fn scene_path(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!("me-scene-text-links-{}-{label}.mscene.ron", std::process::id()))
}

fn edit(log: &mut TransactionLog, world: &mut World, entity: Entity, edit: Edit) {
    log.apply(world, TransactionBatch { label: "Text links".into(), ops: vec![
        SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(edit) },
    ] }).unwrap();
}

#[test]
fn canvas_text_links_read_original_mscene33_with_font_mask_and_collision() {
    // Written by the original MSCENE33 encoder prior to the archive layout change.
    let bytes = include_bytes!("../../../me-scene/src/format/fixtures/canvas_text_links_v33.bin");
    assert_eq!(&bytes[..8], b"MSCENE33");
    let scene = binary::decode_scene_bin(bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert!(scene.entities.iter().all(|record| record.ui_text_links.is_none()));
    let row = &scene.entities[1];
    let text = row.ui_text.as_ref().unwrap();
    assert_eq!(text.text, LEGACY_TEXT);
    assert!(!text.rich_text);
    assert_eq!(text.font.as_ref().unwrap().path, "assets/fonts/primary.ttf");
    assert_eq!(text.fallback_fonts[0].path, "assets/fonts/fallback.ttf");
    assert_eq!(row.ui_mask.unwrap().alpha_cutoff, 1.25);
    let particle = row.particle_system_2d.as_ref().unwrap();
    assert!(particle.collision.enabled);
    assert_eq!(particle.collision.collides_with, 2);
    assert_eq!(binary::decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap(), scene);
}

#[test]
fn canvas_text_links_legacy_ron_stays_byte_identical_after_world_resave() {
    let path = scene_path("legacy");
    let mut world = World::new();
    world.spawn((LocalTransform::IDENTITY, UiText { text: LEGACY_TEXT.into(), ..Default::default() }));
    let authored = capture_scene_document(&mut world, "legacy text");
    let legacy = ron::ser::to_string_pretty(&authored, ron::ser::PrettyConfig::default()).unwrap()
        .replacen(&format!("schema_version: {SCENE_SCHEMA_VERSION}"), "schema_version: 33", 1);
    let legacy = format!("// Preserve author formatting and literal tags.\r\n{}\r\n", legacy.replace('\n', "\r\n"));
    assert!(!legacy.contains("rich_text") && !legacy.contains("ui_text_links"));
    let older = legacy.replacen("schema_version: 33", "schema_version: 19", 1);
    std::fs::write(&path, &older).unwrap();
    save_scene_ron(&path, &authored).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), older.as_bytes());
    std::fs::write(&path, &legacy).unwrap();

    let decoded = load_scene_ron(&path).unwrap();
    let id = decoded.entities[0].stable_id;
    let restored = restore_scene_snapshot(&mut world, &decoded)[&id];
    let text = world.get::<UiText>(restored).unwrap();
    assert_eq!(text.text, LEGACY_TEXT);
    assert!(!text.rich_text);
    assert!(world.get::<UiTextLinks>(restored).is_none());
    let captured = capture_scene_document(&mut world, "legacy text");
    assert!(prepare_scene_ron_save(&path, &captured).unwrap().is_none());
    save_scene_ron(&path, &captured).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), legacy.as_bytes());

    world.get_mut::<UiText>(restored).unwrap().rich_text = true;
    save_scene_ron(&path, &capture_scene_document(&mut world, "legacy text")).unwrap();
    assert!(load_scene_ron(&path).unwrap().entities[0].ui_text.as_ref().unwrap().rich_text);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn canvas_text_links_bindings_and_style_roundtrip_through_world_ron_and_bin() {
    let mut world = World::new();
    let path = scene_path("current");
    let bindings = [
        TextLinkClickBinding::None,
        TextLinkClickBinding::SetText { target_name: "Result".into(), template: "{linkId} {spanIndex} {clickCount}".into() },
        TextLinkClickBinding::ToggleEntityActive { target_name: "Panel".into() },
        TextLinkClickBinding::ScriptCallback { fn_name: "on_open".into() },
    ];
    let text = UiText { text: LEGACY_TEXT.into(), rich_text: true, ..Default::default() };
    let authored: Vec<_> = bindings.into_iter().map(|binding| {
        let links = UiTextLinks {
            interactable: false, underline: false, underline_thickness: 3.25, normal_color: [0.1, 0.2, 0.3, 0.4],
            hovered_color: [0.2, 0.4, 0.6, 0.8], pressed_color: [0.2, 0.3, 0.4, 0.5],
            disabled_color: [0.3, 0.4, 0.5, 0.6], on_link_click: binding,
        };
        (world.spawn((LocalTransform::IDENTITY, text.clone(), links.clone())).id(), links)
    }).collect();
    let scene = capture_scene_document(&mut world, "links");
    let authored: Vec<_> = authored.into_iter().map(|(entity, links)| (scene_record_id(&world, entity).unwrap(), links)).collect();
    let bytes = encode_scene_bin(&scene).unwrap();
    assert_eq!(&bytes[..8], SCENE_BIN_MAGIC);
    save_scene_ron(&path, &scene).unwrap();
    for decoded in [binary::decode_scene_bin(&bytes).unwrap(), load_scene_ron(&path).unwrap()] {
        assert_eq!(decoded, scene);
        let map = restore_scene_snapshot(&mut world, &decoded);
        for (id, links) in &authored {
            assert_eq!(world.get::<UiTextLinks>(map[id]), Some(links));
            assert_eq!(world.get::<UiText>(map[id]), Some(&text));
        }
        assert_eq!(capture_scene_document(&mut world, "links"), scene);
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn canvas_text_links_undo_redo_preserves_authored_and_implicit_dependencies() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let entity = world.spawn(LocalTransform::IDENTITY).id();
    let links = UiTextLinks::default();
    assert_eq!(ron::from_str::<UiTextLinks>("()").unwrap(), links);

    edit(&mut log, &mut world, entity, Edit::TextLinks(Some(links.clone())));
    assert_eq!(world.get::<UiTextLinks>(entity), Some(&links));
    assert_eq!(world.get::<UiText>(entity), Some(&UiText::default()));
    assert!(world.get::<RectTransform>(entity).is_some());
    log.undo(&mut world).unwrap();
    assert!(world.get::<UiTextLinks>(entity).is_none());
    assert!(world.get::<UiText>(entity).is_none());
    assert!(world.get::<RectTransform>(entity).is_none());
    log.redo(&mut world).unwrap();

    let text = UiText { text: LEGACY_TEXT.into(), rich_text: true, ..Default::default() };
    edit(&mut log, &mut world, entity, Edit::Text(Some(text.clone())));
    let rect = *world.get::<RectTransform>(entity).unwrap();
    edit(&mut log, &mut world, entity, Edit::TextLinks(None));
    assert!(world.get::<UiTextLinks>(entity).is_none());
    assert_eq!(world.get::<UiText>(entity), Some(&text));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiTextLinks>(entity), Some(&links));
    assert_eq!(world.get::<UiText>(entity), Some(&text));
    assert_eq!(world.get::<RectTransform>(entity), Some(&rect));
    log.redo(&mut world).unwrap();
    assert!(world.get::<UiTextLinks>(entity).is_none());
    assert_eq!(world.get::<UiText>(entity), Some(&text));
}
