use me_scene_importer::load_scene_ron;
use me_scene_importer::format::save_scene_ron;
use bevy_ecs::prelude::{Entity, World};
use me_asset::create_prefab_asset;
use me_base::Vec3;
use me_ecs::{LocalTransform, SceneRecordId};
use me_physics::{Collider3D, ColliderMaterial3D, FixedJoint3D, HingeJoint3D, JointAngleLimits3D, JointMotor3D,
    PhysicsMaterial3D, RigidBody3D, RuntimeBodyBinding, SerializedBodyBinding, SerializedFixedJoint3D, SerializedHingeJoint3D};
use me_scene::transaction::{PrefabApplyError, PrefabApplyScope, commit_prefab_apply, preview_prefab_apply, reconcile_live_prefabs};
use me_scene::{EntityRecord, Joint3DEdit, PrefabAsset, PrefabInstanceNode, PrefabSourceRef, PrefabSourceRegistry, SCENE_SCHEMA_VERSION,
    SceneLayer, SceneName, SceneOp, SceneSubtree, TransactionBatch, TransactionLog, capture_scene_document, instantiate_linked_prefab, restore_scene_snapshot, scene_record_id};
use std::{collections::BTreeSet, fs, path::{Path, PathBuf}};

const ROOT: u64 = 1;
const PIVOT: u64 = 2;
const ALTERNATE: u64 = 3;
const MISSING: u64 = 41;
const EXTERNAL: u64 = 42;
const FIXED_TARGET: &str = "fixed_joint_3d.connected_body";
const HINGE_TARGET: &str = "hinge_joint_3d.connected_body";
const GRAVITY: &str = "rigid_body_3d.gravity_scale";
const DENSITY: &str = "collider_3d.density";
const MASK: &str = "collider_3d.collision_mask";
const MATERIAL_PATH: &str = "collider_material_3d.path";
const BASE_MATERIAL: &str = "assets/Base.physmat.ron";
const LOCAL_MATERIAL: &str = "assets/Local.physmat.ron";
const MATERIAL: PhysicsMaterial3D = PhysicsMaterial3D { dynamic_friction: 0.25, static_friction: 0.5, bounciness: 0.125 };

struct Project(PathBuf);

