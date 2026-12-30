use me_scene_importer::{decode_scene_ron, load_scene_bin, load_scene_ron};
use bevy_ecs::prelude::World;
use me_asset::{AssetMeta, PrefabAssetLocation, create_prefab_asset};
use me_base::Vec3;
use me_scene::{CanvasEntityBinding, EntityRecord, NavAgent3D, PrefabAsset, PrefabSourceRef, PrefabSourceRegistry, SceneAsset, SerializedPrefabLink, capture_scene_document,
    instantiate_linked_prefab, materialize_scene_variants, scene_record_id};
use me_scene::format::{SCENE_SCHEMA_VERSION, save_scene_bin};
use me_scene::prefab_diff::{PrefabFieldValue, is_override_metadata, reconcile_scene_prefabs, track_prefab_edits};
use me_scene::prefab_instance::{PrefabVariantSourceFailure as Failure, PrefabSourceState};
use me_scene::prefab_variant::{PREFAB_VARIANT_SCHEMA_VERSION, PrefabVariantDocument, PrefabVariantError, PrefabVariantOp};
use std::{fs, path::{Path, PathBuf}};

const BASE: &str = "assets/Base.prefab.ron";
const VARIANT: &str = "assets/Variant.prefab.ron";
const PEER: &str = "assets/Peer.prefab.ron";

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_8721b6d7")
            .join(format!("{name}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn create_base(&self, prefab: &PrefabAsset) -> PrefabAssetLocation {
        create_prefab_asset(&self.0, BASE, ron::to_string(prefab).unwrap().as_bytes()).unwrap()
    }

    fn create_variant(&self, path: &str, base: &PrefabSourceRef, patches: &str) -> PrefabAssetLocation {
        create_prefab_asset(&self.0, path, variant_text(base, patches).as_bytes()).unwrap()
    }

    fn scan(&self) -> PrefabSourceRegistry { PrefabSourceRegistry::scan(&self.0).unwrap() }
}

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn variant_text(base: &PrefabSourceRef, patches: &str) -> String {
    format!("(schema_version: {PREFAB_VARIANT_SCHEMA_VERSION}, name: \"Variant\", base: {}, patches: [{patches}])", ron::to_string(base).unwrap())
}

fn record(stable_id: u64, parent: &str, fields: &str) -> EntityRecord {
    ron::from_str(&format!(r#"(stable_id: {stable_id}, name: "Member", tag: "Base", parent_id: {parent},
        translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0), {fields})"#)).unwrap()
}

fn template() -> PrefabAsset {
    PrefabAsset { schema_version: 2, name: "Base".into(), entities: vec![
        record(10, "None", "rect_transform: Some(()), ui_navigation: Some((select_on_up: Entity(11)))"),
        record(11, "Some(10)", ""), record(12, "Some(10)", ""),
    ] }
}

fn field(scene: &SceneAsset, id: u64) -> &EntityRecord { scene.entities.iter().find(|record| record.stable_id == id).unwrap() }

