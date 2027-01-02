use super::*;
use crate::{AgentState, NavAgent3D, NavAgentRuntime3D, NavPathStatus3D};
use crate::prefab_diff::{PrefabFieldValue, write_prefab_field};

fn set_agent(entity: Entity, agent: Option<NavAgent3D>) -> SceneOp {
    SceneOp::SetNavAgent3D { entity_bits: entity.to_bits(), agent }
}

fn active_path(destination: Vec3) -> NavAgentRuntime3D {
    let mut runtime = NavAgentRuntime3D::default();
    runtime.state = AgentState::Moving;
    runtime.destination = Some(destination);
    runtime.last_path_status = Some(NavPathStatus3D::Complete);
    runtime.waypoints = vec![Vec3::ZERO, Vec3::Z, destination];
    runtime.current_segment = 1;
    runtime
}

#[test]
fn prefab_nav_agent_overrides_inherit_source_updates_and_reopen() {
    let original = NavAgent3D { speed: 2.0, acceleration: 4.0, ..Default::default() };
    let custom = NavAgent3D { enabled: false, speed: 7.0, ..original };
    let updated = NavAgent3D { speed: 3.0, acceleration: 6.0, ..original };
    let mut root = record(10, "Edited", "");
    root.nav_agent_3d = Some(original);
    let mut removed = record(12, "Removed", "parent_id: Some(10), sibling_index: 1");
    removed.nav_agent_3d = Some(original);
    let mut prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Navigation agents".into(), entities: vec![
        root, record(11, "Added", "parent_id: Some(10), sibling_index: 0"), removed,
    ] };
    let source = crate::PrefabSourceRef { guid: None, path: "assets/Agent.prefab.ron".into() };
    let (mut world, a, b) = instantiate_pair(&prefab, source.clone());
    let [edited, added, removed] = [a[0], a[1], a[2]];
    let fields = BTreeSet::from(["nav_agent_3d.enabled".into(), "nav_agent_3d.speed".into()]);
    let presence = BTreeSet::from(["nav_agent_3d".into()]);
    let mut log = TransactionLog::default();

    log.apply(&mut world, batch(vec![set_agent(edited, Some(custom)), set_agent(added, Some(custom)), set_agent(removed, None)])).unwrap();
    assert_eq!(keys(&world, edited), &fields);
    assert_eq!(keys(&world, added), &presence);
    assert_eq!(keys(&world, removed), &presence);
    assert_eq!(world.get::<NavAgent3D>(b[0]), Some(&original));
    assert!(b.iter().all(|&peer| keys(&world, peer).is_empty()));
    log.undo(&mut world).unwrap();
    assert!(a.iter().all(|&member| keys(&world, member).is_empty()));
    assert_eq!(world.get::<NavAgent3D>(edited), Some(&original));
    assert!(world.get::<NavAgent3D>(added).is_none());
    assert_eq!(world.get::<NavAgent3D>(removed), Some(&original));
    log.redo(&mut world).unwrap();
    assert_eq!(keys(&world, edited), &fields);
    assert_eq!(world.get::<NavAgent3D>(edited), Some(&custom));

    world.entity_mut(edited).insert(active_path(Vec3::X * 5.0));
    let saved = crate::capture_scene_document(&mut world, "Linked navigation agents");
    let ids = [edited, added, removed, b[0], b[1], b[2]].map(|entity| crate::scene_record_id(&world, entity).unwrap());
    let mut document = ron::from_str(&ron::to_string(&saved).unwrap()).unwrap();
    let mut registry = world.remove_resource::<crate::PrefabSourceRegistry>().unwrap();
    let state = registry.get(&source).unwrap().state.clone();
    prefab.entities[0].nav_agent_3d = Some(updated);
    prefab.entities[2].nav_agent_3d = Some(updated);
    registry.remember(source, state, prefab);
    crate::prefab_diff::reconcile_scene_prefabs(&mut document, &mut registry).unwrap();
    let mut reopened = World::new();
    reopened.insert_resource(registry);
    let entities = crate::format::try_restore_scene_snapshot(&mut reopened, &document).unwrap();
    let [edited, added, removed, peer, peer_absent, peer_present] = ids.map(|id| entities[&id]);
    let inherited = NavAgent3D { acceleration: updated.acceleration, ..custom };
    assert_eq!(reopened.get::<NavAgent3D>(edited), Some(&inherited));
    assert!(reopened.get::<NavAgentRuntime3D>(edited).is_none());
    assert_eq!(reopened.get::<NavAgent3D>(peer), Some(&updated));
    assert_eq!(reopened.get::<NavAgent3D>(peer_present), Some(&updated));
    assert!(reopened.get::<NavAgent3D>(peer_absent).is_none());
    assert!([peer, peer_absent, peer_present].iter().all(|&peer| keys(&reopened, peer).is_empty()));
    assert_eq!(reopened.get::<NavAgent3D>(added), Some(&custom));
    assert!(reopened.get::<NavAgent3D>(removed).is_none());
    assert_eq!(keys(&reopened, edited), &fields);
    assert_eq!(keys(&reopened, added), &presence);
    assert_eq!(keys(&reopened, removed), &presence);

    let mut log = TransactionLog::default();
    log.apply(&mut reopened, batch(vec![field(edited, "nav_agent_3d.speed"), component(added, "nav_agent_3d"), component(removed, "nav_agent_3d")])).unwrap();
    let after_revert = NavAgent3D { enabled: false, ..updated };
    assert_eq!(reopened.get::<NavAgent3D>(edited), Some(&after_revert));
    assert_eq!(keys(&reopened, edited), &BTreeSet::from(["nav_agent_3d.enabled".into()]));
    assert!(reopened.get::<NavAgent3D>(added).is_none() && keys(&reopened, added).is_empty());
    assert_eq!(reopened.get::<NavAgent3D>(removed), Some(&updated));
    assert!(keys(&reopened, removed).is_empty());
    log.undo(&mut reopened).unwrap();
    assert_eq!(reopened.get::<NavAgent3D>(edited), Some(&inherited));
    assert_eq!(keys(&reopened, edited), &fields);
    assert_eq!(keys(&reopened, added), &presence);
    assert_eq!(keys(&reopened, removed), &presence);
    log.redo(&mut reopened).unwrap();
    assert_eq!(reopened.get::<NavAgent3D>(edited), Some(&after_revert));
    assert!(reopened.get::<NavAgent3D>(added).is_none());
    assert_eq!(reopened.get::<NavAgent3D>(removed), Some(&updated));
}

