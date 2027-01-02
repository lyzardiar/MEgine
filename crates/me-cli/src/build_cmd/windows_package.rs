use crate::font_pack::regular_source;
use me_asset::{AssetMeta, BehaviorTreeAssetIndex, ModelAssetIndex, ProjectFileSnapshot, is_behavior_tree_path};
use me_project::{PROJECT_ENVIRONMENT_SETTINGS_REL_PATH, ProjectEnvironmentSettings, ProjectError, open_plain_file};
use me_render::reflection_probe::{reflection_probe_paths, validate_reflection_probe};
use me_scene::SceneAsset;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

mod player_abi;
mod vc_runtime;

const PLAYER_NAME: &str = "me-player.exe";
const MAX_BT_ASSET_BYTES: u64 = 1024 * 1024;

#[derive(Default)]
pub(crate) struct WindowsBuildOptions {
    pub(crate) exe_name: Option<String>,
    pub(crate) player: Option<PathBuf>,
    pub(crate) runtime: Vec<PathBuf>,
}

pub(super) struct PlayerFiles {
    pub(super) name: String,
    files: BTreeMap<String, PathBuf>,
    _runtime_source: Option<vc_runtime::SourceDirectory>,
}

impl PlayerFiles {
    pub(super) fn read(options: WindowsBuildOptions) -> Result<Self, String> {
        let name = if let Some(name) = options.exe_name {
            if !valid_component(&name) {
                return Err(format!("Invalid Windows executable name {name:?}"));
            }
            let name = if has_extension(&name, "exe") { name } else { format!("{name}.exe") };
            if !valid_program_name(&name) {
                return Err(format!("Invalid Windows executable name {name:?}"));
            }
            name
        } else {
            PLAYER_NAME.into()
        };
        let source = match options.player {
            Some(path) => path,
            None => std::env::current_exe().map_err(|error| format!("WindowsPlayerMissing: cannot locate me-cli: {error}"))?.with_file_name(PLAYER_NAME),
        };
        if !source.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe")) {
            return Err(format!("WindowsPlayerInvalid: expected a Windows .exe: {}", source.display()));
        }
        player_abi::check(&source)?;
        let mut files = BTreeMap::from([(name.clone(), source.clone())]);
        let mut names = BTreeSet::from([name.to_uppercase()]);
        for path in options.runtime {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .filter(|name| valid_program_name(name) && has_extension(name, "dll"))
                .ok_or_else(|| format!("Expected a Windows runtime DLL: {}", path.display()))?;
            if !names.insert(name.to_uppercase()) {
                return Err(format!("Duplicate Windows runtime file {name:?}"));
            }
            open(&path)?;
            files.insert(name.to_owned(), path);
        }
        let _runtime_source = vc_runtime::complete(&source, &mut files)?;
        Ok(Self { name, files, _runtime_source })
    }

    pub(super) fn stage(&self, stage: &Path) -> Result<BTreeMap<String, String>, String> {
        #[cfg(not(windows))]
        if let Some(source) = &self._runtime_source { vc_runtime::SourceDirectory::open(source.path())?; }
        let hashes: BTreeMap<_, _> = self.files
            .iter()
            .map(|(name, path)| {
                let relative = Path::new(name);
                if regular_source(stage, relative)?.is_some() {
                    return Err(format!("Conflicting staged Windows program file: {name}"));
                }
                let destination = stage.join(relative);
                let hash = copy_file(path, &destination)?;
                if name == &self.name { player_abi::check(&destination)?; }
                Ok((name.clone(), hash))
            })
            .collect::<Result<_, String>>()?;
        vc_runtime::validate_staged(stage, &self.name, hashes.keys().cloned())?;
        Ok(hashes)
    }
}

pub(crate) fn valid_program_name(name: &str) -> bool {
    name == "me-player"
        || (valid_component(name)
            && Path::new(name).file_stem().and_then(|stem| stem.to_str()).is_some_and(|stem| !stem.trim_matches('.').is_empty())
            && (has_extension(name, "exe") || has_extension(name, "dll")))
}

fn valid_component(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name.encode_utf16().count() <= 255
        && !name.chars().any(|c| c.is_control() || matches!(c, ':' | '/' | '\\'))
        && !me_base::fs_safe::is_invalid_windows_name(name)
}

fn has_extension(name: &str, ext: &str) -> bool {
    Path::new(name).extension().is_some_and(|actual| actual.eq_ignore_ascii_case(ext))
}

