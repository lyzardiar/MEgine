use super::*;
use crate::{AspectRatioFitMode as Mode, CanvasComponentEdit, PrefabSourceRef, SceneOp, TransactionBatch, TransactionLog, instantiate_linked_prefab};
use crate::prefab_diff::{PrefabDiffError, PrefabFieldId, PrefabFieldValue, canon_eq, copy_prefab_field, read_prefab_field, write_prefab_field};
use crate::prefab_variant::{PrefabVariantDocument, PrefabVariantOp};

const LEGACY_RON: &str = r#"(schema_version:40,name:"Aspect archive",entities:[
    (stable_id:1,name:"Panel",tag:"",translation:(3.0,4.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0),
     rect_transform:Some((anchor_min:(0.125,0.25),anchor_max:(0.75,0.875),pivot:(0.25,0.75),
        anchored_position:(12.0,-9.0),size_delta:(94.0,30.0),rotation_degrees:32.0)),
     ui_scrollbar:Some((axis:Horizontal,value:0.375,size:0.625)),
     content_size_fitter:Some((enabled:false,horizontal_fit:PreferredSize,vertical_fit:MinSize))),
])"#;

fn field(key: &str) -> PrefabFieldId { key.parse().unwrap() }

#[test]
fn aspect_ratio_archive_preserves_invalid_values_and_repairs_one_prefab_field() {
    let mut scene = decode_scene_ron(LEGACY_RON).unwrap();
    let owner = &mut scene.entities[0];
    let rect = owner.rect_transform.unwrap();
    let authored = AspectRatioFitter { mode: Mode::FitInParent, aspect_ratio: f32::from_bits(0x7fc0_1234) };
    owner.aspect_ratio_fitter = Some(authored);
    for ratio in [0.0, -0.0, -2.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut saved = scene.clone();
        saved.entities[0].aspect_ratio_fitter = Some(AspectRatioFitter { aspect_ratio: ratio, ..authored });
        let read = decode_scene_ron(&ron::to_string(&saved).unwrap()).unwrap();
        assert_eq!(read.entities[0].aspect_ratio_fitter.unwrap().aspect_ratio.to_bits(), ratio.to_bits());
        assert_eq!(read.entities[0].rect_transform, Some(rect));
    }
    let scene = decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap();
    let source = &scene.entities[0];
    let ratio_key = field("aspect_ratio_fitter.aspect_ratio");
    let mode_key = field("aspect_ratio_fitter.mode");
    let component_key = field("aspect_ratio_fitter");
    assert_eq!(source.aspect_ratio_fitter, Some(authored));
    let mut repaired = source.clone();
    assert!(write_prefab_field(&mut repaired, &ratio_key, Some(&PrefabFieldValue::new(&-2_f32).unwrap())).is_err());
    write_prefab_field(&mut repaired, &mode_key, Some(&PrefabFieldValue::new(&Mode::EnvelopeParent).unwrap())).unwrap();
    assert_ne!(read_prefab_field(source, &component_key).unwrap(), read_prefab_field(&repaired, &component_key).unwrap());
    assert_eq!(read_prefab_field(source, &ratio_key).unwrap(), read_prefab_field(&repaired, &ratio_key).unwrap());
    let value = PrefabFieldValue::new(&2_f32).unwrap();
    write_prefab_field(&mut repaired, &ratio_key, Some(&value)).unwrap();
    copy_prefab_field(&mut repaired, source, &HashMap::new(), &ratio_key).unwrap();
    assert_eq!(repaired.aspect_ratio_fitter.unwrap().aspect_ratio.to_bits(), authored.aspect_ratio.to_bits());
    assert_eq!(repaired.aspect_ratio_fitter.unwrap().mode, Mode::EnvelopeParent);
    assert!(matches!(canon_eq(&authored.aspect_ratio, &authored.aspect_ratio), Err(PrefabDiffError::NonFinite)));
    repaired.scale[0] = f32::INFINITY;
    assert!(matches!(crate::prefab_diff::validate_prefab_fields(&repaired), Err(PrefabDiffError::NonFinite)));

    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: scene.name, entities: vec![source.clone()] };
    let path = PrefabSourceRef { guid: None, path: "assets/Aspect.prefab.ron".into() };
    let mut variant = PrefabVariantDocument { schema_version: SCENE_SCHEMA_VERSION, name: "Ratio variant".into(), base: path.clone(), patches: Vec::new() };
    variant.set_patch(1, &ratio_key, Some(PrefabVariantOp::set(&value).unwrap())).unwrap();
    let materialized = variant.materialize(&prefab).unwrap();
    assert_eq!(materialized.template.entities[0].aspect_ratio_fitter.unwrap().aspect_ratio, 2.0);
    assert_eq!(materialized.template.entities[0].rect_transform, Some(rect));
    let legacy_ratio = read_prefab_field(source, &ratio_key).unwrap().unwrap();
    variant.set_patch(1, &ratio_key, Some(PrefabVariantOp::set(&legacy_ratio).unwrap())).unwrap();
    let loaded = variant.materialize(&prefab).unwrap().template.entities[0].aspect_ratio_fitter.unwrap();
    assert!(loaded.aspect_ratio.is_nan());
    assert_eq!(loaded.mode, authored.mode);

    let mut world = World::new();
    let entity = instantiate_linked_prefab(&mut world, &prefab, path, Vec3::ZERO).unwrap()[0];
    let mut log = TransactionLog::default();
    log.apply(&mut world, TransactionBatch { label: "Repair aspect".into(), ops: vec![SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(),
        component: Box::new(CanvasComponentEdit::AspectRatioFitter(Some(AspectRatioFitter { aspect_ratio: 2.0, ..authored }))) }] }).unwrap();
    assert_eq!(world.get::<crate::PrefabInstanceNode>(entity).unwrap().overridden_fields.iter().map(String::as_str).collect::<Vec<_>>(), [ratio_key.as_str()]);
    assert_eq!(world.get::<RectTransform>(entity), Some(&rect));
    assert_eq!(world.get::<AspectRatioFitter>(entity).unwrap().aspect_ratio, 2.0);
    assert_eq!(log.undo_len(), 1);
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<AspectRatioFitter>(entity), Some(&authored));
    assert!(world.get::<crate::PrefabInstanceNode>(entity).unwrap().overridden_fields.is_empty());
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<AspectRatioFitter>(entity).unwrap().aspect_ratio, 2.0);
    assert_eq!(world.get::<RectTransform>(entity), Some(&rect));

    log.apply(&mut world, TransactionBatch { label: "Override mode".into(), ops: vec![SceneOp::SetPrefabField { entity_bits: entity.to_bits(),
        field_key: mode_key.to_string(), value: Some(PrefabFieldValue::new(&Mode::EnvelopeParent).unwrap()) }] }).unwrap();
    log.apply(&mut world, TransactionBatch { label: "Revert ratio".into(), ops: vec![SceneOp::RevertPrefabField { entity_bits: entity.to_bits(),
        field_key: ratio_key.to_string() }] }).unwrap();
    assert_eq!(world.get::<AspectRatioFitter>(entity), Some(&AspectRatioFitter { mode: Mode::EnvelopeParent, ..authored }));
    assert_eq!(world.get::<crate::PrefabInstanceNode>(entity).unwrap().overridden_fields.iter().map(String::as_str).collect::<Vec<_>>(), [mode_key.as_str()]);
    assert_eq!(world.get::<RectTransform>(entity), Some(&rect));
}