#[test]
fn prefab_nav_agent_removal_rolls_back_active_path_when_batch_fails() {
    let (mut world, a, b) = fixture();
    let [owner, peer] = [a[0], b[0]];
    let mut log = TransactionLog::default();
    let agent = NavAgent3D::default();
    one(&mut log, &mut world, set_agent(owner, Some(agent)));
    let presence = BTreeSet::from(["nav_agent_3d".into()]);
    assert_eq!(keys(&world, owner), &presence);
    let original_path = active_path(Vec3::X * 5.0);
    world.entity_mut(owner).insert(original_path.clone());
    let mut image = world.get::<UiImage>(peer).unwrap().clone();
    image.fill.amount = f32::NAN;
    let undo_id = log.last_undo_id();

    for remove in [set_agent(owner, None), component(owner, "nav_agent_3d")] {
        let result = log.apply_with_follow_up(&mut world, batch(vec![remove]), |world| {
            assert!(world.get::<NavAgent3D>(owner).is_none());
            assert!(world.get::<NavAgentRuntime3D>(owner).is_none());
            vec![edit(peer, CanvasComponentEdit::Image(Some(image.clone())))]
        });
        assert!(matches!(result, Err(TxError::PrefabField(crate::prefab_diff::PrefabDiffError::NonFinite))));
        assert_eq!(world.get::<NavAgent3D>(owner), Some(&agent));
        assert_eq!(keys(&world, owner), &presence);
        let runtime = world.get::<NavAgentRuntime3D>(owner).unwrap();
        assert_eq!(runtime.destination, original_path.destination);
        assert_eq!(runtime.waypoints, original_path.waypoints);
        assert_eq!(runtime.last_path_status, original_path.last_path_status);
        assert_eq!(runtime.current_segment, original_path.current_segment);
        assert_eq!(runtime.state, original_path.state);
        assert!(world.get::<NavAgent3D>(peer).is_none() && world.get::<NavAgentRuntime3D>(peer).is_none());
        assert!(keys(&world, peer).is_empty());
        assert_eq!(fill(&world, peer).amount, 0.25);
        assert_eq!(log.last_undo_id(), undo_id);
    }
}