#[derive(Default)]
pub(super) struct NativeAssets(BTreeMap<String, (PathBuf, String)>);

impl NativeAssets {
    pub(super) fn add_sample_notice(&mut self, project: &Path) -> Result<(), String> {
        let path = Path::new(crate::scaffold::SAMPLE_NOTICE);
        let source = required_source(project, path)?;
        let hash = digest(&source)?;
        self.insert(path, source, hash)
    }

    pub(super) fn add_prefabs<'a>(&mut self, project: &Path, paths: impl IntoIterator<Item = &'a PathBuf>) -> Result<(), String> {
        for path in paths { self.add(project, path)?; }
        Ok(())
    }

    pub(super) fn add_scene_probes<'a>(&mut self, inputs: &Path, paths: impl IntoIterator<Item = &'a Path>) -> Result<(), ProjectError> {
        for scene in paths {
            let context = |error| ProjectError::at("SceneReflectionProbePreflightFailed", scene, error);
            let relative = me_project::relative_path(scene).map_err(|error| context(error.to_string()))?;
            let [descriptor, radiance] = reflection_probe_paths(&relative);
            let descriptor_source = regular_source(inputs, &descriptor).map_err(context)?;
            let radiance_source = regular_source(inputs, &radiance).map_err(context)?;
            let (descriptor_source, radiance_source) = match (descriptor_source, radiance_source) {
                (Some(descriptor), Some(radiance)) => (descriptor, radiance),
                (None, None) => continue,
                (None, Some(_)) => return Err(context(format!("Missing reflection probe descriptor: {}", inputs.join(&descriptor).display()))),
                (Some(_), None) => return Err(context(format!("Missing reflection probe radiance: {}", inputs.join(&radiance).display()))),
            };
            let descriptor = checked_asset_path(&slash(&descriptor)).map_err(context)?;
            let radiance = checked_asset_path(&slash(&radiance)).map_err(context)?;
            let descriptor_bytes = read(&descriptor_source).map_err(context)?;
            let radiance_bytes = read(&radiance_source).map_err(context)?;
            validate_reflection_probe(&descriptor_bytes, &radiance_bytes).map_err(context)?;
            for (path, source, bytes) in [(descriptor, descriptor_source, descriptor_bytes), (radiance, radiance_source, radiance_bytes)] {
                self.insert(&path, source, blake3::hash(&bytes).to_hex().to_string()).map_err(context)?;
                self.add_sidecar(inputs, &path).map_err(context)?;
            }
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn collect<'a>(project: &Path, inputs: &Path, scenes: impl IntoIterator<Item = (&'a Path, &'a SceneAsset)>) -> Result<Self, ProjectError> {
        let mut snapshot = None;
        Self::collect_with(project, inputs, scenes, &mut snapshot)
    }

    pub(super) fn collect_with<'a>(
        project: &Path,
        inputs: &Path,
        scenes: impl IntoIterator<Item = (&'a Path, &'a SceneAsset)>,
        snapshot: &mut Option<Result<ProjectFileSnapshot, String>>,
    ) -> Result<Self, ProjectError> {
        let mut assets = Self::default();
        let mut index = None;
        let mut bt_index = None;
        let mut models = BTreeSet::new();
        let mut behavior_trees = BTreeSet::new();
        let canon_project = fs::canonicalize(project).unwrap_or_else(|_| project.to_path_buf());
        for (scene_path, scene) in scenes {
            for row in &scene.entities {
                if let Some(bt) = row.behavior_tree_3d.as_ref() {
                    let guid = bt.asset_guid.filter(|guid| !guid.is_zero());
                    let hint = bt.asset_path.trim();
                    if guid.is_some() || !hint.is_empty() {
                        let context = |error: String| {
                            ProjectError::at("NativeBehaviorTreePreflightFailed", scene_path, format!("entity {} ({}) behavior tree {hint:?}: {error}", row.stable_id, row.name))
                        };
                        if !hint.is_empty() {
                            if !is_behavior_tree_path(hint) {
                                return Err(context(format!("expected a .mbt.ron behavior tree asset path, got {hint:?}")));
                            }
                            checked_asset_path(hint).map_err(&context)?;
                        }
                        let relative = if let Some(guid) = guid {
                            let snap = ensure_snapshot(snapshot, project).map_err(&context)?;
                            let bt_index = bt_index.get_or_insert_with(|| BehaviorTreeAssetIndex::from_snapshot(snap));
                            let resolved = bt_index.resolve(guid).map_err(&context)?;
                            let rel = resolved
                                .strip_prefix(&canon_project)
                                .or_else(|_| resolved.strip_prefix(project))
                                .map_err(|_| context(format!("behavior tree escapes project: {}", resolved.display())))?;
                            checked_asset_path(&slash(rel)).map_err(&context)?
                        } else {
                            checked_asset_path(hint).map_err(&context)?
                        };
                        let key = slash(&relative);
                        if behavior_trees.insert(key) {
                            let source = required_source(project, &relative).map_err(&context)?;
                            let bytes = read_capped(&source, MAX_BT_ASSET_BYTES).map_err(&context)?;
                            me_ai::BehaviorTreeAsset::from_ron_bytes(&bytes).map_err(|error| context(error.to_string()))?;
                            assets.insert(&relative, source, blake3::hash(&bytes).to_hex().to_string()).map_err(&context)?;
                            assets.add_sidecar(project, &relative).map_err(&context)?;
                        }
                    }
                }
                let particle = row.particle_system_3d.as_ref().and(row.particle_modules_3d.as_ref()).filter(|modules| modules.mesh_is_bound());
                let bindings = row
                    .skinned_mesh_3d
                    .iter()
                    .map(|model| (model.model_guid, model.model_path.as_str()))
                    .chain(row.static_mesh_3d.iter().map(|model| (model.model_guid, model.model_path.as_str())))
                    .chain(particle.into_iter().map(|modules| (modules.mesh_guid.filter(|guid| !guid.is_zero()), modules.mesh_path.as_str())));
                for (guid, hint) in bindings {
                    if guid.is_none() && hint.is_empty() && row.skinned_mesh_3d.as_ref().is_some_and(|skin| !skin.enabled) {
                        continue;
                    }
                    let context = |error: String| {
                        ProjectError::at("NativeModelPreflightFailed", scene_path, format!("entity {} ({}) model {hint:?}: {error}", row.stable_id, row.name))
                    };
                    if !hint.is_empty() {
                        checked_asset_path(hint).map_err(&context)?;
                    }
                    let snap = ensure_snapshot(snapshot, project).map_err(&context)?;
                    let index =
                        index.get_or_insert_with(|| ModelAssetIndex::from_snapshot(snap).map_err(|e| e.to_string())).as_ref().map_err(|e| context(e.clone()))?;
                    let model = index.resolve(guid, hint).map_err(&context)?;
                    if !models.insert(model.relative.clone()) {
                        continue;
                    }
                    let path = checked_asset_path(&model.relative).map_err(&context)?;
                    let source = required_source(project, &path).map_err(&context)?;
                    let bytes = read(&source).map_err(&context)?;
                    let dependencies = model_dependencies(project, &path, &bytes).map_err(&context)?;
                    assets.insert(&path, source, blake3::hash(&bytes).to_hex().to_string()).map_err(&context)?;
                    assets.add_sidecar(project, &path).map_err(&context)?;
                    for dependency in dependencies {
                        assets.add(project, &dependency).map_err(&context)?;
                    }
                }
            }
        }
        assets
            .add_environment(inputs)
            .map_err(|error| ProjectError::at("EnvironmentPreflightFailed", Path::new(PROJECT_ENVIRONMENT_SETTINGS_REL_PATH), error))?;
        Ok(assets)
    }

    fn add_environment(&mut self, inputs: &Path) -> Result<(), String> {
        let path = Path::new(PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
        let Some(source) = regular_source(inputs, path)? else {
            return Ok(());
        };
        let bytes = read(&source)?;
        let settings = ProjectEnvironmentSettings::from_ron_bytes(&bytes).map_err(|error| error.to_string())?;
        if let Some(hdr) = settings.hdr_texture.as_deref().map(str::trim).filter(|hdr| !hdr.is_empty()) {
            self.add(inputs, &checked_asset_path(hdr)?)?;
        }
        self.insert(path, source, blake3::hash(&bytes).to_hex().to_string())?;
        self.add_sidecar(inputs, path)
    }

    fn add(&mut self, root: &Path, path: &Path) -> Result<(), String> {
        let source = required_source(root, path)?;
        let hash = digest(&source)?;
        self.insert(path, source, hash)?;
        self.add_sidecar(root, path)
    }

    fn add_sidecar(&mut self, root: &Path, path: &Path) -> Result<(), String> {
        let sidecar = AssetMeta::sidecar_path(path);
        if let Some(source) = regular_source(root, &sidecar)? {
            let hash = digest(&source)?;
            self.insert(&sidecar, source, hash)?;
        }
        Ok(())
    }

    fn insert(&mut self, path: &Path, source: PathBuf, hash: String) -> Result<(), String> {
        if self.0.get(&slash(path)).is_some_and(|(_, existing)| existing != &hash) {
            return Err(format!("Conflicting native asset sources: {}", path.display()));
        }
        self.0.insert(slash(path), (source, hash));
        Ok(())
    }

    pub(super) fn stage(&self, project: &Path, inputs: &Path, stage: &Path) -> Result<BTreeMap<String, String>, String> {
        self.0
            .iter()
            .map(|(relative, (original, expected))| {
                let path = Path::new(relative);
                let root = if original.starts_with(inputs) { inputs } else { project };
                let source = required_source(root, path)?;
                let actual = if let Some(existing) = regular_source(stage, path)? {
                    let actual = digest(&source)?;
                    if digest(&existing)? != actual {
                        return Err(format!("Conflicting staged native asset: {relative}"));
                    }
                    actual
                } else {
                    copy_file(&source, &stage.join(path))?
                };
                if &actual != expected {
                    return Err(format!("Native asset changed after preflight: {relative}"));
                }
                Ok((relative.clone(), actual))
            })
            .collect()
    }
}

