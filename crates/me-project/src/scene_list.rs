#![cfg_attr(not(feature = "ron-format"), allow(dead_code, unused_imports))]
use crate::{Project, ProjectError, Result, asset_entry_visible, contained_file, relative_path};
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSceneEntry {
    pub guid: AssetGuid,
    pub path: String,
    #[serde(default = "enabled")]
    pub enabled: bool,
}
fn enabled() -> bool { true }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuiltSceneEntry {
    pub build_index: u32,
    pub guid: AssetGuid,
    pub short_name: String,
    pub bundle_path: String,
    #[serde(default)]
    pub source_path: String,
}

#[derive(Debug, Clone)]
pub struct SceneEntry {
    pub guid: AssetGuid,
    pub path: String,
    pub short_name: String,
    pub build_index: Option<u32>,
    pub flat_fallback: bool,
    pub bundle_path: Option<String>,
}

impl SceneEntry {
    pub fn load_path(&self) -> &str { self.bundle_path.as_deref().unwrap_or(&self.path) }
}

#[derive(Debug, Clone, Default)]
pub struct RuntimeSceneCatalog {
    enabled: Vec<SceneEntry>,
    disabled: Vec<SceneEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneAddress {
    Index(u32),
    PathOrName(String),
    Guid(AssetGuid),
}

#[derive(Debug, Clone)]
pub struct ResolvedSceneList {
    pub catalog: RuntimeSceneCatalog,
    pub warnings: Vec<ProjectError>,
    pub issues: Vec<(bool, ProjectError)>,
}

fn slash(path: &Path) -> String { path.to_string_lossy().replace('\\', "/") }

pub fn scene_short_name(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or_default();
    [".mscene.ron", ".mscene.bin", ".mscene"].into_iter().find_map(|suffix| name.strip_suffix(suffix)).unwrap_or(name)
}

fn scene_stem(path: &str) -> &str {
    [".mscene.ron", ".mscene.bin", ".mscene"].into_iter().find_map(|suffix| path.strip_suffix(suffix)).unwrap_or(path)
}

impl RuntimeSceneCatalog {
    pub fn enabled(&self) -> &[SceneEntry] { &self.enabled }

    pub fn startup(&self) -> Result<&SceneEntry> {
        self.enabled.first().ok_or_else(|| ProjectError::new("NoEnabledStartupScene", "enable a project scene"))
    }

    pub fn active_entry(&self, path: &str) -> Option<&SceneEntry> {
        self.enabled.iter().find(|entry| entry.path == path || entry.load_path() == path)
    }

    pub fn resolve(&self, address: &SceneAddress) -> Result<&SceneEntry> {
        if let SceneAddress::Index(index) = address {
            return self.enabled.get(*index as usize).ok_or_else(|| ProjectError::new("IndexOutOfRange", format!("build index {index}")));
        }
        let normalized = match address {
            SceneAddress::PathOrName(value) => Some(slash(&relative_path(Path::new(value))?)),
            _ => None,
        };
        let matches_entry = |entry: &&SceneEntry| match address {
            SceneAddress::Guid(guid) => entry.guid == *guid,
            SceneAddress::PathOrName(_) => {
                let value = normalized.as_deref().unwrap();
                if value.contains('/') || scene_stem(value) != value {
                    let exact = entry.path == value || entry.load_path() == value;
                    exact || (scene_stem(value) == value && [entry.path.as_str(), entry.load_path()].into_iter().any(|path| scene_stem(path) == value))
                } else {
                    entry.short_name == value
                }
            }
            SceneAddress::Index(_) => unreachable!(),
        };
        let mut matches = self.enabled.iter().filter(matches_entry);
        if let Some(first) = matches.next() {
            return if matches.next().is_some() {
                Err(ProjectError::new("AmbiguousSceneName", format!("{address:?}; use a full path or build index")))
            } else { Ok(first) };
        }
        let code = if self.disabled.iter().any(|entry| matches_entry(&entry)) { "SceneDisabled" } else { "SceneNotFound" };
        Err(ProjectError::new(code, format!("{address:?}")))
    }

    #[cfg(feature = "ron-format")]
    pub fn from_build(project: &Project) -> Result<Option<Self>> {
        let path = project.root.join("build-manifest.ron");
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(ProjectError::at("InvalidBuildManifest", &path, error)),
        };
        Self::parse_build(project, &text).map_err(|error| ProjectError::at("InvalidBuildManifest", &path, error))
    }

