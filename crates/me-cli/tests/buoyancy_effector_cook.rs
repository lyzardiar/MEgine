use me_app::{App, CorePlugin, Time};
use me_asset::{AssetMeta, ImporterKind};
use me_physics::{BuoyancyEffector2D, PhysicsPlugin, sample_physics_2d};
use me_project::{PROJECT_FILE, StagingDir};
use me_scene::{EntityRecord, PrefabAsset, PrefabSourceRef, SCENE_SCHEMA_VERSION, SceneAsset, SerializedPrefabLink, load_scene_bin, load_scene_ron, save_scene_ron};
use std::{fs, path::Path, process::Command};

const BASE: &str = "assets/prefabs/Liquid.prefab.ron";
const LIQUID_ID: u64 = 41;
const TARGET_ID: u64 = 42;
const AUTHORED: BuoyancyEffector2D = BuoyancyEffector2D { enabled: true, surface_offset: -0.25, density: 2.0, linear_drag: 4.0, angular_drag: 8.0, affected_layers: 1 << 2 };
const WET: [f32; 3] = [2.5, -5.0 / 3.0, 10.0 / 7.0];
const DRY: [f32; 3] = [3.0, -3.0, 2.0];

fn liquid_record() -> EntityRecord {
    ron::from_str(r#"(stable_id:41,name:"Liquid",tag:"",parent_id:None,translation:(0.,0.25,0.),rotation:(0.,0.,0.,1.),scale:(1.,1.,1.))"#).unwrap()
}

fn target_record() -> EntityRecord {
    ron::from_str(r#"(stable_id:42,name:"Target",tag:"",parent_id:None,translation:(0.,0.,0.),rotation:(0.,0.,0.,1.),scale:(1.,1.,1.),layer:2,
        rigid_body_2d:Some((kind:Dynamic,gravity_scale:1.,linear_damping:0.,angular_damping:0.,linear_velocity:(3.,-2.),angular_velocity:2.,can_sleep:false)),
        collider_2d:Some((shape:Ball(radius:1.),density:1.,friction:0.,restitution:0.)))"#).unwrap()
}

fn read_first_step(scene: &SceneAsset, expected_effector: Option<BuoyancyEffector2D>) -> [f32; 3] {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(PhysicsPlugin);
    app.world.resource_mut::<Time>().fixed_dt = 0.1;
    let entities = me_scene::format::try_restore_scene_snapshot(&mut app.world, scene).unwrap();
    assert_eq!(app.world.get::<BuoyancyEffector2D>(entities[&LIQUID_ID]).copied(), expected_effector);
    app.tick_fixed_once();
    let sample = sample_physics_2d(&app.world, &[], &[], &[entities[&TARGET_ID]]);
    assert_eq!(sample.fixed_step, 1);
    let body = sample.bodies[0].unwrap();
    [body.linear_velocity.x, body.linear_velocity.y, body.angular_velocity]
}

#[test]
fn production_cook_preserves_buoyancy_presence_and_prefab_overrides() {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_30de43f9");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = StagingDir::new(&artifacts).unwrap();
    let project = stage.path().join("project");
    let package = stage.path().join("package");
    fs::create_dir_all(project.join("assets/scenes")).unwrap();
    fs::create_dir_all(project.join("assets/prefabs")).unwrap();

    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Liquid".into(),
        entities: vec![EntityRecord { stable_id: 1, translation: [0.0, 4.0, 0.0], buoyancy_effector_2d: Some(AUTHORED), ..liquid_record() }] };
    fs::write(project.join(BASE), ron::to_string(&prefab).unwrap()).unwrap();
    let meta = AssetMeta::for_path(BASE, ImporterKind::Prefab);
    meta.write(&project.join(BASE)).unwrap();
    let source = PrefabSourceRef { guid: Some(meta.guid), path: BASE.into() };

    let disabled = BuoyancyEffector2D { enabled: false, ..AUTHORED };
    let stale_override = BuoyancyEffector2D { density: 9.0, ..disabled };
    let default = BuoyancyEffector2D::default();
    let cases = [
        ("Enabled", Some(AUTHORED), None, Some(AUTHORED), Some(WET)),
        ("Disabled", Some(disabled), None, Some(disabled), Some(DRY)),
        ("Default", Some(default), None, Some(default), None),
        ("Omitted", None, None, None, Some(DRY)),
        ("Legacy", None, None, None, Some(DRY)),
        ("Inherited", None, Some(&[][..]), Some(AUTHORED), Some(WET)),
        ("Overridden", Some(stale_override), Some(&["buoyancy_effector_2d.enabled"][..]), Some(disabled), Some(DRY)),
        ("Removed", None, Some(&["buoyancy_effector_2d"][..]), None, Some(DRY)),
    ];
    let mut entries = Vec::new();
    for (name, author_value, overrides, _, _) in cases {
        let path = format!("assets/scenes/{name}.mscene.ron");
        let prefab_link = overrides.map(|keys| SerializedPrefabLink { source: source.clone(), instance_root_id: LIQUID_ID, source_entity_id: 1,
            overridden_fields: keys.iter().map(|key| (*key).into()).collect() });
        let liquid = EntityRecord { buoyancy_effector_2d: author_value, prefab_link, ..liquid_record() };
        let scene = SceneAsset { schema_version: SCENE_SCHEMA_VERSION, name: name.into(), physics_2d: me_physics::PhysicsSettings2D { gravity: [0.0, -10.0] },
            physics_3d: Default::default(), audio_startup_snapshot: None, entities: vec![liquid, target_record()] };
        let file = project.join(&path);
        if name == "Legacy" {
            fs::write(&file, ron::to_string(&SceneAsset { schema_version: 72, ..scene }).unwrap()).unwrap();
        } else {
            save_scene_ron(&file, &scene).unwrap();
        }
        assert_eq!(load_scene_ron(&file).unwrap().entities[0].buoyancy_effector_2d, author_value);
        let meta = AssetMeta::for_path(&path, ImporterKind::Scene);
        meta.write(&file).unwrap();
        entries.push(format!("(guid:{},path:{path:?})", ron::to_string(&meta.guid).unwrap()));
    }
    fs::write(project.join(PROJECT_FILE), format!(r#"(name:"Buoyancy Cook",engine_version:"2.0.0-alpha.0",startup_scene:"assets/scenes/Enabled.mscene.ron",scenes:Some([{}]))"#, entries.join(","))).unwrap();
    let original_legacy = fs::read(project.join("assets/scenes/Legacy.mscene.ron")).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_me-cli")).arg("build").arg(&project).args(["--target", "windows", "--out"]).arg(&package).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(fs::read(project.join("assets/scenes/Legacy.mscene.ron")).unwrap(), original_legacy);
    for (name, _, _, canonical, expected_velocity) in cases {
        let archive = package.join(format!("assets/scenes/{name}.mscene.bin"));
        assert!(fs::read(&archive).unwrap().starts_with(format!("MSCENE{SCENE_SCHEMA_VERSION:02}").as_bytes()));
        let cooked = load_scene_bin(&archive).unwrap();
        let liquid = cooked.entities.iter().find(|row| row.stable_id == LIQUID_ID).unwrap();
        assert_eq!(liquid.buoyancy_effector_2d, canonical, "{name}");
        assert_eq!(liquid.translation, [0.0, 0.25, 0.0], "{name}");
        if let Some(expected) = expected_velocity {
            let velocity = read_first_step(&cooked, canonical);
            for (actual, expected) in velocity.into_iter().zip(expected) {
                assert!((actual - expected).abs() <= 1e-4, "{name}: {actual} != {expected}");
            }
        }
    }
}
