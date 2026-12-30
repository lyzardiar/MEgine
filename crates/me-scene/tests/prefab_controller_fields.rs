//! Author: MiYu. Exercise stored controller fields through scene and Prefab persistence.

#![cfg(all(feature = "ron-format", feature = "physics-3d"))]

use me_base::Vec3;
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneRecordId, World};
use me_physics::{BodyKind, CharacterController3D, Collider3D, RigidBody3D};
use me_scene::format::{decode_scene_bin, decode_scene_ron, encode_scene_bin, prepare_scene_ron_canonical, try_restore_scene_snapshot};
use me_scene::{PrefabAsset, PrefabSourceRef, SceneAsset, SceneName, SceneOp, TransactionBatch, TransactionLog, capture_prefab_subtree, capture_scene_document, instantiate_linked_prefab, scene_record_id};
use me_script::model::{ScriptComponents, ScriptEntityRef, ScriptFieldEntry, ScriptFieldValue, ScriptSlot};
use std::path::Path;

const OWNER_ID: u64 = 100;
const MOTOR_ID: u64 = 200;
const OUTSIDE_ID: u64 = 300;

fn scene() -> (World, Entity, Entity) {
    let mut world = World::new();
    let owner = world.spawn((LocalTransform::IDENTITY, SceneName("Player".into()), SceneRecordId(OWNER_ID))).id();
    let child = world.spawn((LocalTransform::IDENTITY, SceneName("Motor".into()), SceneRecordId(MOTOR_ID), ParentEntity(owner),
        RigidBody3D { kind: BodyKind::KinematicPosition, ..Default::default() }, Collider3D::default(), CharacterController3D::default())).id();
    // `@serializeField motor: CharacterController3D | null` persists as a stable entity reference.
    world.entity_mut(owner).insert(ScriptComponents::from_slots(vec![ScriptSlot {
        slot_id: 1, script_path: "assets/Player.ts".into(), fields: vec![ScriptFieldEntry {
            name: "motor".into(), value: ScriptFieldValue::EntityRef(ScriptEntityRef::bind_stable(child, MOTOR_ID)),
        }], ..Default::default()
    }], 2));
    (world, owner, child)
}

fn motor(slots: &[ScriptSlot]) -> ScriptEntityRef {
    let slot = slots.iter().find(|slot| slot.slot_id == 1).unwrap();
    let field = slot.fields.iter().find(|field| field.name == "motor").unwrap();
    match &field.value {
        ScriptFieldValue::EntityRef(reference) => *reference,
        value => panic!("motor should be stored as EntityRef, got {value:?}"),
    }
}

fn live_motor(world: &World, owner: Entity) -> ScriptEntityRef {
    motor(&world.get::<ScriptComponents>(owner).unwrap().slots)
}

fn assert_binding(world: &World, owner: Entity, child: Entity) {
    assert_eq!(world.get::<ParentEntity>(child).unwrap().0, owner);
    assert_eq!(live_motor(world, owner), ScriptEntityRef::bind_stable(child, scene_record_id(world, child).unwrap()));
    assert_eq!(live_motor(world, owner).target(world), Some(child));
}

fn scene_round_trips(scene: &SceneAsset) -> [SceneAsset; 2] {
    let ron = prepare_scene_ron_canonical(Path::new("Controller.mscene.ron"), scene).unwrap();
    [decode_scene_ron(&ron).unwrap(), decode_scene_bin(&encode_scene_bin(scene).unwrap()).unwrap()]
}

