use super::*;
use crate::{MeshTextureRef, MeshTextureRefs, skinning_3d::{StaticMesh3D, UNRESOLVED_MESH}};

fn source(path: &str) -> MeshTextureRef {
    MeshTextureRef { guid: None, path: format!("assets/{path}.png") }
}

fn edit(entity: Entity, component: CanvasComponentEdit) -> SceneOp {
    SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(component) }
}

fn batch(ops: Vec<SceneOp>) -> TransactionBatch {
    TransactionBatch { label: "Mesh texture authoring".into(), ops }
}

fn mesh(world: &World, entity: Entity) -> MeshRenderer {
    *world.get::<MeshRenderer>(entity).unwrap()
}

#[test]
fn mesh_texture_slot_undo_keeps_the_other_slot_and_skips_gpu_rebinding() {
    let mut world = World::new();
    let mut log = TransactionLog::new(32);
    let base = source("base");
    let replacement = source("replacement");
    let normal = source("normal");
    let live_normal = source("live-normal");
    let entity = world.spawn((
        MeshRenderer { albedo_tex: 5, normal_tex: 8, ..Default::default() },
        MeshTextureRefs { base: Some(base.clone()), normal: Some(normal), ..Default::default() },
    )).id();
    let set_base = |layer, source| batch(vec![edit(entity, CanvasComponentEdit::MeshTexture {
        normal: false, layer, source: Some(source),
    })]);

    // Equal layers can point to different authored assets.
    assert_ne!(log.apply(&mut world, set_base(5, replacement.clone())).unwrap().0, NOOP_TRANSACTION_ID);
    assert_eq!(world.get::<MeshTextureRefs>(entity).unwrap().base, Some(replacement.clone()));
    assert_eq!(log.apply(&mut world, set_base(19, replacement.clone())).unwrap().0, NOOP_TRANSACTION_ID);
    assert_eq!(mesh(&world, entity).albedo_tex, 5);
    assert_eq!(log.undo_len(), 1);

    world.get_mut::<MeshTextureRefs>(entity).unwrap().normal = Some(live_normal.clone());
    world.get_mut::<MeshRenderer>(entity).unwrap().normal_tex = 27;
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<MeshTextureRefs>(entity), Some(&MeshTextureRefs {
        base: Some(base), normal: Some(live_normal.clone()), ..Default::default()
    }));
    assert_eq!((mesh(&world, entity).albedo_tex, mesh(&world, entity).normal_tex), (5, 27));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<MeshTextureRefs>(entity), Some(&MeshTextureRefs {
        base: Some(replacement), normal: Some(live_normal), ..Default::default()
    }));
    assert_eq!((mesh(&world, entity).albedo_tex, mesh(&world, entity).normal_tex), (5, 27));
}

#[test]
fn numeric_mesh_maps_clear_only_their_own_identity_even_when_the_layer_matches() {
    let mut world = World::new();
    let mut log = TransactionLog::new(32);
    let refs = MeshTextureRefs { base: Some(source("base")), normal: Some(source("normal")), ..Default::default() };
    let renderer = MeshRenderer { albedo_tex: 5, normal_tex: 8, ..Default::default() };
    let entity = world.spawn((renderer, refs.clone())).id();
    let numeric = |field| edit(entity, CanvasComponentEdit::MeshMaterial(field));

    log.apply(&mut world, batch(vec![numeric(MeshMaterialField::BaseMap(5))])).unwrap();
    assert_eq!(world.get::<MeshTextureRefs>(entity).unwrap().base, None);
    assert_eq!(world.get::<MeshTextureRefs>(entity).unwrap().normal, refs.normal);
    log.apply(&mut world, batch(vec![numeric(MeshMaterialField::NormalMap(8))])).unwrap();
    assert!(world.get::<MeshTextureRefs>(entity).is_none());
    assert_eq!(mesh(&world, entity), renderer);

    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<MeshTextureRefs>(entity), Some(&MeshTextureRefs { base: None, normal: refs.normal.clone(), ..Default::default() }));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<MeshTextureRefs>(entity), Some(&refs));
    log.redo(&mut world).unwrap();
    log.redo(&mut world).unwrap();
    assert!(world.get::<MeshTextureRefs>(entity).is_none());
}

