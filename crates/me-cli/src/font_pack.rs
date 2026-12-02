//! Resolve authored project fonts once before cooking or publishing a package.

use crate::sprite_normals::scene_paths;
use me_asset::{AssetMeta, FontAssetIndex, FontAssetSource, FontImportSettings, FontSummary, ImporterKind, is_font_asset};
use me_base::FontAssetRef;
use me_project::{PROJECT_FILE, PROJECT_FONT_SETTINGS_REL_PATH, Project, ProjectFontSettings, Role, asset_entry_visible, asset_mount, relative_path};
use me_scene::{EntityRecord, PrefabAsset, load_scene_bin, load_scene_ron};
use std::{collections::{BTreeMap, BTreeSet}, fs, io::ErrorKind, path::{Path, PathBuf}, sync::Arc};

#[derive(Default)]
pub(crate) struct FontPack {
    fonts: BTreeMap<String, PackedFont>,
    settings: Option<Vec<u8>>,
}

struct PackedFont {
    bytes: Arc<[u8]>,
    sidecar: Vec<u8>,
    sources: BTreeSet<String>,
}

impl FontPack {
    pub(crate) fn collect(project: &Path, for_distribution: bool) -> Result<Self, String> {
        Self::collect_from(project, for_distribution, None)
    }

    pub(crate) fn collect_for_web(project: &Path, scenes: &[PathBuf]) -> Result<Self, String> {
        Self::collect_from(project, true, Some(scenes))
    }

    fn collect_from(project: &Path, for_distribution: bool, selected: Option<&[PathBuf]>) -> Result<Self, String> {
        let root = project.canonicalize().map_err(|error| format!("{}: {error}", project.display()))?;
        let settings_path = Path::new(PROJECT_FONT_SETTINGS_REL_PATH);
        let mut pack = Self::default();
        let mut references = Vec::new();
        if let Some(path) = regular_source(&root, settings_path)? {
            let bytes = read(&path)?;
            let text = std::str::from_utf8(&bytes).map_err(|error| format!("InvalidFontSettings: {}: {error}", settings_path.display()))?;
            let settings = ProjectFontSettings::from_ron(text).map_err(|error| error.to_string())?;
            push_refs("project", settings.default_font, settings.fallback_fonts, "default_font", &mut references);
            pack.settings = Some(bytes);
        }
        let assets = asset_mount(&root);
        if fs::symlink_metadata(&assets).is_ok_and(|metadata| reparse(&metadata)) {
            return Err(format!("InvalidPath: project assets cross a reparse point at {}", assets.display()));
        }
        let scenes = match selected { Some(paths) => paths.iter().cloned().collect(), None => build_scenes(&root, &assets)? };
        for relative in scenes {
            let path = root.join(&relative);
            let scene = if relative.extension().is_some_and(|ext| ext == "bin") { load_scene_bin(&path) } else { load_scene_ron(&path) }
                .map_err(|error| format!("{}: {error}", relative.display()))?;
            text_refs("scene", &relative, scene.entities, &mut references);
        }
        let mut prefabs = BTreeSet::new();
        prefab_files(&assets, &mut prefabs)?;
        for prefab in prefabs {
            let text = fs::read_to_string(&prefab).map_err(|error| format!("{}: {error}", prefab.display()))?;
            let prefab_asset: PrefabAsset = ron::from_str(&text).map_err(|error| format!("{}: {error}", prefab.display()))?;
            let relative = prefab.strip_prefix(&root).expect("prefab is inside project");
            text_refs("prefab", relative, prefab_asset.entities, &mut references);
        }
        references.retain(|(_, reference)| reference.guid.is_some_and(|guid| !guid.is_zero()) || !reference.path.is_empty());
        if references.is_empty() { return Ok(pack); }
        let index = FontAssetIndex::scan(&root).map_err(|error| format!("FontIndexFailed: {error}"))?;
        for (origin, reference) in references {
            let checked = |error| format!("{origin} ({:?}, {:?}): {error}", reference.guid, reference.path);
            if !reference.path.is_empty() {
                let hint = relative_path(Path::new(&reference.path)).map_err(|error| checked(error.to_string()))?;
                regular_source(&root, &hint).map_err(&checked)?;
            }
            let source = index.resolve(&reference).map_err(|issue| checked(format!("{}: {issue}", issue.code())))?;
            if let Some(font) = pack.fonts.get_mut(&source.path) {
                font.sources.insert(origin);
            } else {
                let mut font = snapshot_font(&root, source, for_distribution).map_err(checked)?;
                font.sources.insert(origin);
                pack.fonts.insert(source.path.clone(), font);
            }
        }
        Ok(pack)
    }

