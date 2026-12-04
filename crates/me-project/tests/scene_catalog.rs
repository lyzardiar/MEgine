use me_base::AssetGuid;
use me_project::{PROJECT_FILE, Project, ProjectManifest, ProjectSceneEntry, Role, RuntimeSceneCatalog, SceneAddress, StagingDir, atomic_ron};
use std::{fs, path::Path};

const DRAFT: &str = "assets/scenes/Draft.mscene.ron";

fn scene(root: &Path, path: &str, enabled: bool) -> ProjectSceneEntry {
    let guid = AssetGuid::from_hash(path.as_bytes());
    let absolute = root.join(path);
    fs::create_dir_all(absolute.parent().unwrap()).unwrap();
    fs::write(&absolute, "()").unwrap();
    fs::write(root.join(format!("{path}.meta")), format!("(guid: {}, importer: Scene)", ron::to_string(&guid).unwrap())).unwrap();
    ProjectSceneEntry { guid, path: path.into(), enabled }
}

fn manifest() -> ProjectManifest {
    ProjectManifest::from_ron_bytes(br#"(schema_version: 1, name: "Scene list", engine_version: "1.0.0", startup_scene: "assets/scenes/Outpost.mscene.ron")"#).unwrap()
}

#[test]
fn resolves_enabled_order_and_rejects_disabled_or_ambiguous_names() {
    let dir = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = dir.path();
    let manifest_path = root.join(PROJECT_FILE);
    let mut manifest = manifest();
    let first = scene(root, "assets/world1/Boss.mscene.ron", true);
    let second = scene(root, "assets/world2/Boss.mscene.ron", true);
    manifest.scenes = Some(vec![scene(root, DRAFT, false), first.clone(), second.clone()]);
    atomic_ron(&manifest_path, &manifest, true).unwrap();
    let project = Project::open(root).unwrap();
    let list = project.scene_list().unwrap();
    let named = |value: &str| SceneAddress::PathOrName(value.into());
    assert_eq!(project.scene(None, Role::Player, true).unwrap().relative, Path::new(&first.path));
    assert_eq!(list.catalog.resolve(&SceneAddress::Index(1)).unwrap().guid, second.guid);
    assert_eq!(list.catalog.resolve(&SceneAddress::Guid(first.guid)).unwrap().build_index, Some(0));
    assert_eq!(list.catalog.resolve(&named("assets\\world2\\Boss")).unwrap().guid, second.guid);
    for (address, code) in [(named("Boss"), "AmbiguousSceneName"), (named("Draft"), "SceneDisabled"),
        (named("Unknown"), "SceneNotFound"), (SceneAddress::Index(2), "IndexOutOfRange")] {
        assert_eq!(list.catalog.resolve(&address).unwrap_err().code, code);
    }
    assert!(list.warnings.iter().any(|issue| issue.code == "DuplicateSceneShortName"));
    assert!(list.warnings.iter().any(|issue| issue.code == "StartupSceneOutOfSync"));
    assert!(list.issues.is_empty());

    let bundle = first.path.replace(".ron", ".bin");
    fs::write(root.join("build-manifest.ron"), format!("(startup_scene: {bundle:?}, scenes: [(build_index: 0, guid: {}, short_name: \"Boss\", source_path: {:?}, bundle_path: {bundle:?})])",
        ron::to_string(&first.guid).unwrap(), first.path)).unwrap();
    let catalog = RuntimeSceneCatalog::from_build(&project).unwrap().unwrap();
    assert_eq!(catalog.resolve(&named(&first.path)).unwrap().load_path(), bundle);
    assert_eq!(catalog.resolve(&named("Draft")).unwrap_err().code, "SceneDisabled");
}

#[test]
fn legacy_flat_scene_needs_no_sidecar_to_launch() {
    let dir = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = dir.path();
    fs::create_dir(root.join("scenes")).unwrap();
    fs::write(root.join("scenes/Outpost.mscene.ron"), "()").unwrap();
    let path = root.join(PROJECT_FILE);
    atomic_ron(&path, &manifest(), true).unwrap();
    let before = fs::read(&path).unwrap();
    let project = Project::open(root).unwrap();
    for role in [Role::Editor, Role::Player] { assert!(project.scene(None, role, true).unwrap().flat_fallback); }
    let list = project.scene_list().unwrap();
    assert_eq!(list.catalog.enabled().len(), 1);
    assert_eq!(list.catalog.startup().unwrap().guid, project.scene_list().unwrap().catalog.startup().unwrap().guid);
    assert!(list.warnings.iter().any(|issue| issue.code == "SceneMetaMissing"));
    assert_eq!(fs::read(path).unwrap(), before);
}
