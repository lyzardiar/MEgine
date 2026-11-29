//! Asset database half of `EditorState`: path helpers, cached directory scan / recursive index,
//! Project-panel folder navigation + favorites/search, and opening assets (scenes, models, scripts).

use crate::asset_import;
use crate::state::{AssetFavorite, AssetTypeFilter, DiskAssetEntry, EditorState};
use me_agent::ContextAttachment;
use me_app::App;
use me_render::SceneRenderer;
use me_scene::{load_scene_ron, restore_scene_snapshot};
use std::path::{Path, PathBuf};

impl EditorState {
    /// `project_root`-relative display path with forward slashes.
    pub fn rel_path(&self, p: &Path) -> String {
        p.strip_prefix(&self.project_root).unwrap_or(p).to_string_lossy().replace('\\', "/")
    }

    /// Path relative to the asset DB root, prefixed with `assets` (e.g. `assets/Models/x.glb`).
    pub fn asset_rel(&self, p: &Path) -> String {
        match p.strip_prefix(&self.assets_root) {
            Ok(r) if r.as_os_str().is_empty() => "assets".into(),
            Ok(r) => format!("assets/{}", r.to_string_lossy().replace('\\', "/")),
            Err(_) => self.rel_path(p),
        }
    }

    pub fn navigate_to_subdir(&mut self, rel: &str) {
        let dir = if rel.is_empty() { self.assets_root.clone() } else { self.assets_root.join(rel) };
        if dir.is_dir() {
            self.open_folder(dir);
        }
    }

