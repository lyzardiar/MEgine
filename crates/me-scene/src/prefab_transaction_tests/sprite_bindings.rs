use super::*;
use crate::{SerializedSpriteIk2D, SerializedSpriteSkin2D, SerializedTwoBoneIkChain2D};
use me_base::AssetGuid;
use me_ecs::SceneRecordId;
use me_render::{RuntimeIkTargetBinding, SerializedIkTargetBinding, SpriteIk2D, SpriteSkin2D, sprite_skin::{SharedSpriteSkeleton2D, SpritePartMember2D}};

fn sprite_fixture() -> (World, Vec<Entity>, Vec<Entity>) {
    let mut root = record(10, "Skeleton", "");
    root.shared_sprite_skeleton_2d = Some(SharedSpriteSkeleton2D {
        library_guid: AssetGuid::from_hash(b"original library"), library_path: "assets/original.spriteparts.ron".into(),
    });
    let mut member = record(11, "Arm", "parent_id: Some(10)");
    member.sprite_skin_2d = Some(SerializedSpriteSkin2D {
        shared_member: Some(SpritePartMember2D { group_root_id: 10, category_id: 20, part_id: 201 }), ..Default::default()
    });
    member.sprite_ik_2d = Some(SerializedSpriteIk2D { next_solver_id: 2, solvers: vec![
        SerializedTwoBoneIkChain2D { id: 1, target: SerializedIkTargetBinding::Entity(12), ..Default::default() },
    ], ..Default::default() });
    let target = record(12, "IK target", "parent_id: Some(10), sibling_index: 1");
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Sprites".into(), entities: vec![root, member, target] };
    instantiate_pair(&prefab, crate::PrefabSourceRef { guid: None, path: "assets/Sprites.prefab.ron".into() })
}

fn ik(world: &World, host: Entity) -> &SpriteIk2D { world.get::<SpriteIk2D>(host).unwrap() }
fn skin(world: &World, host: Entity) -> &SpriteSkin2D { world.get::<SpriteSkin2D>(host).unwrap() }

#[test]
fn prefab_sprite_skin_refresh_reserves_orphan_roots_and_inherits_unedited_fields() {
    let (mut world, a, b) = sprite_fixture();
    let mut saved = capture_scene_document(&mut world, "Orphan");
    let host = record_id(&world, a[1]);
    let peer = record_id(&world, b[1]);
    let local = saved.entities.iter_mut().find(|row| row.stable_id == host).unwrap();
    local.sprite_skin_2d.as_mut().unwrap().shared_member.as_mut().unwrap().group_root_id = 1;
    let link = local.prefab_link.as_mut().unwrap();
    link.overridden_fields.insert("sprite_skin_2d.binding".into());
    let source = link.source.clone();
    let mut registry = world.remove_resource::<PrefabSourceRegistry>().unwrap();
    let entry = registry.get(&source).unwrap();
    let mut prefab = entry.template.clone().unwrap();
    let skin = prefab.entities[1].sprite_skin_2d.as_mut().unwrap();
    skin.enabled = false;
    skin.shared_member.as_mut().unwrap().part_id = 301;
    prefab.entities.push(record(13, "New bone", "parent_id: Some(10), sibling_index: 2"));
    registry.remember(source, entry.state.clone(), prefab);

    let report = reconcile_scene_prefabs(&mut saved, &mut registry).unwrap();
    assert_eq!(report.added_entities, 2);
    assert!(saved.entities.iter().all(|r| r.stable_id != 1));
    let read = |id| saved.entities.iter().find(|r| r.stable_id == id).unwrap().sprite_skin_2d.as_ref().unwrap();
    assert!(!read(host).enabled && !read(peer).enabled);
    let own = read(host).shared_member.unwrap();
    let other = read(peer).shared_member.unwrap();
    assert_eq!((own.group_root_id, own.part_id), (1, 201));
    assert_eq!((other.group_root_id, other.part_id), (record_id(&world, b[0]), 301));
}