impl Project {
    fn new(case: &str) -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/prefab-physics")
            .join(format!("{case}-{}", std::process::id()));
        fs::create_dir_all(path.join("assets")).unwrap();
        for material in [BASE_MATERIAL, LOCAL_MATERIAL] {
            fs::write(path.join(material), ron::to_string(&MATERIAL).unwrap()).unwrap();
        }
        Self(path)
    }

    fn instantiate_pair(&self) -> (World, PrefabSourceRef, [Entity; 3], [Entity; 3]) {
        let mut root = record(ROOT, "Owner", None, 0);
        root.collider_3d = Some(Collider3D::default());
        root.collider_material_3d = Some(ColliderMaterial3D { path: BASE_MATERIAL.into(), resolved: None });
        root.fixed_joint_3d = Some(SerializedFixedJoint3D { connected_body: SerializedBodyBinding::Entity(PIVOT), ..Default::default() });
        root.hinge_joint_3d = Some(SerializedHingeJoint3D { connected_body: SerializedBodyBinding::Missing(MISSING), ..Default::default() });
        let template = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Physics".into(),
            entities: vec![root, record(PIVOT, "Pivot", Some(ROOT), 0), record(ALTERNATE, "Alternate", Some(ROOT), 1)] };
        let location = create_prefab_asset(&self.0, "assets/Physics.prefab.ron", ron::to_string(&template).unwrap().as_bytes()).unwrap();
        let source = PrefabSourceRef::from(&location);
        let mut world = World::new();
        for id in [ROOT, PIVOT, ALTERNATE, MISSING, EXTERNAL] {
            world.spawn((SceneName(format!("Ordinary {id}")), LocalTransform::IDENTITY, SceneRecordId(id), RigidBody3D::default()));
        }
        world.insert_resource(PrefabSourceRegistry::scan(&self.0).unwrap());
        let left = instantiate_linked_prefab(&mut world, &template, source.clone(), Vec3::ZERO).unwrap().try_into().unwrap();
        let right = instantiate_linked_prefab(&mut world, &template, source.clone(), Vec3::X).unwrap().try_into().unwrap();
        (world, source, left, right)
    }
}

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn record(id: u64, name: &str, parent: Option<u64>, sibling_index: u32) -> EntityRecord {
    let mut record: EntityRecord = ron::from_str(r#"(stable_id:1,name:"Record",tag:"",parent_id:None,translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0))"#).unwrap();
    record.stable_id = id;
    record.name = name.into();
    record.parent_id = parent;
    record.sibling_index = sibling_index;
    record.rigid_body_3d = Some(RigidBody3D::default());
    record
}

fn batch<const N: usize>(label: &str, ops: [SceneOp; N]) -> TransactionBatch {
    TransactionBatch { label: label.into(), ops: Vec::from(ops) }
}

fn binding(world: &World, entity: Entity) -> RuntimeBodyBinding {
    RuntimeBodyBinding::Entity { entity, stable_id: scene_record_id(world, entity).unwrap() }
}

fn fixed_binding(world: &World, entity: Entity) -> RuntimeBodyBinding {
    world.get::<FixedJoint3D>(entity).unwrap().connected_body
}

fn assert_bindings(world: &World, owner: Entity, target: Entity) {
    assert_eq!(fixed_binding(world, owner), binding(world, target));
    assert_eq!(world.get::<HingeJoint3D>(owner).unwrap().connected_body, RuntimeBodyBinding::Missing(MISSING));
}

fn overrides(world: &World, entity: Entity) -> BTreeSet<&str> {
    world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields.iter().map(String::as_str).collect()
}

#[test]
fn prefab_3d_joint_bindings_stay_local_through_apply_copy_and_reopen() {
    let project = Project::new("references");
    let (mut world, source, left, right) = project.instantiate_pair();
    let [owner, pivot, alternate] = left;
    let [sibling, sibling_pivot, sibling_alternate] = right;
    for (instance, ids) in [(left, [ROOT, PIVOT, ALTERNATE]), (right, [ROOT, PIVOT, ALTERNATE])] {
        for (entity, source_id) in instance.into_iter().zip(ids) {
            assert_ne!(scene_record_id(&world, entity), Some(source_id));
            assert_eq!(world.get::<PrefabInstanceNode>(entity).unwrap().source_entity_id, source_id);
        }
    }
    assert_bindings(&world, owner, pivot);
    assert_bindings(&world, sibling, sibling_pivot);
    let external = world.query::<(Entity, &SceneRecordId)>().iter(&world).find(|(_, id)| id.0 == EXTERNAL).unwrap().0;
    let retarget = |log: &mut TransactionLog, world: &mut World, target| {
        let fixed = FixedJoint3D { connected_body: binding(world, target), ..*world.get::<FixedJoint3D>(owner).unwrap() };
        log.apply(world, batch("Retarget Fixed Joint", [SceneOp::EditJoint3D { entity_bits: owner.to_bits(), edit: Joint3DEdit::Fixed(Some(fixed)) }])).unwrap();
    };
    let mut log = TransactionLog::default();
    let scope = || PrefabApplyScope::Field(FIXED_TARGET.parse().unwrap());
    retarget(&mut log, &mut world, external);
    assert_bindings(&world, owner, external);
    assert_bindings(&world, sibling, sibling_pivot);
    assert_eq!(overrides(&world, owner), BTreeSet::from([FIXED_TARGET]));
    let source_path = project.0.join(&source.path);
    let initial = fs::read(&source_path).unwrap();
    let denied = preview_prefab_apply(&mut world, &project.0, owner, scope());
    assert!(matches!(denied, Err(PrefabApplyError::Unsupported(ref reason)) if reason.contains(FIXED_TARGET) && reason.contains("no source member mapping")), "{denied:?}");
    assert_eq!(fs::read(&source_path).unwrap(), initial);
    assert_bindings(&world, owner, external);
    assert_eq!(overrides(&world, owner), BTreeSet::from([FIXED_TARGET]));

    log.apply(&mut world, batch("Delete external target", [SceneOp::Despawn { entity_bits: external.to_bits() }])).unwrap();
    assert_eq!(fixed_binding(&world, owner), RuntimeBodyBinding::Missing(EXTERNAL));
    let (_, restored) = log.undo_with_restored(&mut world).unwrap();
    let [restored]: [Entity; 1] = restored.try_into().unwrap();
    assert_ne!(restored, external);
    assert_eq!(scene_record_id(&world, restored), Some(EXTERNAL));
    assert_bindings(&world, owner, restored);
    log.redo(&mut world).unwrap();
    assert_eq!(fixed_binding(&world, owner), RuntimeBodyBinding::Missing(EXTERNAL));
    let (_, restored_again) = log.undo_with_restored(&mut world).unwrap();
    assert_ne!(restored_again[0], restored);
    assert_bindings(&world, owner, restored_again[0]);
    assert_bindings(&world, sibling, sibling_pivot);

    log.apply(&mut world, batch("Revert Fixed Joint binding", [SceneOp::RevertPrefabField { entity_bits: owner.to_bits(), field_key: FIXED_TARGET.into() }])).unwrap();
    assert_bindings(&world, owner, pivot);
    assert!(overrides(&world, owner).is_empty());
    log.undo(&mut world).unwrap();
    assert_bindings(&world, owner, restored_again[0]);
    assert_eq!(overrides(&world, owner), BTreeSet::from([FIXED_TARGET]));
    log.redo(&mut world).unwrap();
    assert_bindings(&world, owner, pivot);

    retarget(&mut log, &mut world, alternate);
    let preview = preview_prefab_apply(&mut world, &project.0, owner, scope()).unwrap();
    assert_eq!(commit_prefab_apply(&mut world, &project.0, &preview).unwrap(), 1);
    let applied: PrefabAsset = ron::de::from_bytes(&fs::read(&source_path).unwrap()).unwrap();
    assert_eq!(applied.entities[0].fixed_joint_3d.unwrap().connected_body, SerializedBodyBinding::Entity(ALTERNATE));
    assert_bindings(&world, owner, alternate);
    assert_bindings(&world, sibling, sibling_alternate);
    assert!(overrides(&world, owner).is_empty());
    assert!(overrides(&world, sibling).is_empty());

    let copied = SceneSubtree::capture_selection(&mut world, &[owner]).unwrap();
    let (_, pasted) = log.apply(&mut world, batch("Duplicate Prefab", [SceneOp::PasteSubtree { subtree: Box::new(copied), parent: None, root_offset: [2.0, 0.0, 0.0] }])).unwrap();
    let pasted_owner = pasted.iter().copied().find(|&entity| world.get::<PrefabInstanceNode>(entity).unwrap().source_entity_id == ROOT).unwrap();
    let pasted_target = pasted.iter().copied().find(|&entity| world.get::<PrefabInstanceNode>(entity).unwrap().source_entity_id == ALTERNATE).unwrap();
    assert_ne!(pasted_target, alternate);
    assert_bindings(&world, pasted_owner, pasted_target);

    let expected = [(owner, alternate), (sibling, sibling_alternate), (pasted_owner, pasted_target)]
        .map(|(owner, target)| (scene_record_id(&world, owner).unwrap(), scene_record_id(&world, target).unwrap()));
    let scene_path = project.0.join("Scene.mscene.ron");
    let document = capture_scene_document(&mut world, "Physics");
    save_scene_ron(&scene_path, &document).unwrap();
    let reopened = load_scene_ron(&scene_path).unwrap();
    for (owner, target) in expected {
        let record = reopened.entities.iter().find(|record| record.stable_id == owner).unwrap();
        assert_eq!(record.fixed_joint_3d.unwrap().connected_body, SerializedBodyBinding::Entity(target));
        assert_eq!(record.hinge_joint_3d.unwrap().connected_body, SerializedBodyBinding::Missing(MISSING));
    }
    let mut fresh = World::new();
    fresh.insert_resource(PrefabSourceRegistry::scan(&project.0).unwrap());
    let ids = restore_scene_snapshot(&mut fresh, &reopened);
    reconcile_live_prefabs(&mut fresh).unwrap();
    for (owner, target) in expected { assert_bindings(&fresh, ids[&owner], ids[&target]); }
}

#[test]
fn prefab_3d_physics_edits_track_and_revert_rigidbody_layer_mask_material_and_hinge() {
    let project = Project::new("authoring");
    let (mut world, _, [owner, pivot, _], [sibling, ..]) = project.instantiate_pair();
    let mut log = TransactionLog::default();
    let owner_bits = owner.to_bits();
    let sibling_bits = sibling.to_bits();
    let motor = JointMotor3D { target_speed_deg: 35.0, max_torque: 20.0 };
    let limits = JointAngleLimits3D { min_angle_deg: -15.0, max_angle_deg: 30.0 };
    let hinge = HingeJoint3D { connected_body: binding(&world, pivot), motor, limits, use_limits: true, use_motor: true,
        ..*world.get::<HingeJoint3D>(owner).unwrap() };
    let body = RigidBody3D { gravity_scale: 0.25, ..*world.get::<RigidBody3D>(owner).unwrap() };
    let collider = Collider3D { density: 2.5, ..*world.get::<Collider3D>(owner).unwrap() };
    let mask = 1_u32 << 31;
    let baseline_collider = Collider3D::default();
    let owner_collider = Collider3D { collision_mask: mask, ..collider };
    let sibling_collider = Collider3D { collision_mask: 1, ..baseline_collider };
    let assert_values = |world: &World, entity, gravity, layer, collider, path: &str, tuning: Option<(JointMotor3D, JointAngleLimits3D)>| {
        assert_eq!(world.get::<RigidBody3D>(entity).unwrap().gravity_scale, gravity);
        assert_eq!(world.get::<SceneLayer>(entity).map_or(0, |value| value.0), layer);
        assert_eq!(*world.get::<Collider3D>(entity).unwrap(), collider);
        assert_eq!(world.get::<ColliderMaterial3D>(entity).unwrap().path, path);
        let hinge = world.get::<HingeJoint3D>(entity).unwrap();
        let (motor, limits) = tuning.unwrap_or_default();
        assert_eq!((hinge.motor, hinge.limits, hinge.use_motor, hinge.use_limits), (motor, limits, tuning.is_some(), tuning.is_some()));
        let target = if tuning.is_some() { binding(world, pivot) } else { RuntimeBodyBinding::Missing(MISSING) };
        assert_eq!(hinge.connected_body, target);
    };
    log.apply(&mut world, batch("Edit 3D physics", [
        SceneOp::SetRigidBody3D { entity_bits: owner_bits, body: Some(body) },
        SceneOp::SetCollider3D { entity_bits: owner_bits, collider: Some(collider) },
        SceneOp::SetSceneLayer { entity_bits: owner_bits, layer: 31 },
        SceneOp::SetCollisionMasks3D { updates: vec![(owner_bits, mask), (sibling_bits, 1)] },
        SceneOp::SetColliderMaterial3D { entity_bits: owner_bits, material: Some((LOCAL_MATERIAL.into(), MATERIAL)) },
        SceneOp::EditJoint3D { entity_bits: owner_bits, edit: Joint3DEdit::Hinge(Some(hinge)) },
    ])).unwrap();
    let keys = BTreeSet::from([GRAVITY, "layer", DENSITY, MASK, MATERIAL_PATH, "hinge_joint_3d.connected_body", "hinge_joint_3d.motor",
        "hinge_joint_3d.limits", "hinge_joint_3d.use_limits", "hinge_joint_3d.use_motor"]);
    assert_eq!(overrides(&world, owner), keys);
    assert_eq!(overrides(&world, sibling), BTreeSet::from([MASK]));
    assert_values(&world, owner, 0.25, 31, owner_collider, LOCAL_MATERIAL, Some((motor, limits)));
    assert_values(&world, sibling, 1.0, 0, sibling_collider, BASE_MATERIAL, None);
    log.undo(&mut world).unwrap();
    assert_values(&world, owner, 1.0, 0, baseline_collider, BASE_MATERIAL, None);
    assert_values(&world, sibling, 1.0, 0, baseline_collider, BASE_MATERIAL, None);
    assert!(overrides(&world, owner).is_empty());
    assert!(overrides(&world, sibling).is_empty());
    log.redo(&mut world).unwrap();
    assert_eq!(overrides(&world, owner), keys);
    assert_eq!(overrides(&world, sibling), BTreeSet::from([MASK]));

    let revert = |key: &str| SceneOp::RevertPrefabField { entity_bits: owner_bits, field_key: key.into() };
    log.apply(&mut world, batch("Revert 3D physics", [
        revert(GRAVITY), revert("layer"), revert(DENSITY), revert(MASK), revert(MATERIAL_PATH),
        SceneOp::RevertPrefabComponent { entity_bits: owner_bits, component_key: "hinge_joint_3d".into() },
    ])).unwrap();
    assert_values(&world, owner, 1.0, 0, baseline_collider, BASE_MATERIAL, None);
    assert_values(&world, sibling, 1.0, 0, sibling_collider, BASE_MATERIAL, None);
    assert!(overrides(&world, owner).is_empty());
    log.undo(&mut world).unwrap();
    assert_values(&world, owner, 0.25, 31, owner_collider, LOCAL_MATERIAL, Some((motor, limits)));
    assert_eq!(overrides(&world, owner), keys);
    log.redo(&mut world).unwrap();
    assert_values(&world, owner, 1.0, 0, baseline_collider, BASE_MATERIAL, None);
    assert_eq!(overrides(&world, sibling), BTreeSet::from([MASK]));
}

fn material_path(world: &World, entity: Entity) -> Option<&str> {
    world.get::<ColliderMaterial3D>(entity).map(|material| material.path.as_str())
}

#[test]
fn prefab_3d_readded_components_keep_only_leaf_overrides_on_source_reload() {
    let project = Project::new("readd");
    let (mut world, source, [owner, ..], [sibling, ..]) = project.instantiate_pair();
    let mut log = TransactionLog::default();
    let entity_bits = owner.to_bits();
    let collider = *world.get::<Collider3D>(owner).unwrap();
    let hinge = *world.get::<HingeJoint3D>(owner).unwrap();
    log.apply(&mut world, batch("Remove 3D physics components", [
        SceneOp::SetSceneLayer { entity_bits, layer: 7 },
        SceneOp::SetCollider3D { entity_bits, collider: None },
        SceneOp::EditJoint3D { entity_bits, edit: Joint3DEdit::Hinge(None) },
    ])).unwrap();
    assert_eq!(overrides(&world, owner), BTreeSet::from(["layer", "collider_3d", "collider_material_3d", "hinge_joint_3d"]));

    let replacement = Collider3D { density: 2.5, ..collider };
    let motor = JointMotor3D { target_speed_deg: 40.0, ..hinge.motor };
    log.apply(&mut world, batch("Readd 3D physics components", [
        SceneOp::SetCollider3D { entity_bits, collider: Some(replacement) },
        SceneOp::SetColliderMaterial3D { entity_bits, material: Some((LOCAL_MATERIAL.into(), MATERIAL)) },
        SceneOp::EditJoint3D { entity_bits, edit: Joint3DEdit::Hinge(Some(HingeJoint3D { motor, use_motor: true, ..hinge })) },
    ])).unwrap();

    let path = project.0.join(&source.path);
    let mut template: PrefabAsset = ron::de::from_bytes(&fs::read(&path).unwrap()).unwrap();
    let new_collider = Collider3D { density: 3.0, friction: 0.875, ..collider };
    template.entities[0].collider_3d = Some(new_collider);
    let source_hinge = template.entities[0].hinge_joint_3d.as_mut().unwrap();
    source_hinge.local_anchor_a = [0.0, 1.5, 0.0];
    source_hinge.motor.target_speed_deg = 5.0;
    let source_anchor = source_hinge.local_anchor_a;
    let source_motor = source_hinge.motor;
    fs::write(&path, ron::to_string(&template).unwrap()).unwrap();
    world.resource_mut::<PrefabSourceRegistry>().reload(&project.0).unwrap();
    reconcile_live_prefabs(&mut world).unwrap();

    assert_eq!(overrides(&world, owner), BTreeSet::from(["layer", DENSITY, MATERIAL_PATH, "hinge_joint_3d.motor", "hinge_joint_3d.use_motor"]));
    assert_eq!(world.get::<SceneLayer>(owner), Some(&SceneLayer(7)));
    assert_eq!(*world.get::<Collider3D>(owner).unwrap(), Collider3D { density: 2.5, ..new_collider });
    assert_eq!(material_path(&world, owner), Some(LOCAL_MATERIAL));
    let local_hinge = world.get::<HingeJoint3D>(owner).unwrap();
    assert_eq!((local_hinge.local_anchor_a, local_hinge.motor, local_hinge.use_motor), (source_anchor, motor, true));
    assert_eq!(local_hinge.connected_body, RuntimeBodyBinding::Missing(MISSING));

    assert!(overrides(&world, sibling).is_empty());
    assert_eq!(*world.get::<Collider3D>(sibling).unwrap(), new_collider);
    assert_eq!(material_path(&world, sibling), Some(BASE_MATERIAL));
    let sibling_hinge = world.get::<HingeJoint3D>(sibling).unwrap();
    assert_eq!((sibling_hinge.local_anchor_a, sibling_hinge.motor, sibling_hinge.use_motor), (source_anchor, source_motor, false));
}

#[test]
fn prefab_3d_collider_removal_undo_and_revert_restore_its_material() {
    let project = Project::new("collider-removal");
    let (mut world, _, [owner, pivot, _], [sibling, sibling_pivot, _]) = project.instantiate_pair();
    let mut log = TransactionLog::default();
    let entity_bits = owner.to_bits();
    let baseline = *world.get::<Collider3D>(owner).unwrap();
    let local = Collider3D { density: 2.5, ..baseline };
    log.apply(&mut world, batch("Edit collider and layer", [
        SceneOp::SetSceneLayer { entity_bits, layer: 7 },
        SceneOp::SetCollider3D { entity_bits, collider: Some(local) },
        SceneOp::SetColliderMaterial3D { entity_bits, material: Some((LOCAL_MATERIAL.into(), MATERIAL)) },
    ])).unwrap();
    let local_keys = BTreeSet::from(["layer", DENSITY, MATERIAL_PATH]);
    let removed_keys = BTreeSet::from(["layer", "collider_3d", "collider_material_3d"]);

    log.apply(&mut world, batch("Revert material", [SceneOp::RevertPrefabComponent { entity_bits, component_key: "collider_material_3d".into() }])).unwrap();
    assert_eq!(world.get::<Collider3D>(owner), Some(&local));
    assert_eq!(material_path(&world, owner), Some(BASE_MATERIAL));
    assert_eq!(overrides(&world, owner), BTreeSet::from(["layer", DENSITY]));
    log.undo(&mut world).unwrap();

    let assert_removed = |world: &World| {
        assert!(world.get::<Collider3D>(owner).is_none());
        assert_eq!(material_path(world, owner), None);
        assert_eq!(overrides(world, owner), removed_keys);
        assert_eq!(world.get::<SceneLayer>(owner), Some(&SceneLayer(7)));
        assert_bindings(world, owner, pivot);
    };
    log.apply(&mut world, batch("Remove collider", [SceneOp::SetCollider3D { entity_bits, collider: None }])).unwrap();
    assert_removed(&world);
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<Collider3D>(owner), Some(&local));
    assert_eq!(material_path(&world, owner), Some(LOCAL_MATERIAL));
    assert_eq!(overrides(&world, owner), local_keys);
    log.redo(&mut world).unwrap();
    assert_removed(&world);

    log.apply(&mut world, batch("Revert collider", [SceneOp::RevertPrefabComponent { entity_bits, component_key: "collider_3d".into() }])).unwrap();
    let assert_inherited = |world: &World| {
        assert_eq!(world.get::<Collider3D>(owner), Some(&baseline));
        assert_eq!(material_path(world, owner), Some(BASE_MATERIAL));
        assert_eq!(overrides(world, owner), BTreeSet::from(["layer"]));
        assert_eq!(world.get::<SceneLayer>(owner), Some(&SceneLayer(7)));
        assert_bindings(world, owner, pivot);
        assert_eq!(world.get::<Collider3D>(sibling), Some(&baseline));
        assert_eq!(material_path(world, sibling), Some(BASE_MATERIAL));
        assert!(overrides(world, sibling).is_empty());
        assert_bindings(world, sibling, sibling_pivot);
    };
    assert_inherited(&world);
    log.undo(&mut world).unwrap();
    assert_removed(&world);
    log.redo(&mut world).unwrap();
    assert_inherited(&world);
}