#[test]
fn controller_field_remaps_each_prefab_instance_and_survives_scene_reload() {
    let (mut world, owner, child) = scene();
    let prefab = capture_prefab_subtree(&mut world, owner).unwrap().prefab;
    let prefab: PrefabAsset = ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap();
    assert_eq!(motor(&prefab.entities[0].scripts), ScriptEntityRef::Entity(MOTOR_ID));
    let source = PrefabSourceRef { guid: None, path: "assets/Player.prefab.ron".into() };
    let left = instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::ZERO).unwrap();
    let right = instantiate_linked_prefab(&mut world, &prefab, source, Vec3::X).unwrap();
    let instance_records = |entities: &[Entity]| [scene_record_id(&world, entities[0]).unwrap(), scene_record_id(&world, entities[1]).unwrap()];
    let [left_ids, right_ids] = [instance_records(&left), instance_records(&right)];
    assert_ne!(left_ids[1], right_ids[1]);
    assert_binding(&world, owner, child);
    for instance in [&left, &right] {
        assert_binding(&world, instance[0], instance[1]);
        assert!(world.get::<CharacterController3D>(instance[1]).unwrap().enabled);
    }

    let disabled = CharacterController3D { enabled: false, ..Default::default() };
    TransactionLog::default().apply(&mut world, TransactionBatch { label: "Edit instance controllers".into(), ops: vec![
        SceneOp::SetCharacterController3D { entity_bits: left[1].to_bits(), controller: Some(disabled) },
        SceneOp::SetCharacterController3D { entity_bits: right[1].to_bits(), controller: None },
    ] }).unwrap();
    let saved = capture_scene_document(&mut world, "Player instances");
    for archive in scene_round_trips(&saved) {
        let mut restored = World::new();
        for _ in 0..8 { restored.spawn_empty(); }
        let entities = try_restore_scene_snapshot(&mut restored, &archive).unwrap();
        for ([owner_id, child_id], component) in [([OWNER_ID, MOTOR_ID], Some(true)), (left_ids, Some(false)), (right_ids, None)] {
            let record = archive.entities.iter().find(|record| record.stable_id == owner_id).unwrap();
            assert_eq!(motor(&record.scripts), ScriptEntityRef::Entity(child_id));
            let (owner, child) = (entities[&owner_id], entities[&child_id]);
            assert_binding(&restored, owner, child);
            assert_eq!(restored.get::<CharacterController3D>(child).map(|controller| controller.enabled), component);
        }
    }
}

#[test]
fn controller_field_does_not_capture_external_targets_or_rebind_deleted_entities() {
    let (mut world, owner, child) = scene();
    let outside = world.spawn((LocalTransform::IDENTITY, SceneName("Motor".into()), SceneRecordId(OUTSIDE_ID),
        RigidBody3D { kind: BodyKind::KinematicPosition, ..Default::default() }, Collider3D::default(), CharacterController3D::default())).id();
    let mut scripts = world.get_mut::<ScriptComponents>(owner).unwrap();
    scripts.slots[0].fields[0].value = ScriptFieldValue::EntityRef(ScriptEntityRef::bind_stable(outside, OUTSIDE_ID));

    let prefab = capture_prefab_subtree(&mut world, owner).unwrap().prefab;
    assert_eq!(motor(&prefab.entities[0].scripts), ScriptEntityRef::Unassigned);
    assert_eq!(live_motor(&world, owner).target(&world), Some(outside));
    let source = PrefabSourceRef { guid: None, path: "assets/Player.prefab.ron".into() };
    let instance = instantiate_linked_prefab(&mut world, &prefab, source, Vec3::X).unwrap();
    assert_eq!(live_motor(&world, instance[0]), ScriptEntityRef::Unassigned);

    assert!(world.despawn(outside));
    assert!(world.get::<CharacterController3D>(child).is_some());
    let saved = capture_scene_document(&mut world, "Missing controller target");
    for archive in scene_round_trips(&saved) {
        let mut restored = World::new();
        let entities = try_restore_scene_snapshot(&mut restored, &archive).unwrap();
        let reference = live_motor(&restored, entities[&OWNER_ID]);
        assert_eq!(reference, ScriptEntityRef::Missing(OUTSIDE_ID));
        assert_eq!(reference.target(&restored), None);
        assert!(restored.get::<CharacterController3D>(entities[&MOTOR_ID]).is_some());
    }
}
