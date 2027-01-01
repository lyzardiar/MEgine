use me_app::{App, CorePlugin, Time};
use me_asset::{AssetMeta, ImporterKind};
use me_physics::{AreaDirectionalForce2D, PhysicsEventKind, PhysicsPlugin, PhysicsWorld2D, sample_physics_2d, sync_bodies_and_colliders_2d};
use me_project::{ENGINE_VERSION, PROJECT_FILE, Project, RuntimeSceneCatalog, StagingDir};
use me_scene::area_force_2d_probe::{AREA_ID, STEP_SECONDS, TARGET_ID};
use me_scene::format::{encode_scene_bin, try_restore_scene_snapshot};
use me_scene::prefab_diff::{PrefabFieldValue, reconcile_scene_prefabs};
use me_scene::prefab_variant::{PrefabVariantDocument, PrefabVariantOp};
use me_scene::{PrefabAsset, PrefabSourceRef, PrefabSourceRegistry, SCENE_SCHEMA_VERSION, SceneAsset, SerializedPrefabLink, load_scene_bin, load_scene_ron, save_scene_ron};
use sha2::{Digest, Sha256};
use std::{fs, path::{Path, PathBuf}, process::Command};

const BOX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/physics-2d-area-force/assets/scenes/Main.mscene.ron");
const LEGACY_RON: &str = "assets/scenes/LegacyRon.mscene.ron";
const LEGACY_BIN: &str = "assets/scenes/LegacyV114.mscene.bin";
const LEGACY_SOURCE: &[u8] = include_bytes!("../../../assets/physics-2d-mvp/scenes/Main.mscene.ron");
const LEGACY_META: &[u8] = include_bytes!("../../../assets/physics-2d-mvp/scenes/Main.mscene.ron.meta");
const LEGACY_V49_ARCHIVE: &[u8] = include_bytes!("../../me-scene/tests/fixtures/area-force-mvp-v49.mscene.bin");
const PREFAB_REGION_ID: u64 = 19;
const ON: AreaDirectionalForce2D = AreaDirectionalForce2D { enabled: true, direction_degrees: 90.0, force_newtons: 60.0, affected_layers: 1 << 2 };
const OFF: AreaDirectionalForce2D = AreaDirectionalForce2D { enabled: false, ..ON };
const CASES: [(&str, Option<AreaDirectionalForce2D>); 7] = [
    ("Enabled", Some(ON)), ("Disabled", Some(OFF)), ("Absent", None),
    ("PrefabInherited", Some(OFF)), ("PrefabOverride", Some(OFF)), ("PrefabReenabled", Some(ON)), ("PrefabVariant", Some(OFF)),
];

