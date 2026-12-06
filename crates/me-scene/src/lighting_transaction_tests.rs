use super::*;
use crate::{PrefabAsset, SCENE_SCHEMA_VERSION, SiblingIndex, capture_scene_snapshot, capture_scene_subtree, instantiate_prefab, restore_scene_snapshot};
use me_base::{AssetGuid, SpriteDrawMode};
use me_render::{Light2DKind, ShadowShape2D, SortingLayerMask2D, SpriteRenderer};

fn batch(label: &str, ops: Vec<SceneOp>) -> TransactionBatch { TransactionBatch { label: label.into(), ops } }

#[test]
fn lighting_batch_add_update_remove_and_mode_are_undoable() {
    let mut world = World::new();
    let entity = world.spawn(SpriteRenderer::default()).id();
    let entity_bits = entity.to_bits();
    let mut log = TransactionLog::default();
    let added = Light2D::default();
    let light = Light2D { outer_radius: 12.0, ..added.clone() };
    let caster = ShadowCaster2D { self_shadows: true, ..Default::default() };

    let edit = batch("Attach and edit", vec![
        SceneOp::AddLight2D { entity_bits, light: added },
        SceneOp::UpdateLight2D { entity_bits, light: light.clone() },
        SceneOp::AddShadowCaster2D { entity_bits, caster: caster.clone() },
        SceneOp::SetSpriteLightMode { entity_bits, light_mode: LightMode2D::Unlit },
    ]);
    let report = log.dry_run(&world, &edit);
    assert!(report.valid);
    assert_eq!((report.op_count, report.mutations, log.undo_len()), (4, 4, 0));
    assert!(world.get::<Light2D>(entity).is_none());
    assert!(world.get::<ShadowCaster2D>(entity).is_none());
    log.apply(&mut world, edit).unwrap();
    assert_eq!(log.undo_len(), 1);
    assert_eq!(world.get::<Light2D>(entity), Some(&light));
    assert_eq!(world.get::<ShadowCaster2D>(entity), Some(&caster));
    assert_eq!(world.get::<SpriteRenderer>(entity).unwrap().light_mode, LightMode2D::Unlit);
    log.undo(&mut world).unwrap();
    assert!(world.get::<Light2D>(entity).is_none());
    assert!(world.get::<ShadowCaster2D>(entity).is_none());
    assert_eq!(world.get::<SpriteRenderer>(entity).unwrap().light_mode, LightMode2D::Lit);
    log.redo(&mut world).unwrap();

    let remove = batch("Remove both", vec![SceneOp::RemoveLight2D { entity_bits }, SceneOp::RemoveShadowCaster2D { entity_bits }]);
    assert!(log.dry_run(&world, &remove).valid);
    log.apply(&mut world, remove).unwrap();
    assert!(world.get::<Light2D>(entity).is_none());
    assert!(world.get::<ShadowCaster2D>(entity).is_none());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<Light2D>(entity), Some(&light));
    assert_eq!(world.get::<ShadowCaster2D>(entity), Some(&caster));
    log.redo(&mut world).unwrap();
    assert!(world.get::<Light2D>(entity).is_none());
    assert!(world.get::<ShadowCaster2D>(entity).is_none());
}

