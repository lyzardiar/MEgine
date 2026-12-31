//! Scene selection and the browser package's ordered integrity index.

use crate::{font_pack::FontPack, package_scenes::{is_scene, read_scene}, toolchain_check::{BINDINGS_JS, BINDINGS_WASM}, web_build::{Profile, WebBuildError}};
use me_asset::{AssetMeta, ImporterKind};
use crate::navmesh_pack::NavMeshPack;
use me_base::AssetGuid;
use me_project::web_bundle::{PROJECT_ENVIRONMENT_KEY, STATIC_MESH_DIR, scene_archive as bundle_path, static_mesh_key};
use me_project::{ENGINE_VERSION, PROJECT_FILE, Project, ProjectEnvironmentSettings, ProjectManifest, SCHEMA_VERSION, contained_file, relative_path};
use serde::Serialize;
use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}};

type EnvironmentPayload = (me_render::SceneEnvironment, Option<Vec<u8>>);

struct SelectedScene {
    path: PathBuf,
    guid: AssetGuid,
    build_index: Option<u32>,
    asset: me_scene::SceneAsset,
    sidecar: Vec<u8>,
    environment: Option<EnvironmentPayload>,
    rewritten: bool,
}

impl SelectedScene {
    // Only cooked geometry, its embedded Base map and the project environment are scene-local.
    // Script-addressable textures and other global assets keep their original startup policy.
    fn web_payloads(&self) -> Result<BTreeSet<String>, WebBuildError> {
        let mut paths = BTreeSet::new();
        if self.environment.is_none() {
            paths.extend(["json", "rgba16f"].map(|ext| format!("{PROJECT_ENVIRONMENT_KEY}.environment.{ext}")));
        }
        for row in &self.asset.entities {
            if let Some(model) = &row.static_mesh_3d && let Some(key) = static_mesh_key(&model.model_path, model.model_guid).map_err(path_error)? {
                paths.insert(format!("{STATIC_MESH_DIR}/{key}.mcook"));
                if row.mesh.as_ref().is_some_and(|mesh| mesh.albedo_tex == me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO) {
                    paths.insert(format!("{STATIC_MESH_DIR}/{key}.albedo"));
                }
            }
            if let Some(modules) = row.particle_system_3d.as_ref().and(row.particle_modules_3d.as_ref())
                && let Some(key) = static_mesh_key(&modules.mesh_path, modules.mesh_guid).map_err(path_error)? {
                paths.insert(format!("{STATIC_MESH_DIR}/{key}.mcook"));
            }
        }
        Ok(paths)
    }
}

pub(crate) struct ScenePlan {
    inputs: PathBuf,
    project: ProjectManifest,
    scenes: Vec<SelectedScene>,
    startup: PathBuf,
    project_environment: Option<EnvironmentPayload>,
    navigation: NavMeshPack,
    pub(crate) materials: crate::physics_material_pack::PhysicsMaterialPack,
}

impl ScenePlan {
    pub(crate) fn read(root: &Path, scene_override: Option<&Path>) -> Result<Self, WebBuildError> {
        Self::read_for(root, scene_override, false)
    }

    pub(crate) fn read_android(root: &Path, scene_override: Option<&Path>) -> Result<Self, WebBuildError> {
        Self::read_for(root, scene_override, true)
    }

    fn read_for(root: &Path, scene_override: Option<&Path>, android: bool) -> Result<Self, WebBuildError> {
        Self::read_from(root, crate::editor_scenes::root(root), scene_override, android)
    }