#[test]
fn area_force_production_build_preserves_archive_and_prefab_state() {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_7f04c2bc");
    fs::create_dir_all(&artifacts).unwrap();
    let input = StagingDir::new(&artifacts).unwrap();
    let build = StagingDir::new(&artifacts).unwrap();
    let project = input.path();
    let package = build.path().join("package");
    let sources = write_fixture(project);
    let before = fingerprints(project, &sources);
    let mut registry = PrefabSourceRegistry::scan(project).unwrap();
    let mut author_triggers = Vec::new();

    for (name, expected) in CASES {
        let path = project.join(scene_path(name));
        let mut authored = load_scene_ron(&path).unwrap();
        let persisted = if name == "PrefabVariant" { Some(ON) } else { expected };
        assert_config(&authored, persisted);
        let reconciled = reconcile_scene_prefabs(&mut authored, &mut registry).unwrap();
        // The variant deliberately starts with stale materialized fields so Cook must read its source.
        assert_eq!(reconciled.has_effective_change, name == "PrefabVariant", "{name}");
        assert_eq!(reconciled.resolved_instances, usize::from(name.starts_with("Prefab")), "{name}");
        assert_config(&authored, expected);
        assert!(!reconcile_scene_prefabs(&mut authored, &mut registry).unwrap().has_effective_change, "{name}");
        author_triggers.push(assert_fixed_steps(&authored, expected.is_some_and(|force| force.enabled)));
        if expected.is_none() { assert!(!fs::read_to_string(path).unwrap().contains("area_directional_force_2d")); }
    }
    assert_eq!(fingerprints(project, &sources), before, "read-only scene/Prefab reconciliation changed inputs");

    let output = Command::new(env!("CARGO_BIN_EXE_me-cli")).arg("build").arg(project)
        .args(["--target", "windows", "--out"]).arg(&package).output().unwrap();
    assert!(output.status.success(), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));

    let packaged = Project::open(&package).unwrap();
    let runtime = RuntimeSceneCatalog::from_build(&packaged).unwrap().unwrap();
    let startup = Path::new(&scene_path("Enabled")).with_extension("bin");
    assert_eq!(Path::new(runtime.startup().unwrap().load_path()), startup);
    for ((name, expected), triggers) in CASES.into_iter().zip(author_triggers) {
        let relative = scene_path(name);
        let bin = Path::new(&relative).with_extension("bin");
        assert_eq!(Path::new(runtime.active_entry(&relative).unwrap().load_path()), bin, "{name}");
        let path = package.join(bin);
        let cooked = load_scene_bin(&path).unwrap();
        assert!(fs::read(&path).unwrap() == encode_scene_bin(&cooked).unwrap(), "{name} current scene archive");
        assert_config(&cooked, expected);
        assert_eq!(prefab_link(&cooked), prefab_link(&load_scene_ron(&project.join(&relative)).unwrap()), "{name} Prefab link");
        assert_eq!(assert_fixed_steps(&cooked, expected.is_some_and(|force| force.enabled)), triggers, "{name} Trigger steps");
    }
    let mut legacy = load_scene_ron(&project.join(LEGACY_RON)).unwrap();
    assert!(!reconcile_scene_prefabs(&mut legacy, &mut registry).unwrap().has_effective_change);
    assert!(legacy.entities.iter().all(|row| row.area_directional_force_2d.is_none()));
    let recooked_legacy = Path::new(LEGACY_RON).with_extension("bin");
    assert_eq!(Path::new(runtime.active_entry(LEGACY_RON).unwrap().load_path()), recooked_legacy);
    assert_eq!(load_scene_bin(&package.join(recooked_legacy)).unwrap(), legacy);
    assert_eq!(runtime.active_entry(LEGACY_BIN).unwrap().load_path(), LEGACY_BIN);
    let expected_bin = encode_scene_bin(&legacy).unwrap();
    assert!(fs::read(package.join(LEGACY_BIN)).unwrap() == expected_bin, "Cook changed the current BIN");
    assert_eq!(load_scene_bin(&package.join(LEGACY_BIN)).unwrap(), legacy);
    assert!(me_scene::format::decode_scene_bin(LEGACY_V49_ARCHIVE).is_err());
    assert_eq!(fingerprints(project, &sources), before, "production Cook changed source scenes, Prefabs or sidecars");
    println!("AE2-04: {} scene entries, {} source SHA-256 checks, {} author/BIN fixed-step pairs", CASES.len() + 2, before.len(), CASES.len());

    if let Some(destination) = std::env::var_os("ME_AE2_COOK_INPUT") {
        input.publish(Path::new(&destination)).unwrap();
    }
}

fn scene_path(name: &str) -> String { format!("assets/scenes/{name}.mscene.ron") }

