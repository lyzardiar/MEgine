use super::*;
use crate::{AgentState, NavAgent3D, NavAgentRuntime3D, NavPathStatus3D};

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