pub(crate) fn checked_asset_path(path: &str) -> Result<PathBuf, String> {
    let relative = me_project::relative_path(Path::new(path)).map_err(|error| error.to_string())?;
    let key = slash(&relative);
    let mut parts = key.split('/');
    let first = parts.next().expect("nonempty asset path");
    if !valid_component(first)
        || parts.any(|part| !valid_component(part))
        || ["Library", "ProjectSettings", "tmp", "target", "meproject.ron", "build-manifest.ron"].iter().any(|reserved| reserved.eq_ignore_ascii_case(first))
        || valid_program_name(first)
    {
        return Err(format!("Invalid Windows package asset path {path:?}"));
    }
    Ok(relative)
}

pub(crate) fn valid_native_payload_path(path: &str) -> bool {
    path == PROJECT_ENVIRONMENT_SETTINGS_REL_PATH
        || path == format!("{PROJECT_ENVIRONMENT_SETTINGS_REL_PATH}.meta")
        || path == format!("Library/Cache/{}", me_scene::physics_material_2d::RUNTIME_PREFAB_ALIASES)
        || checked_asset_path(path).is_ok_and(|relative| slash(&relative) == path)
}

fn ensure_snapshot<'a>(
    snapshot: &'a mut Option<Result<ProjectFileSnapshot, String>>,
    project: &Path,
) -> Result<&'a ProjectFileSnapshot, String> {
    snapshot
        .get_or_insert_with(|| ProjectFileSnapshot::scan(project).map_err(|e| e.to_string()))
        .as_ref()
        .map_err(Clone::clone)
}