#[test]
fn prefab_nav_agent_rejects_invalid_input_in_preview_and_apply() {
    let (mut world, a, _) = fixture();
    let linked = a[0];
    let original = NavAgent3D::default();
    let ordinary = world.spawn((SceneName("Ordinary agent".into()), original)).id();
    let mut log = TransactionLog::default();
    one(&mut log, &mut world, set_agent(linked, Some(original)));
    let mut path = active_path(Vec3::X * 5.0);
    path.velocity = Vec3::Z * 3.0;
    path.current_speed = 3.0;
    for owner in [ordinary, linked] { world.entity_mut(owner).insert(path.clone()); }
    let history = (log.last_undo_id(), log.undo_len(), log.redo_len());
    let linked_keys = keys(&world, linked).clone();
    let record = crate::format::capture_document_record(&mut world, linked).unwrap();

    type AgentField = fn(&mut NavAgent3D) -> &mut f32;
    let cases: [(&str, AgentField, f32); 8] = [
        ("nav_agent_3d.speed", |agent| &mut agent.speed, -1.0),
        ("nav_agent_3d.speed", |agent| &mut agent.speed, f32::NAN),
        ("nav_agent_3d.acceleration", |agent| &mut agent.acceleration, 0.0),
        ("nav_agent_3d.acceleration", |agent| &mut agent.acceleration, f32::INFINITY),
        ("nav_agent_3d.angular_speed_deg", |agent| &mut agent.angular_speed_deg, -1.0),
        ("nav_agent_3d.stopping_distance", |agent| &mut agent.stopping_distance, -1.0),
        ("nav_agent_3d.base_offset", |agent| &mut agent.base_offset, -101.0),
        ("nav_agent_3d.base_offset", |agent| &mut agent.base_offset, 101.0),
    ];
    for (key, select, value) in cases {
        let mut invalid = original;
        *select(&mut invalid) = value;
        let mut ops = vec![set_agent(ordinary, Some(invalid)), set_agent(linked, Some(invalid))];
        if value.is_finite() {
            let value = PrefabFieldValue::new(&value).unwrap();
            let mut edited = record.clone();
            assert!(write_prefab_field(&mut edited, &key.parse().unwrap(), Some(&value)).is_err(), "{key}");
            assert_eq!(edited.nav_agent_3d, Some(original));
            ops.push(SceneOp::SetPrefabField { entity_bits: linked.to_bits(), field_key: key.into(), value: Some(value) });
        } else { assert!(PrefabFieldValue::new(&value).is_err(), "{key}"); }
        for op in ops {
            let tx = batch(vec![op]);
            assert!(!log.dry_run(&world, &tx).valid, "{key} accepted by dry run");
            assert!(log.apply(&mut world, tx).is_err(), "{key} accepted by apply");
            assert_eq!((log.last_undo_id(), log.undo_len(), log.redo_len()), history);
            assert_eq!(keys(&world, linked), &linked_keys);
            for owner in [ordinary, linked] {
                assert_eq!(world.get::<NavAgent3D>(owner), Some(&original));
                let runtime = world.get::<NavAgentRuntime3D>(owner).unwrap();
                assert_eq!((runtime.state, runtime.destination, runtime.last_path_status), (path.state, path.destination, path.last_path_status));
                assert_eq!((runtime.current_segment, &runtime.waypoints), (path.current_segment, &path.waypoints));
                assert_eq!((runtime.velocity, runtime.current_speed), (path.velocity, path.current_speed));
            }
        }
    }

    for base_offset in [-100.0, 100.0] {
        let boundary = NavAgent3D { speed: 0.0, acceleration: 0.01, base_offset, ..original };
        let tx = batch([ordinary, linked].map(|owner| set_agent(owner, Some(boundary))).into());
        assert!(log.dry_run(&world, &tx).valid);
        log.apply(&mut world, tx).unwrap();
        for owner in [ordinary, linked] { assert_eq!(world.get::<NavAgent3D>(owner), Some(&boundary)); }
    }
}

