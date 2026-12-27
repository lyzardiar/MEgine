//! Scene selection and the browser package's ordered integrity index.

use crate::{font_pack::FontPack, package_scenes::{is_scene, read_scene}, toolchain_check::{BINDINGS_JS, BINDINGS_WASM}, web_build::{Profile, WebBuildError}};
use me_asset::{AssetMeta, ImporterKind};
use crate::navmesh_pack::NavMeshPack;
use me_base::AssetGuid;
use me_project::web_bundle::scene_archive as bundle_path;
use me_project::{ENGINE_VERSION, PROJECT_FILE, Project, ProjectManifest, SCHEMA_VERSION, contained_file, relative_path};
use serde::Serialize;
use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}};

struct SelectedScene {
    path: PathBuf,
    guid: AssetGuid,
    build_index: Option<u32>,
    asset: me_scene::SceneAsset,
    sidecar: Vec<u8>,
    environment: Option<(me_render::SceneEnvironment, Option<Vec<u8>>)>,
    rewritten: bool,
}

pub(crate) struct ScenePlan {
    inputs: PathBuf,
    project: ProjectManifest,
    scenes: Vec<SelectedScene>,
    startup: PathBuf,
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
            scene.rewritten = navigation.bind_scene(root, &scene.path, &mut scene.asset, &mut index)
                .map_err(path_error)? && is_scene(&scene.path, ".mscene.bin");
            scene.rewritten |= materials.bind_scene(root, &scene.path, &mut scene.asset, &mut material_index).map_err(path_error)?;
        }
        Ok(Self { inputs: inputs.to_owned(), project, scenes, startup, navigation, materials })
    }

    pub(crate) fn records(&self) -> impl Iterator<Item = (&Path, &me_scene::SceneAsset)> { self.scenes.iter().map(|scene| (scene.path.as_path(), &scene.asset)) }
    pub(crate) fn startup(&self) -> &Path { &self.startup }
    pub(crate) fn script_entry(&self) -> &str { &self.project.script_entry }
    pub(crate) fn project_name(&self) -> &str { &self.project.name }
    pub(crate) fn assets(&self) -> impl Iterator<Item = &me_scene::SceneAsset> { self.scenes.iter().map(|scene| &scene.asset) }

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
            if let Some((settings, hdr)) = &scene.environment {
                let archive = slash(&archived);
                let data = serde_json::to_vec(settings).map_err(WebBuildError::io)?;
                fs::write(stage.join(format!("{archive}.environment.json")), data).map_err(WebBuildError::io)?;
                if let Some(hdr) = hdr {
                    fs::write(stage.join(format!("{archive}.environment.rgba16f")), hdr).map_err(WebBuildError::io)?;
                }
            }
            if profile == Profile::Debug && archived != scene.path {
                let debug_source = stage.join(&scene.path);
                if scene.rewritten && is_scene(&scene.path, ".mscene.ron") { me_scene::save_scene_ron(&debug_source, &scene.asset).map_err(scene_error)?; }
                else { fs::copy(source, &debug_source).map_err(WebBuildError::io)?; }
                fs::write(AssetMeta::sidecar_path(&debug_source), &scene.sidecar).map_err(WebBuildError::io)?;
            }
        }
        self.materials.publish(&stage.join("Library/Cache")).map_err(WebBuildError::io)?;
        self.navigation.stage(stage).map_err(WebBuildError::io)?;
        self.project.startup_scene = slash(&bundle_path(&self.startup));
        let text = ron::ser::to_string_pretty(&self.project, ron::ser::PrettyConfig::default()).map_err(WebBuildError::io)?;
        fs::write(stage.join(PROJECT_FILE), text).map_err(WebBuildError::io)
    }

    pub(crate) fn manifest(&self, stage: &Path, fonts: &FontPack, sprite_payload: BTreeMap<String, String>, animation_sources: &BTreeSet<String>, profile: Profile) -> Result<PathBuf, WebBuildError> {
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
            let entry = file(&bundle_path)?;
            scenes.push(serde_json::json!({
                "build_index": scene.build_index, "guid": scene.guid.to_string(),
                "short_name": scene.path.file_name().and_then(|name| name.to_str()).unwrap_or_default().split(".mscene").next().unwrap_or_default(),
                "source_path": source_path, "bundle_path": bundle_path, "bytes": entry.bytes, "blake3": entry.blake3,
            }));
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
        let index = serde_json::json!({
            "schema_version": 1, "project_name": self.project.name, "engine_version": ENGINE_VERSION, "build_id": build_id,
            "target": "web-wasm", "graphics_api": "webgpu", "startup_scene": slash(&required_scene), "startup_build_index": startup_build_index,
            "script_entry": Some(self.project.script_entry.as_str()).filter(|entry| !entry.is_empty()),
            "total_bytes": total_bytes, "required_bytes": required_bytes, "scenes": scenes, "files": files.into_values().collect::<Vec<_>>(),
            "font_payload": fonts.payload_hashes(), "sprite_payload": sprite_payload, "input_actions_hash": input_actions_hash,
        });
        let path = stage.join("mengine-web-manifest.json");
        fs::write(&path, serde_json::to_vec_pretty(&index).map_err(WebBuildError::io)?).map_err(WebBuildError::io)?;
        Ok(path)
    }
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
    let (asset, environment) = if orca {
        let (asset, settings, hdr) = me_scene::legacy_pbr::import_web(root, &path, &source).map_err(scene_error)?;
        (asset, Some((settings, hdr)))
    } else {
        (read_scene(root, &path, &source, registry).map_err(scene_error)?, None)
    };
    if web && let Some(row) = asset.entities.iter().find(|row| row.skinned_mesh_3d.is_some()) {
        return Err(WebBuildError::scene("SkinnedMeshPreflightFailed", format!("{}: entity {} ({}) requires Web skinned mesh support", path.display(), row.stable_id, row.name)));
    }
    me_scene::format::try_restore_scene_snapshot(&mut me_ecs::World::new(), &asset)
        .map_err(|error| scene_error(format!("{}: {error}", path.display())))?;
    Ok(SelectedScene { path, guid: meta.guid, build_index, asset, sidecar, environment, rewritten: false })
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