pub(super) fn validate_splash_logo_with(
    project_dir: &Path,
    guid: me_base::AssetGuid,
    snapshot: &mut Option<Result<ProjectFileSnapshot, String>>,
) -> Result<(), String> {
    let snap = ensure_snapshot(snapshot, project_dir)?;
    let index = me_asset::color_texture::ColorTextureIndex::from_snapshot(snap)?;
    index.resolve(Some(guid), "").map(|_| ())
}

pub(crate) fn validate_model_dependencies(root: &Path, source: &Path, raw: &[u8]) -> Result<(), String> {
    let relative = source.strip_prefix(root).map_err(|_| format!("Model is outside the project: {}", source.display()))?;
    let relative = checked_asset_path(&slash(relative))?;
    for dependency in model_dependencies(root, &relative, raw)? {
        required_source(root, &dependency)?;
    }
    Ok(())
}

fn model_dependencies(root: &Path, model: &Path, bytes: &[u8]) -> Result<Vec<PathBuf>, String> {
    if has_extension(model.file_name().and_then(|n| n.to_str()).unwrap_or(""), "fbx") {
        return Ok(Vec::new());
    }
    if has_extension(model.file_name().and_then(|n| n.to_str()).unwrap_or(""), "obj") {
        let abs = root.join(model);
        let canon_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let mut deps = Vec::new();
        for companion in me_asset::obj_import::obj_companion_files(&abs) {
            let rel = companion
                .strip_prefix(&canon_root)
                .or_else(|_| companion.strip_prefix(root))
                .map_err(|_| format!("{}: OBJ companion escapes project: {}", model.display(), companion.display()))?;
            deps.push(checked_asset_path(&slash(rel))?);
        }
        return Ok(deps);
    }
    let invalid = || format!("Invalid GLB JSON chunk: {}", model.display());
    let json = if bytes.starts_with(b"glTF") {
        let len = u32::from_le_bytes(bytes.get(12..16).ok_or_else(invalid)?.try_into().map_err(|_| invalid())?) as usize;
        if bytes.get(16..20) != Some(b"JSON".as_slice()) {
            return Err(invalid());
        }
        bytes.get(20..20usize.checked_add(len).ok_or_else(invalid)?).ok_or_else(invalid)?
    } else {
        bytes
    };
    let document: serde_json::Value = serde_json::from_slice(json).map_err(|error| format!("{}: {error}", model.display()))?;
    let parent = model.parent().expect("project-relative model path");
    ["buffers", "images"]
        .into_iter()
        .flat_map(|kind| document[kind].as_array().into_iter().flatten())
        .filter_map(|item| item["uri"].as_str())
        .filter(|uri| !uri.starts_with("data:"))
        .map(|uri| {
            let fail = || format!("{}: invalid external glTF URI {uri:?}", model.display());
            let mut decoded = Vec::with_capacity(uri.len());
            let mut bytes = uri.bytes();
            while let Some(byte) = bytes.next() {
                if byte == b'%' {
                    let hi = bytes.next().and_then(|byte| char::from(byte).to_digit(16)).ok_or_else(fail)?;
                    let lo = bytes.next().and_then(|byte| char::from(byte).to_digit(16)).ok_or_else(fail)?;
                    decoded.push((hi * 16 + lo) as u8);
                } else {
                    decoded.push(byte);
                }
            }
            let decoded = String::from_utf8(decoded).map_err(|_| fail())?;
            if decoded.contains(['\\', '#']) {
                return Err(fail());
            }
            let asset = checked_asset_path(&decoded).map_err(|_| fail())?;
            checked_asset_path(&slash(&parent.join(asset))).map_err(|_| fail())
        })
        .collect()
}