fn write_fixture(project: &Path) -> Vec<PathBuf> {
    for dir in ["assets/scenes", "assets/prefabs"] { fs::create_dir_all(project.join(dir)).unwrap(); }
    let mut files = vec![PathBuf::from(PROJECT_FILE)];
    let mut sidecar = |relative: &str, importer| {
        let path = project.join(relative);
        let meta = AssetMeta::for_path(relative, importer);
        meta.write(&path).unwrap();
        files.extend([PathBuf::from(relative), PathBuf::from(format!("{relative}.meta"))]);
        meta.guid
    };
    let mut template = load_scene_ron(Path::new(BOX)).unwrap();
    template.entities.retain(|row| row.stable_id != 4);
    let owner = template.entities.iter().find(|row| row.stable_id == AREA_ID).unwrap();
    let mut write_prefab = |name, force| {
        let path = format!("assets/prefabs/{name}.prefab.ron");
        let mut row = owner.clone();
        row.stable_id = PREFAB_REGION_ID;
        row.area_directional_force_2d = Some(force);
        let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name, entities: vec![row] };
        fs::write(project.join(&path), ron::to_string(&prefab).unwrap()).unwrap();
        PrefabSourceRef { guid: Some(sidecar(&path, ImporterKind::Prefab)), path }
    };
    let enabled = write_prefab("Enabled".into(), ON);
    let disabled = write_prefab("Disabled".into(), OFF);
    let mut variant = PrefabVariantDocument { schema_version: SCENE_SCHEMA_VERSION, name: "Disabled Variant".into(), base: enabled.clone(), patches: vec![] };
    let field = "area_directional_force_2d.enabled".parse().unwrap();
    let value = PrefabFieldValue::new(&false).unwrap();
    variant.set_patch(PREFAB_REGION_ID, &field, Some(PrefabVariantOp::set(&value).unwrap())).unwrap();
    let path = "assets/prefabs/DisabledVariant.prefab.ron";
    fs::write(project.join(path), variant.to_ron().unwrap()).unwrap();
    let variant = PrefabSourceRef { guid: Some(sidecar(path, ImporterKind::Prefab)), path: path.into() };

    let mut catalog = Vec::new();
    for (name, force) in CASES {
        let mut scene = template.clone();
        scene.name = name.into();
        let owner = scene.entities.iter_mut().find(|row| row.stable_id == AREA_ID).unwrap();
        owner.area_directional_force_2d = if name == "PrefabVariant" { Some(ON) } else { force };
        if let Some((source, overridden)) = match name {
            "PrefabInherited" => Some((&disabled, false)),
            "PrefabOverride" => Some((&enabled, true)),
            "PrefabReenabled" => Some((&variant, true)),
            "PrefabVariant" => Some((&variant, false)),
            _ => None,
        } {
            owner.prefab_link = Some(SerializedPrefabLink { source: source.clone(), instance_root_id: AREA_ID, source_entity_id: PREFAB_REGION_ID,
                overridden_fields: overridden.then(|| field.as_str().to_owned()).into_iter().collect() });
        }
        if matches!(name, "Enabled" | "Disabled") { owner.area_directional_force_2d.as_mut().unwrap().direction_degrees = -270.0; }
        let relative = scene_path(name);
        save_scene_ron(&project.join(&relative), &scene).unwrap();
        let guid = ron::to_string(&sidecar(&relative, ImporterKind::Scene)).unwrap();
        catalog.push(format!("(guid:{guid}, path:{relative:?})"));
    }
    let legacy_scene = me_scene::format::decode_scene_ron(std::str::from_utf8(LEGACY_SOURCE).unwrap()).unwrap();
    fs::write(project.join(LEGACY_BIN), encode_scene_bin(&legacy_scene).unwrap()).unwrap();
    let guid = ron::to_string(&sidecar(LEGACY_BIN, ImporterKind::Scene)).unwrap();
    catalog.push(format!("(guid:{guid}, path:{LEGACY_BIN:?})"));
    fs::write(project.join(LEGACY_RON), LEGACY_SOURCE).unwrap();
    let legacy_meta = format!("{LEGACY_RON}.meta");
    fs::write(project.join(&legacy_meta), LEGACY_META).unwrap();
    files.extend([PathBuf::from(LEGACY_RON), PathBuf::from(legacy_meta)]);
    let meta = AssetMeta::read(&project.join(LEGACY_RON), LEGACY_RON, ImporterKind::Scene).unwrap();
    let guid = ron::to_string(&meta.guid).unwrap();
    catalog.push(format!("(guid:{guid}, path:{LEGACY_RON:?})"));
    fs::write(project.join(PROJECT_FILE), format!(r#"(name:"AE2 Cook", engine_version:"{ENGINE_VERSION}",
        startup_scene:{:?}, scenes:Some([{}]))"#, scene_path("Enabled"), catalog.join(","))).unwrap();
    files
}