#[test]
fn prefab_sprite_ik_fields_revert_to_the_instance_target() {
    let (mut world, a, b) = sprite_fixture();
    let original = ik(&world, a[1]).clone();
    let peer = ik(&world, b[1]).clone();
    let mut log = TransactionLog::default();
    let edited = SerializedSpriteIk2D { enabled: false, weight: 0.25, next_solver_id: 8, solvers: vec![
        SerializedTwoBoneIkChain2D { id: 7, name: "Wrist".into(), ..Default::default() },
    ] };
    one(&mut log, &mut world, SceneOp::SetSpriteIk2D { entity_bits: a[1].to_bits(), value: Some(edited) });
    let overridden = BTreeSet::from(["sprite_ik_2d.enabled".into(), "sprite_ik_2d.weight".into(), "sprite_ik_2d.solvers".into()]);
    assert_eq!(keys(&world, a[1]), &overridden);
    let custom = ik(&world, a[1]).clone();
    assert_eq!((custom.enabled, custom.weight, custom.next_solver_id, custom.solvers[0].id), (false, 0.25, 8, 7));

    one(&mut log, &mut world, field(a[1], "sprite_ik_2d.solvers"));
    assert_eq!(ik(&world, a[1]).solvers, original.solvers);
    assert_eq!(ik(&world, a[1]).solvers[0].target.resolve_target(&world), Some(a[2]));
    assert_eq!(ik(&world, a[1]).next_solver_id, 8);
    assert!(!keys(&world, a[1]).contains("sprite_ik_2d.solvers"));
    log.undo(&mut world).unwrap();
    assert_eq!(ik(&world, a[1]), &custom);
    assert_eq!(keys(&world, a[1]), &overridden);
    log.redo(&mut world).unwrap();
    assert_eq!(ik(&world, a[1]).solvers, original.solvers);

    one(&mut log, &mut world, component(a[1], "sprite_ik_2d"));
    assert_eq!(ik(&world, a[1]), &original);
    assert!(keys(&world, a[1]).is_empty());
    assert_eq!(ik(&world, b[1]), &peer);
    assert_eq!(ik(&world, b[1]).solvers[0].target.resolve_target(&world), Some(b[2]));
    assert!(keys(&world, b[1]).is_empty());
}

#[test]
fn prefab_sprite_ik_legacy_nan_bits_survive_repair_revert_and_undo() {
    let mut root = record(10, "Legacy IK", "");
    let invalid = f32::from_bits(0x7fc0_0042);
    let old = SerializedSpriteIk2D { weight: invalid, next_solver_id: 3, solvers: vec![SerializedTwoBoneIkChain2D {
        id: 2, weight: invalid, effector: me_render::IkEffector2D::LocalOffset { offset: [invalid, 1.0] }, ..Default::default()
    }], ..Default::default() };
    root.sprite_ik_2d = Some(old.clone());
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Legacy".into(), entities: vec![root] };
    let (mut world, a, _) = instantiate_pair(&prefab, crate::PrefabSourceRef { guid: None, path: "assets/Legacy.prefab.ron".into() });
    let mut log = TransactionLog::default();
    let set = |value| SceneOp::SetSpriteIk2D { entity_bits: a[0].to_bits(), value: Some(value) };
    let unchanged = batch(vec![set(old.clone())]);
    assert_eq!(log.dry_run(&world, &unchanged).mutations, 0);
    assert_eq!(log.apply(&mut world, unchanged).unwrap().0, NOOP_TRANSACTION_ID);
    one(&mut log, &mut world, set(SerializedSpriteIk2D::default()));
    assert!(log.apply(&mut world, batch(vec![set(old)])).is_err());
    one(&mut log, &mut world, component(a[0], "sprite_ik_2d"));
    let check = |world: &World| {
        let ik = ik(world, a[0]);
        let chain = &ik.solvers[0];
        let me_render::IkEffector2D::LocalOffset { offset } = chain.effector else { panic!("expected offset") };
        assert_eq!([ik.weight, chain.weight, offset[0]].map(f32::to_bits), [invalid.to_bits(); 3]);
        assert!(keys(world, a[0]).is_empty());
    };
    check(&world);
    log.undo(&mut world).unwrap();
    assert!(ik(&world, a[0]).solvers.is_empty());
    log.redo(&mut world).unwrap();
    check(&world);
}