    pub(crate) fn count(&self) -> usize { self.fonts.len() }
    pub(crate) fn bytes(&self) -> u64 { self.fonts.values().map(|font| font.bytes.len() as u64).sum() }

    pub(crate) fn sources(&self) -> BTreeMap<&str, &BTreeSet<String>> {
        self.fonts.iter().map(|(path, font)| (path.as_str(), &font.sources)).collect()
    }

    pub(crate) fn file_sources(&self, relative: &str) -> Option<Vec<String>> {
        if relative == PROJECT_FONT_SETTINGS_REL_PATH && self.settings.is_some() {
            return Some(vec!["project.font_settings".into()]);
        }
        self.fonts.get(relative.strip_suffix(".meta").unwrap_or(relative)).map(|font| font.sources.iter().cloned().collect())
    }

    pub(crate) fn payload_hashes(&self) -> BTreeMap<String, String> {
        let digest = |bytes: &[u8]| blake3::hash(bytes).to_hex().to_string();
        let mut files = BTreeMap::new();
        for (path, font) in &self.fonts {
            files.insert(path.clone(), digest(&font.bytes));
            files.insert(format!("{path}.meta"), digest(&font.sidecar));
        }
        if let Some(settings) = &self.settings { files.insert(PROJECT_FONT_SETTINGS_REL_PATH.into(), digest(settings)); }
        files
    }

    pub(crate) fn stage(&self, output: &Path) -> Result<(), String> {
        for (relative, font) in &self.fonts {
            write(&output.join(relative), &font.bytes)?;
            write(&output.join(format!("{relative}.meta")), &font.sidecar)?;
        }
        if let Some(settings) = &self.settings { write(&output.join(PROJECT_FONT_SETTINGS_REL_PATH), settings)?; }
        Ok(())
    }
}

fn snapshot_font(root: &Path, source: &FontAssetSource, for_distribution: bool) -> Result<PackedFont, String> {
    let relative = Path::new(&source.path);
    let path = regular_source(root, relative)?.ok_or_else(|| format!("FileMissing: {}", source.path))?;
    let meta_relative = AssetMeta::sidecar_path(relative);
    let meta_path = regular_source(root, &meta_relative)?.ok_or_else(|| format!("SidecarMissing: {}", meta_relative.display()))?;
    let sidecar = read(&meta_path)?;
    let meta = AssetMeta::read(&path, &source.path, ImporterKind::Font).map_err(|error| format!("SidecarInvalid: {}: {error}", meta_relative.display()))?;
    if meta.importer != ImporterKind::Font || meta.guid != source.key.guid || meta.font != source.settings || read(&meta_path)? != sidecar {
        return Err(format!("FontChangedDuringBuild: {}", source.path));
    }
    if for_distribution {
        // A collection is copied whole, so its unselected faces are distributed too.
        for face_index in 0..source.summary.num_faces {
            let fs_type = if face_index == source.key.face_index { source.summary.fs_type } else {
                FontSummary::from_bytes(relative, &source.bytes, FontImportSettings { face_index })
                    .map_err(|error| format!("{}: {} face {face_index}: {error}", error.code(), source.path))?.fs_type
            };
            if (fs_type & 0x000f) == 0x0002 || (fs_type & 0x0200) != 0 {
                return Err(format!("FontEmbeddingRestricted: {} face {face_index} fsType=0x{fs_type:04x}", source.path));
            }
        }
    }
    Ok(PackedFont { bytes: Arc::clone(&source.bytes), sidecar, sources: BTreeSet::new() })
}