#[test]
fn prefab_v94_joint_migration_repairs_leaked_source_ids_and_keeps_local_bindings() {
    let project = Project::new("v94-joint-bindings");
    let (mut world, source, left, right) = project.instantiate_pair();
    let [owner_id, pivot_id, alternate_id] = left.map(|entity| scene_record_id(&world, entity).unwrap());
    let protected_id = scene_record_id(&world, right[0]).unwrap();
    let source_path = project.0.join(&source.path);
    let mut template: PrefabAsset = ron::de::from_bytes(&fs::read(&source_path).unwrap()).unwrap();
    template.schema_version = 94;
    template.entities[0].hinge_joint_3d.as_mut().unwrap().connected_body = SerializedBodyBinding::Entity(ALTERNATE);
    fs::write(&source_path, ron::to_string(&template).unwrap()).unwrap();

    let mut old_scene = capture_scene_document(&mut world, "Physics before reference remapping");
    old_scene.schema_version = 94;
    for (id, fixed) in [(owner_id, SerializedBodyBinding::Entity(PIVOT)), (protected_id, SerializedBodyBinding::Missing(PIVOT))] {
        let record = old_scene.entities.iter_mut().find(|record| record.stable_id == id).unwrap();
        record.fixed_joint_3d.as_mut().unwrap().connected_body = fixed;
        record.hinge_joint_3d.as_mut().unwrap().connected_body = SerializedBodyBinding::Entity(ALTERNATE);
        if id == protected_id { record.prefab_link.as_mut().unwrap().overridden_fields.insert(HINGE_TARGET.into()); }
    }
    let scene_path = project.0.join("Old.mscene.ron");
    fs::write(&scene_path, ron::to_string(&old_scene).unwrap()).unwrap();
    let migrated = load_scene_ron(&scene_path).unwrap();
    assert_eq!(migrated.schema_version, SCENE_SCHEMA_VERSION);

    let mut reopened = World::new();
    reopened.insert_resource(PrefabSourceRegistry::scan(&project.0).unwrap());
    let ids = restore_scene_snapshot(&mut reopened, &migrated);
    let owner = ids[&owner_id];
    let protected = ids[&protected_id];
    let hinge_binding = |world: &World, entity| world.get::<HingeJoint3D>(entity).unwrap().connected_body;
    let ordinary_pivot = binding(&reopened, ids[&PIVOT]);
    let ordinary_alternate = binding(&reopened, ids[&ALTERNATE]);
    assert_eq!(fixed_binding(&reopened, owner), ordinary_pivot);
    assert_eq!(hinge_binding(&reopened, owner), ordinary_alternate);

    let report = reconcile_live_prefabs(&mut reopened).unwrap();
    assert_eq!(report.resolved_instances, 2);
    assert_eq!(fixed_binding(&reopened, owner), binding(&reopened, ids[&pivot_id]));
    assert_eq!(hinge_binding(&reopened, owner), binding(&reopened, ids[&alternate_id]));
    assert!(overrides(&reopened, owner).is_empty());
    assert_eq!(fixed_binding(&reopened, protected), RuntimeBodyBinding::Missing(PIVOT));
    assert_eq!(hinge_binding(&reopened, protected), ordinary_alternate);
    assert_eq!(overrides(&reopened, protected), BTreeSet::from([FIXED_TARGET, HINGE_TARGET]));
}