fn slash(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn required_source(root: &Path, path: &Path) -> Result<PathBuf, String> {
    regular_source(root, path)?.ok_or_else(|| format!("Missing Windows package input: {}", root.join(path).display()))
}

fn open(path: &Path) -> Result<fs::File, String> {
    open_plain_file(path, false, false).map_err(|error| format!("{}: {error}", path.display()))
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    open(path)?.read_to_end(&mut bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(bytes)
}

fn read_capped(path: &Path, max_bytes: u64) -> Result<Vec<u8>, String> {
    let file = open(path)?;
    let len = file.metadata().map_err(|error| format!("{}: {error}", path.display()))?.len();
    if len > max_bytes {
        return Err(format!("{}: behavior tree exceeds {max_bytes} byte limit ({len} bytes)", path.display()));
    }
    let mut bytes = Vec::new();
    file.take(max_bytes + 1).read_to_end(&mut bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    if bytes.len() as u64 > max_bytes {
        return Err(format!("{}: behavior tree exceeds {max_bytes} byte limit", path.display()));
    }
    Ok(bytes)
}

fn digest(path: &Path) -> Result<String, String> {
    let mut hash = blake3::Hasher::new();
    hash.update_reader(open(path)?).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(hash.finalize().to_hex().to_string())
}

fn copy_file(source: &Path, target: &Path) -> Result<String, String> {
    let error = |error| format!("{}: {error}", target.display());
    fs::create_dir_all(target.parent().expect("staged file has a parent")).map_err(error)?;
    let mut dest = fs::File::create_new(target).map_err(error)?;
    io::copy(&mut open(source)?, &mut dest).map_err(error)?;
    drop(dest);
    #[cfg(unix)]
    if target.file_name().is_some_and(|name| name == "me-player") {
        fs::set_permissions(target, fs::metadata(source).map_err(error)?.permissions()).map_err(error)?;
    }
    digest(target)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod wave10_tests;
#[cfg(test)]
mod wave12_tests;
