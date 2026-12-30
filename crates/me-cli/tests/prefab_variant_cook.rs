use me_asset::{AssetMeta, ImporterKind};
use me_base::FontAssetRef;
use me_project::{PROJECT_FILE, StagingDir};
use me_scene::{DropdownOption, PrefabAsset, PrefabSourceRef, SCENE_SCHEMA_VERSION, SceneAsset, SerializedPrefabLink, SerializedUiDropdown, UiImage, UiText, load_scene_bin, save_scene_bin, save_scene_ron};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, process::{Command, Output}};

const MAIN: &str = "assets/scenes/Main.mscene.ron";
const ENABLED: &str = "assets/levels/Variant.mscene.ron";
const DISABLED: &str = "assets/scenes/Disabled.mscene.ron";
const BASE: &str = "assets/prefabs/Base.prefab.ron";
const VARIANT: &str = "assets/prefabs/Variant.prefab.ron";
const INNER: &str = "assets/prefabs/Inner.prefab.ron";
const HOST: &str = "assets/prefabs/Host.prefab.ron";
const OUTER: &str = "assets/prefabs/Outer.prefab.ron";
const UNUSED: &str = "assets/prefabs/Unused.prefab.ron";
const CORRUPT: &str = "assets/scenes/Corrupt.prefab.ron";
const ORDINARY: &str = "assets/prefabs/Ordinary.prefab.ron";
const SPRITE: &str = "assets/Inherited.png";
const FONT: &str = "assets/Inherited.ttf";

fn run(project: &Path, command: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_me-cli")).arg(command).arg(project).args(args).output().unwrap()
}

fn status(output: Output, success: bool) -> String {
    let report = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.status.success(), success, "{report}");
    report
}

fn sidecar(project: &Path, path: &str, importer: ImporterKind) -> AssetMeta {
    let meta = AssetMeta::for_path(path, importer);
    meta.write(&project.join(path)).unwrap();
    meta
}

fn linked(mut scene: SceneAsset, id: u64, source: PrefabSourceRef) -> SceneAsset {
    let row = &mut scene.entities[0];
    row.stable_id = id;
    row.prefab_link = Some(SerializedPrefabLink { source, instance_root_id: id, source_entity_id: 1, overridden_fields: Default::default() });
    scene
}

fn write_settings(project: &Path, main_guid: me_base::AssetGuid, selected: &str, selected_guid: me_base::AssetGuid) {
    let main_guid = ron::to_string(&main_guid).unwrap();
    let selected_guid = ron::to_string(&selected_guid).unwrap();
    let disabled_guid = ron::to_string(&AssetMeta::for_path(DISABLED, ImporterKind::Scene).guid).unwrap();
    fs::write(project.join(PROJECT_FILE), format!(r#"(
        name: "Variant Cook", engine_version: "2.0.0-alpha.0", startup_scene: "{MAIN}",
        scenes: Some([(guid: {main_guid}, path: "{MAIN}"), (guid: {selected_guid}, path: "{selected}"),
                      (guid: {disabled_guid}, path: "{DISABLED}", enabled: false)]),
    )"#)).unwrap();
}

fn check_runtime_prefab(project: &Path, package: &Path, relative: &str) {
    let original = project.join(relative);
    let published = package.join(relative);
    assert_eq!(fs::read(&published).unwrap(), fs::read(&original).unwrap(), "{relative}");
    assert_eq!(fs::read(AssetMeta::sidecar_path(&published)).unwrap(), fs::read(AssetMeta::sidecar_path(&original)).unwrap(), "{relative}.meta");
}

fn package_fingerprints(root: &Path, dir: &Path, files: &mut BTreeMap<PathBuf, blake3::Hash>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            package_fingerprints(root, &path, files);
        } else {
            let mut hash = blake3::Hasher::new();
            hash.update_reader(fs::File::open(&path).unwrap()).unwrap();
            files.insert(path.strip_prefix(root).unwrap().into(), hash.finalize());
        }
    }
}