    pub(super) fn read_from(root: &Path, inputs: &Path, scene_override: Option<&Path>, android: bool) -> Result<Self, WebBuildError> {
        let manifest = inputs.join(PROJECT_FILE);
        if android && fs::symlink_metadata(&manifest).is_ok() { contained_file(inputs, Path::new(PROJECT_FILE), "ProjectManifestInvalid").map_err(path_error)?; }
        let (mut project, settings) = if manifest.is_file() {
            let project = Project::open(inputs).map_err(scene_error)?;
            let mut manifest = project.manifest;
            let scenes = manifest.scenes.take();
            (manifest, scenes)
        } else {
            let mount = me_project::asset_mount(inputs);
            let mut startup = mount.strip_prefix(inputs).expect("asset mount in root").join("scenes/Main.mscene.ron");
            if !inputs.join(&startup).is_file() { startup.set_extension("bin"); }
            let project = ProjectManifest { schema_version: SCHEMA_VERSION, name: root.file_name().unwrap_or_default().to_string_lossy().into(),
                engine_version: ENGINE_VERSION.into(), engine_build: None, template: None, startup_scene: slash(&startup),
                script_entry: if android { me_project::conventional_script_entry(root).unwrap_or_default() } else { String::new() }, scenes: None };
            (project, None)
        };
        if !project.script_entry.is_empty() {
            let path = web_path(Path::new(&project.script_entry)).map_err(|error| WebBuildError::new(3, "ScriptPreflightFailed", error.to_string(), "Use a project-relative ES module entry."))?;
            project.script_entry = slash(&path);
        }
        let mut scenes = Vec::new();
        let mut registry = None;
        match settings {
            Some(settings) => {
                for entry in settings.into_iter().filter(|item| item.enabled) {
                    scenes.push(checked_scene(root, inputs, Path::new(&entry.path), Some(entry.guid), Some(scenes.len() as u32), &mut registry, !android)?);
                }
            }
            None => {
                let value = Path::new(&project.startup_scene);
                let legacy = me_project::asset_mount(inputs) == inputs && !inputs.join(value).exists();
                let source = if legacy { value.strip_prefix("assets").unwrap_or(value) } else { value };
                scenes.push(checked_scene(root, inputs, source, None, Some(0), &mut registry, !android)?);
            }
        }
        let mut guids = BTreeSet::new();
        let mut paths = BTreeSet::new();
        for scene in &scenes {
            let archive = bundle_path(&scene.path);
            if !guids.insert(scene.guid) || !paths.insert(archive) {
                return Err(WebBuildError::scene("SceneGuidMismatch", format!("duplicate scene identity or archive path: {}", scene.path.display())));
            }
        }
        let startup = if let Some(request) = scene_override {
            let normalized = web_path(request)?;
            if !scenes.iter().any(|scene| scene.path == normalized) {
                if android { return Err(WebBuildError::scene("NoEnabledStartupScene", format!("startup override is not enabled: {}", normalized.display()))); }
                let scene = checked_scene(root, inputs, &normalized, None, None, &mut registry, true)?;
                if !guids.insert(scene.guid) || !paths.insert(bundle_path(&scene.path)) {
                    return Err(WebBuildError::scene("SceneGuidMismatch", format!("duplicate override: {}", scene.path.display())));
                }
                scenes.push(scene);
            }
            normalized
        } else {
            scenes.first().ok_or_else(|| WebBuildError::scene("NoEnabledStartupScene", "No enabled scene in the project."))?.path.clone()
        };
        let mut navigation = NavMeshPack::default();
        let mut index = None;
        let mut materials = crate::physics_material_pack::PhysicsMaterialPack::default();
        let mut material_index = None;
        for scene in &mut scenes {
            scene.rewritten |= navigation.bind_scene(root, &scene.path, &mut scene.asset, &mut index)
                .map_err(path_error)? && is_scene(&scene.path, ".mscene.bin");
            scene.rewritten |= materials.bind_scene(root, &scene.path, &mut scene.asset, &mut material_index).map_err(path_error)?;
        }
        let project_environment = if !android && scenes.iter().any(|scene| scene.environment.is_none()) { load_project_environment(inputs) } else { None };
        Ok(Self { inputs: inputs.to_owned(), project, scenes, startup, project_environment, navigation, materials })
    }

    pub(crate) fn records(&self) -> impl Iterator<Item = (&Path, &me_scene::SceneAsset)> { self.scenes.iter().map(|scene| (scene.path.as_path(), &scene.asset)) }
    pub(crate) fn startup(&self) -> &Path { &self.startup }
    pub(crate) fn script_entry(&self) -> &str { &self.project.script_entry }
    pub(super) fn remap_web_scripts(&mut self, paths: &BTreeMap<String, String>) {
        if paths.is_empty() { return; }
        if let Some(entry) = paths.get(&self.project.script_entry) { self.project.script_entry.clone_from(entry); }
        for scene in &mut self.scenes {
            for slot in scene.asset.entities.iter_mut().flat_map(|entity| &mut entity.scripts) {
                if let Some(path) = paths.get(&slot.script_path.replace('\\', "/")) {
                    slot.script_path.clone_from(path);
                    scene.rewritten = true;
                }
            }
        }
    }
    pub(crate) fn project_name(&self) -> &str { &self.project.name }
    pub(crate) fn assets(&self) -> impl Iterator<Item = &me_scene::SceneAsset> { self.scenes.iter().map(|scene| &scene.asset) }