fn build_scenes(root: &Path, assets: &Path) -> Result<BTreeSet<PathBuf>, String> {
    let scene_dir = assets.strip_prefix(root).expect("asset mount is inside project").join("scenes");
    if fs::symlink_metadata(root.join(&scene_dir)).is_ok_and(|metadata| reparse(&metadata)) {
        return Err(format!("InvalidPath: project scenes cross a reparse point at {}", scene_dir.display()));
    }
    let mut paths = BTreeSet::new();
    scene_paths(root, &scene_dir, &mut paths)?;
    if root.join(PROJECT_FILE).is_file() {
        let project = Project::open(root).map_err(|error| error.to_string())?;
        let role = if project.manifest.startup_scene.ends_with(".mscene") { Role::Editor } else { Role::Player };
        match project.scene(None, role, false) {
            Ok(scene) if scene.relative.to_str().is_some_and(|path| path.ends_with(".mscene.ron") || path.ends_with(".mscene.bin")) => {
                if !scene.relative.starts_with(&scene_dir) { paths.insert(scene.relative); }
            }
            Ok(_) => {}
            Err(error) if error.code == "StartupSceneMissing" => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(paths)
}

fn prefab_files(dir: &Path, out: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("{}: {error}", dir.display())),
    };
    for entry in entries {
        let entry = entry.map_err(|error| format!("{}: {error}", dir.display()))?;
        if !asset_entry_visible(&entry) { continue; }
        let path = entry.path();
        let kind = entry.file_type().map_err(|error| format!("{}: {error}", path.display()))?;
        if kind.is_dir() { prefab_files(&path, out)?; }
        else if kind.is_file() && entry.file_name().to_str().is_some_and(|name| name.ends_with(".prefab.ron")) { out.insert(path); }
    }
    Ok(())
}

fn text_refs(kind: &str, path: &Path, entities: Vec<EntityRecord>, out: &mut Vec<(String, FontAssetRef)>) {
    let relative = path.to_string_lossy().replace('\\', "/");
    for record in entities {
        if let Some(text) = record.ui_text {
            push_refs(&format!("{kind}:{relative}#{}:UiText", record.stable_id), text.font, text.fallback_fonts, "font", out);
        }
    }
}

fn push_refs(origin: &str, primary: Option<FontAssetRef>, fallback: Vec<FontAssetRef>, primary_name: &str, out: &mut Vec<(String, FontAssetRef)>) {
    if let Some(primary) = primary { out.push((format!("{origin}.{primary_name}"), primary)); }
    out.extend(fallback.into_iter().enumerate().map(|(index, reference)| (format!("{origin}.fallback_fonts[{index}]"), reference)));
}

pub(crate) fn regular_source(root: &Path, relative: &Path) -> Result<Option<PathBuf>, String> {
    let mut components = relative.components().peekable();
    let mut path = root.to_path_buf();
    while let Some(component) = components.next() {
        path.push(component);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        let directory = components.peek().is_some();
        if reparse(&metadata) || (directory && !metadata.is_dir()) || (!directory && !metadata.is_file()) {
            return Err(format!("InvalidPath: expected a regular project-local font input at {}", path.display()));
        }
    }
    Ok(Some(path))
}

pub(crate) fn reparse(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    { metadata.file_type().is_symlink() }
}

pub(crate) fn is_loose_font(path: &Path) -> bool {
    is_font_asset(path) || (path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("meta")) && is_font_asset(&path.with_extension("")))
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().expect("packaged font file has a parent");
    fs::create_dir_all(dir).and_then(|()| fs::write(path, bytes)).map_err(|error| format!("{}: {error}", path.display()))
}