#[test]
fn prefab_sprite_ik_target_redo_preserves_id_and_rejects_conflict() {
    let (mut world, a, b) = sprite_fixture();
    let original = ik(&world, a[1]).solvers[0].target;
    let peer = ik(&world, b[1]).solvers[0].target;
    let mut log = TransactionLog::default();
    let local = LocalTransform { translation: [1.0, 2.0, 0.0], ..LocalTransform::IDENTITY };
    let (_, spawned) = log.apply(&mut world, batch(vec![SceneOp::CreateSpriteIkTarget2D {
        host_bits: a[1].to_bits(), solver_id: 1, name: "New IK target".into(), local,
    }])).unwrap();
    let [target] = spawned[..] else { panic!("expected one created IK target") };
    let id = record_id(&world, target);
    let solvers = BTreeSet::from(["sprite_ik_2d.solvers".into()]);
    assert_eq!(keys(&world, a[1]), &solvers);
    assert_eq!(ik(&world, a[1]).solvers[0].target, RuntimeIkTargetBinding::Entity { entity: target, stable_id: id });

    log.undo(&mut world).unwrap();
    assert!(world.get_entity(target).is_err());
    assert!(keys(&world, a[1]).is_empty());
    assert_eq!(ik(&world, a[1]).solvers[0].target, original);
    let blocker = world.spawn((LocalTransform::IDENTITY, SceneRecordId(id))).id();
    let count = world.entities().count_spawned();
    assert!(matches!(log.redo(&mut world), Err(TxError::InvalidSpriteIkTarget { host, .. }) if host == a[1].to_bits()));
    assert_eq!(world.entities().count_spawned(), count);
    assert_eq!(record_id(&world, blocker), id);
    assert!(keys(&world, a[1]).is_empty());
    assert_eq!(ik(&world, a[1]).solvers[0].target, original);
    world.despawn(blocker);

    log.redo(&mut world).unwrap();
    let RuntimeIkTargetBinding::Entity { entity: restored, stable_id } = ik(&world, a[1]).solvers[0].target else { panic!("expected a live IK target") };
    assert_ne!(restored, target);
    assert_eq!(stable_id, id);
    assert_eq!(record_id(&world, restored), id);
    assert_eq!(world.get::<LocalTransform>(restored), Some(&local));
    assert_eq!(keys(&world, a[1]), &solvers);
    assert_eq!(ik(&world, b[1]).solvers[0].target, peer);

    one(&mut log, &mut world, field(a[1], "sprite_ik_2d.solvers"));
    assert_eq!(ik(&world, a[1]).solvers[0].target, original);
    assert!(keys(&world, a[1]).is_empty());
    assert!(world.get_entity(restored).is_ok());
}

