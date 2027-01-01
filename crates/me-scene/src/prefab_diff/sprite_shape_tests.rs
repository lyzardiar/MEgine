use super::*;
use crate::{PrefabAsset, PrefabInstanceNode, PrefabSourceRef, SCENE_SCHEMA_VERSION, SceneOp, TransactionBatch, TransactionLog, instantiate_linked_prefab};
use bevy_ecs::prelude::World;
use me_base::{AssetGuid, Vec3};
use me_render::{EdgeUvMode, LightMode2D, SpriteShape2D};

const COMPONENT: &str = "sprite_shape_2d";
const CONTROL_POINTS: &str = "sprite_shape_2d.control_points";
const FILL: &str = "sprite_shape_2d.fill_sprite";
const EDGE: &str = "sprite_shape_2d.edge_sprite";
const FIELDS: [&str; 23] = [
    CONTROL_POINTS, FILL, EDGE, "sprite_shape_2d.enabled", "sprite_shape_2d.spline_detail_tolerance",
    "sprite_shape_2d.is_closed", "sprite_shape_2d.end_cap_mode", "sprite_shape_2d.end_cap_length",
    "sprite_shape_2d.collider_sync", "sprite_shape_2d.collider_simplify_tolerance",
    "sprite_shape_2d.fill_enabled", "sprite_shape_2d.fill_color", "sprite_shape_2d.fill_pixels_per_unit_scale", "sprite_shape_2d.fill_uv_offset",
    "sprite_shape_2d.edge_enabled", "sprite_shape_2d.edge_color", "sprite_shape_2d.edge_width", "sprite_shape_2d.edge_offset",
    "sprite_shape_2d.edge_uv_mode", "sprite_shape_2d.miter_limit", "sprite_shape_2d.sorting_layer", "sprite_shape_2d.order_in_layer", "sprite_shape_2d.light_mode",
];

fn record(shape: Option<SpriteShape2D>) -> EntityRecord {
    let mut record: EntityRecord = ron::from_str(r#"(stable_id: 10, name: "Shape", tag: "",
        translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0))"#).unwrap();
    record.sprite_shape_2d = shape;
    record
}

fn key(path: &str) -> PrefabFieldId { path.parse().unwrap() }

