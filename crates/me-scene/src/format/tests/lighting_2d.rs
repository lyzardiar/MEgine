use super::super::*;
use crate::transaction::{CanvasComponentEdit as Edit, CanvasSpawn, CanvasSpawnParent, SceneOp, TransactionBatch, TransactionLog};
use me_base::AssetGuid;
use me_render::{Light2DKind, LightMode2D, ShadowShape2D, SortingLayerMask2D};

const AUTHORED_RON: &str = r#"(
    schema_version: 6, name: "Authored 2D lights",
    entities: [
        (stable_id: 1, name: "Ambient", tag: "", parent_id: None,
         translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
         light_2d: Some((kind: Global, intensity: 0.25, target_sorting_layers: Layers(["Background", "Gameplay"])))),
        (stable_id: 2, name: "Wall", tag: "", parent_id: Some(1), sibling_index: 3,
         translation: (-1.5, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
         sprite: Some((light_mode: Unlit)),
         shadow_caster_2d: Some((shape: Rect(size: (1.0, 2.0), offset: (0.0, 0.0))))),
        (stable_id: 3, name: "Invalid torch", tag: "", parent_id: None,
         translation: (-4.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
         sprite: Some(()),
         light_2d: Some((inner_radius: 8.0, outer_radius: 5.0, target_sorting_layers: Layers(["Gmaeplay"])))),
    ],
)"#;

#[test]
fn roundtrips_author_data_and_keeps_invalid_edits_repairable() {
    use ShadowShape2D::*;
    let mut scene = ron::from_str::<SceneAsset>(AUTHORED_RON).unwrap();
    let ambient = scene.entities[0].light_2d.as_ref().unwrap();
    assert!(ambient.is_active(true));
    assert_eq!((ambient.kind, ambient.inner_radius, ambient.shadows_enabled), (Light2DKind::Global, 0.5, true));
    let torch = scene.entities[2].light_2d.as_ref().unwrap();
    assert!(!torch.is_active(true));
    assert_eq!(torch.target_sorting_layers.bits(), 0);
    assert!(scene.entities[2].sprite.as_ref().unwrap().light_mode.is_lit());
    let caster = scene.entities[1].shadow_caster_2d.as_ref().unwrap();
    assert_eq!(caster.shape, Rect { size: [1.0, 2.0], offset: [0.0, 0.0] });
    assert!(caster.enabled && !caster.self_shadows);

    let guid = AssetGuid::from_bytes([7; 16]);
    scene.entities[1].sprite.as_mut().unwrap().sprite_guid = Some(guid);
    for (index, shape) in [SpriteBounds, Polygon { vertices: vec![[0.0, 0.0], [2.0, 0.0], [1.0, 1.0]] }, TilemapSolidCells].into_iter().enumerate() {
        let mut record = scene.entities[1].clone();
        record.stable_id = 4 + index as u64;
        record.light_2d = None;
        record.shadow_caster_2d = Some(ShadowCaster2D { shape, self_shadows: true, target_sorting_layers: SortingLayerMask2D::Layers(Vec::new()), ..Default::default() });
        scene.entities.push(record);
    }
    let mut world = World::new();
    let entities = restore_scene_snapshot(&mut world, &scene);
    assert_eq!(world.get::<SpriteRenderer>(entities[&2]).unwrap().sprite_guid, Some(guid));
    assert_eq!(world.get::<ParentEntity>(entities[&2]), Some(&ParentEntity(entities[&1])));
    assert_eq!(world.get::<Light2D>(entities[&3]), scene.entities[2].light_2d.as_ref());

    let root = std::env::temp_dir().join(format!("mengine-lighting-roundtrip-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let ron_path = root.join("Scene.mscene.ron");
    let bin_path = root.join("Scene.mscene.bin");
    let meta_path = me_asset::AssetMeta::sidecar_path(&ron_path);
    let meta = me_asset::AssetMeta::for_path("Scene.mscene.ron", me_asset::ImporterKind::Scene);
    let meta_bytes = ron::to_string(&meta).unwrap();
    std::fs::write(&meta_path, &meta_bytes).unwrap();
    save_scene_ron(&ron_path, &scene).unwrap();
    assert_eq!(load_scene_ron(&ron_path).unwrap(), scene);
    let mask = &mut scene.entities[0].light_2d.as_mut().unwrap().target_sorting_layers;
    *mask = SortingLayerMask2D::Layers(["Gameplay", "Gmaeplay", "Background", "Gameplay"].map(str::to_owned).into());
    save_scene_ron(&ron_path, &scene).unwrap();
    save_scene_bin(&bin_path, &scene).unwrap();
    assert!(std::fs::read(&bin_path).unwrap().starts_with(b"MSCENE06"));
    assert_eq!(load_scene_bin(&bin_path).unwrap(), scene);
    let mask = &mut scene.entities[0].light_2d.as_mut().unwrap().target_sorting_layers;
    *mask = mask.canonicalized();
    let text = std::fs::read_to_string(&ron_path).unwrap();
    assert_eq!(text.matches("light_mode").count(), 4);
    assert_eq!(text.matches("light_2d:").count(), 2);
    assert_eq!(text.matches("shadow_caster_2d:").count(), 4);
    assert_eq!(load_scene_ron(&ron_path).unwrap(), scene);
    assert_eq!(std::fs::read_to_string(meta_path).unwrap(), meta_bytes);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn restores_light_fields_after_transactions_deletion_and_play_snapshot() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let parent = world.spawn(LocalTransform::IDENTITY).id();
    let light = Light2D { inner_radius: 2.0, outer_radius: 6.0, ..Default::default() };
    let caster = ShadowCaster2D {
        shape: ShadowShape2D::Polygon { vertices: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]] },
        target_sorting_layers: SortingLayerMask2D::Layers(vec!["Gameplay".into()]), ..Default::default()
    };
    let sprite = SpriteRenderer { light_mode: LightMode2D::Unlit, ..Default::default() };
    let create = CanvasSpawn { name: "Torch and caster".into(), parent: Some(CanvasSpawnParent::Existing(parent)), sibling_index: 3,
        components: vec![Edit::Light2D(Some(light.clone())), Edit::ShadowCaster2D(Some(caster.clone())), Edit::Sprite(Some(sprite.clone()))], ..Default::default() };
    let batch = |label: &str, ops| TransactionBatch { label: label.into(), ops };
    let (_, created) = log.apply(&mut world, batch("Create", vec![SceneOp::SpawnCanvas(vec![create])])).unwrap();
    let entity = created[0];
    let child = world.spawn((ParentEntity(entity), LocalTransform::IDENTITY)).id();
    let edit = |entity: Entity, component| SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(component) };
    let global = Light2D { kind: Light2DKind::Global, ..light.clone() };
    let pair = vec![edit(entity, Edit::Light2D(Some(global.clone()))), edit(entity, Edit::ShadowCaster2D(None))];
    assert!(log.dry_run(&world, &batch("Edit", pair.clone())).valid);
    log.apply(&mut world, batch("Edit", pair)).unwrap();
    assert_eq!(log.undo_len(), 2);
    assert_eq!(world.get::<Light2D>(entity), Some(&global));
    assert!(world.get::<ShadowCaster2D>(entity).is_none());
    assert_eq!(log.undo(&mut world).unwrap(), "Edit");
    assert_eq!(world.get::<Light2D>(entity), Some(&light));
    assert_eq!(world.get::<ShadowCaster2D>(entity), Some(&caster));
    assert_eq!(log.redo(&mut world).unwrap(), "Edit");
    assert_eq!(world.get::<Light2D>(entity), Some(&global));
    assert!(world.get::<ShadowCaster2D>(entity).is_none());
    log.undo(&mut world).unwrap();

    let missing = world.spawn_empty().id();
    world.despawn(missing);
    let failing = vec![edit(entity, Edit::Light2D(None)), edit(missing, Edit::ShadowCaster2D(None))];
    assert!(!log.dry_run(&world, &batch("Fail", failing.clone())).valid);
    assert!(log.apply(&mut world, batch("Fail", failing)).is_err());
    assert_eq!(world.get::<Light2D>(entity), Some(&light));
    assert_eq!((log.undo_len(), log.redo_len()), (1, 1));

    log.apply(&mut world, batch("Delete", vec![SceneOp::Despawn { entity_bits: entity.to_bits() }])).unwrap();
    assert!(world.get_entity(entity).is_err());
    log.undo(&mut world).unwrap();
    let entity = world.get::<ParentEntity>(child).unwrap().0;
    assert_eq!(world.get::<ParentEntity>(entity), Some(&ParentEntity(parent)));
    assert_eq!(world.get::<SiblingIndex>(entity), Some(&SiblingIndex(3)));
    assert_eq!(world.get::<Light2D>(entity), Some(&light));
    assert_eq!(world.get::<ShadowCaster2D>(entity), Some(&caster));
    assert_eq!(world.get::<SpriteRenderer>(entity), Some(&sprite));

    let snapshot = capture_scene_snapshot(&mut world, "Before Play");
    world.get_mut::<Light2D>(entity).unwrap().intensity = 0.0;
    world.get_mut::<ShadowCaster2D>(entity).unwrap().self_shadows = true;
    world.get_mut::<SpriteRenderer>(entity).unwrap().light_mode = LightMode2D::Lit;
    let ids = restore_scene_snapshot(&mut world, &snapshot);
    log.rebind_scene_entities(&ids);
    let entity = ids[&entity.to_bits()];
    assert_eq!(world.get::<Light2D>(entity), Some(&light));
    assert_eq!(world.get::<ShadowCaster2D>(entity), Some(&caster));
    assert_eq!(world.get::<SpriteRenderer>(entity), Some(&sprite));
    assert_eq!((log.undo_len(), log.redo_len()), (1, 1));
    assert_eq!(log.redo(&mut world).unwrap(), "Delete");
    assert!(world.get_entity(entity).is_err());
}
