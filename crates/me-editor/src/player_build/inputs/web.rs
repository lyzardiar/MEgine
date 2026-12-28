//! Freeze the Web payload sources selected by the saved scene list.
use super::Snapshot;
use me_asset::{AssetMeta, ModelAssetIndex};
use me_platform::action_model::INPUT_ACTIONS_PATH;
use me_project::{PROJECT_ENVIRONMENT_SETTINGS_REL_PATH, ProjectEnvironmentSettings, ProjectSceneEntry};
use me_scene::PrefabSourceRegistry;
use std::{collections::BTreeSet, fs, io, path::{Path, PathBuf}};

pub(super) fn capture(snapshot: &mut Snapshot, root: &Path, rows: &[ProjectSceneEntry]) -> Result<(), String> {
    let flat = me_project::asset_mount(root) == root;
    let mut registry = None;
    let mut index = None;
    let mut models = BTreeSet::new();
    let mut project_environment = false;
    for row in rows {
        let scene_path = Path::new(&row.path);
        let name = row.path.to_ascii_lowercase();
        let binary = name.ends_with(".mscene.bin");
        // The legacy Orca Web importer creates static model bindings only.
        if !binary && !name.ends_with(".mscene.ron") { continue; }
        project_environment = true;
        let source = snapshot.path().join(scene_path);
        let failure = |detail: String| format!("{}: {detail}", scene_path.display());
        let mut scene = if binary { me_scene_importer::load_scene_bin(&source) } else { me_scene_importer::load_scene_ron(&source) }
            .map_err(|error| failure(error.to_string()))?;
        if !binary && scene.entities.iter().any(|record| record.prefab_link.is_some()) {
            if registry.is_none() {
                registry = Some(PrefabSourceRegistry::scan(root).map_err(|error| failure(error.to_string()))?);
            }
            me_scene::materialize_scene_prefabs(&mut scene, registry.as_mut().expect("loaded Prefab registry"))
                .map_err(|error| failure(error.to_string()))?;
        }
        for record in &scene.entities {
            let Some(binding) = &record.skinned_mesh_3d else { continue; };
            let guid = binding.model_guid.filter(|guid| !guid.is_zero());
            let failure = |detail: String| format!("{}: entity {} ({}) skinned model {:?} ({guid:?}), skin {}: {detail}",
                scene_path.display(), record.stable_id, record.name, binding.model_path, binding.skin_index);
            let hint = if binding.model_path.is_empty() { String::new() } else {
                checked_path(&binding.model_path).map_err(&failure)?.to_string_lossy().replace('\\', "/")
            };
            let hint = match hint.split_once('/') {
                Some((mount, path)) if flat && mount.eq_ignore_ascii_case("assets") => path,
                _ => &hint,
            };
            if index.is_none() {
                index = Some(ModelAssetIndex::scan(root).map_err(|error| failure(error.to_string()))?);
            }
            let source = index.as_ref().expect("loaded model index").resolve(guid, hint).map_err(&failure)?;
            let path = checked_path(&source.relative).map_err(&failure)?;
            if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("glb")) {
                return Err(failure(format!("expected a self-contained .glb, got {}", path.display())));
            }
            if guid.is_some() && source.guid != guid {
                return Err(failure("the model sidecar must match the bound GUID".into()));
            }
            models.insert(path);
        }
    }
    for path in models {
        capture_dependency(snapshot, root, &path, false)?;
        capture_dependency(snapshot, root, &AssetMeta::sidecar_path(&path), true)?;
    }
    capture_dependency(snapshot, root, Path::new(INPUT_ACTIONS_PATH), true)?;
    if !project_environment { return Ok(()); }

    // An HDR path is relative to the project, even when it is outside the asset mount.
    capture_dependency(snapshot, root, Path::new(PROJECT_ENVIRONMENT_SETTINGS_REL_PATH), true)?;
    if let Some(settings) = ProjectEnvironmentSettings::load(snapshot.path())
        && let Some(raw) = settings.hdr_texture.as_deref()
        && settings.resolve_hdr_path(root).is_some()
    {
        let path = me_project::relative_path(Path::new(raw.trim())).map_err(|e| e.to_string())?;
        if !snapshot.path().join(&path).is_file() { capture_dependency(snapshot, root, &path, false)?; }
    }
    Ok(())
}

fn checked_path(value: &str) -> Result<PathBuf, String> {
    let path = me_project::relative_path(Path::new(value)).map_err(|error| error.to_string())?;
    if value.chars().any(char::is_control) || path.iter().next().is_some_and(|part| part.eq_ignore_ascii_case("pkg")) {
        return Err(format!("invalid Web VFS model path {value:?}"));
    }
    Ok(path)
}

