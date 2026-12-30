use super::*;
use std::fs;

const MANIFEST: &str = r#"(name: "Native Project", engine_version: "1.0.0", startup_scene: "assets/Main.mscene.ron")"#;

fn fixture() -> (me_project::StagingDir, PathBuf, PathBuf) {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-tests/external-code");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts.canonicalize().unwrap()).unwrap();
    let project = stage.path().join("原生 工程 & files");
    let assets = project.join("assets");
    fs::create_dir_all(&assets).unwrap();
    let file = assets.join("脚本 (当前) & view.ts");
    fs::write(&file, "const saved = true;").unwrap();
    (stage, project, file)
}

#[test]
fn vscode_external_opens_native_workspace_and_saved_file_as_separate_args() {
    let (_stage, project, file) = fixture();
    fs::write(project.join(me_project::PROJECT_FILE), MANIFEST).unwrap();
    let root = project.canonicalize().unwrap();
    let folder = display_path(root.clone());
    let saved = display_path(file.canonicalize().unwrap());
    assert!(edit_project_text_file_with(&project, &file, |canonical, args| {
        assert_eq!(canonical, root.as_path());
        assert_eq!(args, [OsStr::new("--new-window"), folder.as_os_str(), saved.as_os_str()]);
        Ok(())
    }, |_| panic!("VS Code accepted the launch")));
    assert_eq!(fs::read_to_string(&file).unwrap(), "const saved = true;");
    assert_eq!(fs::read_to_string(project.join(me_project::PROJECT_FILE)).unwrap(), MANIFEST);
}

#[test]
fn vscode_external_legacy_file_mode_keeps_system_editor_fallback() {
    let (_stage, project, file) = fixture();
    let expected = display_path(file.canonicalize().unwrap());
    for invalid in [None, Some("not a MEgine project manifest")] {
        if let Some(invalid) = invalid { fs::write(project.join(me_project::PROJECT_FILE), invalid).unwrap(); }
        assert!(edit_project_text_file_with(&project, &file, |_, args| {
            assert_eq!(args, [OsStr::new("--reuse-window"), expected.as_os_str()]);
            Err(io::Error::new(io::ErrorKind::NotFound, "test CLI unavailable"))
        }, |path| {
            assert_eq!(path, expected.as_path());
            true
        }));
    }
}

#[test]
fn vscode_external_rejects_outside_missing_and_directory_targets() {
    let (stage, project, _) = fixture();
    fs::write(project.join(me_project::PROJECT_FILE), MANIFEST).unwrap();
    let sibling = stage.path().join("原生 工程 & files copy");
    fs::create_dir(&sibling).unwrap();
    let outside = sibling.join("outside.ts");
    fs::write(&outside, "const outside = true;").unwrap();
    let reject = |file: &Path| {
        assert!(!edit_project_text_file_with(&project, file, |_, _| panic!("invalid target reached VS Code"), |_| panic!("invalid target reached fallback")));
    };
    reject(&outside);
    reject(&project.join("assets/missing.ts"));
    reject(&project.join("assets"));
    #[cfg(unix)]
    {
        let alias = project.join("assets/alias.ts");
        std::os::unix::fs::symlink(&outside, &alias).unwrap();
        reject(&alias);
    }
}

#[test]
fn vscode_commands_remove_copilot_variables_from_synthetic_environment() {
    let mut command = Command::new("synthetic-code");
    let private = ["ME_COPILOT_API_KEY", "ME_COPILOT_MODEL", "ME_COPILOT_BASE_URL"];
    for name in private { command.env(name, "synthetic"); }
    command.env("KEEP_FOR_TEST", "unchanged");
    remove_copilot_env(&mut command);
    for name in private { assert!(command.get_envs().any(|(key, value)| key == name && value.is_none())); }
    assert!(command.get_envs().any(|(key, value)| key == "KEEP_FOR_TEST" && value == Some(OsStr::new("unchanged"))));
}