#[test]
fn prefab_variant_cook_materializes_selected_ron_and_keeps_published_output_on_bad_chain() {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/prefab-variant-cook");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = StagingDir::new(&artifacts).unwrap();
    let project = stage.path().join("project");
    let package = stage.path().join("package");
    fs::create_dir_all(project.join("assets/levels")).unwrap();
    fs::create_dir_all(project.join("assets/scenes")).unwrap();
    fs::create_dir_all(project.join("assets/prefabs")).unwrap();
    let mut scene: SceneAsset = ron::from_str(r#"(
        schema_version: 31, name: "Variant Cook", entities: [(
            stable_id: 1, name: "Panel", tag: "", parent_id: None,
            translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
        )],
    )"#).unwrap();
    scene.schema_version = SCENE_SCHEMA_VERSION;

    image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 255, 255, 255])).save(project.join(SPRITE)).unwrap();
    let sprite = sidecar(&project, SPRITE, ImporterKind::Sprite);
    fs::write(project.join(FONT), include_bytes!("../../me-ui/assets/fonts/lucide.ttf")).unwrap();
    let font = sidecar(&project, FONT, ImporterKind::Font);
    let mut base = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Base".into(), entities: scene.entities.clone() };
    base.entities[0].ui_image = Some(UiImage { sprite_guid: Some(sprite.guid), sprite_path: SPRITE.into(), ..Default::default() });
    base.entities[0].ui_text = Some(UiText { font: Some(FontAssetRef { guid: Some(font.guid), path: FONT.into() }), ..Default::default() });
    fs::write(project.join(BASE), ron::to_string(&base).unwrap()).unwrap();
    let base_meta = sidecar(&project, BASE, ImporterKind::Prefab);
    fs::write(project.join(ORDINARY), ron::to_string(&base).unwrap()).unwrap();
    let ordinary_meta = sidecar(&project, ORDINARY, ImporterKind::Prefab);
    let variant = |name, base: &PrefabSourceRef| format!(
        "(schema_version:{SCENE_SCHEMA_VERSION}, name:\"{name}\", base:{}, patches:[])",
        ron::to_string(base).unwrap(),
    );
    fs::write(project.join(VARIANT), variant("Variant", &PrefabSourceRef { guid: Some(base_meta.guid), path: BASE.into() })).unwrap();
    let variant_meta = sidecar(&project, VARIANT, ImporterKind::Prefab);
    fs::write(project.join(UNUSED), variant("Unused", &PrefabSourceRef { guid: None, path: "assets/prefabs/Absent.prefab.ron".into() })).unwrap();
    let unused_meta = sidecar(&project, UNUSED, ImporterKind::Prefab);
    let mut corrupt = base.clone();
    corrupt.entities[0].ui_text.as_mut().unwrap().font = Some(FontAssetRef { guid: None, path: "assets/Missing.ttf".into() });
    let mixed = ron::to_string(&corrupt).unwrap().replacen('(', "(base:(),", 1);
    fs::write(project.join(CORRUPT), mixed).unwrap();
    sidecar(&project, CORRUPT, ImporterKind::Prefab);
    let disabled = linked(scene.clone(), 7, PrefabSourceRef { guid: Some(unused_meta.guid), path: UNUSED.into() });
    save_scene_ron(&project.join(DISABLED), &disabled).unwrap();
    sidecar(&project, DISABLED, ImporterKind::Scene);
    // A scene can also reach the same variant through a position and a second sparse layer.
    let direct = PrefabSourceRef { guid: Some(variant_meta.guid), path: VARIANT.into() };
    let tagged = |relative: &str, base, tag: &str| {
        use me_scene::{prefab_diff::PrefabFieldValue, prefab_variant::{PrefabVariantDocument, PrefabVariantOp}};
        let mut doc = PrefabVariantDocument { schema_version: SCENE_SCHEMA_VERSION, name: tag.into(), base, patches: Vec::new() };
        doc.set_patch(1, &"tag".parse().unwrap(), Some(PrefabVariantOp::set(&PrefabFieldValue::new(&tag).unwrap()).unwrap())).unwrap();
        let location = me_asset::create_prefab_asset(&project, relative, doc.to_ron().unwrap().as_bytes()).unwrap();
        PrefabSourceRef::from(&location)
    };
    let inner = tagged(INNER, direct.clone(), "Inner");
    let mut nested = scene.entities[0].clone();
    nested.stable_id = 2;
    nested.parent_id = Some(1);
    nested.prefab_link = Some(SerializedPrefabLink { source: inner, instance_root_id: 2, source_entity_id: 1, overridden_fields: Default::default() });
    let host = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Host".into(), entities: vec![scene.entities[0].clone(), nested.clone()] };
    let host = me_asset::create_prefab_asset(&project, HOST, ron::to_string(&host).unwrap().as_bytes()).unwrap();
    let outer = tagged(OUTER, PrefabSourceRef::from(&host), "Outer");
    let mut selected = linked(scene.clone(), 11, direct);
    let mut placement = linked(scene.clone(), 20, outer.clone());
    placement.entities[0].sibling_index = 1;
    selected.entities.extend(placement.entities);
    nested.stable_id = 21;
    nested.parent_id = Some(20);
    nested.prefab_link = Some(SerializedPrefabLink { source: outer.clone(), instance_root_id: 20, source_entity_id: 2, overridden_fields: Default::default() });
    selected.entities.push(nested);
    save_scene_ron(&project.join(ENABLED), &selected).unwrap();
    let selected_meta = sidecar(&project, ENABLED, ImporterKind::Scene);
    let mut main = linked(scene, 21, PrefabSourceRef { guid: Some(ordinary_meta.guid), path: ORDINARY.into() });
    // Ordinary linked sources are also reconciled on Cook. Keep these local component decisions explicit.
    main.entities[0].prefab_link.as_mut().unwrap().overridden_fields = ["ui_dropdown".into(), "ui_image".into(), "ui_text".into()].into();
    main.entities[0].ui_dropdown = Some(SerializedUiDropdown {
        options: vec![DropdownOption { text: "Fallback".into(), sprite_path: "assets/OptionalMissing.png".into(), ..Default::default() }],
        ..Default::default()
    });
    save_scene_ron(&project.join(MAIN), &main).unwrap();
    let scene_meta = sidecar(&project, MAIN, ImporterKind::Scene);
    write_settings(&project, scene_meta.guid, ENABLED, selected_meta.guid);

    let watched = [PROJECT_FILE, BASE, VARIANT, INNER, HOST, OUTER, UNUSED, CORRUPT, ORDINARY, MAIN, ENABLED, DISABLED, SPRITE, FONT].into_iter().flat_map(|relative| {
        let path = project.join(relative);
        [path.clone(), AssetMeta::sidecar_path(&path)]
    }).filter(|path| path.is_file()).map(|path| (path.clone(), fs::read(path).unwrap())).collect::<Vec<_>>();

    let build = |destination: &Path| run(&project, "build", &["--target", "windows", "--out", destination.to_str().unwrap()]);
    status(run(&project, "cook", &[]), true);
    let success = status(build(&package), true);
    for path in [UNUSED, CORRUPT, DISABLED] { assert!(!success.contains(path), "{success}"); }
    let binary = Path::new(ENABLED).with_extension("bin");
    let cooked = load_scene_bin(&package.join(&binary)).unwrap();
    let row = cooked.entities.iter().find(|row| row.stable_id == 11).unwrap();
    assert_eq!(row.ui_image.as_ref().unwrap().sprite_guid, Some(sprite.guid));
    assert_eq!(row.ui_text.as_ref().unwrap().font.as_ref().unwrap().guid, Some(font.guid));
    assert_eq!(cooked.entities.iter().find(|row| row.stable_id == 20).unwrap().tag, "Outer");
    let projected = cooked.entities.iter().find(|row| row.stable_id == 21).unwrap();
    assert_eq!(projected.tag, "Inner");
    assert_eq!(projected.ui_image.as_ref().unwrap().sprite_guid, Some(sprite.guid));
    assert_eq!(projected.ui_text.as_ref().unwrap().font.as_ref().unwrap().guid, Some(font.guid));
    assert_eq!(load_scene_bin(&package.join(Path::new(MAIN).with_extension("bin"))).unwrap().entities, main.entities);
    for asset in [SPRITE, FONT] {
        assert_eq!(fs::read(package.join(asset)).unwrap(), fs::read(project.join(asset)).unwrap());
        assert!(AssetMeta::sidecar_path(&package.join(asset)).is_file());
    }
    // The native package retains dynamic Prefab sources independently of the frozen scene BIN.
    for asset in [BASE, VARIANT, INNER, HOST, OUTER, ORDINARY, UNUSED, CORRUPT] { check_runtime_prefab(&project, &package, asset); }
    let mut registry = me_scene::PrefabSourceRegistry::scan(&package).unwrap();
    let runtime = registry.register(&outer);
    assert_eq!(runtime.dependencies().count(), 4);
    assert_eq!(runtime.template.as_ref().unwrap().entities[1].tag, projected.tag);
    assert!(!package.join(DISABLED).exists() && !AssetMeta::sidecar_path(&package.join(DISABLED)).exists());
    assert!(!package.join(Path::new(DISABLED).with_extension("bin")).exists());
    let manifest = package.join("build-manifest.ron");
    let published_manifest = fs::read_to_string(&manifest).unwrap();
    assert!(published_manifest.contains(&format!("scene:{ENABLED}#11:UiText.font")));
    for (path, bytes) in watched { assert_eq!(fs::read(path).unwrap(), bytes); }
    let mut published = BTreeMap::new();
    package_fingerprints(&package, &package, &mut published);

    fs::remove_file(project.join(BASE)).unwrap();
    for error in [status(run(&project, "cook", &[]), false), status(build(&package), false)] {
        for path in [ENABLED, VARIANT, BASE] { assert!(error.replace('\\', "/").contains(path), "{error}"); }
        for path in [UNUSED, CORRUPT, DISABLED] { assert!(!error.contains(path), "{error}"); }
    }
    let mut after_failure = BTreeMap::new();
    package_fingerprints(&package, &package, &mut after_failure);
    assert_eq!(after_failure, published);

    let missing_path = "assets/levels/Missing.mscene.ron";
    write_settings(&project, scene_meta.guid, missing_path, AssetMeta::for_path(missing_path, ImporterKind::Scene).guid);
    let missing = build(&package);
    assert_eq!(missing.status.code(), Some(3));
    let message = status(missing, false);
    assert!(message.contains("SceneFileMissing") && message.replace('\\', "/").contains(missing_path), "{message}");

    // An explicit BIN remains frozen even when a sibling RON still references the bad chain.
    let frozen = binary.to_str().unwrap().replace('\\', "/");
    save_scene_bin(&project.join(&binary), &cooked).unwrap();
    let frozen_meta = sidecar(&project, &frozen, ImporterKind::Scene);
    write_settings(&project, scene_meta.guid, &frozen, frozen_meta.guid);
    status(run(&project, "cook", &[]), true);
    let frozen_package = stage.path().join("frozen");
    status(build(&frozen_package), true);
    assert_eq!(fs::read(frozen_package.join(&binary)).unwrap(), fs::read(project.join(&binary)).unwrap());
    assert!(frozen_package.join(SPRITE).is_file() && frozen_package.join(FONT).is_file());
}

