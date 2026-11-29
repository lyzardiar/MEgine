//! Parallel project asset cooker (`me-cli cook`) powered by `me_jobs` and `me_asset::CookCache`.

use me_asset::{
    cook_gltf_mesh, cook_texture_bc5_normal, cook_texture_bc7, load_cooked_mesh,
    load_cooked_texture, CookCache, CookKey,
};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone, Debug, Default, Serialize)]
pub struct CookSummary {
    pub textures_cooked: usize,
    pub meshes_cooked: usize,
    pub total_triangles: u64,
    pub source_bytes: u64,
    pub cook_seconds: f64,
    pub throughput_mb_s: f64,
    pub warm_load_ms: f64,
    pub cache_dir: String,
}

#[derive(Clone)]
enum SourceItem {
    Texture { path: PathBuf, is_normal: bool },
    Mesh { path: PathBuf },
}

fn collect_sources(root: &Path, out: &mut Vec<SourceItem>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if name.starts_with('.') || name == "target" {
                continue;
            }
            collect_sources(&p, out);
        } else if p.is_file() {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            match ext.as_str() {
                "png" | "jpg" | "jpeg" | "tga" | "webp" => {
                    let stem = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let is_normal = stem.ends_with("_norm")
                        || stem.ends_with("_normal")
                        || stem.contains("normal");
                    out.push(SourceItem::Texture { path: p, is_normal });
                }
                "glb" | "gltf" => {
                    out.push(SourceItem::Mesh { path: p });
                }
                _ => {}
            }
        }
    }
}

pub fn cook_project(project_dir: &Path, clean_cache: bool) -> Result<CookSummary, String> {
    me_jobs::init_task_pools(me_jobs::TaskPoolConfig::default());
    let cache_dir = project_dir.join(".mengine").join("cache");
    if clean_cache && cache_dir.exists() {
        let _ = std::fs::remove_dir_all(&cache_dir);
    }
    let cache = Arc::new(
        CookCache::new(&cache_dir, 4 * 1024 * 1024 * 1024).map_err(|e| e.to_string())?,
    );

    let mut items = Vec::new();
    collect_sources(project_dir, &mut items);
    items.sort_by(|a, b| {
        let pa = match a {
            SourceItem::Texture { path, .. } | SourceItem::Mesh { path } => path,
        };
        let pb = match b {
            SourceItem::Texture { path, .. } | SourceItem::Mesh { path } => path,
        };
        pa.cmp(pb)
    });

    let tex_count = Arc::new(AtomicUsize::new(0));
    let mesh_count = Arc::new(AtomicUsize::new(0));
    let tri_count = Arc::new(AtomicU64::new(0));
    let src_bytes = Arc::new(AtomicU64::new(0));
    let cooked_keys = Arc::new(std::sync::Mutex::new(Vec::<(bool, CookKey)>::new()));
    let errors = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));

    let t_cook = Instant::now();
    let pool = me_jobs::compute_pool();
    pool.scope(|s| {
        for item in &items {
            let cache = Arc::clone(&cache);
            let tex_count = Arc::clone(&tex_count);
            let mesh_count = Arc::clone(&mesh_count);
            let tri_count = Arc::clone(&tri_count);
            let src_bytes = Arc::clone(&src_bytes);
            let cooked_keys = Arc::clone(&cooked_keys);
            let errors = Arc::clone(&errors);
            let item = item.clone();

            s.spawn(async move {
                match item {
                    SourceItem::Texture { path, is_normal } => {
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
    let cook_seconds = t_cook.elapsed().as_secs_f64();

    let errs = errors.lock().unwrap();
    if !errs.is_empty() {
        tracing::warn!(count = errs.len(), first = %errs[0], "some assets failed to cook");
    }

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

    Ok(CookSummary {
        textures_cooked: tex_count.load(Ordering::Relaxed),
        meshes_cooked: mesh_count.load(Ordering::Relaxed),
        total_triangles: tri_count.load(Ordering::Relaxed),
        source_bytes: total_src,
        cook_seconds,
        throughput_mb_s,
        warm_load_ms,
        cache_dir: cache_dir.display().to_string(),
    })
}