#[test]
fn prefab_nav_agent_historical_negative_value_survives_unrelated_edits_and_undo() {
    let root = record(10, "Legacy agent", "nav_agent_3d: Some((speed: -2.0))");
    let legacy = root.nav_agent_3d.unwrap();
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Legacy agent".into(), entities: vec![root] };
    let source = crate::PrefabSourceRef { guid: None, path: "assets/LegacyAgent.prefab.ron".into() };
    let (mut world, linked, _) = instantiate_pair(&prefab, source);
    let ordinary = world.spawn((SceneName("Ordinary agent".into()), legacy)).id();
    let document = crate::capture_scene_document(&mut world, "Legacy navigation agents");
    let ids = [ordinary, linked[0]].map(|owner| crate::scene_record_id(&world, owner).unwrap());
    let document = ron::from_str(&ron::to_string(&document).unwrap()).unwrap();
    let restored = crate::format::try_restore_scene_snapshot(&mut world, &document).unwrap();
    let owners = ids.map(|id| restored[&id]);
    for owner in owners { assert_eq!(world.get::<NavAgent3D>(owner), Some(&legacy)); }

    let mut log = TransactionLog::default();
    let edited = NavAgent3D { acceleration: 2.0, ..legacy };
    let set_field = SceneOp::SetPrefabField {
        entity_bits: owners[1].to_bits(), field_key: "nav_agent_3d.acceleration".into(), value: Some(PrefabFieldValue::new(&edited.acceleration).unwrap()),
    };
    for linked_edit in [set_agent(owners[1], Some(edited)), set_field] {
        let tx = batch(vec![set_agent(owners[0], Some(edited)), linked_edit]);
        assert!(log.dry_run(&world, &tx).valid);
        log.apply(&mut world, tx).unwrap();
        for owner in owners { assert_eq!(world.get::<NavAgent3D>(owner), Some(&edited)); }
        assert_eq!(keys(&world, owners[1]), &BTreeSet::from(["nav_agent_3d.acceleration".into()]));
        log.undo(&mut world).unwrap();
        for owner in owners { assert_eq!(world.get::<NavAgent3D>(owner), Some(&legacy)); }
        assert!(keys(&world, owners[1]).is_empty());
    }
}

#[test]
fn prefab_nav_agent_preview_tracks_presence_and_prior_edits_in_the_same_batch() {
    let (mut world, linked, _) = fixture();
    let owner = linked[0];
    let mut log = TransactionLog::default();
    let agent = NavAgent3D::default();
    let speed = |value: f32| SceneOp::SetPrefabField {
        entity_bits: owner.to_bits(), field_key: "nav_agent_3d.speed".into(), value: Some(PrefabFieldValue::new(&value).unwrap()),
    };
    let tx = batch(vec![set_agent(owner, Some(agent)), speed(agent.speed), speed(7.0), set_agent(owner, Some(NavAgent3D { speed: 7.0, ..agent }))]);
    let preview = log.dry_run(&world, &tx);
    assert!(preview.valid);
    assert_eq!(preview.mutations, 2);
    log.apply(&mut world, tx).unwrap();
    let history = log.last_undo_id();
    for tx in [batch(vec![set_agent(owner, None), speed(1.0)]), batch(vec![speed(2.0), speed(-1.0)])] {
        assert!(!log.dry_run(&world, &tx).valid);
        assert!(log.apply(&mut world, tx).is_err());
        assert_eq!(world.get::<NavAgent3D>(owner).unwrap().speed, 7.0);
        assert_eq!(log.last_undo_id(), history);
    }
    log.undo(&mut world).unwrap();
    assert!(world.get::<NavAgent3D>(owner).is_none());
    assert!(keys(&world, owner).is_empty());
}

#[test]
fn prefab_nav_agent_nan_payload_survives_repair_revert_and_history() {
    let mut root = record(10, "Legacy agent", "");
    let invalid = f32::from_bits(0x7fc0_0042);
    root.nav_agent_3d = Some(NavAgent3D { speed: invalid, ..Default::default() });
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Legacy".into(), entities: vec![root] };
    let source = crate::PrefabSourceRef { guid: None, path: "assets/Legacy.prefab.ron".into() };
    let (mut world, linked, _) = instantiate_pair(&prefab, source);
    let owner = linked[0];
    let read = |world: &World| world.get::<NavAgent3D>(owner).unwrap().speed.to_bits();
    let mut log = TransactionLog::default();
    let legacy = *world.get::<NavAgent3D>(owner).unwrap();
    assert_eq!(one(&mut log, &mut world, set_agent(owner, Some(legacy))), NOOP_TRANSACTION_ID);
    one(&mut log, &mut world, set_agent(owner, Some(NavAgent3D { speed: 2.0, ..legacy })));
    assert_eq!(read(&world), 2.0f32.to_bits());
    assert!(log.apply(&mut world, batch(vec![set_agent(owner, Some(legacy))])).is_err());
    one(&mut log, &mut world, field(owner, "nav_agent_3d.speed"));
    assert_eq!(read(&world), invalid.to_bits());
    assert!(keys(&world, owner).is_empty());
    log.undo(&mut world).unwrap();
    assert_eq!(read(&world), 2.0f32.to_bits());
    log.redo(&mut world).unwrap();
    assert_eq!(read(&world), invalid.to_bits());
}