#[test]
fn prefab_variant_typed_ron_roundtrip_keeps_same_value_orphan_and_dormant_keys() {
    let mut base = template();
    let source = PrefabSourceRef { guid: None, path: BASE.into() };
    let text = variant_text(&source, r#"
        (source_entity_id: 90, fields: [(key: "tag", op: Set("Orphan"))]),
        (source_entity_id: 11, fields: [(key: "tag", op: Set("Base")), (key: "ui_navigation.select_on_up", op: Set(Entity(12)))]),
    "#);
    let document = PrefabVariantDocument::from_ron(&text).unwrap();
    let output = document.to_ron().unwrap();
    assert!(output.contains(r#"Set("Base")"#) && output.contains("Set(Entity(12))"));
    assert_eq!(document.to_ron().unwrap(), PrefabVariantDocument::from_ron(&output).unwrap().to_ron().unwrap());
    let resolved = document.materialize(&base).unwrap();
    assert_eq!(resolved.effective_keys[&11].first().unwrap().as_str(), "tag");
    assert_eq!(resolved.dormant_keys[&11].first().unwrap().as_str(), "ui_navigation.select_on_up");
    assert_eq!(resolved.orphan_keys[&90].first().unwrap().as_str(), "tag");
    assert!(resolved.template.entities[1].ui_navigation.is_none());
    base.entities[1].tag = "Changed".into();
    base.entities[1].ui_navigation = base.entities[0].ui_navigation;
    base.entities.push(record(90, "Some(10)", ""));
    let restored = document.materialize(&base).unwrap();
    assert!(restored.dormant_keys.is_empty() && restored.orphan_keys.is_empty());
    let member = restored.template.entities.iter().find(|record| record.stable_id == 11).unwrap();
    assert_eq!(member.tag, "Base");
    assert_eq!(member.ui_navigation.unwrap().select_on_up, CanvasEntityBinding::Entity(12));
    assert_eq!(restored.template.entities.iter().find(|record| record.stable_id == 90).unwrap().tag, "Orphan");
    let mut edited = document;
    let tag = "tag".parse().unwrap();
    edited.set_patch(11, &tag, Some(PrefabVariantOp::set(&PrefabFieldValue::new("Explicit").unwrap()).unwrap())).unwrap();
    assert!(edited.to_ron().unwrap().contains(r#"Set("Explicit")"#));
    edited.set_patch(11, &tag, None).unwrap();
    let inherited = edited.materialize(&base).unwrap();
    assert_eq!(inherited.template.entities.iter().find(|record| record.stable_id == 11).unwrap().tag, "Changed");
    assert!(!inherited.effective_keys[&11].contains(&tag));
}

#[test]
fn prefab_variant_presence_runs_first_and_rejects_invalid_patches() {
    let base = template();
    let source = PrefabSourceRef { guid: None, path: BASE.into() };
    let parse = |fields: &str| PrefabVariantDocument::from_ron(&variant_text(&source, &format!("(source_entity_id: 11, fields: [{fields}])")));
    let added = parse(r#"(key: "ui_navigation.select_on_up", op: Set(Entity(12))), (key: "ui_navigation", op: Set(()))"#).unwrap().materialize(&base).unwrap();
    assert_eq!(added.template.entities[1].ui_navigation.unwrap().select_on_up, CanvasEntityBinding::Entity(12));
    let removed = PrefabVariantDocument::from_ron(&variant_text(&source, r#"(source_entity_id: 10, fields: [(key: "ui_navigation", op: Remove)])"#))
        .unwrap().materialize(&base).unwrap();
    assert!(removed.template.entities[0].ui_navigation.is_none());
    assert_eq!(removed.effective_keys[&10].first().unwrap().as_str(), "ui_navigation");
    for fields in [r#"(key: "tag", op: Set("A")), (key: "tag", op: Set("B"))"#,
        r#"(key: "made_up", op: Remove)"#, r#"(key: "parent_id", op: Set(None))"#,
        r#"(key: "ui_navigation", op: Remove), (key: "ui_navigation.select_on_up", op: Set(Entity(12)))"#] {
        assert!(parse(fields).is_err(), "{fields}");
    }
    for fields in [r#"(key: "ui_navigation.select_on_up", op: Set(Entity(999)))"#, r#"(key: "ui_navigation.select_on_up", op: Set("wrong type"))"#,
        r#"(key: "nav_agent_3d", op: Set((base_offset: 101.0)))"#, r#"(key: "nav_agent_3d.speed", op: Set(-1.0))"#,
        r#"(key: "nav_agent_3d", op: Set(())), (key: "nav_agent_3d.acceleration", op: Set(0.0))"#,
        r#"(key: "ui_slider.value", op: Set(NaN))"#, r#"(key: "ui_navigation", op: Set((select_on_up: Entity(999))))"#] {
        assert!(parse(fields).unwrap().materialize(&base).is_err(), "{fields}");
    }
    let future = variant_text(&source, "").replace(&format!("schema_version: {PREFAB_VARIANT_SCHEMA_VERSION}"), &format!("schema_version: {}", PREFAB_VARIANT_SCHEMA_VERSION + 1));
    assert!(matches!(PrefabVariantDocument::from_ron(&future), Err(PrefabVariantError::UnsupportedVersion(_))));
    assert!(PrefabVariantDocument::from_ron(&variant_text(&source, "").replace("patches:", "entities: [], patches:")).is_err());
    let duplicate_member = "(source_entity_id: 11, fields: []), (source_entity_id: 11, fields: [])";
    assert!(PrefabVariantDocument::from_ron(&variant_text(&source, duplicate_member)).is_err());
}

#[test]
fn prefab_variant_resolution_distinguishes_chains_and_reports_identities() {
    let project = Project::new("chains");
    let base = PrefabSourceRef::from(&project.create_base(&template()));
    let a = project.create_variant(VARIANT, &base, "");
    let a_ref = PrefabSourceRef::from(&a);
    let b = project.create_variant(PEER, &a_ref, "");
    let b_ref = PrefabSourceRef::from(&b);
    let mut registry = project.scan();
    let entry = registry.register(&b_ref);
    assert!(entry.template.is_some() && entry.variant_issue.is_none());
    assert_eq!(entry.variant.as_ref().unwrap().base_chain.as_ref(), &[a_ref.clone(), base.clone()]);
    assert_eq!(entry.dependencies().count(), 2);
    let corrupt = variant_text(&base, "");
    fs::write(&a.path, corrupt.strip_suffix("])").unwrap()).unwrap();
    let mut corrupt_registry = project.scan();
    let issue = corrupt_registry.register(&a_ref).variant_issue.as_ref().unwrap();
    assert_eq!(issue.base, base);
    assert!(matches!(issue.failure, Failure::Direct(PrefabSourceState::InvalidAsset { .. })));
    fs::write(&a.path, variant_text(&b_ref, "")).unwrap();
    let mut registry = project.scan();
    for source in [&a_ref, &b_ref] {
        let entry = registry.register(source);
        assert!(entry.template.is_none());
        assert_eq!(entry.variant_issue.as_ref().unwrap().failure, Failure::PrefabVariantCycle);
    }
    fs::write(&a.path, variant_text(&a_ref, "")).unwrap();
    assert_eq!(project.scan().register(&a_ref).variant_issue.as_ref().unwrap().failure, Failure::PrefabVariantCycle);
    let invalid_base = PrefabSourceRef { path: "../outside.prefab.ron".into(), ..base };
    fs::write(&a.path, variant_text(&invalid_base, "")).unwrap();
    assert!(matches!(project.scan().register(&a_ref).variant_issue.as_ref().unwrap().failure, Failure::Base(PrefabSourceState::InvalidAsset { .. })));
    let future = variant_text(&invalid_base, "").replace(&format!("schema_version: {PREFAB_VARIANT_SCHEMA_VERSION}"), &format!("schema_version: {}", PREFAB_VARIANT_SCHEMA_VERSION + 1));
    fs::write(&a.path, future).unwrap();
    assert!(matches!(project.scan().register(&a_ref).variant_issue.as_ref().unwrap().failure, Failure::Direct(PrefabSourceState::UnsupportedVersion { .. })));
    fs::write(&a.path, variant_text(&invalid_base, "")).unwrap();
    fs::write(AssetMeta::sidecar_path(&a.path), "broken sidecar").unwrap();
    let mut registry = project.scan();
    let issue = registry.register(&a_ref).variant_issue.as_ref().unwrap();
    assert_eq!(issue.base, invalid_base);
    assert!(matches!(issue.failure, Failure::Direct(PrefabSourceState::InvalidAsset { .. })));
}

#[test]
fn prefab_variant_instances_recover_in_place_and_cook_only_variants() {
    let project = Project::new("recover");
    let mut template = template();
    let base = project.create_base(&template);
    let base_ref = PrefabSourceRef::from(&base);
    let variant = project.create_variant(VARIANT, &base_ref, r#"(source_entity_id: 10, fields: [(key: "ui_navigation.select_on_up", op: Set(Entity(12)))])"#);
    let variant_ref = PrefabSourceRef::from(&variant);
    let variant_bytes = fs::read(&variant.path).unwrap();
    let variant_meta = fs::read(AssetMeta::sidecar_path(&variant.path)).unwrap();
    let mut registry = project.scan();
    let direct = registry.register(&variant_ref).template.clone().unwrap();
    assert_eq!(registry.register(&base_ref).state, PrefabSourceState::Resolved { resolved_guid: base.guid, resolved_path: BASE.into(), source_schema_version: 2 });
    let mut world = World::new();
    world.insert_resource(registry);
    let ordinary = instantiate_linked_prefab(&mut world, &template, base_ref.clone(), Vec3::ZERO).unwrap();
    let left = instantiate_linked_prefab(&mut world, &direct, variant_ref.clone(), Vec3::X).unwrap();
    let right = instantiate_linked_prefab(&mut world, &direct, variant_ref.clone(), Vec3::Y).unwrap();
    let ids = |instance: &[bevy_ecs::entity::Entity]| instance.iter().map(|&entity| scene_record_id(&world, entity).unwrap()).collect::<Vec<_>>();
    let (ordinary, left, right) = (ids(&ordinary), ids(&left), ids(&right));
    let mut scene = capture_scene_document(&mut world, "Variants");
    let original = scene.clone();
    let original_base = fs::read(&base.path).unwrap();
    let original_sidecar = fs::read(AssetMeta::sidecar_path(&base.path)).unwrap();
    let moved = project.0.join("assets/Moved.prefab.ron");
    fs::rename(&base.path, &moved).unwrap();
    fs::rename(AssetMeta::sidecar_path(&base.path), AssetMeta::sidecar_path(&moved)).unwrap();
    let replacement = project.create_base(&template);
    assert_ne!(replacement.guid, base.guid);
    let mut registry = project.scan();
    assert_eq!(registry.register(&variant_ref).variant.as_ref().unwrap().base.path, moved);
    let parked = project.0.join(".Parked.prefab.ron");
    fs::rename(&moved, &parked).unwrap();
    fs::rename(AssetMeta::sidecar_path(&moved), AssetMeta::sidecar_path(&parked)).unwrap();
    registry.reload(&project.0).unwrap();
    assert!(matches!(registry.register(&variant_ref).variant_issue.as_ref().unwrap().failure, Failure::Base(PrefabSourceState::InvalidAsset { .. })));
    world.insert_resource(registry.clone());
    let entities = world.entities().len();
    assert!(instantiate_linked_prefab(&mut world, &direct, variant_ref.clone(), Vec3::ZERO).is_err());
    assert_eq!(world.entities().len(), entities);
    assert!(materialize_scene_variants(&mut scene, &mut registry).is_err());
    assert_eq!(scene, original);
    assert_eq!(reconcile_scene_prefabs(&mut scene, &mut registry).unwrap().unresolved_instances, 2);
    assert_eq!(scene, original);
    let local = scene.entities.iter_mut().find(|record| record.stable_id == left[1]).unwrap();
    let before = local.clone();
    local.tag = "Offline".into();
    local.prefab_link.as_mut().unwrap().overridden_fields = track_prefab_edits(&before, local, None, &Default::default()).unwrap().overridden_fields;
    assert_eq!(fs::read(&parked).unwrap(), original_base);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&parked)).unwrap(), original_sidecar);
    template.entities[1].tag = "Recovered".into();
    let recovered_bytes = ron::to_string(&template).unwrap().into_bytes();
    fs::write(&parked, &recovered_bytes).unwrap();
    fs::rename(&parked, &moved).unwrap();
    fs::rename(AssetMeta::sidecar_path(&parked), AssetMeta::sidecar_path(&moved)).unwrap();
    registry.reload(&project.0).unwrap();
    assert_eq!(materialize_scene_variants(&mut scene, &mut registry).unwrap().resolved_instances, 2);
    assert_eq!(field(&scene, ordinary[1]).tag, "Base");
    assert_eq!(field(&scene, left[1]).tag, "Offline");
    assert_eq!(field(&scene, right[1]).tag, "Recovered");
    for instance in [&left, &right] {
        let root = field(&scene, instance[0]);
        assert_eq!(root.ui_navigation.unwrap().select_on_up, CanvasEntityBinding::Entity(instance[2]));
        assert_eq!(root.translation, field(&original, instance[0]).translation);
        assert_eq!(field(&scene, instance[1]).prefab_link.as_ref().unwrap().source_entity_id, 11);
    }
    assert_eq!(fs::read(&variant.path).unwrap(), variant_bytes);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&variant.path)).unwrap(), variant_meta);
    assert_eq!(fs::read(&moved).unwrap(), recovered_bytes);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&moved)).unwrap(), original_sidecar);
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    let bin = project.0.join("Variants.mscene.bin");
    save_scene_bin(&bin, &scene).unwrap();
    assert_eq!(load_scene_bin(&bin).unwrap(), scene);
}

