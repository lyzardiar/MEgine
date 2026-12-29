//! Lossless edits to the authored project manifest's build-scene fields.

use crate::{PROJECT_FILE, Project, ProjectError, ProjectManifest, ProjectSceneEntry, Result, cache_paths::is_reparse_or_symlink, publish::atomic_bytes_checked};
use crate::ron_fields;
use serde::Deserialize;
use std::{fs, path::Path};

impl Project {
    pub fn save_build_scene_list(root: &Path, expected: &[u8], scenes: &[ProjectSceneEntry]) -> Result<Vec<u8>> {
        let path = root.join(PROJECT_FILE);
        check_revision(&path, expected)?;
        let (mut project, source) = Self::open_with_manifest_source(root)?;
        if source != expected { return Err(changed(&path)); }
        let path = project.root.join(PROJECT_FILE);
        let original = project.manifest.clone();
        project.manifest.scenes = Some(scenes.to_vec());
        project.manifest.sync_scene_startup();
        project.scene_list()?;
        let next = edit_scene_fields(&source, &original, &project.manifest)
            .map_err(|message| ProjectError::at("CannotPreserveManifest", &path, message))?;
        let parsed = ProjectManifest::from_ron_bytes(&next)?;
        if parsed.scenes != project.manifest.scenes || parsed.startup_scene != project.manifest.startup_scene {
            return Err(ProjectError::at("CannotPreserveManifest", &path, "the edited fields did not round-trip. Edit the manifest directly."));
        }
        check_revision(&path, expected)?;
        if next == source { return Ok(next); }

        let mut backup_dir = project.root.clone();
        for segment in ["tmp", "docs-artifacts", "builds"] {
            backup_dir.push(segment);
            let failed = |error| ProjectError::at("WriteManifestBackupFailed", &backup_dir, error);
            if let Err(error) = fs::create_dir(&backup_dir) && error.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(failed(error));
            }
            let metadata = fs::symlink_metadata(&backup_dir).map_err(failed)?;
            if !metadata.is_dir() || is_reparse_or_symlink(&metadata) {
                return Err(ProjectError::at("WriteManifestBackupFailed", &backup_dir, "expected a plain backup directory"));
            }
        }
        let backup = backup_dir.join("meproject.ron.bak");
        atomic_bytes_checked(&backup, &backup_dir, &source, true, || Ok(()))?;
        atomic_bytes_checked(&path, &project.root, &next, true, || check_revision(&path, expected))?;
        Ok(next)
    }
}

fn changed(path: &Path) -> ProjectError {
    ProjectError::at("ManifestChanged", path, "Manifest changed on disk. Reopen settings before saving.")
}

fn check_revision(path: &Path, expected: &[u8]) -> Result<()> {
    let metadata = fs::symlink_metadata(path).map_err(|_| changed(path))?;
    if expected.is_empty() || !metadata.is_file() || is_reparse_or_symlink(&metadata) {
        return Err(changed(path));
    }
    if fs::read(path).map_err(|_| changed(path))? != expected { return Err(changed(path)); }
    Ok(())
}

const UNSUPPORTED: &str = "Cannot locate the scene fields safely. Edit meproject.ron directly.";
const ANNOTATED: &str = "Scenes contains comments or extension fields. Edit meproject.ron directly to preserve them.";

fn edit_scene_fields(source: &[u8], original: &ProjectManifest, updated: &ProjectManifest) -> std::result::Result<Vec<u8>, String> {
    if original.scenes == updated.scenes && original.startup_scene == updated.startup_scene { return Ok(source.to_vec()); }
    let source = std::str::from_utf8(source).map_err(|error| error.to_string())?;
    let fields = ron_fields::top_level_fields(source, ["startup_scene", "scenes"]).map_err(|_| UNSUPPORTED)?;
    let [startup_scene, scenes] = &fields.values;
    let mut edits = Vec::new();
    if original.startup_scene != updated.startup_scene {
        let startup = startup_scene.as_ref().ok_or(UNSUPPORTED)?;
        let text = ron::to_string(&updated.startup_scene).map_err(|error| error.to_string())?;
        edits.push((startup.range.clone(), text));
    }
    if original.scenes != updated.scenes {
        let newline = if source.contains("\r\n") { "\r\n" } else { "\n" };
        let serialized = ron::ser::to_string_pretty(&updated.scenes, ron::ser::PrettyConfig::default())
            .map_err(|error| error.to_string())?.replace('\n', &format!("{newline}    "));
        if let Some(value) = scenes {
            if value.comment || !plain_scenes(&source[value.range.clone()]) { return Err(ANNOTATED.into()); }
            edits.push((value.range.clone(), serialized));
        } else {
            fields.insert(&mut edits, source, "scenes", &serialized);
        }
    }
    Ok(ron_fields::apply(source, edits))
}