#[test]
fn prefab_navmesh_obstacle_preserves_sparse_variant_and_instance_overrides() {
    use crate::{NavMeshObstacle3D, prefab_variant::{PREFAB_VARIANT_SCHEMA_VERSION, PrefabVariantDocument, PrefabVariantError, PrefabVariantOp}};
    let original = NavMeshObstacle3D::default();
    let mut root = record(10, "Obstacle", "");
    root.navmesh_obstacle_3d = Some(original);
    let mut prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Door".into(), entities: vec![root] };
    let source = crate::PrefabSourceRef { guid: None, path: "assets/Door.prefab.ron".into() };
    let key = "navmesh_obstacle_3d.size".parse().unwrap();
    let custom = NavMeshObstacle3D { size: [0.5, 2.0, 3.0], ..original };
    let legacy = PrefabVariantDocument { schema_version: 99, name: "Wide door".into(), base: source.clone(), patches: vec![] };
    assert!(matches!(legacy.to_ron(), Err(PrefabVariantError::UnsupportedVersion(99))));
    let mut variant = PrefabVariantDocument { schema_version: PREFAB_VARIANT_SCHEMA_VERSION, name: "Wide door".into(), base: source.clone(), patches: vec![] };
    let value = PrefabFieldValue::new(&custom.size).unwrap();
    variant.set_patch(10, &key, Some(PrefabVariantOp::set(&value).unwrap())).unwrap();
    let saved = variant.to_ron_for_save().unwrap();
    let loaded = PrefabVariantDocument::from_ron(&saved).unwrap();
    assert_eq!(loaded.schema_version, PREFAB_VARIANT_SCHEMA_VERSION);
    let carve = "navmesh_obstacle_3d.carve".parse().unwrap();
    let value = PrefabFieldValue::new(&true).unwrap();
    variant.set_patch(10, &carve, Some(PrefabVariantOp::set(&value).unwrap())).unwrap();
    let carved = PrefabVariantDocument::from_ron(&variant.to_ron_for_save().unwrap()).unwrap();
    assert_eq!(carved.schema_version, PREFAB_VARIANT_SCHEMA_VERSION);
    assert_eq!(carved.materialize(&prefab).unwrap().template.entities[0].navmesh_obstacle_3d, Some(NavMeshObstacle3D { carve: true, ..custom }));
    let changed_center = [1.0, 2.0, 3.0];
    prefab.entities[0].navmesh_obstacle_3d = Some(NavMeshObstacle3D { center: changed_center, ..original });
    let materialized = loaded.materialize(&prefab).unwrap();
    assert_eq!(materialized.template.entities[0].navmesh_obstacle_3d, Some(NavMeshObstacle3D { center: changed_center, ..custom }));
    assert!(materialized.effective_keys.get(&10).unwrap().contains(&key));
    let (mut world, a, b) = instantiate_pair(&prefab, source);
    let edited = NavMeshObstacle3D { enabled: false, center: changed_center, ..custom };
    let mut log = TransactionLog::default();
    log.apply(&mut world, batch(vec![SceneOp::SetNavMeshObstacle3D { entity_bits: a[0].to_bits(), obstacle: Some(edited) }])).unwrap();
    assert_eq!(world.get::<NavMeshObstacle3D>(a[0]), Some(&edited));
    assert_eq!(keys(&world, a[0]), &BTreeSet::from(["navmesh_obstacle_3d.enabled".into(), "navmesh_obstacle_3d.size".into()]));
    assert!(keys(&world, b[0]).is_empty());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<NavMeshObstacle3D>(a[0]), world.get::<NavMeshObstacle3D>(b[0]));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<NavMeshObstacle3D>(a[0]), Some(&edited));
}