fn fingerprints(project: &Path, sources: &[PathBuf]) -> Vec<(PathBuf, [u8; 32])> {
    sources.iter().map(|path| (path.clone(), Sha256::digest(fs::read(project.join(path)).unwrap()).into())).collect()
}

fn assert_config(scene: &SceneAsset, expected: Option<AreaDirectionalForce2D>) {
    assert_eq!(scene.entities.iter().map(|row| row.stable_id).collect::<Vec<_>>(), [1, AREA_ID, TARGET_ID], "{} stable IDs", scene.name);
    let owner = scene.entities.iter().find(|row| row.stable_id == AREA_ID).unwrap();
    assert_eq!(owner.area_directional_force_2d, expected, "{} area ID {AREA_ID}", scene.name);
}

fn prefab_link(scene: &SceneAsset) -> Option<&SerializedPrefabLink> {
    scene.entities.iter().find(|row| row.stable_id == AREA_ID).unwrap().prefab_link.as_ref()
}

fn assert_fixed_steps(scene: &SceneAsset, enabled: bool) -> Vec<(usize, PhysicsEventKind)> {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(PhysicsPlugin);
    app.world.resource_mut::<Time>().fixed_dt = STEP_SECONDS;
    let ids = try_restore_scene_snapshot(&mut app.world, scene).unwrap();
    let target = ids[&TARGET_ID];
    sync_bodies_and_colliders_2d(&mut app.world);
    let mut triggers = Vec::new();
    for (step, (velocity_y, position_y_60)) in [(0, 0), (0, 0), (1, 1), (2, 3), (3, 6), (3, 9), (3, 12)].into_iter().enumerate() {
        if step > 0 { app.tick_fixed_once(); }
        let sample = sample_physics_2d(&app.world, &[], &[], &[target]);
        let body = sample.bodies[0].unwrap();
        let physics = app.world.resource::<PhysicsWorld2D>();
        let contribution = u32::from(enabled && (2..=4).contains(&step));
        let velocity_y = if enabled { velocity_y as f32 } else { 0.0 };
        let position_y = if enabled { position_y_60 as f32 * STEP_SECONDS } else { 0.0 };
        assert_eq!(sample.fixed_step, step as u64, "{} F{step}", scene.name);
        assert_eq!(physics.body_area_force_contributions(target), contribution, "{} F{step}", scene.name);
        assert!(physics.body_is_sleeping(target).is_some_and(|sleeping| !sleeping), "{} F{step}", scene.name);
        assert!(sample.events.collisions.is_empty(), "{} F{step}", scene.name);
        for trigger in sample.events.triggers {
            assert_eq!((trigger.sensor, trigger.other), (ids[&AREA_ID], target), "{} F{step}", scene.name);
            triggers.push((step, trigger.kind));
        }
        for (actual, expected) in [(body.position.x, step as f32 - 2.0), (body.position.y, position_y),
            (body.linear_velocity.x, 60.0), (body.linear_velocity.y, velocity_y), (body.angle, 0.0)] {
            assert!((actual - expected).abs() <= 1e-4, "{} F{step}: {actual} != {expected}", scene.name);
        }
        assert!((body.mass - 1.0).abs() <= 1e-5, "{} F{step}", scene.name);
    }
    assert_eq!(triggers.iter().map(|&(_, kind)| kind).collect::<Vec<_>>(), [PhysicsEventKind::Enter, PhysicsEventKind::Exit], "{}", scene.name);
    triggers
}
