use super::*;
use crate::{PrefabSourceRef, SceneOp, TransactionBatch, TransactionLog, capture_prefab_subtree, capture_scene_subtree, instantiate_linked_prefab, scene_record_id};
use crate::prefab_diff::PrefabFieldValue;
use me_render::{LodGroup, LodMemberRef};

const LEGACY_RON: &str = r#"(schema_version:41,name:"LOD Archive",entities:[
    (stable_id:10,name:"Group",tag:"",translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0)),
    (stable_id:20,parent_id:Some(10),name:"Member",tag:"",translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0),
     mesh:Some((mesh_id:0,base_color:(1.0,1.0,1.0,1.0),metallic:0.0,roughness:0.5,emissive:(0.0,0.0,0.0),shading_model:0))),
])"#;

fn authored_scene() -> SceneAsset {
    let mut scene = decode_scene_ron(LEGACY_RON).unwrap();
    scene.entities[0].lod_group = Some(SerializedLodGroup { local_center: [2.0, 3.0, 4.0], local_diameter: 6.0, levels: vec![
        SerializedLodLevel { min_screen_height: 0.5, members: vec![SerializedLodMemberRef::Entity(20), SerializedLodMemberRef::Missing(20)], fade_transition_width: 0.0 },
        SerializedLodLevel { min_screen_height: 0.0625, members: Vec::new(), fade_transition_width: 0.0 },
    ], fade_mode: SerializedLodFadeMode::None });
    scene
}

fn group(world: &World, owner: Entity) -> &LodGroup { world.get(owner).unwrap() }

fn apply(log: &mut TransactionLog, world: &mut World, ops: Vec<SceneOp>) -> Vec<Entity> {
    log.apply(world, TransactionBatch { label: "LOD archive".into(), ops }).unwrap().1
}

#[test]
fn lod_archive_ron_binary_and_play_preserve_author_data() {
    let legacy = decode_scene_ron(LEGACY_RON).unwrap();
    assert!(legacy.entities.iter().all(|row| row.lod_group.is_none()));
    assert!(!ron::to_string(&legacy).unwrap().contains("lod_group"));

    let authored = authored_scene();
    let ron = ron::to_string(&authored).unwrap();
    assert!(ron.contains("lod_group"));
    let bytes = encode_scene_bin(&authored).unwrap();
    assert_eq!(&bytes[..8], me_scene::format::SCENE_BIN_MAGIC);
    for scene in [decode_scene_ron(&ron).unwrap(), decode_scene_bin(&bytes).unwrap()] {
        assert_eq!(scene, authored);
        let mut world = World::new();
        // Ensure the runtime handles cannot be confused with the source IDs.
        world.spawn_empty();
        let ids = restore_scene_snapshot(&mut world, &scene);
        let (owner, member) = (ids[&10], ids[&20]);
        let level = &group(&world, owner).levels[0];
        assert_eq!(level.members, [LodMemberRef::Resolved { entity: member, stable_id: 20 }, LodMemberRef::Missing(20)]);
        let snapshot = capture_scene_snapshot(&mut world, &scene.name);
        world.get_mut::<LodGroup>(owner).unwrap().levels.clear();
        let restored = restore_scene_snapshot(&mut world, &snapshot);
        assert_eq!(group(&world, restored[&owner.to_bits()]).levels[0].members,
            [LodMemberRef::Resolved { entity: restored[&member.to_bits()], stable_id: 20 }, LodMemberRef::Missing(20)]);
        assert_eq!(capture_scene_document(&mut world, &scene.name), authored);
    }
}

#[test]
fn lod_archive_missing_survives_reopen_and_only_detached_slots_reconnect_on_undo() {
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &authored_scene());
    let (owner, member) = (ids[&10], ids[&20]);
    let mut log = TransactionLog::default();
    apply(&mut log, &mut world, vec![SceneOp::Despawn { entity_bits: member.to_bits() }]);
    assert_eq!(group(&world, owner).levels[0].members, [LodMemberRef::Missing(20); 2]);
    let replacement = world.spawn((LocalTransform::IDENTITY, ParentEntity(owner), SceneName("Member".into()), MeshRenderer::default())).id();
    let deleted = capture_scene_document(&mut world, "Deleted");
    assert_ne!(scene_record_id(&world, replacement), Some(20));
    let ron = decode_scene_ron(&ron::to_string(&deleted).unwrap()).unwrap();
    let bin = decode_scene_bin(&encode_scene_bin(&deleted).unwrap()).unwrap();
    for disk in [ron, bin] {
        let mut reopened = World::new();
        let ids = restore_scene_snapshot(&mut reopened, &disk);
        assert_eq!(group(&reopened, ids[&10]).levels[0].members, [LodMemberRef::Missing(20); 2]);
    }

    log.undo(&mut world).unwrap();
    let LodMemberRef::Resolved { entity: restored, stable_id: 20 } = group(&world, owner).levels[0].members[0] else { panic!("member was not restored"); };
    assert_ne!(restored, replacement);
    assert_ne!(restored, member);
    assert_eq!(scene_record_id(&world, restored), Some(20));
    assert_eq!(group(&world, owner).levels[0].members[1], LodMemberRef::Missing(20));
    log.redo(&mut world).unwrap();
    assert_eq!(group(&world, owner).levels[0].members, [LodMemberRef::Missing(20); 2]);
}

