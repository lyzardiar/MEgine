use super::*;
use crate::prefab_diff::PrefabFieldValue;
use me_physics::OneWayPlatform2D;
use me_render::{Light2D, Light2DIssue, Light2DKind};

const UP: &str = "one_way_platform_2d.local_up";
const ARC: &str = "one_way_platform_2d.surface_arc_deg";
const PENETRATION: &str = "one_way_platform_2d.max_penetration";
const HEIGHT: &str = "light_2d.height";

fn source(platform: OneWayPlatform2D, light: Light2D) -> (PrefabAsset, crate::PrefabSourceRef) {
    let mut root = record(10, "Platform and light", "");
    root.one_way_platform_2d = Some(platform);
    root.light_2d = Some(light);
    (PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Platform and light".into(), entities: vec![root] },
        crate::PrefabSourceRef { guid: None, path: "assets/PlatformAndLight.prefab.ron".into() })
}

fn set_field(entity: Entity, key: &str, value: &impl serde::Serialize) -> SceneOp {
    SceneOp::SetPrefabField { entity_bits: entity.to_bits(), field_key: key.into(), value: Some(PrefabFieldValue::new(value).unwrap()) }
}

fn set_platform(entity: Entity, platform: OneWayPlatform2D) -> SceneOp {
    edit(entity, CanvasComponentEdit::OneWayPlatform2D(Some(platform)))
}

fn set_light(entity: Entity, light: Light2D) -> SceneOp {
    SceneOp::UpdateLight2D { entity_bits: entity.to_bits(), light }
}

fn add_light(entity: Entity, light: Light2D) -> SceneOp {
    SceneOp::AddLight2D { entity_bits: entity.to_bits(), light }
}

#[test]
fn prefab_authoring_2d_previews_native_edits_and_fields_in_batch_order() {
    let platform = OneWayPlatform2D { surface_arc_deg: -20.0, ..Default::default() };
    let light = Light2D::default();
    let (prefab, source) = source(platform, light.clone());
    let (mut world, a, _) = instantiate_pair(&prefab, source);
    let owner = a[0];
    let mut log = TransactionLog::default();
    let rejected = batch(vec![set_field(owner, ARC, &85.0_f32), set_platform(owner, platform)]);
    let preview = log.dry_run(&world, &rejected);
    assert!(!preview.valid);
    assert_eq!(preview.errors, vec![log.apply(&mut world, rejected).unwrap_err().to_string()]);
    assert_eq!(world.get::<OneWayPlatform2D>(owner), Some(&platform));
    assert!(keys(&world, owner).is_empty());

    let global = Light2D { kind: Light2DKind::Global, height: 512.0, ..light.clone() };
    let point = Light2D { height: 768.0, ..light };
    let staged = batch(vec![
        edit(owner, CanvasComponentEdit::Light2D(None)),
        add_light(owner, global),
        set_field(owner, HEIGHT, &768.0_f32),
        set_light(owner, point.clone()),
    ]);
    assert!(log.dry_run(&world, &staged).valid);
    log.apply(&mut world, staged).unwrap();
    assert_eq!(world.get::<Light2D>(owner), Some(&point));
    assert_eq!(keys(&world, owner), &BTreeSet::from([HEIGHT.into()]));
}

#[test]
fn prefab_authoring_2d_previews_and_rejects_invalid_native_edits_on_plain_entities() {
    let light = Light2D::default();
    let invalid = Light2D { height: 300.0, ..light.clone() };
    let mut world = World::new();
    let owner = world.spawn_empty().id();
    let mut log = TransactionLog::default();
    for operations in [
        vec![set_platform(owner, OneWayPlatform2D { local_up: [0.0; 2], ..Default::default() })],
        vec![edit(owner, CanvasComponentEdit::Light2D(Some(invalid.clone())))],
        vec![add_light(owner, invalid.clone())],
        vec![add_light(owner, light), set_light(owner, invalid)],
    ] {
        let transaction = batch(operations);
        let preview = log.dry_run(&world, &transaction);
        assert!(!preview.valid);
        assert_eq!(preview.errors, vec![log.apply(&mut world, transaction).unwrap_err().to_string()]);
        assert!(world.get::<OneWayPlatform2D>(owner).is_none());
        assert!(world.get::<Light2D>(owner).is_none());
        assert!(log.last_undo_id().is_none());
    }
}