    #[cfg(feature = "ron-format")]
    fn parse_build(project: &Project, text: &str) -> Result<Option<Self>> {
        #[derive(Deserialize)]
        struct BuildScenes { startup_scene: String, #[serde(default)] scenes: Vec<BuiltSceneEntry> }
        let invalid = |message: &str| ProjectError::new("InvalidBuildManifest", message);
        let build: BuildScenes = ron::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|error| ProjectError::new("InvalidBuildManifest", error.to_string()))?;
        let scenes = build.scenes;
        if scenes.is_empty() { return Ok(None); }
        if scenes.first().is_none_or(|scene| scene.bundle_path != build.startup_scene) {
            return Err(invalid("startup_scene must identify build index 0"));
        }
        let mut catalog = Self::default();
        let mut guids = BTreeSet::new();
        let mut paths = BTreeSet::new();
        let mut sources = BTreeSet::new();
        for scene in scenes {
            let bundle_path = slash(&relative_path(Path::new(&scene.bundle_path))?);
            let path = if scene.source_path.is_empty() { bundle_path.clone() } else { slash(&relative_path(Path::new(&scene.source_path))?) };
            if !guids.insert(scene.guid) || !paths.insert(bundle_path.clone()) || !sources.insert(path.clone())
                || scene.build_index as usize != catalog.enabled.len() || scene.short_name != scene_short_name(&path) {
                return Err(invalid("invalid scene identity, short name or build index"));
            }
            catalog.enabled.push(SceneEntry { guid: scene.guid, path, short_name: scene.short_name,
                build_index: Some(scene.build_index), flat_fallback: false, bundle_path: Some(bundle_path) });
        }
        for entry in project.manifest.scenes.iter().flatten().filter(|entry| !entry.enabled) {
            let path = slash(&relative_path(Path::new(&entry.path))?);
            catalog.disabled.push(SceneEntry { guid: entry.guid, short_name: scene_short_name(&path).into(), path,
                build_index: None, flat_fallback: false, bundle_path: None });
        }
        Ok(Some(catalog))
    }
}