fn capture_dependency(snapshot: &mut Snapshot, root: &Path, path: &Path, optional: bool) -> Result<(), String> {
    let expected = snapshot.dependencies.get(path).copied();
    if optional {
        match fs::symlink_metadata(root.join(path)) {
            Ok(meta) if meta.is_file() && !me_project::cache_paths::is_reparse_or_symlink(&meta) => {}
            Ok(_) => return Err(format!("Expected a regular Web build input at {}", path.display())),
            Err(error) if error.kind() == io::ErrorKind::NotFound && expected.is_none() => return Ok(()),
            Err(error) => return Err(format!("{}: {error}", path.display())),
        }
    }
    let actual = snapshot.copy(root, path)?;
    if expected.is_some_and(|expected| expected != actual) {
        return Err(format!("Web build input changed during capture: {}", path.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_asset::ImporterKind;

    #[test]
    fn web_snapshot_freezes_relocated_and_path_only_models_and_input_actions() {
        let work = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = work.path().join("project");
        fs::create_dir_all(project.join("assets/scenes")).unwrap();
        fs::create_dir_all(project.join("ProjectSettings")).unwrap();
        let root = project.canonicalize().unwrap();
        let moved = "assets/Moved.glb";
        let path_only = "assets/Loose.glb";
        let unused = "assets/Unused.glb";
        for path in [moved, path_only, unused] { fs::write(root.join(path), path).unwrap(); }
        let meta = AssetMeta::for_path("assets/Original.glb", ImporterKind::GltfMesh);
        meta.write(&root.join(moved)).unwrap();
        fs::write(root.join(me_project::PROJECT_FILE), b"manifest").unwrap();
        fs::write(root.join(INPUT_ACTIONS_PATH), b"input actions").unwrap();
        let settings = br#"(hdr_texture: Some(" Lighting/./Sky.hdr "), exposure_ev: 1.5)"#;
        fs::write(root.join(PROJECT_ENVIRONMENT_SETTINGS_REL_PATH), settings).unwrap();
        let sky = "Lighting/Sky.hdr";
        fs::create_dir(root.join("Lighting")).unwrap();
        fs::write(root.join(sky), b"custom HDR").unwrap();

        let mut rows = Vec::new();
        for (path, model, guid, binary) in [
            ("assets/scenes/Start.mscene.ron", "assets/Original.glb", Some(meta.guid), false),
            ("assets/scenes/Next.mscene.bin", path_only, None, true),
        ] {
            let mut world = me_ecs::World::new();
            world.spawn((me_ecs::LocalTransform::IDENTITY, me_render::SkinnedMesh3D {
                model_guid: guid, model_path: model.into(), ..Default::default()
            }));
            let scene = me_scene::capture_scene_document(&mut world, "Build scene");
            let target = root.join(path);
            if binary { me_scene::save_scene_bin(&target, &scene).unwrap(); }
            else { me_scene::save_scene_ron(&target, &scene).unwrap(); }
            let meta = AssetMeta::for_path(path, ImporterKind::Scene);
            meta.write(&target).unwrap();
            rows.push(ProjectSceneEntry { path: path.into(), guid: meta.guid, enabled: true });
        }

        let snapshot = Snapshot::capture_web(&root, work.path(), b"manifest", &rows).unwrap();
        let frozen = snapshot.path();
        let moved_meta = AssetMeta::sidecar_path(Path::new(moved));
        let meta_bytes = fs::read(root.join(&moved_meta)).unwrap();
        for (path, original) in [
            (Path::new(moved), moved.as_bytes()),
            (Path::new(path_only), path_only.as_bytes()),
            (moved_meta.as_path(), meta_bytes.as_slice()),
            (Path::new(INPUT_ACTIONS_PATH), b"input actions".as_slice()),
            (Path::new(PROJECT_ENVIRONMENT_SETTINGS_REL_PATH), settings.as_slice()),
            (Path::new(sky), b"custom HDR".as_slice()),
        ] {
            fs::write(root.join(path), b"live replacement").unwrap();
            assert_eq!(fs::read(frozen.join(path)).unwrap(), original);
            assert!(snapshot.verify(&root).unwrap_err().contains("changed"));
            fs::write(root.join(path), original).unwrap();
        }
        snapshot.verify(&root).unwrap();
        assert!(!frozen.join(unused).exists());
        assert!(!frozen.join(AssetMeta::sidecar_path(Path::new(path_only))).exists());

        fs::remove_file(root.join(sky)).unwrap();
        fs::remove_file(root.join(INPUT_ACTIONS_PATH)).unwrap();
        let absent = Snapshot::capture_web(&root, work.path(), b"manifest", &rows).unwrap();
        assert!(!absent.path().join(INPUT_ACTIONS_PATH).exists());
        assert!(!absent.path().join(sky).exists());
        assert_eq!(ProjectEnvironmentSettings::load(absent.path()).unwrap().exposure_ev, 1.5);
        fs::write(root.join(INPUT_ACTIONS_PATH), b"new settings").unwrap();
        assert!(absent.verify(&root).unwrap_err().contains("added"));
    }
}