#[test]
fn prefab_authoring_2d_identical_light_edits_do_not_create_history() {
    let light = Light2D { height: f32::from_bits(0x7fc0_0042), ..Default::default() };
    let mut world = World::new();
    let owner = world.spawn(light.clone()).id();
    let mut log = TransactionLog::default();
    let edits = batch(vec![set_light(owner, light.clone()), edit(owner, CanvasComponentEdit::Light2D(Some(light)))]);
    let preview = log.dry_run(&world, &edits);
    assert!(preview.valid);
    assert_eq!(preview.mutations, 0);
    log.apply(&mut world, edits).unwrap();
    assert!(log.last_undo_id().is_none());
    assert_eq!(world.get::<Light2D>(owner).unwrap().height.to_bits(), 0x7fc0_0042);
}

#[test]
fn prefab_authoring_2d_repairs_and_restores_legacy_values_without_losing_nan_payloads() {
    let raw = f32::from_bits(0x7fc0_0042);
    let platform = OneWayPlatform2D { local_up: [raw, -0.0], surface_arc_deg: -20.0, ..Default::default() };
    let light = Light2D { height: raw, ..Default::default() };
    let (prefab, source) = source(platform, light.clone());
    let (mut world, a, b) = instantiate_pair(&prefab, source);
    let [owner, peer] = [a[0], b[0]];
    let read_platform = |world: &World, entity| *world.get::<OneWayPlatform2D>(entity).unwrap();
    let read_height = |world: &World, entity| world.get::<Light2D>(entity).unwrap().height.to_bits();
    let assert_legacy = |world: &World, entity| {
        let old = read_platform(world, entity);
        assert_eq!(old.local_up.map(f32::to_bits), platform.local_up.map(f32::to_bits));
        assert_eq!(old.surface_arc_deg, -20.0);
        assert_eq!(read_height(world, entity), raw.to_bits());
        assert!(keys(world, entity).is_empty());
    };
    let mut log = TransactionLog::default();
    assert_legacy(&world, owner);
    let repair = batch(vec![set_field(owner, ARC, &80.0_f32), set_light(owner, Light2D { height: 4.0, ..light })]);
    assert!(log.dry_run(&world, &repair).valid);
    log.apply(&mut world, repair).unwrap();
    assert_eq!(read_platform(&world, owner).local_up.map(f32::to_bits), platform.local_up.map(f32::to_bits));
    assert_eq!(read_platform(&world, owner).surface_arc_deg, 80.0);
    assert_eq!(read_height(&world, owner), 4.0_f32.to_bits());
    assert_eq!(keys(&world, owner), &BTreeSet::from([ARC.into(), HEIGHT.into()]));
    assert_legacy(&world, peer);
    log.undo(&mut world).unwrap();
    assert_legacy(&world, owner);
    log.redo(&mut world).unwrap();
    assert_eq!(read_height(&world, owner), 4.0_f32.to_bits());

    log.apply(&mut world, batch(vec![field(owner, ARC), field(owner, HEIGHT)])).unwrap();
    assert_legacy(&world, owner);
    log.undo(&mut world).unwrap();
    assert_eq!(read_platform(&world, owner).surface_arc_deg, 80.0);
    assert_eq!(read_height(&world, owner), 4.0_f32.to_bits());
}