#[test]
fn whole_mesh_material_history_restores_ids_and_preserves_live_renderer_state() {
    let mut world = World::new();
    let mut log = TransactionLog::new(32);
    let before = MeshTextureRefs { base: Some(source("base")), normal: Some(source("normal")), ..Default::default() };
    let after = MeshTextureRefs { base: Some(source("new-base")), normal: before.normal.clone(), ..Default::default() };
    let renderer = MeshRenderer { mesh_id: 14, albedo_tex: 5, normal_tex: 8, ..Default::default() };
    let entity = world.spawn((renderer, before.clone())).id();
    let set = |material, textures| SceneOp::SetMeshMaterial {
        entity_bits: entity.to_bits(), material: Box::new(material), textures: Some(textures),
    };
    let layer_only = MeshRenderer { albedo_tex: 90, normal_tex: 91, ..renderer };
    assert_eq!(log.apply(&mut world, batch(vec![set(layer_only, before.clone())])).unwrap().0, NOOP_TRANSACTION_ID);
    assert_eq!(mesh(&world, entity), renderer);
    let new_material = MeshRenderer { roughness: 0.8, ..layer_only };
    log.apply(&mut world, batch(vec![set(new_material, after.clone())])).unwrap();
    assert_eq!(world.get::<MeshTextureRefs>(entity), Some(&after));
    assert_eq!((mesh(&world, entity).albedo_tex, mesh(&world, entity).normal_tex), (90, 8));

    {
        let mut live = world.get_mut::<MeshRenderer>(entity).unwrap();
        live.normal_tex = 31;
        live.mesh_id = 27;
        live.enabled = false;
    }
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<MeshTextureRefs>(entity), Some(&before));
    assert_eq!(mesh(&world, entity), MeshRenderer { mesh_id: 27, normal_tex: 31, enabled: false, ..renderer });
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<MeshTextureRefs>(entity), Some(&after));
    assert_eq!(mesh(&world, entity), MeshRenderer { mesh_id: 27, normal_tex: 31, enabled: false, ..new_material });

    let clear = SceneOp::SetMeshMaterial {
        entity_bits: entity.to_bits(),
        material: Box::new(MeshRenderer { albedo_tex: 0, normal_tex: 0, ..new_material }),
        textures: None,
    };
    log.apply(&mut world, batch(vec![clear])).unwrap();
    assert!(world.get::<MeshTextureRefs>(entity).is_none());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<MeshTextureRefs>(entity), Some(&after));
    assert_eq!((mesh(&world, entity).albedo_tex, mesh(&world, entity).normal_tex), (90, 31));
    log.redo(&mut world).unwrap();
    assert!(world.get::<MeshTextureRefs>(entity).is_none());
    assert_eq!((mesh(&world, entity).albedo_tex, mesh(&world, entity).normal_tex), (0, 0));
}

#[test]
fn mesh_renderer_history_restores_textures_and_the_static_gltf_sentinel() {
    let mut world = World::new();
    let mut log = TransactionLog::new(32);
    let entity = world.spawn_empty().id();
    let renderer = MeshRenderer { albedo_tex: 5, normal_tex: 8, ..Default::default() };
    let binding = StaticMesh3D { model_guid: None, model_path: "assets/model.glb".into() };
    let textures = MeshTextureRefs { base: Some(source("base")), normal: Some(source("normal")), ..Default::default() };
    let create = CanvasComponentEdit::MeshRenderer(Some(renderer), Some(binding.clone()), Some(textures.clone()));
    log.apply(&mut world, batch(vec![edit(entity, create)])).unwrap();
    assert_eq!(mesh(&world, entity).mesh_id, UNRESOLVED_MESH);
    assert_eq!(world.get::<MeshTextureRefs>(entity), Some(&textures));
    log.undo(&mut world).unwrap();
    assert!(world.get::<MeshRenderer>(entity).is_none());
    assert!(world.get::<MeshTextureRefs>(entity).is_none());
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<MeshTextureRefs>(entity), Some(&textures));
    world.get_mut::<MeshRenderer>(entity).unwrap().mesh_id = 14;

    let remove = CanvasComponentEdit::MeshRenderer(None, None, None);
    log.apply(&mut world, batch(vec![edit(entity, remove)])).unwrap();
    assert!(world.get::<MeshRenderer>(entity).is_none());
    assert!(world.get::<StaticMesh3D>(entity).is_none());
    assert!(world.get::<MeshTextureRefs>(entity).is_none());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<StaticMesh3D>(entity), Some(&binding));
    assert_eq!(world.get::<MeshTextureRefs>(entity), Some(&textures));
    assert_eq!(mesh(&world, entity), MeshRenderer { mesh_id: UNRESOLVED_MESH, ..renderer });
    log.redo(&mut world).unwrap();
    assert!(world.get::<MeshRenderer>(entity).is_none());
    assert!(world.get::<MeshTextureRefs>(entity).is_none());
}

#[test]
fn mesh_texture_identity_and_layer_rollback_together() {
    let mut world = World::new();
    let mut log = TransactionLog::new(32);
    let renderer = MeshRenderer { albedo_tex: 5, ..Default::default() };
    let textures = MeshTextureRefs { base: Some(source("base")), ..Default::default() };
    let entity = world.spawn((renderer, textures.clone())).id();
    let invalid = world.spawn_empty().id();
    let replace = CanvasComponentEdit::MeshTexture { normal: false, layer: 17, source: Some(source("new")) };
    let clear = CanvasComponentEdit::MeshTexture { normal: false, layer: 0, source: None };
    assert!(matches!(
        log.apply(&mut world, batch(vec![edit(entity, replace), edit(invalid, clear)])),
        Err(TxError::MissingMeshRenderer(bits)) if bits == invalid.to_bits()
    ));
    assert_eq!(world.get::<MeshTextureRefs>(entity), Some(&textures));
    assert_eq!(mesh(&world, entity), renderer);
    assert_eq!(log.undo_len(), 0);
}