    fn read_dir_entries(dir: &Path) -> Vec<DiskAssetEntry> {
        let mut out = Vec::new();
        let Ok(rd) = std::fs::read_dir(dir) else { return out };
        for entry in rd.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name == "target" || name.ends_with(".meta") { continue; }
            let is_dir = p.is_dir();
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            out.push(DiskAssetEntry { name, path: p, is_dir, ext });
        }
        out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase())));
        out
    }

    /// Cached directory listing (filled lazily; cleared by `refresh_assets`).
    pub fn dir_entries(&mut self, dir: &Path) -> Vec<DiskAssetEntry> {
        if let Some(v) = self.dir_cache.get(dir) {
            return v.clone();
        }
        let v = Self::read_dir_entries(dir);
        self.dir_cache.insert(dir.to_path_buf(), v.clone());
        v
    }

    /// Re-scan the asset DB: clears listing cache and rebuilds the recursive index (favorites / search).
    pub fn refresh_assets(&mut self) {
        self.dir_cache.clear();
        self.asset_index.clear();
        self.asset_children.clear();
        let mut stack = vec![self.assets_root.clone()];
        while let Some(d) = stack.pop() {
            let mut kids = Vec::new();
            for e in Self::read_dir_entries(&d) {
                if e.is_dir {
                    stack.push(e.path.clone());
                }
                kids.push(self.asset_index.len());
                self.asset_index.push(e);
            }
            self.asset_children.insert(d, kids);
            if self.asset_index.len() > 20_000 {
                break;
            }
        }
        self.refresh_disk_entries();
    }

    pub fn refresh_disk_entries(&mut self) {
        let dir = self.current_dir.clone();
        self.disk_entries = self.dir_entries(&dir);
    }

    /// Show `dir` in the Project panel and expand it (and its ancestors) in both trees.
    pub fn open_folder(&mut self, dir: PathBuf) {
        let mut p = dir.as_path();
        while p.starts_with(&self.assets_root) {
            self.expanded_dirs.insert(p.to_path_buf());
            match p.parent() {
                Some(pp) => p = pp,
                None => break,
            }
        }
        self.current_dir = dir;
        self.project_favorite = None;
        self.project_scroll = 0.0;
        self.refresh_disk_entries();
    }

    /// Entries shown in the Project grid (current folder, favorite query, type filter, or search results).
    pub fn project_items(&self) -> Vec<DiskAssetEntry> {
        let q = self.project_search.trim().to_ascii_lowercase();
        let fav_match = |e: &DiskAssetEntry| match self.project_favorite {
            Some(AssetFavorite::AllModels) => matches!(e.ext.as_str(), "glb" | "gltf" | "fbx" | "obj"),
            Some(AssetFavorite::AllTextures) => matches!(e.ext.as_str(), "png" | "jpg" | "jpeg" | "hdr" | "ktx2" | "dds" | "webp"),
            Some(AssetFavorite::AllScenes) => e.name.ends_with(".mscene.ron") || e.ext == "mscene",
            Some(AssetFavorite::AllMaterials) => e.name.ends_with(".mat.ron") || e.ext == "mat",
            Some(AssetFavorite::AllScripts) => matches!(e.ext.as_str(), "js" | "ts" | "rs"),
            None => true,
        };
        let type_match = |e: &DiskAssetEntry| match self.project_type_filter {
            AssetTypeFilter::All => true,
            AssetTypeFilter::Models => !e.is_dir && matches!(e.ext.as_str(), "glb" | "gltf" | "fbx" | "obj"),
            AssetTypeFilter::Textures => !e.is_dir && matches!(e.ext.as_str(), "png" | "jpg" | "jpeg" | "hdr" | "ktx2" | "dds" | "webp"),
            AssetTypeFilter::Scenes => !e.is_dir && (e.name.ends_with(".mscene.ron") || e.ext == "mscene"),
            AssetTypeFilter::Materials => !e.is_dir && (e.name.ends_with(".mat.ron") || e.ext == "mat"),
            AssetTypeFilter::Scripts => !e.is_dir && matches!(e.ext.as_str(), "js" | "ts" | "rs"),
            AssetTypeFilter::Audio => !e.is_dir && matches!(e.ext.as_str(), "wav" | "ogg" | "mp3"),
        };
        if self.project_favorite.is_some() || !q.is_empty() || self.project_type_filter != AssetTypeFilter::All {
            let scope: Vec<&DiskAssetEntry> = if self.project_favorite.is_some() {
                self.asset_index.iter().filter(|e| !e.is_dir && fav_match(e)).collect()
            } else {
                self.asset_index.iter().filter(|e| e.path.starts_with(&self.current_dir)).collect()
            };
            return scope
                .into_iter()
                .filter(|e| type_match(e))
                .filter(|e| q.is_empty() || e.name.to_ascii_lowercase().contains(&q))
                .cloned()
                .collect();
        }
        self.disk_entries.clone()
    }

    pub fn duplicate_selected_asset(&mut self) {
        let Some(src) = self.selected_asset.clone() else { return };
        if !src.is_file() || !src.starts_with(&self.assets_root) {
            return;
        }
        let stem = src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Copy".into());
        let ext = src.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        let parent = src.parent().unwrap_or(&self.current_dir);
        let mut idx = 1usize;
        loop {
            let dst = parent.join(format!("{stem}_Copy{idx}{ext}"));
            if !dst.exists() {
                match std::fs::copy(&src, &dst) {
                    Ok(_) => {
                        self.refresh_assets();
                        self.selected_asset = Some(dst);
                        self.log("INFO", format!("Duplicated asset '{stem}_Copy{idx}{ext}'"));
                    }
                    Err(e) => self.log("ERR", format!("Duplicate failed: {e}")),
                }
                return;
            }
            idx += 1;
        }
    }

    pub fn delete_selected_asset(&mut self) {
        let Some(target) = self.selected_asset.clone() else { return };
        if target == self.assets_root || !target.starts_with(&self.assets_root) {
            self.log("WARN", "Cannot delete asset root directory");
            return;
        }
        let res = if target.is_dir() {
            std::fs::remove_dir_all(&target)
        } else {
            std::fs::remove_file(&target)
        };
        match res {
            Ok(()) => {
                self.selected_asset = None;
                self.refresh_assets();
                self.log("INFO", format!("Deleted asset '{}'", self.asset_rel(&target)));
            }
            Err(e) => self.log("ERR", format!("Delete failed: {e}")),
        }
    }

    /// Open an asset (double-click in Assets tree / Project grid): folders navigate, scenes load,
    /// models import into the scene, scripts attach to the Agent context.
    pub fn open_asset(&mut self, path: &Path, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if path.is_dir() {
            self.open_folder(path.to_path_buf());
            return;
        }
        if name.ends_with(".mscene.ron") {
            match load_scene_ron(path) {
                Ok(scene) => {
                    let _ = restore_scene_snapshot(&mut app.world, &scene);
                    self.active_scene_name = name.clone();
                    self.selected = None;
                    app.tick(0.0);
                    self.log("INFO", format!("Opened scene '{name}'"));
                }
                Err(e) => self.log("ERR", format!("Load scene failed: {e}")),
            }
        } else if ext == "glb" || ext == "gltf" {
            if let Some(r) = renderer {
                match asset_import::import_single_glb(&self.project_root, path, app, r) {
                    Ok((e, name, tris)) => {
                        self.select_entity(Some(e), app);
                        self.log("INFO", format!("Imported '{name}' ({tris} tris)"));
                    }
                    Err(err) => self.log("ERR", format!("GLB import failed: {err}")),
                }
            }
        } else if matches!(ext.as_str(), "js" | "ts" | "rs") {
            let rel = self.rel_path(path);
            self.agent.sessions.active_mut().attach(ContextAttachment::File { path: rel.clone() });
            self.log("INFO", format!("Attached '{rel}' to AI Agent context"));
        } else {
            self.log("INFO", format!("No editor registered for '{name}'"));
        }
    }
}
