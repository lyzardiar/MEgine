//! Parallel project asset cooker (`me-cli cook`) powered by `me_jobs` and `me_asset::CookCache`.

pub(crate) mod sources;
mod rule_tile_variants;

use crate::audio_assets::{self, CookedAudio};
use crate::package_scenes::PackageScenes;
use crate::sprite_normals::{AuthoredSprites, Collection, SpriteNormals};
use crate::font_pack::FontPack;
use crate::localization_pack::LocalizationPack;
use me_asset::{
    AssetMeta, CookCache, CookKey, ImporterKind, MeshCompression, MeshPlatformTarget, RuleTileSpriteDependency, SpriteAssetIndex, SpriteAtlasCatalog, TileAnimationFrameWarning, TileAssetIndex, TileSpriteDependency, cook_gltf_mesh_bytes_at,
    import_sprite_readonly, load_cooked_mesh, load_cooked_texture, mesh_cook_key, texture_import::cook_native_texture,
};
use me_asset::sprite_atlas::bake_sprite_atlases_for_cook_with_tile_fallbacks;
use me_base::AssetGuid;
use me_project::{Project, ProjectError};
use me_project::active_lock::{ActiveRole, ExclusiveProjectLock, SharedProjectLock, verify_delegated_lock_tx};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;
pub(crate) use me_asset::meta::legacy_texture_is_normal as is_normal_map;
pub(crate) use sources::is_link;
pub(crate) use rule_tile_variants::RuleTileVariantDependency;
use sources::{SourceItem, collect_sources};

#[derive(Clone, Debug, Default, Serialize)]
pub struct CookSummary {
    #[serde(skip)]
    pub(crate) localization: LocalizationPack,
    #[serde(default)]
    pub fonts_packaged: usize,
    #[serde(default)]
    pub font_bytes: u64,
    pub textures_cooked: usize,
    #[serde(skip)]
    pub(crate) texture_cache_files: BTreeMap<String, PathBuf>,
    pub meshes_cooked: usize,
    pub audio_clips_cooked: usize,
    #[serde(skip)]
    pub(crate) audio: Vec<CookedAudio>,
    pub sprite_atlases_cooked: usize,
    pub sprite_atlas_pages: usize,
    pub tile_dependencies: Vec<TileSpriteDependency>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tile_animation_frame_warnings: Vec<TileAnimationFrameWarning>,
    pub rule_tile_dependencies: Vec<RuleTileSpriteDependency>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rule_tile_variant_dependencies: Vec<RuleTileVariantDependency>,
    #[serde(skip)]
    pub(crate) tile_payload: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) atlas_authors: BTreeMap<AssetGuid, String>,
    #[serde(skip)]
    pub(crate) sprite_normals: SpriteNormals,
    pub total_triangles: u64,
    pub source_bytes: u64,
    pub cook_seconds: f64,
    pub throughput_mb_s: f64,
    pub warm_load_ms: f64,
    pub cache_dir: String,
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
    cook_locked(project_dir, clean_cache, None, false).map_err(|err| err.to_string())
}

pub(crate) fn cook_project_bench(project_dir: &Path, clean_cache: bool) -> Result<CookSummary, String> {
    cook_locked(project_dir, clean_cache, None, true).map_err(|err| err.to_string())
}