#[cfg(feature = "ron-format")]
impl Project {
    pub fn scene_choices(&self) -> Result<Vec<ProjectSceneEntry>> {
        let mut entries = Vec::new();
        for (guid, paths) in scan_scenes(self, &self.assets)? {
            if let [path] = paths.as_slice() { entries.push(ProjectSceneEntry { guid, path: slash(path), enabled: true }); }
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(entries)
    }

    pub fn scene_list(&self) -> Result<ResolvedSceneList> {
        let legacy;
        let entries = match &self.manifest.scenes {
            Some(entries) => entries.as_slice(),
            None => {
                let (path, _) = self.scene_path(Path::new(&self.manifest.startup_scene), true)?;
                let guid = scene_meta(self, &path)?.unwrap_or_else(|| AssetGuid::from_hash(slash(&path).as_bytes()));
                legacy = [ProjectSceneEntry { guid, path: self.manifest.startup_scene.clone(), enabled: true }];
                &legacy
            }
        };
        let mut list = ResolvedSceneList { catalog: RuntimeSceneCatalog::default(), warnings: Vec::new(), issues: Vec::new() };
        let mut guids = BTreeMap::new();
        let mut files = BTreeMap::new();
        let mut names = BTreeSet::new();
        let mut relocation = None;
        for (row, entry) in entries.iter().enumerate() {
            let (mut path, flat_fallback) = self.scene_path(Path::new(&entry.path), true)?;
            let mut file = checked_file(self, &path)?;
            if file.is_none() && self.manifest.scenes.is_some() {
                if relocation.is_none() { relocation = Some(scan_scenes(self, &self.assets)?); }
                if let Some(candidates) = relocation.as_ref().unwrap().get(&entry.guid) {
                    if candidates.len() != 1 {
                        return Err(ProjectError::at("DuplicateSceneGuid", &path, format!("GUID {} has multiple sidecars", entry.guid)));
                    }
                    path.clone_from(&candidates[0]);
                    file = checked_file(self, &path)?;
                    list.warnings.push(ProjectError::at("ScenePathRelocated", &path, format!("previous path {}", entry.path)));
                }
            }
            let same_file = file.as_deref().and_then(file_identity).and_then(|id| files.insert(id, row));
            if let Some(first) = guids.insert(entry.guid, row).or(same_file) {
                return Err(ProjectError::at("DuplicateSceneGuid", &path, format!("rows {} and {}", first + 1, row + 1)));
            }
            let issue = if file.is_none() { Some(ProjectError::at("SceneFileMissing", &path, "scene file was not found")) }
                else { match scene_meta(self, &path)? {
                    None => Some(ProjectError::at("SceneMetaMissing", &path, "expected a scene sidecar")),
                    Some(guid) if guid != entry.guid => Some(ProjectError::at("SceneGuidMismatch", &path, format!("expected {}, found {guid}", entry.guid))),
                    _ => None,
                } };
            if let Some(issue) = issue {
                if !entry.enabled || issue.code != "SceneFileMissing" { list.warnings.push(issue.clone()); }
                list.issues.push((entry.enabled, issue));
            }
            let path = slash(&path);
            let short_name = scene_short_name(&path).to_owned();
            let build_index = entry.enabled.then_some(list.catalog.enabled.len() as u32);
            if entry.enabled && !names.insert(short_name.clone()) {
                list.warnings.push(ProjectError::at("DuplicateSceneShortName", Path::new(&path), &short_name));
            }
            let resolved = SceneEntry { guid: entry.guid, path, short_name, build_index, flat_fallback, bundle_path: None };
            if entry.enabled { list.catalog.enabled.push(resolved); } else { list.catalog.disabled.push(resolved); }
        }
        if let Some(first) = list.catalog.enabled.first() && self.manifest.scenes.is_some()
            && slash(&relative_path(Path::new(&self.manifest.startup_scene))?) != first.path {
            list.warnings.push(ProjectError::at("StartupSceneOutOfSync", Path::new(&first.path), &self.manifest.startup_scene));
        }
        Ok(list)
    }
}

impl crate::ProjectManifest {
    pub fn sync_scene_startup(&mut self) {
        if let Some(first) = self.scenes.iter().flatten().find(|entry| entry.enabled) { self.startup_scene.clone_from(&first.path); }
    }
}

fn checked_file(project: &Project, path: &Path) -> Result<Option<PathBuf>> {
    match contained_file(&project.root, path, "SceneFileMissing") {
        Ok(path) => Ok(Some(path)),
        Err(error) if error.code == "SceneFileMissing" => {
            // A missing leaf can still cross a junction or symlink in an existing ancestor.
            for parent in path.ancestors().skip(1).filter(|path| !path.as_os_str().is_empty()) {
                if let Ok(actual) = project.root.join(parent).canonicalize() && !actual.starts_with(&project.root) {
                    return Err(ProjectError::at("PathOutsideRoot", path, "resolved ancestor escapes the project"));
                }
            }
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

#[cfg(feature = "ron-format")]
fn scene_meta(project: &Project, path: &Path) -> Result<Option<AssetGuid>> {
    #[derive(Deserialize)]
    enum Importer { Scene, #[serde(other)] Other }
    #[derive(Deserialize)]
    struct Meta { importer: Importer, guid: AssetGuid }
    let mut sidecar = path.as_os_str().to_owned();
    sidecar.push(".meta");
    let Some(path) = checked_file(project, Path::new(&sidecar))? else { return Ok(None); };
    Ok(fs::read_to_string(path).ok().and_then(|text| ron::from_str::<Meta>(text.trim_start_matches('\u{feff}')).ok())
        .filter(|meta| matches!(meta.importer, Importer::Scene) && !meta.guid.is_zero()).map(|meta| meta.guid))
}

#[cfg(feature = "ron-format")]
fn scan_scenes(project: &Project, root: &Path) -> Result<BTreeMap<AssetGuid, Vec<PathBuf>>> {
    let mut found = BTreeMap::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue; };
        for entry in entries.filter_map(std::result::Result::ok).filter(asset_entry_visible) {
            let path = entry.path();
            if path.is_dir() { dirs.push(path); continue; }
            let Some(name) = path.file_name().and_then(|name| name.to_str()).and_then(|name| name.strip_suffix(".meta")) else { continue; };
            if !name.ends_with(".mscene.ron") && !name.ends_with(".mscene.bin") { continue; }
            let scene = path.with_file_name(name);
            let relative = scene.strip_prefix(&project.root).expect("asset scan inside project");
            if checked_file(project, relative)?.is_some() && let Some(guid) = scene_meta(project, relative)? {
                found.entry(guid).or_insert_with(Vec::new).push(relative.to_path_buf());
            }
        }
    }
    Ok(found)
}

#[cfg(windows)]
fn file_identity(path: &Path) -> Option<(u64, [u8; 16])> { crate::paths::windows_file_id(&fs::File::open(path).ok()?).ok() }
#[cfg(unix)]
fn file_identity(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let metadata = fs::metadata(path).ok()?;
    Some((metadata.dev(), metadata.ino()))
}
#[cfg(not(any(unix, windows)))]
fn file_identity(path: &Path) -> Option<PathBuf> { Some(path.to_path_buf()) }
