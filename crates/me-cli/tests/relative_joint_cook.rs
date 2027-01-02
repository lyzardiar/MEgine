use me_asset::{AssetMeta, ImporterKind};
use me_project::{PROJECT_FILE, StagingDir};
use me_scene::format::{SerializedRelativeBodyBinding2D as Binding, SerializedRelativeJoint2D};
use me_scene::prefab_diff::{PrefabFieldId, PrefabFieldValue};
use me_scene::prefab_variant::{PrefabVariantDocument, PrefabVariantOp};
use me_scene::{EntityRecord, PrefabAsset, PrefabSourceRef, SCENE_SCHEMA_VERSION, SceneAsset, SerializedPrefabLink, load_scene_bin, load_scene_ron, save_scene_ron};
use std::{fs, path::Path, process::Command};

const MAIN: &str = "assets/scenes/Main.mscene.ron";
const LEGACY: &str = "assets/scenes/RJ08.mscene.ron";
const BASE: &str = "assets/prefabs/Relative.prefab.ron";
const VARIANT: &str = "assets/prefabs/RelativeVariant.prefab.ron";

#[test]
fn relative_joint_production_build_keeps_committed_offsets_and_legacy_absence() {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_cc086385");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = StagingDir::new(&artifacts).unwrap();
    let project = stage.path().join("project");
    let package = stage.path().join("package");
    fs::create_dir_all(project.join("assets/scenes")).unwrap();
    fs::create_dir_all(project.join("assets/prefabs")).unwrap();
    let legacy_text = include_str!("../../me-scene/tests/fixtures/relative-joint-rj08-v69.mscene.ron")
        .replacen("schema_version: 69", &format!("schema_version: {SCENE_SCHEMA_VERSION}"), 1);
    fs::write(project.join(LEGACY), legacy_text).unwrap();
    let legacy_meta = AssetMeta::for_path(LEGACY, ImporterKind::Scene);
    legacy_meta.write(&project.join(LEGACY)).unwrap();

    let joint = SerializedRelativeJoint2D { connected_body: Binding::Entity(22), linear_offset: [3., -4.], angular_offset_deg: 35., ..Default::default() };
    let mut a: EntityRecord = ron::from_str(r#"(stable_id:1, name:"A", tag:"", parent_id:None,
        translation:(0.,0.,0.), rotation:(0.,0.,0.,1.), scale:(1.,1.,1.))"#).unwrap();
    a.rigid_body_2d = Some(Default::default());
    let b = EntityRecord { stable_id: 22, name: "B".into(), parent_id: Some(1), translation: [9., 0., 0.], ..a.clone() };
    let lost = EntityRecord { stable_id: 23, name: "Lost".into(), parent_id: Some(1), sibling_index: 1,
        relative_joint_2d: Some(SerializedRelativeJoint2D { connected_body: Binding::Missing(73), ..joint }), ..a.clone() };
    a.relative_joint_2d = Some(joint);
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Relative".into(), entities: vec![a.clone(), b, lost] };
    let base_meta = AssetMeta::for_path(BASE, ImporterKind::Prefab);
    fs::write(project.join(BASE), ron::to_string(&prefab).unwrap()).unwrap();
    base_meta.write(&project.join(BASE)).unwrap();
    let base = PrefabSourceRef { guid: Some(base_meta.guid), path: BASE.into() };
    let mut variant = PrefabVariantDocument { schema_version: SCENE_SCHEMA_VERSION, name: "Relative Variant".into(), base, patches: Vec::new() };
    let field: PrefabFieldId = "relative_joint_2d.angular_offset_deg".parse().unwrap();
    variant.set_patch(1, &field, Some(PrefabVariantOp::set(&PrefabFieldValue::new(&80_f32).unwrap()).unwrap())).unwrap();
    let binding_field = "relative_joint_2d.connected_body".parse().unwrap();
    variant.set_patch(23, &binding_field, Some(PrefabVariantOp::set(&PrefabFieldValue::new(&Binding::Missing(81)).unwrap()).unwrap())).unwrap();
    let variant_meta = AssetMeta::for_path(VARIANT, ImporterKind::Prefab);
    fs::write(project.join(VARIANT), variant.to_ron().unwrap()).unwrap();
    variant_meta.write(&project.join(VARIANT)).unwrap();

    let source = PrefabSourceRef { guid: Some(variant_meta.guid), path: VARIANT.into() };
    let placement = |id, override_angle: Option<f32>| EntityRecord {
        stable_id: id,
        prefab_link: Some(SerializedPrefabLink { source: source.clone(), instance_root_id: id, source_entity_id: 1,
            overridden_fields: override_angle.map(|_| field.as_str().to_owned()).into_iter().collect() }),
        relative_joint_2d: override_angle.map(|angular_offset_deg| SerializedRelativeJoint2D { angular_offset_deg, ..joint }),
        ..a.clone()
    };
    let scene = SceneAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Relative Cook".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: None, entities: vec![placement(101, None), placement(201, Some(110.))] };
    save_scene_ron(&project.join(MAIN), &scene).unwrap();
    let main_meta = AssetMeta::for_path(MAIN, ImporterKind::Scene);
    main_meta.write(&project.join(MAIN)).unwrap();
    let main_guid = ron::to_string(&main_meta.guid).unwrap();
    let legacy_guid = ron::to_string(&legacy_meta.guid).unwrap();
    fs::write(project.join(PROJECT_FILE), format!(r#"(
        name:"Relative Cook", engine_version:"2.0.0-alpha.0", startup_scene:"{MAIN}",
        scenes:Some([(guid:{main_guid}, path:"{MAIN}"), (guid:{legacy_guid}, path:"{LEGACY}")]),
    )"#)).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_me-cli")).arg("build").arg(&project)
        .args(["--target", "windows", "--out"]).arg(&package).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let cooked = load_scene_bin(&package.join(Path::new(MAIN).with_extension("bin"))).unwrap();
    let mut target_ids = Vec::new();
    for (root, angle) in [(101, 80.), (201, 110.)] {
        let owner = cooked.entities.iter().find(|row| row.stable_id == root).unwrap();
        let child = cooked.entities.iter().find(|row| row.name == "B" && row.parent_id == Some(root)).unwrap();
        assert_eq!(owner.relative_joint_2d, Some(SerializedRelativeJoint2D {
            connected_body: Binding::Entity(child.stable_id), angular_offset_deg: angle, ..joint
        }));
        let lost = cooked.entities.iter().find(|row| row.name == "Lost" && row.parent_id == Some(root)).unwrap();
        assert_eq!(lost.relative_joint_2d, Some(SerializedRelativeJoint2D { connected_body: Binding::Missing(81), ..joint }));
        target_ids.push(child.stable_id);
    }
    assert_ne!(target_ids[0], target_ids[1]);
    assert!(!target_ids.contains(&22));
    let old = load_scene_ron(&project.join(LEGACY)).unwrap();
    let recooked = load_scene_bin(&package.join(Path::new(LEGACY).with_extension("bin"))).unwrap();
    assert_eq!(recooked, old);
    assert!(recooked.entities.iter().all(|row| row.relative_joint_2d.is_none()));
}
