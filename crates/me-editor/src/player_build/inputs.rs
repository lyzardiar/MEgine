//! Bind the saved build list to bytes before the CLI opens it, leaving unrelated
//! project assets and the import cache in their original locations.
use me_asset::{AssetMeta, ImporterKind};
use me_project::{PROJECT_FILE, ProjectSceneEntry, StagingDir};
use std::{collections::{BTreeMap, BTreeSet}, fs::{self, File}, io::{self, Read, Write}, path::{Path, PathBuf}};

mod web;
#[cfg(test)]
mod tests;

pub(super) struct Snapshot {
    stage: StagingDir,
    files: Vec<(PathBuf, blake3::Hash)>,
    dependencies: BTreeMap<PathBuf, blake3::Hash>,
}

impl Snapshot {
    pub(super) fn path(&self) -> &Path { self.stage.path() }

    pub(super) fn capture(root: &Path, parent: &Path, manifest: &[u8], rows: &[ProjectSceneEntry]) -> Result<Self, String> {
        let stage = StagingDir::new(parent).map_err(|e| e.to_string())?;
        let layout = if me_project::asset_mount(root) == root { "scenes" } else { "assets" };
        fs::create_dir(stage.path().join(layout)).map_err(|e| e.to_string())?;
        let mut snapshot = Self { stage, files: Vec::new(), dependencies: BTreeMap::new() };
        let manifest_path = Path::new(PROJECT_FILE);
        if snapshot.copy(root, manifest_path)? != blake3::hash(manifest) {
            return Err("The saved project manifest changed. Reopen Build Settings before building.".into());
        }
        for scene in rows {
            let path = me_project::relative_path(Path::new(&scene.path)).map_err(|e| e.to_string())?;
            snapshot.copy(root, &path)?;
            snapshot.copy(root, &AssetMeta::sidecar_path(&path))?;
            let meta = AssetMeta::read(&snapshot.path().join(&path), &scene.path, ImporterKind::Scene)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            if meta.importer != ImporterKind::Scene || meta.guid != scene.guid || meta.guid.is_zero() {
                return Err(format!("Saved scene identity changed: {}", path.display()));
            }
        }
        snapshot.dependencies = capture_dependencies(root)?;
        snapshot.verify_saved_scenes(root)?;
        Ok(snapshot)
    }

    pub(super) fn capture_web(root: &Path, parent: &Path, manifest: &[u8], rows: &[ProjectSceneEntry]) -> Result<Self, String> {
        let mut snapshot = Self::capture(root, parent, manifest, rows)?;
        web::capture(&mut snapshot, root, rows)?;
        Ok(snapshot)
    }

