use super::*;
use crate::external_project_ui::Registry;
use std::fs;

#[test]
fn missing_folder_suggests_a_valid_sibling_and_keeps_the_entered_path() {
    let fixture = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let nearby = root.join("godot-tps-demo");
    let missing = root.join("godot-tps-demo3");
    fs::create_dir(&nearby).unwrap();
    let manifest = format!(r#"(name: "TPS Demo", engine_version: {:?}, startup_scene: "assets/scenes/Main.mscene.ron")"#, me_project::ENGINE_VERSION);
    fs::write(nearby.join(PROJECT_FILE), &manifest).unwrap();
    let mut ui = State::with_registry(Registry::memory());
    ui.choose_folder(Folder::Native);
    let entered = format!(" \"{}\" ", me_project::cache_paths::display(&missing));
    ui.path.clone_from(&entered);

    reject_open(&mut ui, &missing, Project::open(&missing).err().unwrap());

    assert_eq!(ui.path, entered);
    assert!(ui.path_focused());
    assert!(ui.error.as_deref().unwrap().starts_with("Project folder does not exist · ProjectMissing"));
    assert_eq!(ui.native_folder_hint(), Some(me_project::cache_paths::display(&nearby)));

    ui.use_native_folder_hint();
    assert_eq!(ui.path, me_project::cache_paths::display(&nearby));
    assert!(ui.path_focused());
    assert!(ui.native_folder_hint().is_none() && ui.error.is_none() && ui.effect.is_none());
    assert!(!missing.exists());
    assert_eq!(fs::read_to_string(nearby.join(PROJECT_FILE)).unwrap(), manifest);
}

#[test]
fn folder_without_a_manifest_and_corrupt_manifest_have_distinct_messages() {
    let fixture = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let folder = fixture.path().join("project");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("package.json"), r#"{"name":"creator-fixture","creator":{"version":"3.8.5"}}"#).unwrap();
    let mut ui = State::with_registry(Registry::memory());
    for (manifest, expected) in [
        (None, "Project folder is missing meproject.ron · ManifestMissing"),
        (Some("broken manifest"), "meproject.ron is unreadable or invalid · InvalidManifest"),
    ] {
        if let Some(value) = manifest { fs::write(folder.join(PROJECT_FILE), value).unwrap(); }
        reject_open(&mut ui, &folder, Project::open(&folder).err().unwrap());
        let error = ui.error.as_deref().unwrap();
        assert!(error.starts_with(expected), "{error}");
        assert!(!error.contains("Use Open External Project"));
        assert!(ui.native_folder_hint().is_none());
        assert!(ui.path_focused());
    }
    assert!(nearby_project(&fixture.path().join("project3")).is_none());
}
