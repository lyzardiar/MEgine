use super::*;
use crate::{CameraTargetTexture, CanvasComponentEdit, SceneOp, TransactionBatch, TransactionLog,
    prefab_diff::{read_prefab_field, track_prefab_edits, write_prefab_field}};
use me_asset::{AssetMeta, ImporterKind, RenderTextureRef};
use std::{collections::HashMap, fs};

const DESCRIPTOR: &str = "assets/View.rendertexture.ron";
const SCENE: &str = "assets/Main.mscene.ron";

#[test]
fn render_texture_transactions_prefab_and_archive_keep_sprite_independent() {
    let mut world = World::new();
    let mut records = restore_scene_snapshot(&mut world, &decode_scene_ron(include_str!("../../../me-scene/src/format/fixtures/render_texture_v57.ron")).unwrap());
    let entity = records.remove(&1).unwrap();
    let sprite = world.get::<UiImage>(entity).unwrap().clone();
    let binding = RenderTextureRef { guid: None, path: DESCRIPTOR.into() };
    let camera = CameraTargetTexture { target_guid: None, target_path: DESCRIPTOR.into() };

    let make_batch = |ops: Vec<CanvasComponentEdit>| TransactionBatch {
        label: "Edit render texture".into(),
        ops: ops.into_iter().map(|component| SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(component) }).collect(),
    };
    let mut log = TransactionLog::default();
    let change = || make_batch(vec![CanvasComponentEdit::CameraTargetTexture(Some(camera.clone())), CanvasComponentEdit::ImageRenderTexture(binding.clone())]);
    let mut rejected = change();
    rejected.ops.extend(make_batch(vec![CanvasComponentEdit::ImageRenderTexture(RenderTextureRef { guid: None, path: "../outside.rendertexture.ron".into() })]).ops);
    assert!(log.apply(&mut world, rejected).is_err());
    assert_eq!(log.undo_len(), 0);
    assert!(world.get::<CameraTargetTexture>(entity).is_none());
    assert_eq!(world.get::<UiImage>(entity), Some(&sprite));
    let before = capture_entity_record(&mut world, entity).unwrap();

    log.apply(&mut world, change()).unwrap();
    log.apply(&mut world, change()).unwrap();
    assert_eq!(log.undo_len(), 1);
    let after = capture_entity_record(&mut world, entity).unwrap();
    let mut linked = before.clone();
    linked.prefab_link = Some(crate::SerializedPrefabLink {
        source: Default::default(), instance_root_id: before.stable_id, source_entity_id: before.stable_id, overridden_fields: Default::default(),
    });
    let edits = track_prefab_edits(&linked, &after, Some(&before), &HashMap::new()).unwrap();
    assert_eq!(edits.overridden_fields.into_iter().collect::<Vec<_>>(), ["camera_target_texture", "ui_image.render_texture"]);

    let mut target = before.clone();
    for field in ["camera_target_texture", "camera_target_texture.target", "ui_image.render_texture"] {
        let field = field.parse().unwrap();
        let value = read_prefab_field(&after, &field).unwrap().unwrap();
        write_prefab_field(&mut target, &field, Some(&value)).unwrap();
    }
    assert_eq!(target, after);
    let snapshot = capture_scene_snapshot(&mut world, "Current");
    assert_eq!(binary::decode_scene_bin(&binary::encode_scene_bin(&snapshot).unwrap()).unwrap().entities[0].camera_target_texture, Some(camera.clone()));
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Copy".into(), entities: vec![after] };
    let mut copy = World::new();
    let copied = instantiate_prefab_with_map(&mut copy, &prefab, Vec3::ZERO, &[]);
    let copied = *copied.values().next().unwrap();
    assert_eq!(copy.get::<CameraTargetTexture>(copied), Some(&camera));
    assert_eq!(copy.get::<UiImage>(copied).unwrap().render_texture(), binding);

    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiImage>(entity), Some(&sprite));
    log.redo(&mut world).unwrap();
    log.apply(&mut world, make_batch(vec![CanvasComponentEdit::ImageRenderTexture(RenderTextureRef::default()),
        CanvasComponentEdit::CameraTargetTexture(Some(CameraTargetTexture::default()))])).unwrap();
    assert_eq!(world.get::<UiImage>(entity), Some(&sprite));
    assert!(world.get::<CameraTargetTexture>(entity).unwrap().target().is_unbound());
}

#[test]
fn render_texture_explicit_scene_save_refreshes_moved_hint() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_b42ec80f");
    fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base).unwrap();
    let root = stage.path();
    fs::create_dir_all(root.join("assets")).unwrap();
    let path = root.join(DESCRIPTOR);
    let meta = AssetMeta::for_path(DESCRIPTOR, ImporterKind::RenderTexture);
    fs::write(&path, "(schema_version:1,name:\"Monitor\",width:16,height:32)").unwrap();
    meta.write(&path).unwrap();
    let mut scene = decode_scene_ron(include_str!("../../../me-scene/src/format/fixtures/render_texture_v57.ron")).unwrap();
    scene.entities[0].ui_image.as_mut().unwrap().render_texture_path = DESCRIPTOR.into();
    let scene_path = root.join(SCENE);
    fs::write(&scene_path, ron::to_string(&scene).unwrap()).unwrap();
    scene = load_scene_ron(&scene_path).unwrap();
    let reference = scene.entities[0].ui_image.as_ref().unwrap().render_texture();
    assert_eq!(reference.guid, Some(meta.guid));
    let moved_path = "assets/Moved.rendertexture.ron";
    let moved = root.join(moved_path);
    fs::rename(&path, &moved).unwrap();
    fs::rename(AssetMeta::sidecar_path(&path), AssetMeta::sidecar_path(&moved)).unwrap();

    save_scene_ron(&root.join(SCENE), &scene).unwrap();
    assert_eq!(scene.entities[0].ui_image.as_ref().unwrap().render_texture(), reference);
    let saved = load_scene_ron(&root.join(SCENE)).unwrap();
    let saved = saved.entities[0].ui_image.as_ref().unwrap().render_texture();
    assert_eq!((saved.guid, saved.path.as_str()), (Some(meta.guid), moved_path));
}