    pub(super) fn capture_desktop(root: &Path, parent: &Path, manifest: &[u8], rows: &[ProjectSceneEntry]) -> Result<Self, String> {
        let mut snapshot = Self::capture(root, parent, manifest, rows)?;
        for path in [me_project::player_settings::PLAYER_SETTINGS_PATH, me_project::frame_pacing::FRAME_PACING_PATH,
            me_project::physics_layers::PHYSICS_LAYERS_PATH, me_project::script_order::SCRIPT_ORDER_PATH] {
            snapshot.copy_optional(root, Path::new(path))?;
        }
        for scene in rows {
            let path = me_project::relative_path(Path::new(&scene.path)).map_err(|e| e.to_string())?;
            let [config, hdr] = me_render::reflection_probe::reflection_probe_paths(&path);
            match (open_probe_input(root, &config)?, open_probe_input(root, &hdr)?) {
                (None, None) => {}
                (None, Some(_)) => return Err(format!("Missing reflection probe descriptor: {}", config.display())),
                (Some(_), None) => return Err(format!("Missing reflection probe radiance: {}", hdr.display())),
                (Some(config_file), Some(hdr_file)) => {
                    for (relative, file) in [(config, config_file), (hdr, hdr_file)] {
                        snapshot.copy_file(&relative, file)?;
                        let meta = AssetMeta::sidecar_path(&relative);
                        if let Some(file) = open_probe_input(root, &meta)? { snapshot.copy_file(&meta, file)?; }
                    }
                }
            }
        }
        let settings = Path::new(me_project::environment_settings::PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
        if snapshot.copy_optional(root, settings)? {
            snapshot.copy_optional(root, &AssetMeta::sidecar_path(settings))?;
            let text = fs::read_to_string(snapshot.path().join(settings)).map_err(|error| format!("{}: {error}", settings.display()))?;
            let environment: me_project::ProjectEnvironmentSettings = ron::from_str(text.trim_start_matches('\u{feff}'))
                .map_err(|error| format!("{}: {error}", settings.display()))?;
            if let Some(hdr) = environment.hdr_texture.as_deref().map(str::trim).filter(|path| !path.is_empty()) {
                let hdr = me_project::relative_path(Path::new(hdr)).map_err(|error| error.to_string())?;
                snapshot.copy(root, &hdr)?;
                snapshot.copy_optional(root, &AssetMeta::sidecar_path(&hdr))?;
            }
        }
        snapshot.verify_saved_scenes(root)?;
        Ok(snapshot)
    }

    fn copy_optional(&mut self, root: &Path, path: &Path) -> Result<bool, String> {
        match fs::symlink_metadata(root.join(path)) {
            Ok(_) => self.copy(root, path).map(|_| true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(format!("{}: {error}", path.display())),
        }
    }

    fn copy(&mut self, root: &Path, path: &Path) -> Result<blake3::Hash, String> {
        self.copy_file(path, open_source(root, path)?)
    }

    fn copy_file(&mut self, path: &Path, source: File) -> Result<blake3::Hash, String> {
        let target = self.path().join(path);
        let write = || -> io::Result<blake3::Hash> {
            fs::create_dir_all(target.parent().expect("captured file has parent"))?;
            let mut target = File::create_new(&target)?;
            let mut hash = blake3::Hasher::new();
            let mut source = source;
            let mut buf = [0; 64 * 1024];
            loop {
                let n = source.read(&mut buf)?;
                if n == 0 { break; }
                target.write_all(&buf[..n])?;
                hash.update(&buf[..n]);
            }
            Ok(hash.finalize())
        };
        let digest = write().map_err(|e| format!("Could not capture {}: {e}", path.display()))?;
        self.files.push((path.to_owned(), digest));
        Ok(digest)
    }

    pub(super) fn publish(&self, root: &Path, staged: &Path, destination: &Path) -> Result<(), String> {
        self.verify(root)?;
        me_project::rename_exclusive(staged, destination)
            .map_err(|e| format!("Publish {}: {e}", destination.display()))
    }

    fn verify_saved_scenes(&self, root: &Path) -> Result<(), String> {
        for (path, expected) in &self.files {
            let mut hash = blake3::Hasher::new();
            hash.update_reader(open_source(root, path)?).map_err(|e| format!("{}: {e}", path.display()))?;
            if hash.finalize() != *expected {
                return Err(format!("Saved build input changed during packaging: {}. Review the scene list and build again.", path.display()));
            }
        }
        Ok(())
    }

    pub(super) fn verify(&self, root: &Path) -> Result<(), String> {
        let current = capture_dependencies(root)?;
        for (path, expected) in &self.dependencies {
            let Some(actual) = current.get(path) else {
                return Err(format!("Build input was removed during packaging: {}. Review the project assets and build again.", path.display()));
            };
            if actual != expected {
                return Err(format!("Build input changed during packaging: {}. Review the project assets and build again.", path.display()));
            }
        }
        if let Some(path) = current.keys().find(|path| !self.dependencies.contains_key(*path)) {
            return Err(format!("Build input was added during packaging: {}. Review the project assets and build again.", path.display()));
        }
        self.verify_saved_scenes(root)
    }
}

/// Hash build source trees without copying them or retaining file contents. The CLI
/// scans the asset mount for Prefabs and indexed image/font assets, archives scene
/// extras, and copies project scripts. ProjectSettings can live outside `assets`.
fn capture_dependencies(root: &Path) -> Result<BTreeMap<PathBuf, blake3::Hash>, String> {
    let mut paths = BTreeSet::new();
    let assets = me_project::asset_mount(root);
    collect_tree(root, &assets, true, &mut paths)?;
    for relative in [Path::new("scripts"), Path::new("ProjectSettings")] {
        let directory = root.join(relative);
        collect_tree(root, &directory, false, &mut paths)?;
    }
    if root.join(me_project::creator_scripts::SETTINGS_PATH).is_file() {
        collect_tree(root, &root.join(me_project::creator_scripts::SOURCE_DIR), false, &mut paths)?;
        // The current resource table is already in the ProjectSettings tree above.
        let resource_map = Path::new(me_project::creator_scripts::LEGACY_RESOURCE_MAP_PATH);
        match fs::symlink_metadata(root.join(resource_map)) {
            Ok(meta) if meta.is_file() && !me_project::cache_paths::is_reparse_or_symlink(&meta) => { paths.insert(resource_map.to_owned()); }
            Ok(_) => return Err(format!("Expected a regular Creator resource map at {}", resource_map.display())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("{}: {error}", resource_map.display())),
        }
    }
    let mut dependencies = BTreeMap::new();
    for path in paths {
        let mut hash = blake3::Hasher::new();
        hash.update_reader(open_source(root, &path)?).map_err(|error| format!("{}: {error}", path.display()))?;
        dependencies.insert(path, hash.finalize());
    }
    Ok(dependencies)
}

fn collect_tree(root: &Path, directory: &Path, asset_tree: bool, paths: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    match fs::symlink_metadata(directory) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("{}: {error}", directory.display())),
        Ok(_) => {}
    }
    let mut pending = vec![directory.to_owned()];
    while let Some(dir) = pending.pop() {
        let _pin = me_project::pin_plain_directory(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in fs::read_dir(&dir).map_err(|error| format!("{}: {error}", dir.display()))? {
            let entry = entry.map_err(|error| error.to_string())?;
            let path = entry.path();
            let meta = entry.metadata().map_err(|error| format!("{}: {error}", path.display()))?;
            if me_project::cache_paths::is_reparse_or_symlink(&meta)
                || asset_tree && !me_project::asset_entry_visible(&entry) { continue; }
            if meta.is_dir() {
                pending.push(path);
            } else if meta.is_file() {
                // The ordered build list owns scene inputs. Changes to a disabled
                // scene must not cancel an otherwise valid build.
                if asset_tree {
                    let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                    let name = name.strip_suffix(".meta").unwrap_or(&name);
                    if [".mscene", ".mscene.ron", ".mscene.bin"].into_iter().any(|suffix| name.ends_with(suffix)) { continue; }
                }
                let relative = path.strip_prefix(root).map_err(|error| error.to_string())?;
                paths.insert(me_project::relative_path(relative).map_err(|error| error.to_string())?);
            }
        }
    }
    Ok(())
}

fn open_source(root: &Path, path: &Path) -> Result<File, String> {
    let source = me_project::contained_file(root, path, "BuildInputMissing").map_err(|e| e.to_string())?;
    File::open(&source).map_err(|e| format!("{}: {e}", source.display()))
}

fn open_probe_input(root: &Path, path: &Path) -> Result<Option<File>, String> {
    let source = root.join(path);
    let error = |e| format!("{}: {e}", source.display());
    match fs::symlink_metadata(&source) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(error(e)),
        Ok(_) => {}
    }
    let mut parents: Vec<_> = path.ancestors().skip(1).collect();
    parents.reverse();
    let _pins = parents.into_iter().map(|dir| me_project::pin_plain_directory(&root.join(dir))).collect::<io::Result<Vec<_>>>().map_err(error)?;
    me_project::open_plain_file(&source, false, false).map(Some).map_err(error)
}