#[test]
fn prefab_sprite_skin_binding_and_shared_library_revert_atomically() {
    let (mut world, a, b) = sprite_fixture();
    let original_skin = skin(&world, a[1]).clone();
    let peer_skin = skin(&world, b[1]).clone();
    let original_library = world.get::<SharedSpriteSkeleton2D>(a[0]).unwrap().clone();
    let custom_skin = SpriteSkin2D {
        enabled: false, rig_guid: Some(AssetGuid::from_hash(b"single rig")), rig_path: "assets/arm.spriterig.ron".into(), shared_member: None,
    };
    let custom_library = SharedSpriteSkeleton2D {
        library_guid: AssetGuid::from_hash(b"other library"), library_path: "assets/other.spriteparts.ron".into(),
    };
    let skin_keys = BTreeSet::from(["sprite_skin_2d.binding".into(), "sprite_skin_2d.enabled".into()]);
    let library_key = BTreeSet::from(["shared_sprite_skeleton_2d.library".into()]);
    let mut log = TransactionLog::default();

    log.apply(&mut world, batch(vec![
        SceneOp::SetSpriteSkin2D { entity_bits: a[1].to_bits(), value: Some(SerializedSpriteSkin2D::from(&custom_skin)) },
        SceneOp::SetSharedSpriteSkeleton2D { entity_bits: a[0].to_bits(), value: Some(custom_library.clone()) },
    ])).unwrap();
    assert_eq!(skin(&world, a[1]), &custom_skin);
    assert_eq!(world.get::<SharedSpriteSkeleton2D>(a[0]), Some(&custom_library));
    assert_eq!(keys(&world, a[1]), &skin_keys);
    assert_eq!(keys(&world, a[0]), &library_key);

    log.apply(&mut world, batch(vec![field(a[1], "sprite_skin_2d.binding"), field(a[0], "shared_sprite_skeleton_2d.library")])).unwrap();
    let disabled_shared = SpriteSkin2D { enabled: false, ..original_skin.clone() };
    assert_eq!(skin(&world, a[1]), &disabled_shared);
    assert_eq!(skin(&world, a[1]).shared_member.unwrap().group_root_id, record_id(&world, a[0]));
    assert_eq!(world.get::<SharedSpriteSkeleton2D>(a[0]), Some(&original_library));
    assert_eq!(keys(&world, a[1]), &BTreeSet::from(["sprite_skin_2d.enabled".into()]));
    assert!(keys(&world, a[0]).is_empty());

    log.undo(&mut world).unwrap();
    assert_eq!(skin(&world, a[1]), &custom_skin);
    assert_eq!(world.get::<SharedSpriteSkeleton2D>(a[0]), Some(&custom_library));
    assert_eq!(keys(&world, a[1]), &skin_keys);
    assert_eq!(keys(&world, a[0]), &library_key);
    log.redo(&mut world).unwrap();
    assert_eq!(skin(&world, a[1]), &disabled_shared);

    one(&mut log, &mut world, component(a[1], "sprite_skin_2d"));
    assert_eq!(skin(&world, a[1]), &original_skin);
    assert_eq!(skin(&world, b[1]), &peer_skin);
    assert_eq!(skin(&world, b[1]).shared_member.unwrap().group_root_id, record_id(&world, b[0]));
    assert_eq!(world.get::<SharedSpriteSkeleton2D>(b[0]), Some(&original_library));
    assert!(a.iter().chain(&b).all(|&entity| keys(&world, entity).is_empty()));
}

#[test]
fn prefab_sprite_ik_preview_uses_staged_chains_and_rolls_back_invalid_batches() {
    let (mut world, a, _) = sprite_fixture();
    let mut log = TransactionLog::default();
    let host = a[1];
    let entity_bits = host.to_bits();
    let original = ik(&world, host).clone();
    let set = |solvers: Vec<SerializedTwoBoneIkChain2D>| SceneOp::SetPrefabField {
        entity_bits, field_key: "sprite_ik_2d.solvers".into(), value: Some(PrefabFieldValue::new(&solvers).unwrap()),
    };
    let create = |solver_id| SceneOp::CreateSpriteIkTarget2D { host_bits: entity_bits, solver_id, name: "Hand".into(), local: LocalTransform::IDENTITY };
    let chain = |id| SerializedTwoBoneIkChain2D { id, ..Default::default() };
    let tx = batch(vec![set(vec![chain(42)]), create(42)]);
    let preview = log.dry_run(&world, &tx);
    assert!(preview.valid);
    assert_eq!((preview.spawns, preview.mutations), (1, 2));
    assert_eq!(ik(&world, host), &original);
    let (_, created) = log.apply(&mut world, tx).unwrap();
    assert_eq!(ik(&world, host).next_solver_id, 43);
    assert_eq!(ik(&world, host).solvers[0].target.resolve_target(&world), Some(created[0]));
    log.undo(&mut world).unwrap();
    assert_eq!(ik(&world, host), &original);
    assert!(keys(&world, host).is_empty());
    for invalid in [
        set(vec![chain(0)]), set(vec![chain(3), chain(3)]), set((1..=17).map(chain).collect()),
        set(vec![SerializedTwoBoneIkChain2D { weight: 1.25, ..chain(3) }]),
        SceneOp::SetPrefabField { entity_bits, field_key: "sprite_ik_2d.weight".into(), value: Some(PrefabFieldValue::new(&-0.1_f32).unwrap()) },
        SceneOp::SetSpriteIk2D { entity_bits, value: Some(SerializedSpriteIk2D { weight: f32::NAN, ..Default::default() }) },
        SceneOp::SetSpriteIk2D { entity_bits, value: Some(SerializedSpriteIk2D { solvers: vec![SerializedTwoBoneIkChain2D {
            effector: me_render::IkEffector2D::LocalOffset { offset: [f32::INFINITY, 0.0] }, ..chain(4)
        }], ..Default::default() }) },
        create(1),
    ] {
        let tx = batch(vec![set(vec![chain(42)]), invalid]);
        assert!(!log.dry_run(&world, &tx).valid);
        assert!(log.apply(&mut world, tx).is_err());
        assert_eq!(ik(&world, host), &original);
        assert!(keys(&world, host).is_empty());
        assert_eq!((log.undo_len(), log.redo_len()), (0, 1));
    }
    log.redo(&mut world).unwrap();
    assert!(ik(&world, host).solvers[0].target.resolve_target(&world).is_some());
}