/// PN-05: freeze the effective nested record and retain the published directory on preflight failure.
#[test]
fn nested_prefab_cook_keeps_published_output_on_missing_child_and_cycle() {
    const PARENT: &str = "assets/prefabs/Parent.prefab.ron";
    const CHILD: &str = "assets/prefabs/Child.prefab.ron";
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_39a6ed2c");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = StagingDir::new(&artifacts).unwrap();
    let project = stage.path().join("project");
    let package = stage.path().join("package");
    for dir in ["assets/scenes", "assets/levels", "assets/prefabs"] { fs::create_dir_all(project.join(dir)).unwrap(); }

    let mut scene: SceneAsset = ron::from_str(r#"(
        schema_version: 31, name: "Nested Cook", entities: [(
            stable_id: 1, name: "Panel", tag: "", parent_id: None,
            translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
        )],
    )"#).unwrap();
    scene.schema_version = SCENE_SCHEMA_VERSION;
    let root = scene.entities[0].clone();
    let mut image = root.clone();
    let blue = [0.0, 0.0, 1.0, 1.0];
    image.ui_image = Some(UiImage { color: blue, ..Default::default() });
    let mut child = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Child".into(), entities: vec![image.clone()] };
    let child_bytes = ron::to_string(&child).unwrap();
    fs::write(project.join(CHILD), &child_bytes).unwrap();
    let child_guid = sidecar(&project, CHILD, ImporterKind::Prefab).guid;
    let child_link = PrefabSourceRef { guid: Some(child_guid), path: CHILD.into() };
    image.stable_id = 2;
    image.parent_id = Some(1);
    image.ui_image.as_mut().unwrap().color = [1.0, 0.0, 0.0, 1.0];
    image.prefab_link = Some(SerializedPrefabLink { source: child_link, instance_root_id: 2, source_entity_id: 1, overridden_fields: Default::default() });
    let parent = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Parent".into(), entities: vec![root, image.clone()] };
    let parent_bytes = ron::to_string(&parent).unwrap();
    fs::write(project.join(PARENT), &parent_bytes).unwrap();
    let parent_guid = sidecar(&project, PARENT, ImporterKind::Prefab).guid;
    let parent_link = PrefabSourceRef { guid: Some(parent_guid), path: PARENT.into() };
    save_scene_ron(&project.join(MAIN), &scene).unwrap();
    let main_meta = sidecar(&project, MAIN, ImporterKind::Scene);
    save_scene_ron(&project.join(DISABLED), &scene).unwrap();
    sidecar(&project, DISABLED, ImporterKind::Scene);
    let mut active = linked(scene, 10, parent_link.clone());
    image.stable_id = 11;
    image.parent_id = Some(10);
    image.prefab_link = Some(SerializedPrefabLink { source: parent_link.clone(), instance_root_id: 10, source_entity_id: 2, overridden_fields: Default::default() });
    active.entities.push(image);
    save_scene_ron(&project.join(ENABLED), &active).unwrap();
    let active_meta = sidecar(&project, ENABLED, ImporterKind::Scene);
    write_settings(&project, main_meta.guid, ENABLED, active_meta.guid);

    let build = || run(&project, "build", &["--target", "windows", "--out", package.to_str().unwrap()]);
    status(run(&project, "cook", &[]), true);
    status(build(), true);
    let cooked = load_scene_bin(&package.join(Path::new(ENABLED).with_extension("bin"))).unwrap();
    assert_eq!(cooked.entities.iter().find(|record| record.stable_id == 11).unwrap().ui_image.as_ref().unwrap().color, blue);
    for source in [PARENT, CHILD] { check_runtime_prefab(&project, &package, source); }
    assert_eq!(fs::read_to_string(project.join(PARENT)).unwrap(), parent_bytes);
    assert_eq!(fs::read_to_string(project.join(CHILD)).unwrap(), child_bytes);
    let mut published = BTreeMap::new();
    package_fingerprints(&package, &package, &mut published);

    fs::remove_file(project.join(CHILD)).unwrap();
    for output in [status(run(&project, "cook", &[]), false), status(build(), false)] {
        for location in [ENABLED, PARENT, CHILD, "position 2", "Missing"] { assert!(output.replace('\\', "/").contains(location), "{output}"); }
    }
    let mut after = BTreeMap::new();
    package_fingerprints(&package, &package, &mut after);
    assert_eq!(after, published);

    let mut edge = child.entities[0].clone();
    edge.stable_id = 3;
    edge.parent_id = Some(1);
    edge.prefab_link = Some(SerializedPrefabLink { source: parent_link, instance_root_id: 3, source_entity_id: 1, overridden_fields: Default::default() });
    child.entities.push(edge);
    fs::write(project.join(CHILD), ron::to_string(&child).unwrap()).unwrap();
    for output in [status(run(&project, "cook", &[]), false), status(build(), false)] {
        for location in [ENABLED, PARENT, CHILD, "position 2", "Cycle"] { assert!(output.replace('\\', "/").contains(location), "{output}"); }
    }
    after.clear();
    package_fingerprints(&package, &package, &mut after);
    assert_eq!(after, published);
}