#[test]
fn failed_lighting_batch_and_redo_roll_back_changes_and_history() {
    let mut world = World::new();
    let empty = world.spawn_empty().id();
    let sprite = world.spawn(SpriteRenderer::default()).id();
    let mut log = TransactionLog::default();
    let add = SceneOp::AddLight2D { entity_bits: empty.to_bits(), light: Light2D::default() };
    let set_mode = SceneOp::SetSpriteLightMode { entity_bits: sprite.to_bits(), light_mode: LightMode2D::Unlit };

    let bad = batch("Duplicate light", vec![set_mode.clone(), add.clone(), add.clone()]);
    assert!(!log.dry_run(&world, &bad).valid);
    assert!(matches!(log.apply(&mut world, bad), Err(TxError::DuplicateLightingComponent { .. })));
    assert_eq!(world.get::<SpriteRenderer>(sprite).unwrap().light_mode, LightMode2D::Lit);
    assert!(!world.entity(empty).contains::<Light2D>());
    assert!(!world.entity(empty).contains::<LocalTransform>());
    assert!(!world.entity(empty).contains::<WorldTransform>());
    assert_eq!((log.undo_len(), log.redo_len()), (0, 0));

    let create = batch("Attach with mode", vec![add, set_mode]);
    log.apply(&mut world, create).unwrap();
    log.undo(&mut world).unwrap();
    world.entity_mut(sprite).remove::<SpriteRenderer>();
    assert!(matches!(log.redo(&mut world), Err(TxError::MissingLightingComponent { .. })));
    assert!(!world.entity(empty).contains::<Light2D>());
    assert!(!world.entity(empty).contains::<LocalTransform>());
    assert!(!world.entity(empty).contains::<WorldTransform>());
    assert_eq!((log.undo_len(), log.redo_len()), (0, 1));

    let removed_then_edit = batch("Remove then edit", vec![
        SceneOp::Despawn { entity_bits: empty.to_bits() }, SceneOp::RemoveShadowCaster2D { entity_bits: empty.to_bits() },
    ]);
    assert!(!log.dry_run(&world, &removed_then_edit).valid);
    let install_then_edit = batch("Install Sprite then edit", vec![
        SceneOp::SetCanvasComponent { entity_bits: empty.to_bits(), component: Box::new(CanvasComponentEdit::Sprite(Some(SpriteRenderer::default()))) },
        SceneOp::SetSpriteLightMode { entity_bits: empty.to_bits(), light_mode: LightMode2D::Unlit },
    ]);
    assert!(log.dry_run(&world, &install_then_edit).valid);
    let mut failed_install = install_then_edit;
    failed_install.ops.push(SceneOp::RemoveShadowCaster2D { entity_bits: empty.to_bits() });
    assert!(log.apply(&mut world, failed_install).is_err());
    assert!(!world.entity(empty).contains::<SpriteRenderer>());
    assert!(!world.entity(empty).contains::<LocalTransform>());
    assert!(!world.entity(empty).contains::<WorldTransform>());
}