#[test]
fn lod_archive_clipboard_and_prefab_bind_their_own_members() {
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &authored_scene());
    let mut log = TransactionLog::default();
    let subtree = capture_scene_subtree(&mut world, ids[&10]).unwrap();
    let pasted = apply(&mut log, &mut world, vec![SceneOp::PasteSubtree { subtree: Box::new(subtree.clone()), parent: None, root_offset: [0.0; 3] }]);
    let pasted_id = scene_record_id(&world, pasted[1]).unwrap();
    assert_ne!(pasted_id, 20);
    assert_eq!(group(&world, pasted[0]).levels[0].members, [LodMemberRef::Resolved { entity: pasted[1], stable_id: pasted_id }, LodMemberRef::Missing(20)]);
    log.undo(&mut world).unwrap();
    log.redo(&mut world).unwrap();
    assert!(capture_scene_document(&mut world, "Redo").entities.iter().any(|record| record.stable_id != 10
        && record.lod_group.as_ref().is_some_and(|group| group.levels[0].members == [SerializedLodMemberRef::Entity(pasted_id), SerializedLodMemberRef::Missing(20)])));

    let mut other = World::new();
    other.spawn_empty();
    let pasted = apply(&mut TransactionLog::default(), &mut other, vec![SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [0.0; 3] }]);
    let other_id = scene_record_id(&other, pasted[1]).unwrap();
    assert_eq!(group(&other, pasted[0]).levels[0].members, [LodMemberRef::Resolved { entity: pasted[1], stable_id: other_id }, LodMemberRef::Missing(20)]);

    let template = capture_prefab_subtree(&mut world, ids[&10]).unwrap().prefab;
    let prefab: PrefabAsset = ron::from_str(&ron::to_string(&template).unwrap()).unwrap();
    let source = PrefabSourceRef { guid: None, path: "assets/LOD.prefab.ron".into() };
    for _ in 0..2 {
        let instance = instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::ZERO).unwrap();
        let id = scene_record_id(&world, instance[1]).unwrap();
        assert_ne!(id, 20);
        assert_eq!(group(&world, instance[0]).levels[0].members, [LodMemberRef::Resolved { entity: instance[1], stable_id: id }, LodMemberRef::Missing(20)]);
    }
}

#[test]
fn lod_archive_prefab_field_revert_remaps_template_members() {
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &authored_scene());
    let prefab = capture_prefab_subtree(&mut world, ids[&10]).unwrap().prefab;
    let source = PrefabSourceRef { guid: None, path: "assets/LOD.prefab.ron".into() };
    let instance = instantiate_linked_prefab(&mut world, &prefab, source, Vec3::ZERO).unwrap();
    let member_id = scene_record_id(&world, instance[1]).unwrap();
    let key = "lod_group.levels".to_owned();
    let mut log = TransactionLog::default();
    let levels = vec![SerializedLodLevel { min_screen_height: 0.25, members: vec![SerializedLodMemberRef::Missing(member_id)], fade_transition_width: 0.0 }];
    let value = Some(PrefabFieldValue::new(&levels).unwrap());
    apply(&mut log, &mut world, vec![SceneOp::SetPrefabField { entity_bits: instance[0].to_bits(), field_key: key.clone(), value }]);
    assert_eq!(group(&world, instance[0]).levels[0].members, [LodMemberRef::Missing(member_id)]);
    apply(&mut log, &mut world, vec![SceneOp::RevertPrefabField { entity_bits: instance[0].to_bits(), field_key: key }]);
    assert_eq!(group(&world, instance[0]).levels[0].members,
        [LodMemberRef::Resolved { entity: instance[1], stable_id: member_id }, LodMemberRef::Missing(20)]);
    log.undo(&mut world).unwrap();
    assert_eq!(group(&world, instance[0]).levels[0].members, [LodMemberRef::Missing(member_id)]);
}