    pub(crate) fn rewrite_android_records(&mut self, mut rewrite: impl FnMut(&Path, &mut me_scene::SceneAsset) -> Result<bool, WebBuildError>) -> Result<(), WebBuildError> {
        for scene in &mut self.scenes { scene.rewritten |= rewrite(&scene.path, &mut scene.asset)?; }
        Ok(())
    }

    pub(crate) fn android_scenes(&self) -> impl Iterator<Item = (u32, AssetGuid, String, String)> + '_ {
        self.scenes.iter().map(|scene| (scene.build_index.expect("enabled Android scene"), scene.guid, slash(&scene.path), slash(&bundle_path(&scene.path))))
    }

    pub(crate) fn startup_build_index(&self) -> Option<u32> { self.scenes.iter().find(|scene| scene.path == self.startup).and_then(|scene| scene.build_index) }

    pub(crate) fn archive_android(&mut self, _root: &Path, stage: &Path, texture_payload: BTreeMap<String, String>) -> Result<String, WebBuildError> {
        #[derive(Serialize)]
        struct Scene { build_index: u32, guid: AssetGuid, short_name: String, source_path: String, bundle_path: String }
        #[derive(Serialize)]
        struct Manifest { schema_version: u32, target: &'static str, startup_scene: String, scenes: Vec<Scene>, texture_payload: BTreeMap<String, String> }
        let mut scenes = Vec::new();
        for scene in &self.scenes {
            let archived = bundle_path(&scene.path);
            let target = stage.join(&archived);
            fs::create_dir_all(target.parent().expect("scene archive parent")).map_err(WebBuildError::io)?;
            if is_scene(&scene.path, ".mscene.bin") && !scene.rewritten {
                fs::copy(self.inputs.join(&scene.path), &target).map_err(WebBuildError::io)?;
            } else {
                me_scene::save_scene_bin(&target, &scene.asset).map_err(scene_error)?;
            }
            fs::write(stage.join(AssetMeta::sidecar_path(&scene.path)), &scene.sidecar).map_err(WebBuildError::io)?;
            scenes.push(Scene { build_index: scene.build_index.expect("enabled Android scene"), guid: scene.guid,
                short_name: scene_short_name(&scene.path),
                source_path: slash(&scene.path), bundle_path: slash(&archived) });
        }
        self.materials.publish(&stage.join("Library/Cache")).map_err(WebBuildError::io)?;
        self.navigation.stage(stage).map_err(WebBuildError::io)?;
        let startup_scene = slash(&bundle_path(&self.startup));
        self.project.startup_scene.clone_from(&startup_scene);
        me_project::atomic_ron(&stage.join(PROJECT_FILE), &self.project, false).map_err(WebBuildError::io)?;
        let manifest = Manifest { schema_version: 1, target: "android-apk", startup_scene: startup_scene.clone(), scenes, texture_payload };
        me_project::atomic_ron(&stage.join("build-manifest.ron"), &manifest, false).map_err(WebBuildError::io)?;
        Ok(startup_scene)
    }

    pub(crate) fn archive(&mut self, _root: &Path, stage: &Path, profile: Profile) -> Result<(), WebBuildError> {
        for scene in &self.scenes {
            let source = self.inputs.join(&scene.path);
            let archived = bundle_path(&scene.path);
            let target = stage.join(&archived);
            fs::create_dir_all(target.parent().expect("scene archive parent")).map_err(WebBuildError::io)?;
            if is_scene(&scene.path, ".mscene.bin") && !scene.rewritten {
                fs::copy(&source, &target).map_err(WebBuildError::io)?;
            } else {
                me_scene::save_scene_bin(&target, &scene.asset).map_err(scene_error)?;
            }
            fs::write(AssetMeta::sidecar_path(&target), &scene.sidecar).map_err(WebBuildError::io)?;
            if let Some(environment) = &scene.environment { write_environment(stage, &slash(&archived), environment)?; }
            if profile == Profile::Debug && archived != scene.path {
                let debug_source = stage.join(&scene.path);
                if scene.rewritten && is_scene(&scene.path, ".mscene.ron") { me_scene::save_scene_ron(&debug_source, &scene.asset).map_err(scene_error)?; }
                else { fs::copy(source, &debug_source).map_err(WebBuildError::io)?; }
                fs::write(AssetMeta::sidecar_path(&debug_source), &scene.sidecar).map_err(WebBuildError::io)?;
            }
        }
        if let Some(environment) = &self.project_environment { write_environment(stage, PROJECT_ENVIRONMENT_KEY, environment)?; }
        self.materials.publish(&stage.join("Library/Cache")).map_err(WebBuildError::io)?;
        self.navigation.stage(stage).map_err(WebBuildError::io)?;
        self.project.startup_scene = slash(&bundle_path(&self.startup));
        let text = ron::ser::to_string_pretty(&self.project, ron::ser::PrettyConfig::default()).map_err(WebBuildError::io)?;
        fs::write(stage.join(PROJECT_FILE), text).map_err(WebBuildError::io)
    }

    #[cfg(test)]
    pub(crate) fn manifest(&self, stage: &Path, fonts: &FontPack, sprite_payload: BTreeMap<String, String>, animation_sources: &BTreeSet<String>, profile: Profile) -> Result<PathBuf, WebBuildError> {
        let full: Vec<String> = crate::web_build::features::FULL_FEATURES.iter().map(|&s| s.to_owned()).collect();
        self.manifest_with_features(stage, fonts, sprite_payload, animation_sources, profile, "full", &full)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn manifest_with_features(&self, stage: &Path, fonts: &FontPack, sprite_payload: BTreeMap<String, String>, animation_sources: &BTreeSet<String>, profile: Profile, engine_preset: &str, engine_features: &[String]) -> Result<PathBuf, WebBuildError> {
        let required_scene = bundle_path(&self.startup);
        let mut deferred = BTreeSet::new();
        for scene in &self.scenes {
            let archive = bundle_path(&scene.path);
            if archive != scene.path {
                deferred.insert(slash(&scene.path));
                deferred.insert(slash(&AssetMeta::sidecar_path(&scene.path)));
            }
            if scene.path != self.startup {
                let path = slash(&archive);
                deferred.extend(["", ".meta", ".environment.json", ".environment.rgba16f"].map(|suffix| format!("{path}{suffix}")));
            }
        }
        let mut files = BTreeMap::new();
        collect_files(stage, stage, fonts, &deferred, &mut files).map_err(WebBuildError::io)?;
        let mut preload = BTreeMap::new();
        if self.scenes.len() > 1 {
            let startup = self.scenes.iter().find(|scene| scene.path == self.startup).expect("validated startup scene").web_payloads()?;
            for scene in self.scenes.iter().filter(|scene| scene.path != self.startup) {
                let mut extra = Vec::new();
                for path in scene.web_payloads()? {
                    // Optional maps may not be present. A shared startup file must remain required.
                    if !startup.contains(&path) && let Some(file) = files.get_mut(&path) {
                        file.required = false;
                        extra.push(path);
                    }
                }
                if !extra.is_empty() { preload.insert(&scene.path, extra); }
            }
        }
        let file = |path: &str| files.get(path).ok_or_else(|| WebBuildError::io(format!("missing staged manifest file {path}")));
        for source in animation_sources {
            for path in [source.clone(), slash(&AssetMeta::sidecar_path(Path::new(source)))] {
                let entry = file(&path)?;
                if !entry.required || !entry.vfs { return Err(WebBuildError::io(format!("animation dependency is not mounted: {path}"))); }
            }
        }
        let mut scenes = Vec::new();
        for scene in self.scenes.iter().filter(|scene| scene.build_index.is_some()) {
            let source_path = slash(&scene.path);
            let bundle_path = slash(&bundle_path(&scene.path));
            let archive = file(&bundle_path)?;
            let mut entry = serde_json::json!({
                "build_index": scene.build_index, "guid": scene.guid.to_string(),
                "short_name": scene.path.file_name().and_then(|name| name.to_str()).unwrap_or_default().split(".mscene").next().unwrap_or_default(),
                "source_path": source_path, "bundle_path": bundle_path, "bytes": archive.bytes, "blake3": archive.blake3,
            });
            if let Some(paths) = preload.remove(&scene.path) { entry["preload"] = serde_json::json!(paths); }
            scenes.push(entry);
        }
        let wasm = file(BINDINGS_WASM)?;
        file(BINDINGS_JS)?;
        file(&slash(&required_scene))?;
        let mut signature = blake3::Hasher::new();
        signature.update(wasm.blake3.as_bytes());
        for (path, entry) in &files {
            signature.update(path.as_bytes());
            signature.update(entry.blake3.as_bytes());
        }
        let digest = signature.finalize().to_hex();
        let build_id = format!("web-wasm-{}-{}", profile.name(), &digest[..16]);
        let required_bytes = files.values().filter(|entry| entry.required).map(|entry| entry.bytes).sum::<u64>();
        let total_bytes = files.values().map(|entry| entry.bytes).sum::<u64>();
        let startup_build_index = self.scenes.iter().find(|scene| scene.path == self.startup).and_then(|scene| scene.build_index);
        let input_actions_hash = files.get(me_platform::action_model::INPUT_ACTIONS_PATH).map(|entry| entry.blake3.clone());
        let font_payload: BTreeMap<String, String> = files.iter()
            .filter(|(_, entry)| entry.font_sources.is_some())
            .map(|(path, entry)| (path.clone(), entry.blake3.clone()))
            .collect();
        let index = serde_json::json!({
            "schema_version": 1, "project_name": self.project.name, "engine_version": ENGINE_VERSION, "build_id": build_id,
            "target": "web-wasm", "graphics_api": "webgpu", "engine_preset": engine_preset, "engine_features": engine_features, "startup_scene": slash(&required_scene), "startup_build_index": startup_build_index,
            "script_entry": Some(self.project.script_entry.as_str()).filter(|entry| !entry.is_empty()),
            "total_bytes": total_bytes, "required_bytes": required_bytes, "scenes": scenes, "files": files.into_values().collect::<Vec<_>>(),
            "font_payload": font_payload, "sprite_payload": sprite_payload, "input_actions_hash": input_actions_hash,
        });
        let path = stage.join("mengine-web-manifest.json");
        fs::write(&path, serde_json::to_vec_pretty(&index).map_err(WebBuildError::io)?).map_err(WebBuildError::io)?;
        Ok(path)
    }
}

fn write_environment(stage: &Path, key: &str, (settings, hdr): &EnvironmentPayload) -> Result<(), WebBuildError> {
    let target = stage.join(format!("{key}.environment.json"));
    fs::create_dir_all(target.parent().expect("environment parent")).map_err(WebBuildError::io)?;
    fs::write(target, serde_json::to_vec(settings).map_err(WebBuildError::io)?).map_err(WebBuildError::io)?;
    if let Some(hdr) = hdr { fs::write(stage.join(format!("{key}.environment.rgba16f")), hdr).map_err(WebBuildError::io)?; }
    Ok(())
}

fn load_project_environment(inputs: &Path) -> Option<EnvironmentPayload> {
    let settings = ProjectEnvironmentSettings::load(inputs)?;
    let hdr = settings.resolve_hdr_path(inputs)
        .and_then(|path| fs::read(path).ok())
        .and_then(|bytes| me_render::decode_radiance_hdr_rgba32f(&bytes).ok())
        .and_then(|(w, h, pixels)| me_render::prepare_environment_hdr_f16(w, h, &pixels));
    Some((me_scene::project_scene_environment(&settings), hdr))
}

fn checked_scene(root: &Path, inputs: &Path, path: &Path, expected: Option<AssetGuid>, build_index: Option<u32>, registry: &mut Option<me_scene::PrefabSourceRegistry>, web: bool) -> Result<SelectedScene, WebBuildError> {
    let path = web_path(path)?;
    let orca = web && is_scene(&path, ".mscene");
    if !orca && !is_scene(&path, ".mscene.ron") && !is_scene(&path, ".mscene.bin") {
        return Err(WebBuildError::scene("SceneCorruptOrUnsupported", format!("unsupported scene archive: {}", path.display())));
    }
    let source = contained_file(inputs, &path, "SceneFileMissing").map_err(path_error)?;
    let meta_path = contained_file(inputs, &AssetMeta::sidecar_path(&path), "SceneMetaMissing").map_err(path_error)?;
    let sidecar = fs::read(meta_path).map_err(scene_error)?;
    let meta = AssetMeta::read(&inputs.join(&path), &slash(&path), ImporterKind::Scene).map_err(scene_error)?;
    if meta.importer != ImporterKind::Scene || meta.guid.is_zero() || expected.is_some_and(|guid| guid != meta.guid) {
        return Err(WebBuildError::scene("SceneGuidMismatch", format!("unexpected scene sidecar identity: {}", path.display())));
    }
    let (asset, environment, rewritten) = if orca {
        let (asset, settings, hdr) = me_scene_importer::legacy_pbr::import_web(root, &path, &source).map_err(scene_error)?;
        (asset, Some((settings, hdr)), false)
    } else {
        let (asset, upgraded) = read_scene(root, &path, &source, registry).map_err(scene_error)?;
        (asset, None, upgraded)
    };
    me_scene::format::try_restore_scene_snapshot(&mut me_ecs::World::new(), &asset)
        .map_err(|error| scene_error(format!("{}: {error}", path.display())))?;
    Ok(SelectedScene { path, guid: meta.guid, build_index, asset, sidecar, environment, rewritten })
}

#[derive(Serialize)]
struct FileEntry {
    path: String,
    bytes: u64,
    blake3: String,
    required: bool,
    vfs: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    font_sources: Option<Vec<String>>,
}

fn collect_files(root: &Path, dir: &Path, fonts: &FontPack, deferred: &BTreeSet<String>, files: &mut BTreeMap<String, FileEntry>) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            collect_files(root, &path, fonts, deferred, files)?;
        } else if path.is_file() {
            let relative = slash(path.strip_prefix(root).expect("in staging tree"));
            if matches!(relative.as_str(), "index.html" | "mengine-web-host.js" | "mengine-web-manifest.json") { continue; }
            web_path(Path::new(&relative)).map_err(|error| error.to_string())?;
            let input = fs::File::open(&path).map_err(|error| error.to_string())?;
            let bytes = input.metadata().map_err(|error| error.to_string())?.len();
            let mut hash = blake3::Hasher::new();
            hash.update_reader(input).map_err(|error| error.to_string())?;
            files.insert(relative.clone(), FileEntry { path: relative.clone(), bytes, blake3: hash.finalize().to_hex().to_string(),
                required: !deferred.contains(&relative), vfs: !relative.starts_with("pkg/"), font_sources: fonts.file_sources(&relative) });
        }
    }
    Ok(())
}