pub(crate) fn cook_locked(project_dir: &Path, clean_cache: bool, delegation: Option<&str>, bench_warm_load: bool) -> me_project::Result<CookSummary> {
    let path = me_project::cache_paths::to_verbatim_fs_path(project_dir)
        .map_err(|err| ProjectError::at("ProjectUnreadable", project_dir, err))?;
    let root = if delegation.is_some() { Project::open(&path)?.root }
        else { path.canonicalize().map_err(|err| ProjectError::at("ProjectUnreadable", &path, err))? };
    let (_shared, _exclusive, _lease);
    if let Some(token) = delegation {
        if !clean_cache { return Err(ProjectError::new("CacheInUse", "Hub rebuild requires cook --clean")); }
        _lease = verify_delegated_lock_tx(&root, token)?;
    } else if clean_cache {
        _exclusive = ExclusiveProjectLock::acquire(&root, ActiveRole::Cli, "CookClean", None)?;
        let cache = root.join("Library/Cache");
        me_project::cache_journal::preflight_cache_tree(&root, &cache, false, false)?;
    } else {
        _shared = SharedProjectLock::acquire(&root, ActiveRole::Cli, "Cook")?;
    }
    crate::render_texture_pkg::validate_metadata(&root)?;
    let failed = |message| ProjectError::new("CookFailed", message);
    me_asset::project_data::validate(&root).map_err(|error| failed(error.to_string()))?;
    let sprites = SpriteAssetIndex::scan(&root).map_err(|err| failed(err.to_string()))?;
    let scenes = PackageScenes::read(&root, false).map_err(|error| failed(error.into()))?;
    let _raw_images = crate::raw_image_pkg::RawImagePack::collect(&root, scenes.iter()).map_err(failed)?;
    let fonts = FontPack::collect(&root, false, scenes.iter()).map_err(failed)?;
    let authored = AuthoredSprites::collect(&root, &sprites, &scenes.startup, scenes.iter(), Collection::Legacy).map_err(|error| failed(error.into()))?;
    let mut summary = cook_impl(&root, clean_cache, delegation.is_some(), &sprites, &authored, None, false, bench_warm_load).map_err(failed)?;
    scenes.materials.publish(&root.join("Library/Cache")).map_err(failed)?;
    summary.fonts_packaged = fonts.count();
    summary.font_bytes = fonts.bytes();
    Ok(summary)
}

pub(crate) fn cook_with_sprites(project_dir: &Path, clean_cache: bool, sprites: &SpriteAssetIndex, authored: &AuthoredSprites) -> Result<CookSummary, String> {
    cook_impl(project_dir, clean_cache, false, sprites, authored, None, true, false)
}

pub(crate) fn cook_web_sprites(project_dir: &Path, sprites: &SpriteAssetIndex, authored: &AuthoredSprites, cache: &Path) -> Result<CookSummary, String> {
    cook_impl(project_dir, false, false, sprites, authored, Some(cache), false, false)
}

