//! Parallel project asset cooker (`me-cli cook`) powered by `me_jobs` and `me_asset::CookCache`.

use crate::sprite_normals::SpriteNormals;
use me_asset::{
    AssetMeta, CookCache, CookKey, ImporterKind, RuleTileSpriteDependency, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteKey, TileAssetIndex, TileSpriteDependency, bake_sprite_atlases, cook_gltf_mesh,
    cook_texture_bc5_normal, cook_texture_bc7, import_sprite, load_cooked_mesh, load_cooked_texture,
};
use me_base::AssetGuid;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone, Debug, Default, Serialize)]
pub struct CookSummary {
    pub textures_cooked: usize,
    pub meshes_cooked: usize,
    pub sprite_atlases_cooked: usize,
    pub sprite_atlas_pages: usize,
    pub tile_dependencies: Vec<TileSpriteDependency>,
    pub rule_tile_dependencies: Vec<RuleTileSpriteDependency>,
    #[serde(skip)]
    pub(crate) tile_payload: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) atlas_authors: BTreeMap<AssetGuid, String>,
    #[serde(skip)]
    pub(crate) sprite_normals: SpriteNormals,
    #[serde(skip)]
    pub(crate) motion_payload: BTreeSet<String>,
    pub total_triangles: u64,
    pub source_bytes: u64,
    pub cook_seconds: f64,
    pub throughput_mb_s: f64,
    pub warm_load_ms: f64,
    pub cache_dir: String,
}

#[derive(Clone)]
enum SourceItem {
    Texture { path: PathBuf, relative: String, is_normal: bool },
    Sprite { path: PathBuf, relative: String },
    Mesh { path: PathBuf },
    Atlas { path: PathBuf, relative: String },
    Motion { path: PathBuf, relative: String },
}

impl SourceItem {
    fn path(&self) -> &Path {
        match self { Self::Texture { path, .. } | Self::Sprite { path, .. } | Self::Mesh { path } | Self::Atlas { path, .. } | Self::Motion { path, .. } => path }
    }
}

fn collect_sources(project: &Path, dir: &Path, cache_dir: &Path, out: &mut Vec<SourceItem>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(metadata) = std::fs::symlink_metadata(&p) else { continue };
        if is_link(&metadata) { continue; }
        if metadata.is_dir() {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if name.starts_with('.') || name == "target" || p == cache_dir {
                continue;
            }
            collect_sources(project, &p, cache_dir, out);
        } else if metadata.is_file() {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            match ext.as_str() {
                "png" | "jpg" | "jpeg" | "tga" | "webp" => {
                    let relative = p.strip_prefix(project).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                    if AssetMeta::read(&p, &relative, ImporterKind::TextureColor).is_ok_and(|meta| meta.importer == ImporterKind::Sprite) {
                        out.push(SourceItem::Sprite { path: p, relative });
                        continue;
                    }
                    let stem = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let is_normal = stem.ends_with("_norm")
                        || stem.ends_with("_normal")
                        || stem.contains("normal");
                    out.push(SourceItem::Texture { path: p, relative, is_normal });
                }
                "glb" | "gltf" => {
                    out.push(SourceItem::Mesh { path: p });
                }
                "ron" if SpriteAtlas::is_asset_path(&p) => {
                    let relative = p.strip_prefix(project).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                    out.push(SourceItem::Atlas { path: p, relative });
                }
                "ron" if p.file_name().and_then(|name| name.to_str()).is_some_and(is_motion_file) => {
                    let relative = p.strip_prefix(project).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                    out.push(SourceItem::Motion { path: p, relative });
                }
                _ => {}
            }
        }
    }
}

fn is_motion_file(name: &str) -> bool { name.ends_with(".anim2d.ron") || name.ends_with(".controller.ron") }

fn is_link(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    metadata.file_type().is_symlink()
}

fn clean_cache_except_atlases(cache_dir: &Path, atlas_dir: &Path) -> std::io::Result<()> {
    let metadata = match std::fs::symlink_metadata(cache_dir) {
        Ok(value) => value,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err),
    };
    if is_link(&metadata) || !metadata.is_dir() {
        return Err(std::io::Error::other("Library/Cache must be a regular directory"));
    }
    let library = cache_dir.parent().expect("cache has Library parent");
    let project = library.parent().expect("Library has project parent");
    if is_link(&std::fs::symlink_metadata(library)?) || !cache_dir.canonicalize()?.starts_with(project.canonicalize()?) {
        return Err(std::io::Error::other("Library/Cache must resolve inside the project directory"));
    }
    for entry in std::fs::read_dir(cache_dir)? {
        let path = entry?.path();
        if path == atlas_dir { continue; }
        let metadata = std::fs::symlink_metadata(&path)?;
        if metadata.is_dir() && !is_link(&metadata) { std::fs::remove_dir_all(&path)?; }
        else if is_link(&metadata) && path.is_dir() {
            #[cfg(windows)]
            std::fs::remove_dir(&path)?;
            #[cfg(not(windows))]
            std::fs::remove_file(&path)?;
        } else { std::fs::remove_file(&path)?; }
    }
    Ok(())
}