// Rebuilding a list would silently discard data the typed scene rows cannot represent.
fn plain_scenes(value: &str) -> bool {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct PlainScene {
        #[serde(rename = "path")] _path: String,
        #[serde(rename = "guid")] _guid: me_base::AssetGuid,
        #[serde(rename = "enabled", default)] _enabled: bool,
    }
    ron::from_str::<Option<Vec<PlainScene>>>(value).is_ok() || ron::from_str::<Vec<PlainScene>>(value).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(path: &str) -> ProjectSceneEntry {
        ProjectSceneEntry { guid: me_base::AssetGuid::from_hash(path.as_bytes()), path: path.into(), enabled: true }
    }

    fn revise(source: &[u8], scenes: Vec<ProjectSceneEntry>) -> std::result::Result<Vec<u8>, String> {
        let original = ProjectManifest::from_ron_bytes(source).unwrap();
        let mut next = original.clone();
        next.scenes = Some(scenes);
        next.sync_scene_startup();
        edit_scene_fields(source, &original, &next)
    }

    #[test]
    fn inserts_absent_scenes_and_keeps_utf8_bom_crlf_nested_fields_and_comments() {
        let prefix = "\u{feff}/* 项目 /* nested block */ comment */\r\n(\r\n  name: \"场景项目\",\r\n  engine_version: \"1.0.0\",\r\n";
        let extension = r###"  extension: (startup_scene: "nested", scenes: [r#"//, ) " abc /*"#, "escaped \" )"])"###;
        let source = format!("{prefix}{extension},\r\n  startup_scene: /* ensure this stays */ \"Old.mscene.ron\" // trailing\r\n) // end\r\n");
        let target = row("assets/关卡.mscene.ron");
        let next = String::from_utf8(revise(source.as_bytes(), vec![target.clone()]).unwrap()).unwrap();
        assert!(next.starts_with(prefix));
        assert!(next.contains(extension));
        assert!(next.contains("startup_scene: /* ensure this stays */ \"assets/关卡.mscene.ron\", // trailing\r\n"));
        assert!(next.ends_with(") // end\r\n"));
        assert!(!next.replace("\r\n", "").contains('\n'));
        let parsed = ProjectManifest::from_ron_bytes(next.as_bytes()).unwrap();
        assert_eq!(parsed.startup_scene, target.path);
        assert_eq!(parsed.scenes, Some(vec![target]));
    }

    #[test]
    fn refuses_to_discard_internal_scene_annotations_or_extension_fields() {
        let old = row("Old.mscene.ron");
        let new = row("New.mscene.ron");
        let guid = ron::to_string(&old.guid).unwrap();
        for extra in [", /* author note */ enabled: true", ", build_hint: (label: \"kept\")"] {
            let source = format!("(name: \"Fixture\", engine_version: \"1.0.0\", startup_scene: \"Old.mscene.ron\", scenes: Some([(guid: {guid}, path: \"Old.mscene.ron\"{extra})]))");
            assert_eq!(revise(source.as_bytes(), vec![new.clone()]).unwrap_err(), ANNOTATED);
            assert_eq!(revise(source.as_bytes(), vec![old.clone()]).unwrap(), source.as_bytes());
        }
    }

    #[test]
    fn build_scene_save_retains_unrelated_bytes_and_rejects_external_changes_or_deletion() {
        let stage = crate::StagingDir::new(&std::env::temp_dir()).unwrap();
        let file = stage.path().join(PROJECT_FILE);
        let old = b"(name: \"Fixture\", engine_version: \"1.0.0\", startup_scene: \"Old.mscene.ron\", extension: (keep: true),) // original";
        fs::write(&file, old).unwrap();
        let rows = [row("New.mscene.ron")];
        let saved = Project::save_build_scene_list(stage.path(), old, &rows).unwrap();
        assert_eq!(fs::read(&file).unwrap(), saved);
        assert!(std::str::from_utf8(&saved).unwrap().contains("extension: (keep: true),"));
        let backup = stage.path().join("tmp/docs-artifacts/builds/meproject.ron.bak");
        assert_eq!(fs::read(&backup).unwrap(), old);
        fs::write(&file, b"external edit").unwrap();
        assert_eq!(Project::save_build_scene_list(stage.path(), &saved, &rows).unwrap_err().code, "ManifestChanged");
        assert_eq!(fs::read(&file).unwrap(), b"external edit");
        fs::remove_file(&file).unwrap();
        assert_eq!(Project::save_build_scene_list(stage.path(), &saved, &rows).unwrap_err().code, "ManifestChanged");
        assert!(!file.exists());
        assert_eq!(fs::read(backup).unwrap(), old);
    }
}
