use super::{decode_scene_bin, encode_scene_bin};
use crate::{
    CanvasComponentEdit, SceneOp, TransactionBatch, TransactionLog,
    format::{capture_scene_snapshot, decode_scene_ron, restore_scene_snapshot},
    prefab_diff::{prefab_field_ids, read_prefab_field, write_prefab_field},
};
use me_ecs::{LocalTransform, SceneLayer, World};
use me_render::{DecalProjector, RenderTargetLayers3D};

#[test]
fn v103_components_share_one_archive_and_upgrade_sparse_variants() {
    use crate::{PrefabSourceRef, UiSafeArea, UiTooltipTrigger, prefab_variant::{PREFAB_VARIANT_SCHEMA_VERSION, PrefabVariantDocument, PrefabVariantOp}};
    use me_physics::{Collider3D, PhysicsCombine3D, PhysicsCombineRule3D};

    let mut world = World::new();
    let safe = UiSafeArea { apply_top: false, ..Default::default() };
    let tip = UiTooltipTrigger { text: "打开".into(), delay_ms: Some(120), ..Default::default() };
    let combine = PhysicsCombine3D { friction: PhysicsCombineRule3D::Max, ..Default::default() };
    let layers = RenderTargetLayers3D { mask: 0x8000_0001 };
    let owner = world.spawn((LocalTransform::IDENTITY, safe, tip.clone(), Collider3D::default(), combine, layers)).id();
    let snapshot = capture_scene_snapshot(&mut world, "v103");
    let bytes = encode_scene_bin(&snapshot).unwrap();
    assert!(bytes.starts_with(super::SCENE_BIN_MAGIC));
    for scene in [decode_scene_bin(&bytes).unwrap(), decode_scene_ron(&ron::to_string(&snapshot).unwrap()).unwrap()] {
        let mut reopened = World::new();
        let entity = restore_scene_snapshot(&mut reopened, &scene)[&owner.to_bits()];
        assert_eq!(reopened.get::<UiSafeArea>(entity), Some(&safe));
        assert_eq!(reopened.get::<UiTooltipTrigger>(entity), Some(&tip));
        assert_eq!(reopened.get::<PhysicsCombine3D>(entity), Some(&combine));
        assert_eq!(reopened.get::<RenderTargetLayers3D>(entity), Some(&layers));
        for name in ["ui_safe_area.apply_top", "ui_tooltip.text", "physics_combine_3d.friction", "render_target_layers_3d.mask"] {
            let base = PrefabSourceRef { guid: None, path: "assets/Panel.prefab.ron".into() };
            let mut variant = PrefabVariantDocument { schema_version: PREFAB_VARIANT_SCHEMA_VERSION, name: "Panel".into(), base, patches: vec![] };
            let field = name.parse().unwrap();
            let value = read_prefab_field(&scene.entities[0], &field).unwrap().unwrap();
            variant.set_patch(1, &field, Some(PrefabVariantOp::set(&value).unwrap())).unwrap();
            let saved = variant.to_ron_for_save().unwrap();
            assert_eq!(PrefabVariantDocument::from_ron(&saved).unwrap().schema_version, PREFAB_VARIANT_SCHEMA_VERSION);
        }
    }
}

#[test]
fn render_target_layers_3d_round_trip_and_undo() {
    let mut world = World::new();
    let owner = world.spawn((LocalTransform::IDENTITY, DecalProjector::default(), SceneLayer(31))).id();
    let mut log = TransactionLog::new(4);
    let layers = RenderTargetLayers3D { mask: 1 << 31 };
    let entity_bits = owner.to_bits();
    log.apply(&mut world, TransactionBatch {
        label: "Set target layers".into(),
        ops: vec![SceneOp::SetCanvasComponent { entity_bits, component: Box::new(CanvasComponentEdit::RenderTargetLayers3D(Some(layers))) }],
    }).unwrap();
    assert_eq!(world.get::<RenderTargetLayers3D>(owner), Some(&layers));
    log.undo(&mut world).unwrap();
    assert!(world.get::<RenderTargetLayers3D>(owner).is_none());
    log.redo(&mut world).unwrap();

    let snapshot = capture_scene_snapshot(&mut world, "Target layers");
    let bytes = encode_scene_bin(&snapshot).unwrap();
    let text = ron::to_string(&snapshot).unwrap();
    for scene in [decode_scene_bin(&bytes).unwrap(), decode_scene_ron(&text).unwrap()] {
        assert_eq!(scene.entities[0].render_target_layers_3d, Some(layers));
        let mut reopened = World::new();
        let restored = restore_scene_snapshot(&mut reopened, &scene)[&entity_bits];
        assert_eq!(reopened.get::<SceneLayer>(restored).unwrap().mask(), layers.mask);
        assert_eq!(reopened.get::<RenderTargetLayers3D>(restored), Some(&layers));

        let mut row = scene.entities[0].clone();
        let field = prefab_field_ids(&row).into_iter().find(|field| field.as_str() == "render_target_layers_3d.mask").unwrap();
        let value = read_prefab_field(&row, &field).unwrap().unwrap();
        row.render_target_layers_3d = Some(RenderTargetLayers3D::default());
        write_prefab_field(&mut row, &field, Some(&value)).unwrap();
        assert_eq!(row.render_target_layers_3d, Some(layers));
    }
}
