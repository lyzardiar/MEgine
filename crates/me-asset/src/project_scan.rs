//! One deterministic, read-only pass over the mounted asset tree.

use crate::{AudioAssetIndex, PrefabAssetIndex, RenderTextureAssetIndex, audio_index, file, prefab_index};
use me_base::AssetGuid;
use std::{collections::{HashMap, HashSet}, fs, io, path::{Path, PathBuf}};

#[derive(Clone, Debug)]
pub struct ProjectEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub ext: String,
}

pub struct Identities {
    pub prefabs: PrefabAssetIndex,
    pub audio: Option<AudioAssetIndex>,
    pub clips: Vec<(PathBuf, AssetGuid)>,
}

/// Reject sidecar links, including Windows junctions, before reading any sprite data.
pub fn sprite_meta(path: &Path) -> Option<crate::AssetMeta> {
    if !crate::sprite_index::regular_file(&crate::AssetMeta::sidecar_path(path)) { return None; }
    crate::AssetMeta::read(path, "", crate::ImporterKind::Sprite).ok()
}

pub struct Catalog {
    pub entries: Vec<ProjectEntry>,
    pub children: HashMap<PathBuf, Vec<usize>>,
    pub textures: RenderTextureAssetIndex,
    pub metadata_dirs: HashSet<PathBuf>,
    pub physics_materials_2d: Result<crate::physics_material_2d::MaterialIndex, String>,
    pub identities: Option<Identities>,
}

fn regular_directory(dir: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(dir)?;
    if !metadata.is_dir() || file::is_link(&metadata) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("not a regular directory: {}", dir.display())));
    }
    Ok(())
}

fn check(cancelled: &impl Fn() -> bool) -> io::Result<()> {
    if cancelled() { return Err(io::ErrorKind::Interrupted.into()); }
    Ok(())
}

/// Keep name ties deterministic across filesystems and directory enumeration order.
fn order(children: &mut [ProjectEntry]) {
    children.sort_by_cached_key(|entry| (!entry.is_dir, entry.name.to_ascii_lowercase(), entry.path.file_name().map(ToOwned::to_owned)));
}

pub fn scan(project: &Path, mount: &Path, excluded: &Path, identities: bool, cancelled: impl Fn() -> bool) -> io::Result<Catalog> {
    check(&cancelled)?;
    regular_directory(mount)?;
    let root = mount.canonicalize()?;
    let project_root = project.canonicalize()?;
    let flat = project == mount;
    let standard = mount == me_project::asset_mount(project);
    if (standard || mount.starts_with(project)) && !root.starts_with(&project_root) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut textures = RenderTextureAssetIndex::scan_except(project, standard.then_some(root.as_path()), &cancelled)?;
    let mut identities = (identities && standard).then(|| Identities {
        prefabs: PrefabAssetIndex::empty(project, flat),
        audio: Some(AudioAssetIndex::empty(project_root.clone())),
        clips: Vec::new(),
    });
    let mut audio_invalid = false;
    let mut metadata_dirs = HashSet::new();
    let mut material_paths = HashSet::new();
    let mut visited = HashSet::new();
    let mut pending = vec![(mount.to_owned(), true)];
    let mut entries = Vec::new();
    let mut children = HashMap::new();
    while let Some((dir, visible)) = pending.pop() {
        check(&cancelled)?;
        regular_directory(&dir)?;
        let actual = dir.canonicalize()?;
        if !actual.starts_with(&root) || !visited.insert(actual.clone()) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("cycle or escaped directory: {}", dir.display())));
        }
        let mut rows = Vec::new();
        let mut has_meta = false;
        for entry in fs::read_dir(&dir)? {
            check(&cancelled)?;
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str().filter(|name| !name.starts_with('.')) else { continue };
            // A present but invalid sidecar (directory, symlink or junction) is
            // distinct from a first import, even if it is the only .meta here.
            if visible && !has_meta {
                has_meta = name.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("meta"));
            }
            let kind = entry.file_type()?;
            if kind.is_symlink() || (!kind.is_dir() && !kind.is_file()) { continue; }
            #[cfg(windows)]
            if file::is_link(&entry.metadata()?) { continue; }
            let shown = visible && me_project::asset_entry_visible(&entry);
            // The runtime also resolves non-hidden folders inside assets, even when
            // the editor omits a reserved folder from the browser.
            if !shown && (identities.is_none() || flat && dir == mount) { continue; }
            let path = entry.path();
            // An orphaned sidecar still owns its GUID. Omission here could bind
            // a missing reference to an unrelated file at its old path hint.
            if shown && kind.is_file() {
                let source = name.strip_suffix(".meta").unwrap_or(name);
                if crate::physics_material_2d::is_material_path(Path::new(source)) {
                    material_paths.insert(actual.join(source));
                }
            }
            if kind.is_file() && visible && standard
                && name.strip_suffix(".meta").unwrap_or(name).ends_with(crate::render_texture::RENDER_TEXTURE_SUFFIX)
            {
                textures.observe(&actual.join(name));
            }
            if kind.is_file() && let Some(ids) = identities.as_mut() {
                if audio_index::is_audio(&path) {
                    let actual_path = actual.join(name);
                    let relative = actual_path.strip_prefix(&project_root).or_else(|_| path.strip_prefix(project))
                        .map_err(|_| io::Error::new(io::ErrorKind::PermissionDenied, format!("escaped project mount: {}", path.display())))?
                        .to_string_lossy().replace('\\', "/");
                    match ids.audio.as_mut().expect("building audio index").add_file(relative, actual_path) {
                        Ok(Some(guid)) if shown => ids.clips.push((path.clone(), guid)),
                        Err(_) => audio_invalid = true,
                        _ => {}
                    }
                } else if prefab_index::is_prefab_path(name) {
                    let actual_path = actual.join(name);
                    let relative = actual_path.strip_prefix(&project_root).or_else(|_| path.strip_prefix(project))
                        .map_err(|_| io::Error::new(io::ErrorKind::PermissionDenied, format!("escaped project mount: {}", path.display())))?
                        .to_string_lossy().replace('\\', "/");
                    ids.prefabs.add_file(relative, path.clone());
                }
            }
            if !shown || path == excluded || name.ends_with(".meta") {
                if kind.is_dir() && identities.is_some() { pending.push((path, false)); }
                continue;
            }
            let ext = path.extension().and_then(|value| value.to_str()).unwrap_or("").to_ascii_lowercase();
            rows.push(ProjectEntry { name: name.into(), path, is_dir: kind.is_dir(), ext });
        }
        if visible {
            if has_meta { metadata_dirs.insert(dir.clone()); }
            order(&mut rows);
            let start = entries.len();
            for row in rows {
                if row.is_dir { pending.push((row.path.clone(), true)); }
                entries.push(row);
            }
            children.insert(dir, (start..entries.len()).collect());
        }
    }
    check(&cancelled)?;
    if let Some(ids) = &mut identities {
        ids.clips.sort_unstable();
        if audio_invalid { ids.audio = None; }
    }
    let physics_materials_2d = if material_paths.is_empty() {
        Ok(crate::physics_material_2d::MaterialIndex::default())
    } else {
        crate::physics_material_2d::MaterialIndex::from_paths(project, material_paths.iter().map(PathBuf::as_path))
    };
    check(&cancelled)?;
    Ok(Catalog { entries, children, textures, metadata_dirs, identities, physics_materials_2d })
}