#[test]
fn sprite_shape_prefab_all_keys_read_and_revert_independently() {
    let source = record(Some(SpriteShape2D {
        fill_sprite_guid: Some(AssetGuid([1; 16])), fill_sprite_path: "missing/source-fill.png".into(), fill_sprite_slice_id: 991,
        edge_sprite_guid: Some(AssetGuid([2; 16])), edge_sprite_path: "missing/source-edge.png".into(), edge_sprite_slice_id: 992,
        ..Default::default()
    }));
    let mut edited = SpriteShape2D {
        enabled: false, spline_detail_tolerance: 0.02, is_closed: false,
        end_cap_mode: me_base::spline_shape_2d::SplineEndCapMode2D::Square, end_cap_length: 0.4,
        collider_sync: me_render::SpriteShapeColliderSync::Edge, collider_simplify_tolerance: 0.12,
        fill_enabled: false, fill_color: [0.5, 0.6, 0.7, 1.0],
        fill_sprite_guid: Some(AssetGuid([3; 16])), fill_sprite_path: "missing/local-fill.png".into(), fill_sprite_slice_id: 993,
        fill_pixels_per_unit_scale: 2.0, fill_uv_offset: [0.25, 0.5], edge_enabled: false, edge_color: [0.2, 0.3, 0.4, 1.0],
        edge_sprite_guid: Some(AssetGuid([4; 16])), edge_sprite_path: "missing/local-edge.png".into(), edge_sprite_slice_id: 994,
        edge_width: 0.5, edge_offset: 0.5, edge_uv_mode: EdgeUvMode::ContinuousArcLength, miter_limit: 3.0,
        sorting_layer: "Ground".into(), order_in_layer: 4, light_mode: LightMode2D::Unlit, ..Default::default()
    };
    edited.control_points.pop();
    let edited = record(Some(edited));
    let field_keys = FIELDS.map(key);
    let expected: BTreeSet<_> = field_keys.iter().cloned().collect();
    let listed: BTreeSet<_> = prefab_field_ids(&source).into_iter().filter(|id| id.component_key() == Some(COMPONENT) && id.as_str() != COMPONENT).collect();
    assert_eq!(listed, expected);
    let changes = diff_prefab_instance(&edited, Some(&source), &HashMap::new()).unwrap();
    assert!(changes.iter().all(|change| change.kind == PrefabDifferenceKind::Field));
    assert_eq!(changes.into_iter().map(|change| change.field).collect::<BTreeSet<_>>(), expected);

    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Shape".into(), entities: vec![source.clone()] };
    let source_ref = PrefabSourceRef { guid: None, path: "assets/Shape.prefab.ron".into() };
    let mut world = World::new();
    let entity = instantiate_linked_prefab(&mut world, &prefab, source_ref, Vec3::ZERO).unwrap()[0];
    let entity_bits = entity.to_bits();
    let mut log = TransactionLog::default();
    for field in &field_keys {
        let value = read_prefab_field(&edited, field).unwrap().unwrap();
        let op = SceneOp::SetPrefabField { entity_bits, field_key: field.to_string(), value: Some(value) };
        log.apply(&mut world, TransactionBatch { label: "Set Sprite Shape field".into(), ops: vec![op] }).unwrap();
    }
    let all_overrides = FIELDS.map(str::to_owned).into_iter().collect::<BTreeSet<_>>();
    assert_eq!(world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields, all_overrides);
    assert_eq!(world.get::<SpriteShape2D>(entity), edited.sprite_shape_2d.as_ref());
    for field in &field_keys {
        let op = SceneOp::RevertPrefabField { entity_bits, field_key: field.to_string() };
        log.apply(&mut world, TransactionBatch { label: "Revert Sprite Shape field".into(), ops: vec![op] }).unwrap();
        let actual = record(world.get::<SpriteShape2D>(entity).cloned());
        for other in &field_keys {
            let expected_record = if other == field { &source } else { &edited };
            let actual = read_prefab_field(&actual, other).unwrap().unwrap();
            let expected = read_prefab_field(expected_record, other).unwrap().unwrap();
            assert_eq!(actual.as_ron(), expected.as_ron(), "when reverting {field}, reading {other}");
        }
        let mut remaining = all_overrides.clone();
        remaining.remove(field.as_str());
        assert_eq!(world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields, remaining);
        log.undo(&mut world).unwrap();
        assert_eq!(world.get::<SpriteShape2D>(entity), edited.sprite_shape_2d.as_ref());
        assert_eq!(world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields, all_overrides);
    }
}

