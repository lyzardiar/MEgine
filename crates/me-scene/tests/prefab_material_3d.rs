use bevy_ecs::prelude::{Entity, World};
use me_asset::create_prefab_asset;
use me_base::Vec3;
use me_physics::{Collider3D, ColliderMaterial3D, PhysicsMaterial3D};
use me_scene::prefab_variant::PREFAB_VARIANT_SCHEMA_VERSION;
use me_scene::transaction::{PrefabApplyScope, commit_prefab_apply, preview_prefab_apply};
use me_scene::{EntityRecord, PrefabAsset, PrefabInstanceNode, PrefabSourceRef, PrefabSourceRegistry, SCENE_SCHEMA_VERSION, SceneOp,
    TransactionBatch, TransactionLog, instantiate_linked_prefab, physics_material_3d::refresh_world};
use std::{fs, path::{Path, PathBuf}};

const BASE: &str = "assets/Base.physmat.ron";
const LOCAL: &str = "assets/Local.physmat.ron";
const VARIANT: &str = "assets/Variant.prefab.ron";
const PATH: &str = "collider_material_3d.path";
const BASE_VALUES: PhysicsMaterial3D = PhysicsMaterial3D { dynamic_friction: 0.25, static_friction: 0.5, bounciness: 0.125 };
const LOCAL_VALUES: PhysicsMaterial3D = PhysicsMaterial3D { dynamic_friction: 0.75, static_friction: 0.875, bounciness: 0.25 };
const UPDATED: PhysicsMaterial3D = PhysicsMaterial3D { dynamic_friction: 0.125, static_friction: 0.375, bounciness: 0.5 };

struct Project(PathBuf);

impl Project {
    fn new(case: &str) -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/prefab-material-3d").join(format!("{case}-{}", std::process::id()));
        fs::create_dir_all(path.join("assets")).unwrap();
        let project = Self(path);
        project.write_material(BASE, BASE_VALUES);
        project.write_material(LOCAL, LOCAL_VALUES);
        project
    }

    fn write_material(&self, path: &str, value: PhysicsMaterial3D) {
        fs::write(self.0.join(path), ron::to_string(&value).unwrap()).unwrap();
    }

    fn instantiate_pair(&self) -> (World, Entity, Entity) {
        let mut root: EntityRecord = ron::from_str(r#"(stable_id:1,name:"Collider",tag:"",parent_id:None,translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0))"#).unwrap();
        root.collider_3d = Some(Collider3D { friction: 0.375, restitution: 0.625, ..Default::default() });
        root.collider_material_3d = Some(ColliderMaterial3D { path: BASE.into(), resolved: None });
        let template = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Base".into(), entities: vec![root] };
        let base = create_prefab_asset(&self.0, "assets/Base.prefab.ron", ron::to_string(&template).unwrap().as_bytes()).unwrap();
        let variant = format!("(schema_version:{PREFAB_VARIANT_SCHEMA_VERSION},name:\"Variant\",base:{},patches:[])", ron::to_string(&PrefabSourceRef::from(&base)).unwrap());
        let source = PrefabSourceRef::from(&create_prefab_asset(&self.0, VARIANT, variant.as_bytes()).unwrap());
        let mut registry = PrefabSourceRegistry::scan(&self.0).unwrap();
        let template = registry.register(&source).template.clone().unwrap();
        let mut world = World::new();
        world.insert_resource(registry);
        let owner = instantiate_linked_prefab(&mut world, &template, source.clone(), Vec3::ZERO).unwrap()[0];
        let peer = instantiate_linked_prefab(&mut world, &template, source, Vec3::X).unwrap()[0];
        assert!(refresh_world(&mut world, &self.0).is_empty());
        (world, owner, peer)
    }
}

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn assert_material(world: &World, entity: Entity, path: &str, coefficients: Option<PhysicsMaterial3D>) {
    let material = world.get::<ColliderMaterial3D>(entity).unwrap();
    let collider = world.get::<Collider3D>(entity).unwrap();
    assert_eq!(material.path, path);
    assert_eq!(material.effective(), coefficients);
    assert_eq!((collider.friction, collider.restitution), (0.375, 0.625));
}

fn bind_local(log: &mut TransactionLog, world: &mut World, entity: Entity) {
    log.apply(world, TransactionBatch { label: "Bind local material".into(), ops: vec![SceneOp::SetColliderMaterial3D {
        entity_bits: entity.to_bits(), material: Some((LOCAL.into(), LOCAL_VALUES)),
    }] }).unwrap();
}

