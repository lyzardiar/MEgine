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

#[test]
fn creator_project_with_assets_points_to_open_external_project() {
    let fixture = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let folder = fixture.path().join("creator-demo");
    fs::create_dir_all(folder.join("assets")).unwrap();
    fs::write(folder.join("package.json"), r#"{"name":"creator-demo","creator":{"version":"3.8.5"}}"#).unwrap();
    let mut ui = State::with_registry(Registry::memory());
    let display = me_project::cache_paths::display(&folder);
    ui.choose_folder(Folder::Native);
    ui.set_folder_path(display.clone());

    validate_selected(&mut ui, &folder);
    let error = ui.error.as_deref().unwrap();
    assert!(error.starts_with("Cocos Creator project. Use Open External Project. · ManifestMissing"), "{error}");
    assert_eq!(ui.path, display);
    assert!(ui.path_focused());
    assert!(ui.native_folder_hint().is_none());

    reject_open(&mut ui, &folder.join(PROJECT_FILE), Project::open(&folder.join(PROJECT_FILE)).err().unwrap());
    assert!(ui.error.as_deref().unwrap().starts_with("Cocos Creator project. Use Open External Project. · ManifestMissing"));
}

#[test]
fn browse_validation_distinguishes_file_error_missing_and_valid_project() {
    let fixture = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let file = fixture.path().join("note.txt");
    fs::write(&file, "not a folder").unwrap();
    let valid = fixture.path().join("valid-demo");
    fs::create_dir_all(valid.join("assets/scenes")).unwrap();
    fs::write(valid.join("assets/scenes/Main.mscene.ron"), "(schema_version: 95, name: \"Main\", entities: [])").unwrap();
    let manifest = format!(r#"(name: "Valid", engine_version: {:?}, startup_scene: "assets/scenes/Main.mscene.ron")"#, me_project::ENGINE_VERSION);
    fs::write(valid.join(PROJECT_FILE), manifest).unwrap();

    let mut ui = State::with_registry(Registry::memory());
    ui.choose_folder(Folder::Native);
    let file_display = me_project::cache_paths::display(&file);
    ui.set_folder_path(file_display.clone());
    validate_selected(&mut ui, &file);
    assert!(ui.error.as_deref().unwrap().starts_with("Path is not a folder · ProjectUnreadable"));
    assert_eq!(ui.path, file_display);
    assert!(ui.path_focused());

    assert_eq!(unreadable_reason_for_kind(std::io::ErrorKind::PermissionDenied), "Permission denied accessing folder");
    assert_eq!(unreadable_reason_for_kind(std::io::ErrorKind::Other), "Could not access the project folder");

    let valid_display = me_project::cache_paths::display(&valid);
    ui.set_folder_path(valid_display.clone());
    validate_selected(&mut ui, &valid);
    assert_eq!(ui.path, valid_display);
    assert!(ui.error.is_none());
    assert!(ui.native_folder_hint().is_none());
}