#[test]
fn sprite_shape_prefab_presence_and_atomic_inheritance() {
    let source = record(Some(SpriteShape2D {
        fill_sprite_guid: Some(AssetGuid([1; 16])), fill_sprite_path: "missing/source.png".into(), fill_sprite_slice_id: 21,
        edge_sprite_guid: Some(AssetGuid([2; 16])), edge_sprite_path: "missing/edge.png".into(), edge_sprite_slice_id: 41,
        ..Default::default()
    }));
    let mut absent = record(None);
    let map = HashMap::new();
    for (instance, upstream, kind) in [(&source, &absent, PrefabDifferenceKind::AddedComponent), (&absent, &source, PrefabDifferenceKind::RemovedComponent)] {
        let changes = diff_prefab_instance(instance, Some(upstream), &map).unwrap();
        assert_eq!(changes.len(), 1);
        assert_eq!((changes[0].field.as_str(), changes[0].kind), (COMPONENT, kind));
    }
    assert!(read_prefab_field(&absent, &key(CONTROL_POINTS)).unwrap().is_none());
    copy_prefab_field(&mut absent, &source, &map, &key(COMPONENT)).unwrap();
    assert_eq!(absent.sprite_shape_2d, source.sprite_shape_2d);
    let mut instance = absent;
    let mut absent = record(None);
    copy_prefab_field(&mut instance, &absent, &map, &key(COMPONENT)).unwrap();
    assert!(instance.sprite_shape_2d.is_none());

    absent.prefab_link = Some(crate::SerializedPrefabLink {
        source: PrefabSourceRef::default(), instance_root_id: 10, source_entity_id: 10,
        overridden_fields: BTreeSet::from([COMPONENT.into()]),
    });
    merge::inherit(&mut absent, &source).unwrap();
    assert!(absent.sprite_shape_2d.is_none());
    absent.prefab_link.as_mut().unwrap().overridden_fields.clear();
    merge::inherit(&mut absent, &source).unwrap();
    let mut instance = absent;
    let local = instance.sprite_shape_2d.as_mut().unwrap();
    (local.fill_sprite_guid, local.fill_sprite_path, local.fill_sprite_slice_id) = (Some(AssetGuid([3; 16])), "missing/local.png".into(), 31);
    local.control_points.push(me_base::spline_shape_2d::SplineControlPoint2D { position: [-2.0, 0.0], ..local.control_points[0] });
    let local_points = local.control_points.clone();
    let local_fill = read_prefab_field(&instance, &key(FILL)).unwrap().unwrap();
    instance.prefab_link.as_mut().unwrap().overridden_fields = BTreeSet::from([FILL.into(), CONTROL_POINTS.into()]);
    let mut upstream = source.clone();
    let shape = upstream.sprite_shape_2d.as_mut().unwrap();
    (shape.edge_sprite_guid, shape.edge_sprite_path, shape.edge_sprite_slice_id) = (Some(AssetGuid([4; 16])), "missing/new-edge.png".into(), 51);
    merge::inherit(&mut instance, &upstream).unwrap();
    assert_eq!(instance.sprite_shape_2d.as_ref().unwrap().control_points, local_points);
    assert_eq!(read_prefab_field(&instance, &key(FILL)).unwrap().unwrap().as_ron(), local_fill.as_ron());
    assert_eq!(read_prefab_field(&instance, &key(EDGE)).unwrap().unwrap().as_ron(), read_prefab_field(&upstream, &key(EDGE)).unwrap().unwrap().as_ron());
    assert_eq!(instance.prefab_link.as_ref().unwrap().overridden_fields, BTreeSet::from([FILL.into(), CONTROL_POINTS.into()]));
    copy_prefab_field(&mut instance, &upstream, &map, &key(CONTROL_POINTS)).unwrap();
    assert_eq!(instance.sprite_shape_2d.unwrap().control_points, upstream.sprite_shape_2d.unwrap().control_points);
}

#[test]
fn sprite_shape_prefab_canonicalizes_nested_signed_zero_and_sprite_identity() {
    let mut shape = SpriteShape2D { fill_sprite_guid: Some(AssetGuid([1; 16])), fill_sprite_path: "old/path.png".into(), fill_sprite_slice_id: 271, ..Default::default() };
    shape.control_points[0].position[0] = 0.0;
    let source = record(Some(shape.clone()));
    shape.control_points[0].position[0] = -0.0;
    shape.control_points[0].left_tangent = [-0.0; 2];
    shape.control_points[0].right_tangent = [-0.0; 2];
    shape.fill_uv_offset = [-0.0; 2];
    shape.edge_offset = -0.0;
    shape.fill_sprite_path = "new/path.png".into();
    let edited = record(Some(shape.clone()));
    let map = HashMap::new();
    assert!(diff_prefab_instance(&edited, Some(&source), &map).unwrap().is_empty());
    assert!(!track_prefab_edits(&source, &edited, Some(&source), &map).unwrap().has_effective_change);
    shape.control_points[0].left_tangent[0] = f32::from_bits(1);
    shape.fill_sprite_slice_id += 1;
    let actual: BTreeSet<_> = diff_prefab_instance(&record(Some(shape)), Some(&source), &map).unwrap().into_iter().map(|change| change.field).collect();
    assert_eq!(actual, BTreeSet::from([key(CONTROL_POINTS), key(FILL)]));
    for slot in ["fill", "edge"] {
        for member in ["guid", "path", "slice_id"] {
            assert!(format!("{COMPONENT}.{slot}_sprite_{member}").parse::<PrefabFieldId>().is_err());
        }
    }
}