#[test]
fn prefab_sprite_skin_and_ik_legacy_recover_only_serializable_edits_after_projection() {
    use crate::prefab_diff::{legacy, merge};
    let mut source = record(11, "Arm", "parent_id: Some(10)");
    source.sprite_skin_2d = Some(SerializedSpriteSkin2D {
        shared_member: Some(SpritePartMember2D { group_root_id: 10, category_id: 20, part_id: 201 }), ..Default::default()
    });
    source.shared_sprite_skeleton_2d = Some(SharedSpriteSkeleton2D { library_guid: AssetGuid([3; 16]), library_path: "old".into() });
    source.sprite_ik_2d = Some(SerializedSpriteIk2D::default());
    let mut projected = source.clone();
    projected.sprite_skin_2d.as_mut().unwrap().shared_member.as_mut().unwrap().group_root_id = 100;
    for schema in [20, 21, 52, 53, 63, 64, 94] {
        let mut local = record(101, "Arm", "parent_id: Some(100)");
        let mut link = crate::SerializedPrefabLink {
            source: crate::PrefabSourceRef { guid: None, path: "assets/Sprites.prefab.ron".into() },
            instance_root_id: 100, source_entity_id: 11, overridden_fields: BTreeSet::new(),
        };
        legacy::mark(&mut link, schema);
        local.prefab_link = Some(link);
        let mut absent = local.clone();
        merge::inherit_with_keys(&mut absent, &projected, false).unwrap();
        assert_eq!(absent.sprite_skin_2d.is_none(), schema >= 21);
        assert_eq!(absent.shared_sprite_skeleton_2d.is_none(), schema >= 53);
        assert_eq!(absent.sprite_ik_2d.is_none(), schema >= 64);

        if schema >= 21 { local.sprite_skin_2d = Some(SerializedSpriteSkin2D::default()); }
        if schema >= 53 {
            local.sprite_skin_2d.clone_from(&source.sprite_skin_2d);
            local.shared_sprite_skeleton_2d.clone_from(&source.shared_sprite_skeleton_2d);
            local.shared_sprite_skeleton_2d.as_mut().unwrap().library_path = "moved".into();
            if schema > 53 { local.sprite_skin_2d.as_mut().unwrap().shared_member.as_mut().unwrap().part_id = 202; }
        }
        if schema >= 63 { local.sprite_ik_2d = Some(SerializedSpriteIk2D { weight: 0.4, ..Default::default() }); }
        legacy::repair_references(&mut local, &source, &projected);
        merge::inherit_with_keys(&mut local, &projected, false).unwrap();
        let member = local.sprite_skin_2d.unwrap().shared_member.unwrap();
        assert_eq!((member.group_root_id, member.part_id), (100, if schema > 53 { 202 } else { 201 }));
        let expected = if schema >= 63 { BTreeSet::from(["sprite_ik_2d.weight".into(), "sprite_skin_2d.binding".into()]) } else { BTreeSet::new() };
        assert_eq!(local.prefab_link.unwrap().overridden_fields, expected, "schema {schema}");
        assert_eq!(local.shared_sprite_skeleton_2d.unwrap().library_path, if schema >= 53 { "moved" } else { "old" });
    }
}