#[test]
fn legacy_variant_instance_nav_agent_migrates_after_base_recovers() {
    let project = Project::new("legacy-nav-agent");
    let mut base_root = record(10, "None", "");
    base_root.nav_agent_3d = Some(NavAgent3D { speed: 7.0, acceleration: 8.0, ..Default::default() });
    let mut template = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Base".into(), entities: vec![base_root.clone()] };
    let base = project.create_base(&template);
    let base_ref = PrefabSourceRef::from(&base);
    let variant = project.create_variant(VARIANT, &base_ref, r#"(source_entity_id: 10, fields: [(key: "nav_agent_3d.speed", op: Set(4.0))])"#);
    let mut instance = base_root;
    instance.stable_id = 100;
    instance.prefab_link = Some(SerializedPrefabLink { source: PrefabSourceRef::from(&variant), instance_root_id: 100, source_entity_id: 10, overridden_fields: Default::default() });
    let legacy = SceneAsset { schema_version: 94, name: "Legacy".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: None, entities: vec![instance] };
    let parked = project.0.join("Parked.prefab.ron.bak");
    fs::rename(&base.path, &parked).unwrap();

    let mut scene = decode_scene_ron(&ron::to_string(&legacy).unwrap()).unwrap();
    let pending = scene.clone();
    let keys = &field(&pending, 100).prefab_link.as_ref().unwrap().overridden_fields;
    assert_eq!(keys.len(), 1);
    assert!(keys.iter().all(|key| is_override_metadata(key)));
    let mut registry = project.scan();
    assert_eq!(reconcile_scene_prefabs(&mut scene, &mut registry).unwrap().unresolved_instances, 1);
    assert_eq!(scene, pending);
    assert!(materialize_scene_variants(&mut scene, &mut registry).is_err());
    assert_eq!(scene, pending);

    let assert_agent = |scene: &SceneAsset, acceleration| {
        let member = field(scene, 100);
        let agent = member.nav_agent_3d.unwrap();
        assert_eq!((agent.speed, agent.acceleration), (7.0, acceleration));
        assert_eq!(member.prefab_link.as_ref().unwrap().overridden_fields, ["nav_agent_3d.speed".into()].into());
    };
    fs::rename(&parked, &base.path).unwrap();
    registry.reload(&project.0).unwrap();
    assert_eq!(materialize_scene_variants(&mut scene, &mut registry).unwrap().resolved_instances, 1);
    assert_agent(&scene, 8.0);
    template.entities[0].nav_agent_3d.as_mut().unwrap().acceleration = 13.0;
    fs::write(&base.path, ron::to_string(&template).unwrap()).unwrap();
    fs::write(&variant.path, variant_text(&base_ref, r#"(source_entity_id: 10, fields: [(key: "nav_agent_3d.speed", op: Set(11.0))])"#)).unwrap();
    registry.reload(&project.0).unwrap();
    assert_eq!(materialize_scene_variants(&mut scene, &mut registry).unwrap().resolved_instances, 1);
    assert_agent(&scene, 13.0);
}

#[test]
fn prefab_variant_publish_rechecks_base_and_preserves_sidecars() {
    let project = Project::new("publication");
    let base = project.create_base(&template());
    let variant = project.create_variant(VARIANT, &PrefabSourceRef::from(&base), "");
    let mut registry = project.scan();
    let resolved = registry.register(&PrefabSourceRef::from(&variant)).variant.clone().unwrap();
    let mut document = resolved.document.clone();
    document.name = "Authored".into();
    let replacement = document.to_ron().unwrap();
    let external = [resolved.base_revision.0.as_slice(), b"\n// edited externally"].concat();
    fs::write(&base.path, &external).unwrap();
    assert!(resolved.replace_for_apply(&project.0, replacement.as_bytes()).is_err());
    assert_eq!(fs::read(&variant.path).unwrap(), resolved.source_revision.0);
    fs::write(&base.path, &resolved.base_revision.0).unwrap();
    resolved.replace_for_apply(&project.0, replacement.as_bytes()).unwrap();
    assert_eq!(fs::read(&variant.path).unwrap(), replacement.as_bytes());
    assert_eq!(fs::read(AssetMeta::sidecar_path(&variant.path)).unwrap(), resolved.source_revision.1);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&base.path)).unwrap(), resolved.base_revision.1);
}

#[test]
fn prefab_variant_keeps_legacy_linked_bin_readable() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut bin = load_scene_bin(&root.join("../me-scene/src/format/fixtures/prefab_apply_v27.bin")).unwrap();
    let mut ron = load_scene_ron(&root.join("../../assets/prefab-instance-overrides/scenes/DualInstances.mscene.ron")).unwrap();
    let mut registry = PrefabSourceRegistry::scan(&root.join("../..")).unwrap();
    for document in [&mut bin, &mut ron] {
        let report = reconcile_scene_prefabs(document, &mut registry).unwrap();
        assert_eq!((report.resolved_instances, report.migrated_links), (2, 10));
        assert!(!report.has_effective_change && !report.has_link_change);
    }
    assert_eq!(bin, ron);
    assert_eq!(bin.entities.iter().filter(|record| record.prefab_link.is_some()).count(), 10);
}
