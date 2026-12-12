//! Explicit protocol for an editor build. Older CLIs reject the command instead
//! of silently reading live scenes when they encounter an unknown build flag.
use std::{path::{Path, PathBuf}, sync::OnceLock};

struct Inputs { project: PathBuf, scenes: PathBuf }
static INPUTS: OnceLock<Inputs> = OnceLock::new();

pub(crate) fn configure(args: &mut Vec<String>) -> Result<(), String> {
    if !args.first().is_some_and(|s| s == "editor-build") { return Ok(()); }
    let [_, scenes, project, ..] = args.as_slice() else {
        return Err("expected editor-build <captured-scenes> <project> --target <target> --out <output>".into());
    };
    let resolve = |path: &str| Path::new(path).canonicalize().map_err(|e| format!("{path}: {e}"));
    let project = resolve(project)?;
    let scenes = resolve(scenes)?;
    if scenes.starts_with(&project) || project.starts_with(&scenes) {
        return Err("the captured scene directory must be outside the project".into());
    }
    me_project::contained_file(&scenes, Path::new(me_project::PROJECT_FILE), "CapturedManifestMissing")
        .map_err(|e| e.to_string())?;
    INPUTS.set(Inputs { project, scenes }).map_err(|_| "editor build inputs already set")?;
    args.remove(1);
    args[0] = "build".into();
    Ok(())
}

pub(crate) fn root(project: &Path) -> &Path {
    INPUTS.get().filter(|i| i.project == project).map_or(project, |i| i.scenes.as_path())
}

#[cfg(test)]
#[test]
fn all_targets_archive_captured_scenes_and_metadata_after_live_files_change() {
    use crate::{package_scenes::PackageScenes, web_build::Profile, web_manifest::ScenePlan};
    use me_asset::{AssetMeta, ImporterKind};
    use std::fs;
    let work = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let project = work.path().join("project");
    let frozen = work.path().join("snapshot");
    let paths = ["assets/scenes/First.mscene.bin", "assets/scenes/Second.mscene.ron"];
    let mut rows = Vec::new();
    let mut active = me_ecs::World::new();
    let scene = me_scene::capture_scene_document(&mut active, "Frozen");
    for dir in [&project, &frozen] {
        fs::create_dir_all(dir.join("assets/scenes")).unwrap();
    }
    for (index, path) in paths.iter().enumerate() {
        let dest = frozen.join(path);
        if index == 0 { me_scene::save_scene_bin(&dest, &scene).unwrap(); }
        else { me_scene::save_scene_ron(&dest, &scene).unwrap(); }
        let meta = AssetMeta::for_path(path, ImporterKind::Scene);
        meta.write(&dest).unwrap();
        rows.push(me_project::ProjectSceneEntry { path: (*path).into(), guid: meta.guid, enabled: true });
    }
    let manifest = format!(r#"(name:"Capture",engine_version:"2.0.0-alpha.0",startup_scene:"{}",scenes:Some({}))"#,
        paths[0], ron::to_string(&rows).unwrap());
    fs::write(frozen.join(me_project::PROJECT_FILE), manifest).unwrap();
    let project = project.canonicalize().unwrap();
    let frozen = frozen.canonicalize().unwrap();
    let desktop = PackageScenes::read_from(&project, &frozen, true).unwrap();
    let mut web = ScenePlan::read_from(&project, &frozen, None, false).unwrap();
    let mut android = ScenePlan::read_from(&project, &frozen, None, true).unwrap();
    fs::write(project.join(me_project::PROJECT_FILE), b"replaced after preflight").unwrap();
    for path in paths {
        let live = project.join(path);
        fs::write(&live, b"new version").unwrap();
        fs::write(AssetMeta::sidecar_path(&live), b"changed").unwrap();
    }
    let win_out = work.path().join("win");
    let web_out = work.path().join("web");
    let apk_out = work.path().join("android");
    desktop.archive(&project, &win_out).unwrap();
    web.archive(&project, &web_out, Profile::Debug).unwrap();
    android.archive_android(&project, &apk_out, Default::default()).unwrap();
    for output in [&win_out, &web_out, &apk_out] {
        assert_eq!(fs::read(output.join(paths[0])).unwrap(), fs::read(frozen.join(paths[0])).unwrap());
        assert_eq!(fs::read(AssetMeta::sidecar_path(&output.join(paths[0]))).unwrap(), fs::read(AssetMeta::sidecar_path(&frozen.join(paths[0]))).unwrap());
    }
    for output in [&win_out, &web_out] {
        assert_eq!(fs::read(output.join(paths[1])).unwrap(), fs::read(frozen.join(paths[1])).unwrap());
    }
}