#[test]
fn prefab_authoring_2d_keeps_local_fields_and_inherits_other_source_updates() {
    let platform = OneWayPlatform2D::default();
    let light = Light2D { kind: Light2DKind::Global, height: 512.0, ..Default::default() };
    let (mut prefab, source) = source(platform, light.clone());
    let (mut world, a, b) = instantiate_pair(&prefab, source.clone());
    let [owner, peer] = [a[0], b[0]];
    let mut log = TransactionLog::default();
    let point = Light2D { kind: Light2DKind::Point, ..light.clone() };
    one(&mut log, &mut world, set_light(owner, point));
    let point = world.get::<Light2D>(owner).unwrap();
    assert_eq!(point.height, 512.0);
    assert_eq!(point.validate(), Err(Light2DIssue::Height));
    assert_eq!(keys(&world, owner), &BTreeSet::from(["light_2d.kind".into()]));
    log.apply(&mut world, batch(vec![set_platform(owner, OneWayPlatform2D { surface_arc_deg: 75.0, ..platform }), set_field(owner, HEIGHT, &3.0_f32)])).unwrap();

    let saved = crate::capture_scene_document(&mut world, "2D authoring");
    let ids = [owner, peer].map(|entity| crate::scene_record_id(&world, entity).unwrap());
    let mut saved = ron::from_str(&ron::to_string(&saved).unwrap()).unwrap();
    let mut fallback = World::new();
    let fallback_entities = crate::format::try_restore_scene_snapshot(&mut fallback, &saved).unwrap();
    let fallback_owner = fallback_entities[&ids[0]];
    assert_eq!(fallback.get::<PrefabInstanceNode>(fallback_owner).unwrap().source_state, PrefabSourceState::MissingAsset);
    assert_eq!(fallback.get::<OneWayPlatform2D>(fallback_owner), Some(&OneWayPlatform2D { surface_arc_deg: 75.0, ..platform }));
    assert_eq!(fallback.get::<Light2D>(fallback_owner), Some(&Light2D { kind: Light2DKind::Point, height: 3.0, ..light.clone() }));
    assert_eq!(keys(&fallback, fallback_owner), &BTreeSet::from([ARC.into(), HEIGHT.into(), "light_2d.kind".into()]));

    let mut registry = world.remove_resource::<crate::PrefabSourceRegistry>().unwrap();
    let state = registry.get(&source).unwrap().state.clone();
    let new_platform = OneWayPlatform2D { surface_arc_deg: 60.0, max_penetration: 0.45, ..platform };
    let new_light = Light2D { height: 128.0, intensity: 2.0, ..light };
    prefab.entities[0].one_way_platform_2d = Some(new_platform);
    prefab.entities[0].light_2d = Some(new_light.clone());
    registry.remember(source, state, prefab);
    crate::prefab_diff::reconcile_scene_prefabs(&mut saved, &mut registry).unwrap();
    let mut reopened = World::new();
    reopened.insert_resource(registry);
    let entities = crate::format::try_restore_scene_snapshot(&mut reopened, &saved).unwrap();
    let [owner, peer] = ids.map(|id| entities[&id]);
    assert_eq!(reopened.get::<OneWayPlatform2D>(owner), Some(&OneWayPlatform2D { surface_arc_deg: 75.0, ..new_platform }));
    assert_eq!(reopened.get::<Light2D>(owner), Some(&Light2D { kind: Light2DKind::Point, height: 3.0, ..new_light.clone() }));
    assert_eq!(reopened.get::<OneWayPlatform2D>(peer), Some(&new_platform));
    assert_eq!(reopened.get::<Light2D>(peer), Some(&new_light));
    assert_eq!(keys(&reopened, owner), &BTreeSet::from([ARC.into(), HEIGHT.into(), "light_2d.kind".into()]));
    assert!(keys(&reopened, peer).is_empty());
}

#[test]
fn prefab_authoring_2d_rejects_new_invalid_values_and_rolls_back_follow_up_failure() {
    let platform = OneWayPlatform2D::default();
    let light = Light2D::default();
    let (prefab, source) = source(platform, light.clone());
    let (mut world, a, b) = instantiate_pair(&prefab, source);
    let [owner, peer] = [a[0], b[0]];
    let mut log = TransactionLog::default();
    for invalid in [set_field(owner, UP, &[0.0_f32, 0.0]), set_field(owner, ARC, &181.0_f32),
        set_field(owner, PENETRATION, &-0.1_f32), set_field(owner, HEIGHT, &0.01_f32),
        set_platform(owner, OneWayPlatform2D { max_penetration: 5.0, ..platform }),
        set_light(owner, Light2D { height: f32::INFINITY, ..light.clone() })]
    {
        let tx = batch(vec![invalid]);
        assert!(!log.dry_run(&world, &tx).valid);
        assert!(log.apply(&mut world, tx).is_err());
    }
    let initial = log.last_undo_id();
    let result = log.apply_with_follow_up(&mut world, batch(vec![set_field(owner, ARC, &85.0_f32), set_field(owner, HEIGHT, &2.0_f32)]), |world| {
        assert_eq!(world.get::<OneWayPlatform2D>(owner).unwrap().surface_arc_deg, 85.0);
        assert_eq!(world.get::<Light2D>(owner).unwrap().height, 2.0);
        vec![set_field(peer, HEIGHT, &300.0_f32)]
    });
    assert!(result.is_err());
    for entity in [owner, peer] {
        assert_eq!(world.get::<OneWayPlatform2D>(entity), Some(&platform));
        assert_eq!(world.get::<Light2D>(entity), Some(&light));
        assert!(keys(&world, entity).is_empty());
    }
    assert_eq!(log.last_undo_id(), initial);
}