#[test]
fn lighting_drag_group_restores_prefab_copy_deleted_entity_and_play_snapshot() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let initial_light = Light2D { kind: Light2DKind::Global, color: [0.4, 0.55, 0.7], intensity: 0.8,
        target_sorting_layers: SortingLayerMask2D::Layers(vec!["Gameplay".into()]), ..Default::default() };
    let initial_caster = ShadowCaster2D { enabled: true, self_shadows: true,
        shape: ShadowShape2D::Polygon { vertices: vec![[0.0, 0.0], [3.0, 0.0], [0.0, 2.0]] },
        target_sorting_layers: SortingLayerMask2D::Layers(vec!["Foreground".into()]) };
    let sprite = SpriteRenderer { sprite_guid: Some(AssetGuid::from_hash(b"lit-sprite")), sprite_slice_id: 8,
        sprite_path: "assets/Lighting/Cover.png".into(), draw_mode: SpriteDrawMode::Sliced, ..Default::default() };
    let parent = world.spawn((SceneName("Parent".into()), LocalTransform::default())).id();
    let create = batch("Create lit subtree", vec![SceneOp::SpawnCanvas(vec![
        CanvasSpawn {
            name: "Lit".into(), parent: Some(CanvasSpawnParent::Existing(parent)), sibling_index: 2,
            components: vec![CanvasComponentEdit::Light2D(Some(initial_light.clone())), CanvasComponentEdit::ShadowCaster2D(Some(initial_caster.clone())),
                CanvasComponentEdit::Sprite(Some(sprite.clone()))], ..Default::default()
        },
        CanvasSpawn { name: "Child".into(), parent: Some(CanvasSpawnParent::Earlier(0)), ..Default::default() },
    ])]);
    let (_, created) = log.apply(&mut world, create).unwrap();
    let mut entity = created[0];
    let mut child = created[1];
    let mut parent = parent;
    let entity_bits = entity.to_bits();
    let light = Light2D { kind: Light2DKind::Point, inner_radius: 2.0, outer_radius: 7.0, height: 2.75, ..initial_light.clone() };
    let caster = ShadowCaster2D { shape: ShadowShape2D::Polygon { vertices: vec![[0.0, 0.0], [4.0, 0.0], [0.0, 2.5]] }, ..initial_caster.clone() };
    let scaled_sprite = SpriteRenderer { normal_scale: 1.75, ..sprite.clone() };
    let drag = batch("Commit lighting drag", vec![
        SceneOp::UpdateLight2D { entity_bits, light: light.clone() },
        SceneOp::UpdateShadowCaster2D { entity_bits, caster: caster.clone() },
        SceneOp::SetCanvasComponent { entity_bits, component: Box::new(CanvasComponentEdit::Sprite(Some(scaled_sprite.clone()))) },
        SceneOp::SetSpriteLightMode { entity_bits, light_mode: LightMode2D::Unlit },
    ]);
    assert!(log.dry_run(&world, &drag).valid);
    log.apply(&mut world, drag).unwrap();
    assert_eq!(log.undo_len(), 2);
    let unlit_sprite = SpriteRenderer { light_mode: LightMode2D::Unlit, ..scaled_sprite };
    let assert_edited = |world: &World, entity| {
        assert_eq!(world.get::<Light2D>(entity), Some(&light));
        assert_eq!(world.get::<ShadowCaster2D>(entity), Some(&caster));
        assert_eq!(world.get::<SpriteRenderer>(entity), Some(&unlit_sprite));
    };

    let snapshot = capture_scene_snapshot(&mut world, "Before play");
    let subtree = capture_scene_subtree(&mut world, entity).unwrap();
    let mut copy_log = TransactionLog::default();
    let (_, copied) = copy_log.apply(&mut world, batch("Paste", vec![
        SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: Some(parent), root_offset: [3.0, 0.0, 0.0] },
    ])).unwrap();
    assert_edited(&world, copied[0]);
    assert_eq!(world.get::<ParentEntity>(copied[1]).unwrap().0, copied[0]);
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Lighting".into(), entities: snapshot.entities.clone() };
    let prefab: PrefabAsset = ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap();
    let spawned = instantiate_prefab(&mut world, &prefab, Vec3::ZERO, &[]);
    assert_edited(&world, *spawned.iter().find(|&&e| world.get::<Light2D>(e).is_some()).unwrap());

    let mut play_light = world.get_mut::<Light2D>(entity).unwrap();
    play_light.enabled = false;
    play_light.height = 5.0;
    world.get_mut::<ShadowCaster2D>(entity).unwrap().shape = ShadowShape2D::SpriteBounds;
    let mut play_sprite = world.get_mut::<SpriteRenderer>(entity).unwrap();
    play_sprite.light_mode = LightMode2D::Lit;
    play_sprite.normal_scale = 0.25;
    let restored = restore_scene_snapshot(&mut world, &snapshot);
    log.rebind_scene_entities(&restored);
    entity = restored[&entity.to_bits()];
    child = restored[&child.to_bits()];
    parent = restored[&parent.to_bits()];
    assert_edited(&world, entity);
    assert_eq!(log.undo_len(), 2);

    log.apply(&mut world, batch("Delete", vec![SceneOp::Despawn { entity_bits: entity.to_bits() }])).unwrap();
    let (_, restored) = log.undo_with_restored(&mut world).unwrap();
    assert_eq!(restored.len(), 1);
    entity = restored[0];
    assert_edited(&world, entity);
    assert_eq!(world.get::<SiblingIndex>(entity), Some(&SiblingIndex(2)));
    assert_eq!(world.get::<ParentEntity>(entity).unwrap().0, parent);
    assert_eq!(world.get::<ParentEntity>(child).unwrap().0, entity);

    assert_eq!(log.undo(&mut world).unwrap(), "Commit lighting drag");
    assert_eq!(world.get::<Light2D>(entity), Some(&initial_light));
    assert_eq!(world.get::<ShadowCaster2D>(entity), Some(&initial_caster));
    assert_eq!(world.get::<SpriteRenderer>(entity), Some(&sprite));
    log.redo(&mut world).unwrap();
    assert_edited(&world, entity);
    log.redo(&mut world).unwrap();
    assert!(world.get_entity(entity).is_err());
}