fn web_path(path: &Path) -> Result<PathBuf, WebBuildError> {
    if path.to_string_lossy().chars().any(char::is_control) {
        return Err(WebBuildError::scene("InvalidRelativePath", format!("invalid path {}", path.display())));
    }
    relative_path(path).map_err(path_error)
}

fn scene_short_name(path: &Path) -> String { path.file_name().unwrap_or_default().to_string_lossy().split(".mscene").next().unwrap_or_default().into() }
pub(crate) fn slash(path: &Path) -> String { path.to_string_lossy().replace('\\', "/") }
fn scene_error(error: impl std::fmt::Display) -> WebBuildError { WebBuildError::scene("SceneCorruptOrUnsupported", error.to_string()) }
fn path_error(error: me_project::ProjectError) -> WebBuildError { WebBuildError::scene(error.code.as_str(), error.message.clone()) }

#[cfg(test)]
mod tests {
    use super::*;
    use me_project::{PROJECT_ENVIRONMENT_SETTINGS_REL_PATH, ProjectSceneEntry, StagingDir};

    const HDR: &[u8] = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 1\n\xc0\x24\x08\x81";
    const HDR_PATH: &str = "Environment/Probe.hdr";

    fn write(root: &Path, relative: &str, bytes: &[u8]) {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn add_scenes(root: &Path, paths: &[&str]) {
        fs::create_dir_all(root.join("assets/scenes")).unwrap();
        let scene = me_scene::capture_scene_document(&mut me_ecs::World::new(), "Modern");
        let mut rows = Vec::new();
        for path in paths {
            let dest = root.join(path);
            if path.ends_with(".bin") { me_scene::save_scene_bin(&dest, &scene).unwrap(); }
            else if path.ends_with(".ron") { me_scene::save_scene_ron(&dest, &scene).unwrap(); }
            else { fs::write(&dest, br#"{"version":2,"world":{"entities":[{"entity":1,"name":"Environment","components":{"EnvironmentLight":{"ambient_intensity":0.25}}}]}}"#).unwrap(); }
            let meta = AssetMeta::for_path(path, ImporterKind::Scene);
            meta.write(&dest).unwrap();
            rows.push(ProjectSceneEntry { path: (*path).into(), guid: meta.guid, enabled: true });
        }
        let manifest = format!(r#"(name:"Environment",engine_version:"2.0.0-alpha.0",startup_scene:"{}",scenes:Some({}))"#, paths[0], ron::to_string(&rows).unwrap());
        write(root, PROJECT_FILE, manifest.as_bytes());
    }

    fn name(path: &str, suffix: &str) -> String { format!("{}{}", slash(&bundle_path(Path::new(path))), suffix) }

    fn project_file(suffix: &str) -> String { format!("{PROJECT_ENVIRONMENT_KEY}.environment.{suffix}") }

    fn index(plan: &ScenePlan, stage: &Path) -> me_project::web_bundle::manifest::WebManifest {
        write(stage, BINDINGS_WASM, b"wasm");
        write(stage, BINDINGS_JS, b"js");
        let path = plan.manifest(stage, &FontPack::default(), Default::default(), &BTreeSet::new(), Profile::Release).unwrap();
        me_project::web_bundle::manifest::WebManifest::checked(serde_json::from_slice(&fs::read(path).unwrap())).unwrap()
    }

    #[test]
    fn legacy_mscene96_sources_are_recooked_for_desktop_web_and_android() {
        let work = StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = work.path().join("project");
        let relative = "assets/scenes/Camera.mscene.bin";
        add_scenes(&project, &[relative]);
        let original = include_bytes!("../../me-scene/tests/fixtures/legacy-v96.bin");
        write(&project, relative, original);
        let project = project.canonicalize().unwrap();
        let desktop = work.path().join("desktop");
        crate::package_scenes::PackageScenes::read(&project, true).unwrap().archive(&project, &desktop).unwrap();
        let web = work.path().join("web");
        ScenePlan::read_from(&project, &project, None, false).unwrap().archive(&project, &web, Profile::Release).unwrap();
        let android = work.path().join("android");
        ScenePlan::read_from(&project, &project, None, true).unwrap().archive_android(&project, &android, BTreeMap::new()).unwrap();
        let bundle = bundle_path(Path::new(relative));
        for output in [desktop.join(relative), web.join(&bundle), android.join(&bundle)] {
            let bytes = fs::read(output).unwrap();
            assert!(bytes.starts_with(me_scene::format::SCENE_BIN_MAGIC));
            assert_eq!(me_scene::format::decode_scene_bin(&bytes).unwrap().name, "NewScene2D");
        }
        assert_eq!(fs::read(project.join(relative)).unwrap(), original.as_slice());
    }

    #[test]
    fn web_archives_frozen_project_environment_for_modern_scenes() {
        let work = StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = work.path().join("project");
        let captured = work.path().join("captured");
        let stage = work.path().join("web");
        let modern = ["assets/scenes/First.mscene.ron", "assets/scenes/Second.mscene.bin"];
        let orca = "assets/scenes/Orca.mscene";
        add_scenes(&captured, &[modern[0], modern[1], orca]);
        fs::create_dir_all(project.join("assets/scenes")).unwrap();
        write(&captured, PROJECT_ENVIRONMENT_SETTINGS_REL_PATH, br#"(ambient_intensity: 0.75, hdr_texture: Some("Environment/Probe.hdr"))"#);
        write(&captured, HDR_PATH, HDR);
        write(&project, PROJECT_ENVIRONMENT_SETTINGS_REL_PATH, br#"(ambient_intensity: 0.5, hdr_texture: Some("Environment/Probe.hdr"))"#);
        let mut changed = HDR.to_vec();
        *changed.last_mut().unwrap() = 0x82;
        write(&project, HDR_PATH, &changed);

        let project = project.canonicalize().unwrap();
        let captured = captured.canonicalize().unwrap();
        let mut plan = ScenePlan::read_from(&project, &captured, None, false).unwrap();
        plan.archive(&project, &stage, Profile::Release).unwrap();
        let (w, h, pixels) = me_render::decode_radiance_hdr_rgba32f(HDR).unwrap();
        let expected_hdr = me_render::prepare_environment_hdr_f16(w, h, &pixels).unwrap();
        let data = fs::read(stage.join(project_file("json"))).unwrap();
        let settings: me_render::SceneEnvironment = serde_json::from_slice(&data).unwrap();
        assert_eq!(settings.ambient_intensity, 0.75);
        assert_eq!(fs::read(stage.join(project_file("rgba16f"))).unwrap(), expected_hdr);
        for scene in modern {
            assert!(!stage.join(name(scene, ".environment.json")).exists());
            assert!(!stage.join(name(scene, ".environment.rgba16f")).exists());
        }
        let data = fs::read(stage.join(name(orca, ".environment.json"))).unwrap();
        let settings: me_render::SceneEnvironment = serde_json::from_slice(&data).unwrap();
        assert_eq!(settings.ambient_intensity, 0.25);
        assert!(!stage.join(name(orca, ".environment.rgba16f")).exists());

        let shared = [project_file("json"), project_file("rgba16f")];
        let modern_start = index(&plan, &stage);
        assert!(shared.iter().all(|path| modern_start.file(path).is_some_and(|f| f.required && f.vfs)));
        assert!(modern_start.scenes.iter().all(|scene| scene.preload.is_empty()));
        plan.startup = orca.into();
        let orca_start = index(&plan, &stage);
        assert!(shared.iter().all(|path| orca_start.file(path).is_some_and(|f| !f.required && f.vfs)));
        assert_eq!(orca_start.scenes[0].preload, shared);
        assert_eq!(orca_start.scenes[1].preload, shared);
        assert!(orca_start.scenes[2].preload.is_empty());
    }

    #[test]
    fn web_delays_only_static_payloads_exclusive_to_other_scenes() {
        let work = StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = work.path().join("project");
        add_scenes(&project, &["assets/scenes/A.mscene.ron", "assets/scenes/B.mscene.ron"]);
        let project = project.canonicalize().unwrap();
        let stage = work.path().join("web");
        let mut plan = ScenePlan::read_from(&project, &project, None, false).unwrap();
        for (scene, models) in plan.scenes.iter_mut().zip([&["shared.glb"][..], &["shared.glb", "tree.glb"][..]]) {
            let mut world = me_ecs::World::new();
            for (id, &model) in (1..).zip(models) {
                world.spawn((me_scene::skinning_3d::StaticMesh3D { model_path: model.into(), model_guid: None },
                    me_render::MeshRenderer { albedo_tex: me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO, ..Default::default() },
                    me_ecs::SceneRecordId(id), me_scene::SceneName(model.into()), me_ecs::LocalTransform::default()));
            }
            scene.asset = me_scene::capture_scene_document(&mut world, "Static");
        }
        plan.archive(&project, &stage, Profile::Release).unwrap();
        let geometry = format!("{STATIC_MESH_DIR}/shared.glb.mcook");
        let extra = [format!("{STATIC_MESH_DIR}/tree.glb.albedo"), format!("{STATIC_MESH_DIR}/tree.glb.mcook")];
        write(&stage, &geometry, b"shared");
        for path in &extra { write(&stage, path, b"tree"); }
        let result = index(&plan, &stage);
        assert!(result.file(&geometry).unwrap().required);
        assert!(extra.iter().all(|path| !result.file(path).unwrap().required));
        assert!(result.scenes[0].preload.is_empty());
        assert_eq!(result.scenes[1].preload, extra);
    }

    #[test]
    fn web_settings_fall_back_without_hdr_and_android_skips_project_environment() {
        let work = StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = work.path().join("project");
        let scene = "assets/scenes/Main.mscene.ron";
        add_scenes(&project, &[scene]);
        let project = project.canonicalize().unwrap();
        let missing = work.path().join("missing");
        let mut plan = ScenePlan::read_from(&project, &project, None, false).unwrap();
        plan.archive(&project, &missing, Profile::Release).unwrap();
        assert!(!missing.join(project_file("json")).exists());
        assert!(!missing.join(project_file("rgba16f")).exists());

        write(work.path(), "Outside.hdr", HDR);
        write(&project, HDR_PATH, b"corrupt");
        for (index, hdr) in ["Environment/Missing.hdr", "../Outside.hdr", HDR_PATH].into_iter().enumerate() {
            let settings = format!(r#"(ambient_intensity: 0.75, hdr_texture: Some("{hdr}"))"#);
            write(&project, PROJECT_ENVIRONMENT_SETTINGS_REL_PATH, settings.as_bytes());
            let stage = work.path().join(format!("fallback-{index}"));
            let mut plan = ScenePlan::read_from(&project, &project, None, false).unwrap();
            plan.archive(&project, &stage, Profile::Release).unwrap();
            let data = fs::read(stage.join(project_file("json"))).unwrap();
            let settings: me_render::SceneEnvironment = serde_json::from_slice(&data).unwrap();
            assert_eq!(settings.ambient_intensity, 0.75);
            assert!(!stage.join(project_file("rgba16f")).exists());
        }
        write(&project, HDR_PATH, HDR);
        let stage = work.path().join("android");
        let mut plan = ScenePlan::read_from(&project, &project, None, true).unwrap();
        assert!(plan.project_environment.is_none());
        plan.archive_android(&project, &stage, BTreeMap::new()).unwrap();
        assert!(!stage.join(project_file("json")).exists());
        assert!(!stage.join(project_file("rgba16f")).exists());
    }
}