fn cook_impl(project_dir: &Path, clean_cache: bool, delegated: bool, sprites: &SpriteAssetIndex, authored: &AuthoredSprites, web_cache: Option<&Path>, desktop: bool, bench_warm_load: bool) -> Result<CookSummary, String> {
    let t_cook = Instant::now();
    let tiles = TileAssetIndex::scan(project_dir).map_err(|err| err.to_string())?;
    let (used_rules, rule_tile_variant_dependencies) = rule_tile_variants::collect(&tiles, sprites, &authored.tiles)?;
    let mut tile_report = tiles.check_sprite_dependencies(sprites).map_err(|err| err.to_string())?;
    let rule_tile_dependencies = tiles.validate_rule_tile_sprite_dependencies(sprites).map_err(|err| err.to_string())?;
    let sources_with_bad_frames: Vec<_> = tile_report.frame_warnings.iter().filter_map(|warning| {
        let source = sprites.resolve(Some(warning.sprite.guid), &warning.sprite_path).ok()?;
        Some((source, warning.sprite.slice_id))
    }).collect();
    let mut bad_slice_sources = BTreeMap::<_, BTreeSet<_>>::new();
    for &(source, slice_id) in &sources_with_bad_frames {
        if source.meta.sprite.slices.iter().any(|slice| slice.id == slice_id) && !rule_tile_dependencies.iter().any(|dep| dep.sprite_path == source.relative) {
            bad_slice_sources.entry(source.relative.as_str()).or_default().insert(slice_id);
        }
    }
    let mut sprite_normals = SpriteNormals::collect(sprites);
    if !sprite_normals.unavailable.is_empty() {
        let required: BTreeSet<_> = authored.required.iter().copied().chain(tile_report.dependencies.iter().map(|dep| dep.sprite.guid))
            .chain(rule_tile_dependencies.iter().map(|dep| dep.sprite.guid))
            .chain(rule_tile_variant_dependencies.iter().flat_map(|variant| variant.sprites.iter().map(|dep| dep.sprite.guid))).collect();
        sprite_normals.unavailable.retain(|(guid, _)| guid.is_none_or(|guid| !required.contains(&guid)));
        sprite_normals.broken_sources.retain(|_, guid| !required.contains(guid));
    }
    me_jobs::init_task_pools(me_jobs::TaskPoolConfig::default());
    let cache_dir = web_cache.map(Path::to_owned).unwrap_or_else(|| project_dir.join("Library/Cache"));
    if clean_cache {
        let index = SpriteAtlasCatalog::index_path(project_dir);
        clean_cache_except_atlases(&cache_dir, index.parent().expect("atlas index has a parent")).map_err(|err| err.to_string())?;
    }
    let cache = Arc::new(
        CookCache::new(&cache_dir, 4 * 1024 * 1024 * 1024).map_err(|e| e.to_string())?,
    );
    let localization = if web_cache.is_none() { LocalizationPack::cook(project_dir, &cache)? } else { LocalizationPack::default() };

    let mut items = Vec::new();
    let mount = me_project::asset_mount(project_dir);
    let source_root = if delegated && mount.is_dir() { mount.clone() } else { project_dir.to_owned() };
    collect_sources(project_dir, &source_root, clean_cache, &mount, web_cache.is_none(), &mut items).map_err(|err| format!("enumerate Cook sources: {err}"))?;
    items.sort_by(|a, b| a.path().cmp(b.path()));

    let tex_count = Arc::new(AtomicUsize::new(0));
    let mesh_count = Arc::new(AtomicUsize::new(0));
    let tri_count = Arc::new(AtomicU64::new(0));
    let src_bytes = Arc::new(AtomicU64::new(0));
    let cooked_keys = Arc::new(std::sync::Mutex::new(Vec::<(Option<String>, CookKey)>::new()));
    let errors = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let audio_results = Arc::new(std::sync::Mutex::new(Vec::new()));
    let sprite_errors = Arc::new(std::sync::Mutex::new(Vec::<(String, me_asset::AssetError)>::new()));

    let pool = me_jobs::compute_pool();
    pool.scope(|s| {
        for item in items.iter().filter(|_| web_cache.is_none()) {
            match item {
                SourceItem::Sprite { relative, .. } if sprite_normals.broken_sources.contains_key(relative) => continue,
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
            let audio_results = Arc::clone(&audio_results);
            let sprite_errors = Arc::clone(&sprite_errors);
            let cache_dir_for_audio = &cache_dir;
            let item = item.clone();
            let bad_slice_sources = &bad_slice_sources;

            s.spawn(async move {
                match item {
                    SourceItem::Atlas { .. } => {}
                    SourceItem::Audio { path, relative } => {
                        let output = audio_assets::cook(&cache, cache_dir_for_audio, &path, &relative);
                        if let Ok((_, size)) = &output { src_bytes.fetch_add(*size, Ordering::Relaxed); }
                        audio_results.lock().unwrap().push((relative, output.map(|(clip, _)| clip)));
                    }
                    SourceItem::Sprite { path, relative } => {
                        if let Err(error) = (|| -> Result<(), me_asset::AssetError> {
                            let size = std::fs::metadata(&path)?.len();
                            src_bytes.fetch_add(size, Ordering::Relaxed);
                            let key = match import_sprite_readonly(&cache, &path, &relative) {
                                Ok((_, _, key)) => key,
                                // A malformed frame rectangle must not discard the valid pixels needed by the base.
                                Err(error @ me_asset::AssetError::InvalidSprite(_)) => {
                                    let Some(bad_slices) = bad_slice_sources.get(relative.as_str()) else { return Err(error); };
                                    let mut meta = AssetMeta::read(&path, &relative, ImporterKind::Sprite)?;
                                    let bytes = std::fs::read(&path)?;
                                    let (key, texture) = me_asset::cooker::cook_sprite_with_key_at(&path, &cache, &bytes, &meta.sprite)?;
                                    meta.sprite.slices.retain(|slice| !bad_slices.contains(&slice.id));
                                    meta.sprite.validate([texture.width, texture.height])?;
                                    key
                                }
                                Err(error) => return Err(error),
                            };
                            tex_count.fetch_add(1, Ordering::Relaxed);
                            cooked_keys.lock().unwrap().push((Some(relative.clone()), key));
                            Ok(())
                        })() {
                            sprite_errors.lock().unwrap().push((relative, error));
                        }
                    }
                    SourceItem::Texture { path, relative, settings } => {
                        let raw = match std::fs::read(&path) {
                            Ok(raw) => raw,
                            Err(err) => { errors.lock().unwrap().push(format!("{}: {err}", me_project::cache_paths::display(&path))); return; }
                        };
                        src_bytes.fetch_add(raw.len() as u64, Ordering::Relaxed);
                        match cook_native_texture(&cache, &path, &raw, settings) {
                            Ok((key, _)) => {
                                tex_count.fetch_add(1, Ordering::Relaxed);
                                cooked_keys.lock().unwrap().push((Some(relative), key));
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
                        let raw = match std::fs::read(&path) {
                            Ok(raw) => raw,
                            Err(err) => { errors.lock().unwrap().push(format!("{}: {err}", me_project::cache_paths::display(&path))); return; }
                        };
                        if desktop && let Err(error) = crate::build_cmd::windows_package::validate_model_dependencies(project_dir, &path, &raw) {
                            errors.lock().unwrap().push(error);
                            return;
                        }
                        src_bytes.fetch_add(raw.len() as u64, Ordering::Relaxed);
                        let relative = path.strip_prefix(project_dir).unwrap_or(&path).to_string_lossy().replace('\\', "/");
                        let compression = match resolve_mesh_compression(&path, &relative, MeshPlatformTarget::Desktop) {
                            Ok(compression) => compression,
                            Err(e) => {
                                errors.lock().unwrap().push(format!("{}: {e}", path.display()));
                                return;
                            }
                        };
                        let key = mesh_cook_key(&raw, compression);
                        let cooked = cook_gltf_mesh_bytes_at(&cache, key, &path, &raw, compression);
                        match cooked {
                            Ok(mesh) => {
                                mesh_count.fetch_add(1, Ordering::Relaxed);
                                tri_count
                                    .fetch_add((mesh.indices.len() / 3) as u64, Ordering::Relaxed);
                                cooked_keys.lock().unwrap().push((None, key));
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
    let mut errs = errors.lock().unwrap();
    let mut sprite_failures = sprite_errors.lock().unwrap();
    if !sprite_failures.is_empty() {
        sprite_failures.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let mut failed_frame_sources = BTreeMap::new();
        errs.extend(sprite_failures.iter().filter_map(|(relative, error)| {
            let tile_refs = || tile_report.dependencies.iter().filter(|dep| dep.sprite_path == *relative);
            let rule_refs = || rule_tile_dependencies.iter().filter(|dep| dep.sprite_path == *relative);
            let used_by_frame = tile_refs().any(|dep| dep.frame_index.is_some()) || sources_with_bad_frames.iter().any(|(source, _)| source.relative == *relative);
            let frame_source_failed = match error {
                // A valid image header can mask an undecodable pixel payload.
                me_asset::AssetError::Image(_) => used_by_frame,
                me_asset::AssetError::InvalidSprite(_) => bad_slice_sources.contains_key(relative.as_str()) && tile_refs().next().is_none(),
                _ => false,
            };
            if frame_source_failed && !tile_refs().any(|dep| dep.frame_index.is_none()) && rule_refs().next().is_none() {
                failed_frame_sources.insert(relative.as_str(), error);
                return None;
            }
            let dependents: Vec<_> = tile_refs()
                .map(|dep| format!("Tile {} (GUID {}) -> Sprite {} #{}", dep.tile_path, dep.tile_guid, dep.sprite.guid, dep.sprite.slice_id))
                .chain(rule_refs().map(|dep| {
                    format!("RuleTile {} (GUID {}, {}) -> Sprite {} #{}", dep.tile_path, dep.tile_guid, rule_label(dep.rule_id), dep.sprite.guid, dep.sprite.slice_id)
                })).collect();
            Some(if dependents.is_empty() { format!("{relative}: {error}") } else { format!("{} ({relative}): {error}", dependents.join(", ")) })
        }));
        tile_report = tiles.check_sprite_dependencies_with(sprites, |source| {
            if let Some(error) = failed_frame_sources.get(source.relative.as_str()) {
                return Err(me_asset::AssetError::InvalidSprite(error.to_string()));
            }
            source.dimensions()
        }).map_err(|err| err.to_string())?;
    }
    if !errs.is_empty() {
        errs.sort_unstable();
        return Err(errs.join("\n"));
    }
    let tile_dependencies = tile_report.dependencies;
    let tile_animation_frame_warnings = tile_report.frame_warnings;
    for warning in &tile_animation_frame_warnings { eprintln!("warning: {warning}"); }
    let missing_tile_slices = tile_animation_frame_warnings.iter().map(|warning| warning.sprite).collect();
    let atlases = match web_cache {
        Some(cache) => me_asset::sprite_atlas::bake_sprite_atlases_for_web(project_dir, &cache.join("sprite-atlas"), &sprite_normals.unavailable, &missing_tile_slices),
        None => bake_sprite_atlases_for_cook_with_tile_fallbacks(project_dir, clean_cache, &sprite_normals.unavailable, &missing_tile_slices),
    }.map_err(|error| error.to_string())?;
    // A skipped atlas can contain an unavailable optional normal. Baking still
    // validates every required atlas and the Hub verifies the published catalog.
    if delegated && sprite_normals.unavailable.is_empty() && atlases.len() != items.iter().filter(|item| matches!(item, SourceItem::Atlas { .. })).count() {
        return Err("Cook did not rebuild every authored Sprite Atlas".into());
    }
    let audio = audio_assets::validate(std::mem::take(&mut *audio_results.lock().unwrap()))?;
    sprite_normals.report();
    let cook_seconds = t_cook.elapsed().as_secs_f64();

    let keys = std::mem::take(&mut *cooked_keys.lock().unwrap());
    let warm_load_ms = if bench_warm_load {
        // Measure warm rkyv + mmap parallel load across all cooked artifacts when requested.
        let t_warm = Instant::now();
        pool.scope(|s| {
            for (source, key) in &keys {
                let is_tex = source.is_some();
                let path = cache.path_for(*key);
                s.spawn(async move {
                    if is_tex {
                        let _ = load_cooked_texture(&path);
                    } else {
                        let _ = load_cooked_mesh(&path);
                    }
                });
            }
        });
        t_warm.elapsed().as_secs_f64() * 1000.0
    } else {
        0.0
    };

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

    if !rule_tile_variant_dependencies.is_empty() {
        println!("Validated {} RuleTileVariant assets", rule_tile_variant_dependencies.len());
    }
    let tile_payload = tile_dependencies.iter().map(|dep| dep.tile_path.clone())
        .chain(rule_tile_dependencies.iter().filter(|dep| used_rules.contains(&dep.tile_guid)).map(|dep| dep.tile_path.clone()))
        .chain(rule_tile_variant_dependencies.iter().flat_map(|variant| [variant.variant_path.clone(), variant.base_path.clone()])).collect();
    let published: BTreeSet<_> = atlases.iter().map(|atlas| atlas.atlas_guid).collect();
    let mount = me_project::asset_mount(project_dir);
    let atlas_authors = items.iter().filter_map(|item| match item {
        SourceItem::Atlas { path, relative } if path.starts_with(&mount) && AssetMeta::sidecar_path(path).is_file() => {
            let meta = AssetMeta::read(path, relative, ImporterKind::SpriteAtlas).ok()?;
            published.contains(&meta.guid).then(|| (meta.guid, relative.clone()))
        }
        _ => None,
    }).collect();

    Ok(CookSummary {
        localization,
        fonts_packaged: 0,
        font_bytes: 0,
        textures_cooked: tex_count.load(Ordering::Relaxed),
        texture_cache_files: keys.into_iter().filter_map(|(source, key)| source.map(|name| (name, cache.path_for(key)))).collect(),
        meshes_cooked: mesh_count.load(Ordering::Relaxed),
        audio_clips_cooked: audio.len(),
        audio,
        sprite_atlases_cooked: atlases.len(),
        sprite_atlas_pages: atlases.iter().map(|atlas| atlas.pages.len()).sum(),
        tile_dependencies,
        tile_animation_frame_warnings,
        rule_tile_dependencies,
        rule_tile_variant_dependencies,
        tile_payload,
        atlas_authors,
        sprite_normals,
        total_triangles: tri_count.load(Ordering::Relaxed),
        source_bytes: total_src,
        cook_seconds,
        throughput_mb_s,
        warm_load_ms,
        cache_dir: me_project::cache_paths::display(&cache_dir),
    })
}

fn resolve_mesh_compression(path: &Path, relative: &str, target: MeshPlatformTarget) -> Result<MeshCompression, me_asset::AssetError> {
    match AssetMeta::read(path, relative, ImporterKind::GltfMesh) {
        Ok(meta) => Ok(meta.mesh.map_or(MeshCompression::Off, |settings| settings.effective_compression(target))),
        Err(me_asset::AssetError::Io(ref err)) if err.kind() == std::io::ErrorKind::NotFound => Ok(MeshCompression::Off),
        Err(err) => Err(err),
    }
}

fn rule_label(id: Option<u32>) -> String {
    id.map_or_else(|| "default Sprite".to_owned(), |id| format!("rule ID {id}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_asset::MeshImportSettings;

    fn test_quad_glb() -> Vec<u8> {
        // 4 vertices + 2 triangles so quantized payload is clearly smaller than uncompressed f32 vertices.
        let model = serde_json::json!({
            "asset": { "version": "2.0" },
            "buffers": [{ "byteLength": 60 }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": 0, "byteLength": 48 },
                { "buffer": 0, "byteOffset": 48, "byteLength": 12 }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3", "min": [0, 0, 0], "max": [1, 1, 0] },
                { "bufferView": 1, "componentType": 5123, "count": 6, "type": "SCALAR" }
            ],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "indices": 1 }] }]
        });
        let mut json = serde_json::to_vec(&model).unwrap();
        json.resize(json.len().next_multiple_of(4), b' ');
        let mut bin = Vec::with_capacity(60);
        for v in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0] {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        for i in [0u16, 1, 2, 0, 2, 3] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let mut bytes = b"glTF".to_vec();
        bytes.extend_from_slice(&2u32.to_le_bytes());
        bytes.extend_from_slice(&((28 + json.len() + bin.len()) as u32).to_le_bytes());
        bytes.extend_from_slice(&(json.len() as u32).to_le_bytes());
        bytes.extend_from_slice(b"JSON");
        bytes.extend_from_slice(&json);
        bytes.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        bytes.extend_from_slice(b"BIN\0");
        bytes.extend_from_slice(&bin);
        bytes
    }

    #[test]
    fn cook_mesh_with_medium_compression_is_smaller_and_decodes_cleanly() {
        let dir = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = dir.path().join("project");
        let scene_dir = project.join("assets/scenes");
        let model_path = project.join("assets/models/quad.glb");
        std::fs::create_dir_all(&scene_dir).unwrap();
        std::fs::create_dir_all(model_path.parent().unwrap()).unwrap();
        let raw = test_quad_glb();
        std::fs::write(&model_path, &raw).unwrap();
        let scene_path = scene_dir.join("Main.mscene.ron");
        let scene_ron = format!(
            r#"(schema_version:{},name:"CookMesh",entities:[])"#,
            me_scene::SCENE_SCHEMA_VERSION
        );
        std::fs::write(&scene_path, scene_ron).unwrap();
        AssetMeta::for_path("assets/scenes/Main.mscene.ron", ImporterKind::Scene)
            .write(&scene_path)
            .unwrap();
        std::fs::write(
            project.join(me_project::PROJECT_FILE),
            r#"(name:"CookMesh",engine_version:"2.0.0-alpha.0",startup_scene:"assets/scenes/Main.mscene.ron")"#,
        )
        .unwrap();

        let mut meta = AssetMeta::for_path("assets/models/quad.glb", ImporterKind::GltfMesh);
        meta.mesh = Some(MeshImportSettings {
            compression: MeshCompression::Off,
            ..Default::default()
        });
        meta.write(&model_path).unwrap();
        let summary_off = cook_project(&project, true).unwrap();
        assert_eq!(summary_off.meshes_cooked, 1);
        assert_eq!(summary_off.warm_load_ms, 0.0);
        let cache = CookCache::new(project.join("Library/Cache"), u64::MAX).unwrap();
        let off_path = cache.path_for(mesh_cook_key(&raw, MeshCompression::Off));
        let off_bytes = std::fs::read(&off_path).unwrap();

        meta.mesh = Some(MeshImportSettings {
            compression: MeshCompression::Medium,
            ..Default::default()
        });
        meta.write(&model_path).unwrap();
        let summary_med = cook_project(&project, true).unwrap();
        assert_eq!(summary_med.meshes_cooked, 1);
        let med_path = cache.path_for(mesh_cook_key(&raw, MeshCompression::Medium));
        let med_bytes = std::fs::read(&med_path).unwrap();

        assert!(
            med_bytes.len() < off_bytes.len(),
            "expected Medium ({}) < Off ({})",
            med_bytes.len(),
            off_bytes.len()
        );
        let decoded = load_cooked_mesh(&med_path).unwrap();
        assert_eq!(decoded.vertices.len(), 4);
        assert_eq!(decoded.indices, vec![0, 1, 2, 0, 2, 3]);
    }

    #[test]
    fn cook_external_bin_gltf_with_medium_compression_decodes_cleanly() {
        let dir = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = dir.path().join("project");
        let scene_dir = project.join("assets/scenes");
        let model_dir = project.join("assets/models");
        let gltf_path = model_dir.join("quad.gltf");
        let bin_path = model_dir.join("quad.bin");
        std::fs::create_dir_all(&scene_dir).unwrap();
        std::fs::create_dir_all(&model_dir).unwrap();

        let mut bin = Vec::with_capacity(60);
        for v in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0] {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        for i in [0u16, 1, 2, 0, 2, 3] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        std::fs::write(&bin_path, &bin).unwrap();

        let model = serde_json::json!({
            "asset": { "version": "2.0" },
            "buffers": [{ "uri": "quad.bin", "byteLength": 60 }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": 0, "byteLength": 48 },
                { "buffer": 0, "byteOffset": 48, "byteLength": 12 }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3", "min": [0, 0, 0], "max": [1, 1, 0] },
                { "bufferView": 1, "componentType": 5123, "count": 6, "type": "SCALAR" }
            ],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "indices": 1 }] }]
        });
        let gltf_raw = serde_json::to_vec(&model).unwrap();
        std::fs::write(&gltf_path, &gltf_raw).unwrap();

        let scene_path = scene_dir.join("Main.mscene.ron");
        let scene_ron = format!(
            r#"(schema_version:{},name:"CookGltf",entities:[])"#,
            me_scene::SCENE_SCHEMA_VERSION
        );
        std::fs::write(&scene_path, scene_ron).unwrap();
        AssetMeta::for_path("assets/scenes/Main.mscene.ron", ImporterKind::Scene)
            .write(&scene_path)
            .unwrap();
        std::fs::write(
            project.join(me_project::PROJECT_FILE),
            r#"(name:"CookGltf",engine_version:"2.0.0-alpha.0",startup_scene:"assets/scenes/Main.mscene.ron")"#,
        )
        .unwrap();

        let mut meta = AssetMeta::for_path("assets/models/quad.gltf", ImporterKind::GltfMesh);
        meta.mesh = Some(MeshImportSettings {
            compression: MeshCompression::Medium,
            ..Default::default()
        });
        meta.write(&gltf_path).unwrap();

        let summary = cook_project(&project, true).unwrap();
        assert_eq!(summary.meshes_cooked, 1);
        let cache = CookCache::new(project.join("Library/Cache"), u64::MAX).unwrap();
        let med_path = cache.path_for(mesh_cook_key(&gltf_raw, MeshCompression::Medium));
        let decoded = load_cooked_mesh(&med_path).unwrap();
        assert_eq!(decoded.vertices.len(), 4);
        assert_eq!(decoded.indices, vec![0, 1, 2, 0, 2, 3]);
    }

    #[test]
    fn cook_non_clean_fails_on_corrupt_asset() {
        let dir = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = dir.path().join("project");
        let scene_dir = project.join("assets/scenes");
        let bad_tex = project.join("assets/bad.png");
        std::fs::create_dir_all(&scene_dir).unwrap();
        let scene_path = scene_dir.join("Main.mscene.ron");
        let scene_ron = format!(
            r#"(schema_version:{},name:"CookErr",entities:[])"#,
            me_scene::SCENE_SCHEMA_VERSION
        );
        std::fs::write(&scene_path, scene_ron).unwrap();
        AssetMeta::for_path("assets/scenes/Main.mscene.ron", ImporterKind::Scene)
            .write(&scene_path)
            .unwrap();
        std::fs::write(
            project.join(me_project::PROJECT_FILE),
            r#"(name:"CookErr",engine_version:"2.0.0-alpha.0",startup_scene:"assets/scenes/Main.mscene.ron")"#,
        )
        .unwrap();
        std::fs::write(&bad_tex, b"not a valid png").unwrap();

        let err = cook_project(&project, false).unwrap_err();
        assert!(err.contains("bad.png"), "expected bad.png error, got: {err}");
    }
}