pub fn cook_project(project_dir: &Path, clean_cache: bool) -> Result<CookSummary, String> {
    let sprites = SpriteAssetIndex::scan(project_dir).map_err(|err| err.to_string())?;
    cook_with_sprite_index(project_dir, clean_cache, &sprites, None)
}

pub(crate) fn cook_with_sprite_index(project_dir: &Path, clean_cache: bool, sprites: &SpriteAssetIndex, authored: Option<&BTreeSet<SpriteKey>>) -> Result<CookSummary, String> {
    let t_cook = Instant::now();
    let tiles = TileAssetIndex::scan(project_dir).map_err(|err| err.to_string())?;
    let tile_dependencies = tiles.validate_sprite_dependencies(sprites).map_err(|err| err.to_string())?;
    let rule_tile_dependencies = tiles.validate_rule_tile_sprite_dependencies(sprites).map_err(|err| err.to_string())?;
    let sprite_normals = SpriteNormals::collect(sprites);
    let mut optional_broken = sprite_normals.broken_sources.clone();
    if !optional_broken.is_empty() {
        let scene_keys;
        let authored = match authored {
            Some(keys) => keys,
            None => {
                scene_keys = crate::runtime_payload::authored_sprite_keys(project_dir, sprites)?;
                &scene_keys
            }
        };
        for guid in authored.iter().map(|key| key.guid).chain(tile_dependencies.iter().map(|dep| dep.sprite.guid)).chain(rule_tile_dependencies.iter().map(|dep| dep.sprite.guid)) {
            let source = sprites.resolve(Some(guid), "").map_err(|err| err.to_string())?;
            optional_broken.remove(&source.relative);
        }
    }
    me_jobs::init_task_pools(me_jobs::TaskPoolConfig::default());
    let cache_dir = project_dir.join("Library").join("Cache");
    if clean_cache {
        let index = SpriteAtlasCatalog::index_path(project_dir);
        clean_cache_except_atlases(&cache_dir, index.parent().expect("atlas index has a parent")).map_err(|err| err.to_string())?;
    }
    let cache = Arc::new(
        CookCache::new(&cache_dir, 4 * 1024 * 1024 * 1024).map_err(|e| e.to_string())?,
    );

    let mut items = Vec::new();
    collect_sources(project_dir, project_dir, &cache_dir, &mut items);
    items.sort_by(|a, b| a.path().cmp(b.path()));

    let tex_count = Arc::new(AtomicUsize::new(0));
    let mesh_count = Arc::new(AtomicUsize::new(0));
    let tri_count = Arc::new(AtomicU64::new(0));
    let src_bytes = Arc::new(AtomicU64::new(0));
    let cooked_keys = Arc::new(std::sync::Mutex::new(Vec::<(bool, CookKey)>::new()));
    let errors = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let sprite_errors = Arc::new(std::sync::Mutex::new(Vec::<(String, String)>::new()));

    let pool = me_jobs::compute_pool();
    pool.scope(|s| {
        for item in &items {
            match item {
                SourceItem::Sprite { relative, .. } if optional_broken.contains(relative) => continue,
                SourceItem::Texture { relative, .. } if sprite_normals.skip_generic.contains(relative) => continue,
                _ => {}
            }
            let cache = Arc::clone(&cache);
            let tex_count = Arc::clone(&tex_count);
            let mesh_count = Arc::clone(&mesh_count);
            let tri_count = Arc::clone(&tri_count);
            let src_bytes = Arc::clone(&src_bytes);
            let cooked_keys = Arc::clone(&cooked_keys);
            let errors = Arc::clone(&errors);
            let sprite_errors = Arc::clone(&sprite_errors);
            let item = item.clone();

            s.spawn(async move {
                match item {
                    SourceItem::Atlas { .. } | SourceItem::Motion { .. } => {}
                    SourceItem::Sprite { path, relative } => {
                        if let Err(error) = (|| -> Result<(), me_asset::AssetError> {
                            let size = std::fs::metadata(&path)?.len();
                            src_bytes.fetch_add(size, Ordering::Relaxed);
                            let (meta, _) = import_sprite(&cache, &path, &relative)?;
                            let tag: &[u8] = if meta.sprite.srgb { b"sprite_rgba8_srgb" } else { b"sprite_rgba8_unorm" };
                            let key = CookKey::compute(&std::fs::read(&path)?, &[], tag);
                            tex_count.fetch_add(1, Ordering::Relaxed);
                            cooked_keys.lock().unwrap().push((true, key));
                            Ok(())
                        })() {
                            sprite_errors.lock().unwrap().push((relative, error.to_string()));
                        }
                    }
                    SourceItem::Texture { path, is_normal, .. } => {
                        let Ok(raw) = std::fs::read(&path) else {
                            return;
                        };
                        src_bytes.fetch_add(raw.len() as u64, Ordering::Relaxed);
                        let tag: &[u8] = if is_normal { b"bc5_mips" } else { b"bc7_srgb_mips" };
                        let key = CookKey::compute(&raw, &[], tag);
                        let res = if cache.contains(key) {
                            load_cooked_texture(&cache.path_for(key))
                        } else {
                            match image::load_from_memory(&raw) {
                                Ok(img) => {
                                    let rgba = img.to_rgba8();
                                    let (w, h) = rgba.dimensions();
                                    if is_normal {
                                        cook_texture_bc5_normal(&cache, key, w, h, &rgba, true)
                                    } else {
                                        cook_texture_bc7(&cache, key, w, h, &rgba, true, true)
                                    }
                                }
                                Err(e) => Err(me_asset::AssetError::Image(e)),
                            }
                        };
                        match res {
                            Ok(_) => {
                                tex_count.fetch_add(1, Ordering::Relaxed);
                                cooked_keys.lock().unwrap().push((true, key));
                            }
                            Err(e) => {
                                errors
                                    .lock()
                                    .unwrap()
                                    .push(format!("{}: {e}", path.display()));
                            }
                        }
                    }
                    SourceItem::Mesh { path } => {
                        let Ok(raw) = std::fs::read(&path) else {
                            return;
                        };
                        src_bytes.fetch_add(raw.len() as u64, Ordering::Relaxed);
                        let key = CookKey::compute(&raw, &[], b"gltf_mesh_v2");
                        match cook_gltf_mesh(&cache, key, &path) {
                            Ok(mesh) => {
                                mesh_count.fetch_add(1, Ordering::Relaxed);
                                tri_count
                                    .fetch_add((mesh.indices.len() / 3) as u64, Ordering::Relaxed);
                                cooked_keys.lock().unwrap().push((false, key));
                            }
                            Err(e) => {
                                errors
                                    .lock()
                                    .unwrap()
                                    .push(format!("{}: {e}", path.display()));
                            }
                        }
                    }
                }
            });
        }
    });
    let errs = errors.lock().unwrap();
    if !errs.is_empty() {
        tracing::warn!(count = errs.len(), first = %errs[0], "some assets failed to cook");
    }
    let mut sprite_failures = sprite_errors.lock().unwrap();
    if !sprite_failures.is_empty() {
        sprite_failures.sort_unstable();
        let errors: Vec<_> = sprite_failures.iter().map(|(relative, error)| {
            let dependents: Vec<_> = tile_dependencies.iter().filter(|dep| dep.sprite_path == *relative)
                .map(|dep| format!("Tile {} (GUID {}) -> Sprite {} #{}", dep.tile_path, dep.tile_guid, dep.sprite.guid, dep.sprite.slice_id))
                .chain(rule_tile_dependencies.iter().filter(|dep| dep.sprite_path == *relative).map(|dep| {
                    format!("RuleTile {} (GUID {}, {}) -> Sprite {} #{}", dep.tile_path, dep.tile_guid, rule_label(dep.rule_id), dep.sprite.guid, dep.sprite.slice_id)
                })).collect();
            if dependents.is_empty() { format!("{relative}: {error}") } else { format!("{} ({relative}): {error}", dependents.join(", ")) }
        }).collect();
        return Err(errors.join("; "));
    }
    let atlases = bake_sprite_atlases(project_dir, clean_cache).map_err(|error| error.to_string())?;
    let cook_seconds = t_cook.elapsed().as_secs_f64();

    // Measure warm rkyv + mmap parallel load across all cooked artifacts.
    let keys = cooked_keys.lock().unwrap().clone();
    let t_warm = Instant::now();
    pool.scope(|s| {
        for &(is_tex, key) in &keys {
            let path = cache.path_for(key);
            s.spawn(async move {
                if is_tex {
                    let _ = load_cooked_texture(&path);
                } else {
                    let _ = load_cooked_mesh(&path);
                }
            });
        }
    });
    let warm_load_ms = t_warm.elapsed().as_secs_f64() * 1000.0;

    let total_src = src_bytes.load(Ordering::Relaxed);
    let throughput_mb_s = if cook_seconds > 1e-6 {
        (total_src as f64 / (1024.0 * 1024.0)) / cook_seconds
    } else {
        0.0
    };

    if !tile_dependencies.is_empty() {
        println!("Validated {} Tile -> Sprite dependencies", tile_dependencies.len());
        for dep in &tile_dependencies {
            tracing::debug!(tile_guid = %dep.tile_guid, tile_path = %dep.tile_path, sprite_guid = %dep.sprite.guid, slice = dep.sprite.slice_id, sprite_path = %dep.sprite_path, "Tile -> Sprite");
            if dep.stale_sprite_path_hint {
                eprintln!("Tile {} has a stale Sprite path hint; Sprite {} #{} now resolves to {}", dep.tile_path, dep.sprite.guid, dep.sprite.slice_id, dep.sprite_path);
            }
        }
    }

    if !rule_tile_dependencies.is_empty() {
        println!("Validated {} RuleTile -> Sprite dependencies", rule_tile_dependencies.len());
        for dep in &rule_tile_dependencies {
            tracing::debug!(tile_guid = %dep.tile_guid, tile_path = %dep.tile_path, rule_id = ?dep.rule_id, sprite_guid = %dep.sprite.guid, slice = dep.sprite.slice_id, sprite_path = %dep.sprite_path, "RuleTile -> Sprite");
            if dep.stale_sprite_path_hint {
                eprintln!("RuleTile {} {} has a stale Sprite path hint; Sprite {} #{} now resolves to {}", dep.tile_path, rule_label(dep.rule_id), dep.sprite.guid, dep.sprite.slice_id, dep.sprite_path);
            }
        }
    }

    let baked_guids: BTreeSet<_> = atlases.iter().map(|atlas| atlas.atlas_guid).collect();
    let atlas_authors: BTreeMap<_, _> = items.iter().filter_map(|item| match item {
        SourceItem::Atlas { path, relative } if relative.starts_with("assets/") => {
            let guid = AssetMeta::read(path, relative, ImporterKind::SpriteAtlas).ok()?.guid;
            baked_guids.contains(&guid).then(|| (guid, relative.clone()))
        }
        _ => None,
    }).collect();
    let mut tile_payload: BTreeSet<_> = tile_dependencies.iter().flat_map(|dep| [dep.tile_path.clone(), dep.sprite_path.clone()])
        .chain(rule_tile_dependencies.iter().flat_map(|dep| [dep.tile_path.clone(), dep.sprite_path.clone()])).collect();
    if !tile_payload.is_empty() && !atlases.is_empty() {
        // Runtime validates the packed pages against their atlas authoring inputs.
        tile_payload.extend(atlas_authors.values().cloned());
        for entry in atlases.iter().flat_map(|atlas| &atlas.entries) {
            let source = sprites.resolve(Some(entry.key.guid), "").map_err(|error| error.to_string())?;
            tile_payload.insert(source.relative.clone());
        }
    }

    let mount = me_project::asset_mount(project_dir);
    let motion_payload = items.iter().filter_map(|item| match item {
        SourceItem::Motion { path, relative } if path.starts_with(&mount) && AssetMeta::sidecar_path(path).is_file() => Some(relative.clone()),
        _ => None,
    }).collect();

    Ok(CookSummary {
        textures_cooked: tex_count.load(Ordering::Relaxed),
        meshes_cooked: mesh_count.load(Ordering::Relaxed),
        sprite_atlases_cooked: atlases.len(),
        sprite_atlas_pages: atlases.iter().map(|atlas| atlas.pages.len()).sum(),
        tile_dependencies,
        rule_tile_dependencies,
        tile_payload,
        atlas_authors,
        sprite_normals,
        motion_payload,
        total_triangles: tri_count.load(Ordering::Relaxed),
        source_bytes: total_src,
        cook_seconds,
        throughput_mb_s,
        warm_load_ms,
        cache_dir: cache_dir.display().to_string(),
    })
}

fn rule_label(id: Option<u32>) -> String {
    id.map_or_else(|| "default Sprite".to_owned(), |id| format!("rule ID {id}"))
}