#[test]
fn aspect_ratio_archive_prefab_presence_undo_removes_its_new_dependency() {
    let mut scene = decode_scene_ron(LEGACY_RON).unwrap();
    scene.entities[0].rect_transform = None;
    scene.entities[0].ui_scrollbar = None;
    scene.entities[0].content_size_fitter = None;
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: scene.name, entities: scene.entities };
    let path = PrefabSourceRef { guid: None, path: "assets/AspectPresence.prefab.ron".into() };
    let mut world = World::new();
    let entity = instantiate_linked_prefab(&mut world, &prefab, path, Vec3::ZERO).unwrap()[0];
    assert!(world.get::<RectTransform>(entity).is_none());
    let fitter = AspectRatioFitter { mode: Mode::WidthControlsHeight, aspect_ratio: 2.0 };
    let mut log = TransactionLog::default();
    log.apply(&mut world, TransactionBatch { label: "Add Prefab fitter".into(), ops: vec![SceneOp::SetPrefabField { entity_bits: entity.to_bits(),
        field_key: "aspect_ratio_fitter".into(), value: Some(PrefabFieldValue::new(&fitter).unwrap()) }] }).unwrap();
    assert_eq!(world.get::<AspectRatioFitter>(entity), Some(&fitter));
    assert_eq!(world.get::<RectTransform>(entity), Some(&RectTransform::default()));
    log.undo(&mut world).unwrap();
    assert!(world.get::<AspectRatioFitter>(entity).is_none() && world.get::<RectTransform>(entity).is_none());
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<AspectRatioFitter>(entity), Some(&fitter));
    assert_eq!(world.get::<RectTransform>(entity), Some(&RectTransform::default()));
}