#[test]
fn prefab_material_revert_resolves_source_and_falls_back_to_inline() {
    let project = Project::new("revert");
    let (mut world, owner, peer) = project.instantiate_pair();
    let mut log = TransactionLog::default();
    let revert = || TransactionBatch { label: "Revert material path".into(), ops: vec![SceneOp::RevertPrefabField {
        entity_bits: owner.to_bits(), field_key: PATH.into(),
    }] };
    bind_local(&mut log, &mut world, owner);
    assert_material(&world, owner, LOCAL, Some(LOCAL_VALUES));
    log.apply(&mut world, revert()).unwrap();
    assert_material(&world, owner, BASE, Some(BASE_VALUES));
    assert_material(&world, peer, BASE, Some(BASE_VALUES));
    log.undo(&mut world).unwrap();
    assert_material(&world, owner, LOCAL, Some(LOCAL_VALUES));

    fs::remove_file(project.0.join(BASE)).unwrap();
    log.apply(&mut world, revert()).unwrap();
    assert_material(&world, owner, BASE, None);
}


#[test]
fn prefab_physics_combine_tracks_overrides_and_collider_undo() {
    use me_physics::{PhysicsCombine3D, PhysicsCombineRule3D::{Min, Multiply}};
    let project = Project::new("combine");
    let (mut world, owner, peer) = project.instantiate_pair();
    let mut log = TransactionLog::default();
    let combine = PhysicsCombine3D { friction: Min, restitution: Multiply };
    let entity_bits = owner.to_bits();
    log.apply(&mut world, TransactionBatch { label: "Set combine rules".into(), ops: vec![
        SceneOp::SetPhysicsCombine3D { entity_bits, combine: Some(combine) },
    ] }).unwrap();
    assert_eq!(world.get::<PhysicsCombine3D>(owner), Some(&combine));
    assert!(world.get::<PhysicsCombine3D>(peer).is_none());
    assert!(world.get::<PrefabInstanceNode>(owner).unwrap().overridden_fields.contains("physics_combine_3d"));

    let captured = me_scene::format::capture_document_record(&world, owner).unwrap();
    let decoded: EntityRecord = ron::from_str(&ron::to_string(&captured).unwrap()).unwrap();
    assert_eq!(decoded.physics_combine_3d, Some(combine));

    log.apply(&mut world, TransactionBatch { label: "Remove collider".into(), ops: vec![
        SceneOp::SetCollider3D { entity_bits, collider: None },
    ] }).unwrap();
    assert!(world.get::<PhysicsCombine3D>(owner).is_none());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<PhysicsCombine3D>(owner), Some(&combine));

    log.apply(&mut world, TransactionBatch { label: "Revert combine rules".into(), ops: vec![
        SceneOp::RevertPrefabComponent { entity_bits, component_key: "physics_combine_3d".into() },
    ] }).unwrap();
    assert!(world.get::<PhysicsCombine3D>(owner).is_none());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<PhysicsCombine3D>(owner), Some(&combine));
}

#[test]
fn prefab_material_apply_replays_after_coefficient_refresh() {
    let project = Project::new("apply-history");
    let (mut world, owner, peer) = project.instantiate_pair();
    let variant = project.0.join(VARIANT);
    let original = fs::read(&variant).unwrap();
    bind_local(&mut TransactionLog::default(), &mut world, owner);
    let preview = preview_prefab_apply(&mut world, &project.0, owner, PrefabApplyScope::Field(PATH.parse().unwrap())).unwrap();
    assert!(preview.is_variant());
    project.write_material(LOCAL, UPDATED);
    assert!(refresh_world(&mut world, &project.0).is_empty());
    assert_eq!(commit_prefab_apply(&mut world, &project.0, &preview).unwrap(), 1);
    let applied = fs::read(&variant).unwrap();
    assert_ne!(original, applied);
    for entity in [owner, peer] { assert_material(&world, entity, LOCAL, Some(UPDATED)); }

    project.write_material(LOCAL, LOCAL_VALUES);
    assert!(refresh_world(&mut world, &project.0).is_empty());
    let mut history = world.remove_resource::<TransactionLog>().unwrap();
    history.undo(&mut world).unwrap();
    assert_eq!(fs::read(&variant).unwrap(), original);
    assert_material(&world, owner, LOCAL, Some(LOCAL_VALUES));
    assert_material(&world, peer, BASE, Some(BASE_VALUES));
    assert!(world.get::<PrefabInstanceNode>(owner).unwrap().overridden_fields.contains(PATH));

    project.write_material(BASE, UPDATED);
    assert!(refresh_world(&mut world, &project.0).is_empty());
    history.redo(&mut world).unwrap();
    assert_eq!(fs::read(&variant).unwrap(), applied);
    for entity in [owner, peer] { assert_material(&world, entity, LOCAL, Some(LOCAL_VALUES)); }
    assert!(world.get::<PrefabInstanceNode>(owner).unwrap().overridden_fields.is_empty());
}
