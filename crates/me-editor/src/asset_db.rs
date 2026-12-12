//! Asset database half of `EditorState`: path helpers, cached directory scan / recursive index,
//! Unity `Assets > Create` (8 templates), `F2` rename with `.meta` sidecar preservation,
//! `Copy Path`, `Reimport`, `Find References In Scene`, `Save .mat`, and live project texture loading.

use crate::state::{AssetFavorite, AssetTypeFilter, DiskAssetEntry, EditorState, FocusPanel, FocusedInput};
use me_agent::ContextAttachment;
use me_anim::{AnimatorController, TimelinePlayer};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind, PrefabAssetIndex, SpriteKey, SpriteMode, SpriteSlice};
use me_base::{AssetGuid, Vec3};
use me_ecs::Entity;
use me_render::{MeshRenderer, SceneRenderer};
use me_scene::{PrefabInstanceNode, PrefabSourceRef, PrefabSourceRegistry, SceneName, prefab_instance::RegisteredPrefabSource};
use me_scene::prefab_variant::{PREFAB_VARIANT_SCHEMA_VERSION, PrefabVariantDocument};
use std::cell::Ref;
use std::path::{Path, PathBuf};

pub(crate) struct ProjectSpriteSource {
    pub index: usize,
    pub guid: AssetGuid,
    pub slices: Vec<SpriteSlice>,
}

pub(crate) struct PrefabAssetInspection {
    project: PathBuf,
    path: PathBuf,
    revision: u64,
    pub(crate) entry: Option<RegisteredPrefabSource>,
    pub(crate) stored_patches: Option<usize>,
    pub(crate) recovery_base: Option<PathBuf>,
}

pub(crate) fn is_prefab_asset(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name.to_string_lossy().ends_with(".prefab.ron"))
}

impl ProjectSpriteSource {
    fn key(&self, slice_id: u32) -> Option<SpriteKey> {
        self.slices.iter().any(|slice| slice.id == slice_id).then_some(SpriteKey { guid: self.guid, slice_id })
    }
}

fn applied_slices(path: &Path) -> Option<AssetMeta> {
    let mut meta = crate::canvas_preview::asset_meta(path)?;
    if meta.importer != ImporterKind::Sprite || meta.sprite.mode != SpriteMode::Multiple { return None; }
    meta.sprite.slices.retain(|slice| slice.id != 0);
    (!meta.sprite.slices.is_empty()).then_some(meta)
}

fn default_tiling() -> [f32; 2] {
    [1.0, 1.0]
}

#[derive(serde::Deserialize)]
struct MaterialRonAsset {
    base_color: [f32; 4],
    metallic: f32,
    roughness: f32,
    #[serde(default)]
    emissive: [f32; 3],
    #[serde(default)]
    shading_model: u32,
    #[serde(default = "default_tiling")]
    uv_tiling: [f32; 2],
    #[serde(default)]
    uv_offset: [f32; 2],
}

impl EditorState {
    pub(crate) fn prefab_workspace_source(&self, path: &Path) -> Result<PrefabSourceRef, String> {
        let index = PrefabAssetIndex::scan(&self.project_root).map_err(|error| error.to_string())?;
        let source = index.resolve_strict(None, &self.rel_path(path)).map_err(|error| error.to_string())?;
        if source.guid.is_none() { return Err("Parent Prefab needs an asset GUID".into()); }
        Ok(source.into())
    }

    pub(crate) fn inspect_prefab_asset(&self, path: &Path) -> Ref<'_, PrefabAssetInspection> {
        if !self.prefab_asset_inspection.borrow().as_ref().is_some_and(|cached| cached.path == path
            && cached.project == self.project_root && cached.revision == self.asset_index_revision)
        {
            let source = PrefabSourceRef { guid: None, path: self.rel_path(path) };
            let entry = PrefabSourceRegistry::scan(&self.project_root).ok().map(|mut registry| registry.register(&source).clone());
            let recovery_base = entry.as_ref().and_then(|entry| entry.variant_issue.as_ref()).and_then(|issue| {
                let index = PrefabAssetIndex::scan(&self.project_root).ok()?;
                let base = index.resolve_strict(issue.base.guid, &issue.base.path).ok()?;
                (base.relative != source.path).then(|| base.path.clone())
            });
            let stored_patches = entry.as_ref().filter(|entry| entry.variant_issue.is_some())
                .and_then(|_| std::fs::read_to_string(path).ok()).and_then(|text| PrefabVariantDocument::from_ron(&text).ok())
                .map(|document| document.patches.iter().map(|patch| patch.fields.len()).sum());
            self.prefab_asset_inspection.replace(Some(PrefabAssetInspection {
                project: self.project_root.clone(), path: path.to_owned(), revision: self.asset_index_revision, entry, stored_patches, recovery_base,
            }));
        }
        Ref::map(self.prefab_asset_inspection.borrow(), |cached| cached.as_ref().expect("selected Prefab was inspected"))
    }

    pub(crate) fn prefab_variant_creation_reason(&self, path: &Path) -> Option<&'static str> {
        if self.is_playing { return Some("Read-only while playing"); }
        let inspected = self.inspect_prefab_asset(path);
        let Some(entry) = &inspected.entry else { return Some("Prefab source unavailable"); };
        if entry.variant.is_some() { return Some("A Prefab Variant cannot be a parent"); }
        if entry.nested.is_some() { return Some("A Prefab with nested instances cannot be a Variant base"); }
        if entry.template.is_none() { return Some("Prefab source unavailable"); }
        if entry.state.resolved_source().and_then(|source| source.guid).is_none() { return Some("Base needs a Prefab asset GUID"); }
        None
    }

    pub(crate) fn create_prefab_variant(&mut self) -> Result<(), String> {
        let path = self.selected_asset.clone().filter(|path| is_prefab_asset(path)).ok_or("Select a Base Prefab")?;
        if let Some(reason) = self.prefab_variant_creation_reason(&path) { return Err(reason.into()); }
        let expected = self.inspect_prefab_asset(&path).entry.as_ref().and_then(|entry| entry.state.resolved_source()).ok_or("Prefab source unavailable")?;
        let index = PrefabAssetIndex::scan(&self.project_root).map_err(|error| error.to_string())?;
        let base = index.resolve_strict(expected.guid, &expected.path).map_err(|error| error.to_string())?;
        let identity = PrefabSourceRef::from(base);
        let revision = base.read_revision().map_err(|error| error.to_string())?;
        let mut registry = PrefabSourceRegistry::scan(&self.project_root).map_err(|error| error.to_string())?;
        let entry = registry.register(&identity);
        if entry.variant.is_some() { return Err("A Prefab Variant cannot be a parent".into()); }
        if entry.nested.is_some() { return Err("A Prefab with nested instances cannot be a Variant base".into()); }
        if entry.template.is_none() || entry.state.resolved_source() != Some(identity.clone()) {
            return Err(entry.variant_issue.as_ref().map_or_else(|| format!("{} · {:?}", identity.path, entry.state), ToString::to_string));
        }
        let folder = base.path.parent().ok_or("Base Prefab has no project folder")?;
        let stem = base.relative.rsplit('/').next().and_then(|name| name.strip_suffix(".prefab.ron")).ok_or("Base Prefab path is invalid")?;
        let (name, destination) = (1..).find_map(|index| {
            let name = if index == 1 { format!("{stem} Variant") } else { format!("{stem} Variant {index}") };
            let path = folder.join(format!("{name}.prefab.ron"));
            (!path.exists() && !AssetMeta::sidecar_path(&path).exists()).then_some((name, path))
        }).expect("Prefab variant name");
        let document = PrefabVariantDocument { schema_version: PREFAB_VARIANT_SCHEMA_VERSION, name, base: identity, patches: Vec::new() };
        let text = document.to_ron().map_err(|error| error.to_string())?;
        if base.read_revision().map_err(|error| error.to_string())? != revision { return Err("Base Prefab or sidecar changed. Re-scan the Project.".into()); }
        let created = me_asset::create_prefab_asset(&self.project_root, &self.rel_path(&destination), text.as_bytes()).map_err(|error| error.to_string())?;
        self.refresh_assets();
        self.open_folder(folder.to_owned());
        self.project_search.clear();
        self.focus_panel = FocusPanel::Project;
        crate::control_actions::inspect_asset(self, destination);
        self.log("INFO", format!("Created Prefab Variant '{}'", created.relative));
        Ok(())
    }

    pub fn rel_path(&self, p: &Path) -> String {
        p.strip_prefix(&self.project_root).unwrap_or(p).to_string_lossy().replace('\\', "/")
    }

    pub fn asset_rel(&self, p: &Path) -> String {
        if self.assets_root == self.project_root { return self.rel_path(p); }
        let root_name = self
            .assets_root
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "assets".into());
        match p.strip_prefix(&self.assets_root) {
            Ok(r) if r.as_os_str().is_empty() => root_name,
            Ok(r) => format!("{root_name}/{}", r.to_string_lossy().replace('\\', "/")),
            Err(_) => self.rel_path(p),
        }
    }

    pub fn navigate_to_subdir(&mut self, rel: &str) {
        let dir = if rel.is_empty() { self.assets_root.clone() } else { self.assets_root.join(rel) };
        if dir.is_dir() {
            self.open_folder(dir);
        }
    }

    fn read_dir_entries(&self, dir: &Path) -> Vec<DiskAssetEntry> {
        let config = self.project_root.join(me_platform::action_model::INPUT_ACTIONS_PATH);
        let mut out = Vec::new();
        let Ok(rd) = std::fs::read_dir(dir) else { return out };
        for entry in rd.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if p == config || !me_project::asset_entry_visible(&entry) || name.ends_with(".meta") {
                continue;
            }
            let is_dir = p.is_dir();
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            out.push(DiskAssetEntry { name, path: p, is_dir, ext });
        }
        out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase())));
        out
    }

    pub fn dir_entries(&mut self, dir: &Path) -> Vec<DiskAssetEntry> {
        if let Some(v) = self.dir_cache.get(dir) {
            return v.clone();
        }
        let v = self.read_dir_entries(dir);
        self.dir_cache.insert(dir.to_path_buf(), v.clone());
        v
    }

    pub fn refresh_assets(&mut self) {
        crate::render_texture_actions::refresh(self);
        self.script_ui.invalidate_assets();
        self.sprite_normal_runtime.clear();
        self.asset_index_revision = self.asset_index_revision.wrapping_add(1);
        self.dir_cache.clear();
        self.asset_index.clear();
        self.asset_children.clear();
        let mut stack = vec![self.assets_root.clone()];
        while let Some(d) = stack.pop() {
            let mut kids = Vec::new();
            for e in self.read_dir_entries(&d) {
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
        self.project_sprite_sources = self.asset_index.iter().enumerate().filter_map(|(index, entry)| {
            if entry.is_dir || !crate::canvas_ops::image_asset(&entry.path) { return None; }
            let meta = applied_slices(&entry.path)?;
            Some((entry.path.clone(), ProjectSpriteSource { index, guid: meta.guid, slices: meta.sprite.slices }))
        }).collect();
        if !self.expanded_project_sprites.is_empty() {
            let guids: std::collections::HashSet<_> = self.project_sprite_sources.values().map(|source| source.guid).collect();
            self.expanded_project_sprites.retain(|guid| guids.contains(guid));
        }
        if let Some(path) = &self.selected_asset
            && !self.project_sprite_sources.get(path).is_some_and(|source| source.slices.iter().any(|slice| slice.id == self.project_sprite_slice))
        {
            self.project_sprite_slice = 0;
        }
        self.refresh_disk_entries();
        crate::tile_palette::refresh_selected(self);
        crate::rule_tile_actions::refresh(self);
        crate::inspector_panel::tile_inspector_actions::refresh(self);
    }

    pub(crate) fn project_slice_at(&self, name: &str) -> Option<(&Path, SpriteKey)> {
        let (index, id) = name.strip_prefix("ProjSlice_")?.split_once('-')?;
        let (index, slice_id) = (index.parse::<usize>().ok()?, id.parse::<u32>().ok()?);
        let path = &self.asset_index.get(index)?.path;
        let source = self.project_sprite_sources.get(path)?;
        Some((path, source.key(slice_id)?))
    }

    pub(crate) fn project_slice_is_current(&self, path: &Path, key: SpriteKey) -> bool {
        self.project_sprite_sources.get(path).and_then(|source| source.key(key.slice_id)) == Some(key)
            && path.is_file() && applied_slices(path).is_some_and(|meta| {
                meta.guid == key.guid && meta.sprite.slices.iter().any(|slice| slice.id == key.slice_id)
            })
    }

    pub fn refresh_disk_entries(&mut self) {
        let dir = self.current_dir.clone();
        self.disk_entries = self.dir_entries(&dir);
    }

    pub fn open_folder(&mut self, dir: PathBuf) {
        self.tile_palette.take_project_reveal_offset();
        self.script_ui.project_scroll.set(None);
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

    pub fn project_items(&self) -> Vec<DiskAssetEntry> {
        let q = self.project_search.trim().to_ascii_lowercase();
        let audio = |e: &DiskAssetEntry| crate::state::audio::is_audio(&e.path) && self.audio.indexed_paths.as_ref().is_none_or(|index| index.contains(&e.path));
        let script = |e: &DiskAssetEntry| me_asset::is_script_asset(&e.path) || matches!(e.ext.as_str(), "rs" | "wgsl");
        let fav_match = |e: &DiskAssetEntry| match self.project_favorite {
            Some(AssetFavorite::AllModels) => matches!(e.ext.as_str(), "glb" | "gltf" | "fbx" | "obj"),
            Some(AssetFavorite::AllTextures) => matches!(e.ext.as_str(), "png" | "jpg" | "jpeg" | "hdr" | "ktx2" | "dds" | "webp"),
            Some(AssetFavorite::AllScenes) => crate::scene_document::is_scene_document(&e.path) || e.ext == "mscene",
            Some(AssetFavorite::AllMaterials) => e.name.ends_with(".mat.ron") || matches!(e.ext.as_str(), "mat" | "mmat"),
            Some(AssetFavorite::AllFonts) => crate::font_importer::supported(&e.ext),
            Some(AssetFavorite::AllScripts) => script(e),
            Some(AssetFavorite::AllAudio) => audio(e),
            None => true,
        };
        let type_match = |e: &DiskAssetEntry| match self.project_type_filter {
            AssetTypeFilter::All => true,
            AssetTypeFilter::Models => !e.is_dir && matches!(e.ext.as_str(), "glb" | "gltf" | "fbx" | "obj"),
            AssetTypeFilter::Textures => !e.is_dir && matches!(e.ext.as_str(), "png" | "jpg" | "jpeg" | "hdr" | "ktx2" | "dds" | "webp"),
            AssetTypeFilter::Sprites => !e.is_dir && crate::canvas_ops::image_asset(&e.path),
            AssetTypeFilter::Scenes => !e.is_dir && (crate::scene_document::is_scene_document(&e.path) || e.ext == "mscene"),
            AssetTypeFilter::Materials => !e.is_dir && (e.name.ends_with(".mat.ron") || matches!(e.ext.as_str(), "mat" | "mmat")),
            AssetTypeFilter::Scripts => !e.is_dir && script(e),
            AssetTypeFilter::Fonts => !e.is_dir && crate::font_importer::supported(&e.ext),
            AssetTypeFilter::Localization => !e.is_dir && crate::localization_actions::is_table(&e.path),
            AssetTypeFilter::Audio => !e.is_dir && audio(e),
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

    pub fn begin_rename_selected_asset(&mut self) {
        let Some(ref p) = self.selected_asset else { return };
        if p == &self.assets_root {
            return;
        }
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        self.rename_asset_path = Some(p.clone());
        self.asset_rename_draft = if crate::localization_actions::is_table(p) { crate::localization_actions::table_stem(&name).to_owned() } else if me_asset::SpriteRig2DAsset::is_asset_path(p) { name.trim_end_matches(".spriterig.ron").to_owned() } else { name };
        self.focused_input = FocusedInput::ProjectRename;
    }

    /// Commit inline `F2` asset rename, moving any paired `.meta` sidecar to preserve GUID integrity.
    pub fn commit_asset_rename(&mut self) -> bool {
        self.focused_input = FocusedInput::None;
        let Some(old_path) = self.rename_asset_path.take() else { return false };
        let mut new_name = self.asset_rename_draft.trim().replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
        if let Some(ext) = old_path.extension().and_then(|ext| ext.to_str()).filter(|ext| crate::font_importer::supported(ext))
            && !new_name.is_empty() && Path::new(&new_name).extension().is_none() { new_name.push('.'); new_name.push_str(ext); }
        if new_name.is_empty() {
            return false;
        }
        if crate::localization_actions::is_table(&old_path) { new_name = format!("{}{}", crate::localization_actions::table_stem(&new_name), me_asset::string_table::STRING_TABLE_SUFFIX); }
        if me_asset::SpriteRig2DAsset::is_asset_path(&old_path) && !new_name.ends_with(".spriterig.ron") { new_name.push_str(".spriterig.ron"); }
        if crate::timeline_2d_actions::is_clip(&old_path) && !new_name.ends_with(".anim2d.ron") {
            new_name.push_str(".anim2d.ron");
        }
        if crate::inspector_panel::script_assets::attachable(&old_path) && !crate::inspector_panel::script_assets::attachable(Path::new(&new_name)) {
            new_name.push('.');
            new_name.push_str(old_path.extension().and_then(|ext| ext.to_str()).unwrap_or("js"));
        }
        let Some(parent) = old_path.parent() else { return false };
        let new_path = parent.join(&new_name);
        if new_path == old_path {
            if crate::inspector_panel::script_assets::is_script(&old_path) { let _ = self.script_ui.schema(&self.project_root, None, &self.rel_path(&old_path), None); }
            return false;
        }
        if new_path.exists() || me_asset::AssetMeta::sidecar_path(&new_path).exists() {
            self.log("WARN", format!("Rename skipped: '{new_name}' already exists"));
            return false;
        }
        match std::fs::rename(&old_path, &new_path) {
            Ok(()) => {
                let old_meta = me_asset::AssetMeta::sidecar_path(&old_path);
                if old_meta.exists() {
                    let new_meta = me_asset::AssetMeta::sidecar_path(&new_path);
                    if let Err(err) = std::fs::rename(&old_meta, &new_meta) {
                        let rollback = std::fs::rename(&new_path, &old_path);
                        self.log("ERR", format!("Asset sidecar rename failed: {err}. Asset rollback: {rollback:?}"));
                        return false;
                    }
                }
                if let Some(path) = &self.active_scene_path && let Ok(suffix) = path.strip_prefix(&old_path) {
                    let path = if suffix.as_os_str().is_empty() { new_path.clone() } else { new_path.join(suffix) };
                    self.active_scene_name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    self.active_scene_path = Some(path);
                }
                if crate::font_importer::recognizes(&old_path) { self.font_import.renamed(&old_path, &new_path); self.font_watcher.request(); }
                self.selected_asset = Some(new_path.clone());
                self.refresh_assets();
                if crate::inspector_panel::script_assets::is_script(&new_path) { let _ = self.script_ui.schema(&self.project_root, None, &self.rel_path(&new_path), None); }
                self.log("INFO", format!("Renamed asset -> '{}'", self.asset_rel(&new_path)));
                true
            }
            Err(e) => {
                self.log("ERR", format!("Rename failed: {e}"));
                false
            }
        }
    }

    pub fn copy_selected_asset_path(&mut self) {
        let target = self.selected_asset.as_deref().unwrap_or(&self.current_dir);
        let rel = self.asset_rel(target);
        self.clipboard_text = rel.clone();
        self.log("INFO", format!("Copied asset path: {rel}"));
    }

    pub fn reimport_selected_asset(&mut self) {
        if self.tools.frame_dbg.session.is_some() { self.close_frame_debugger(Some("Render assets reimported")); }
        self.inspected_glb_meta.borrow_mut().take();
        self.refresh_assets();
        let label = self.selected_asset.as_deref().map(|p| self.asset_rel(p)).unwrap_or_else(|| "assets".into());
        self.log("INFO", format!("Reimported '{label}' & refreshed cache"));
    }

    pub fn find_references_in_scene(&mut self, app: &App) {
        let Some(ref path) = self.selected_asset else { return };
        let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let rel = self.asset_rel(path);
        let matching_mesh_ids: Vec<u32> = self
            .mesh_registry_snapshot
            .iter()
            .filter(|m| m.name == stem || m.source_path.as_deref() == Some(rel.as_str()))
            .map(|m| m.mesh_id)
            .collect();

        let mut hits: Vec<Entity> = Vec::new();
        for arch in app.world.archetypes().iter() {
            for er in arch.entities() {
                let e = er.id();
                let name_hit = app.world.get::<SceneName>(e).is_some_and(|n| !stem.is_empty() && n.0.contains(&stem));
                let mesh_hit = app.world.get::<MeshRenderer>(e).is_some_and(|mr| matching_mesh_ids.contains(&mr.mesh_id));
                if name_hit || mesh_hit {
                    hits.push(e);
                }
            }
        }
        if let Some(&first) = hits.first() {
            self.select_entity(Some(first), app);
            self.log("INFO", format!("Found {} scene reference(s) to '{stem}'", hits.len()));
        } else {
            self.log("INFO", format!("0 scene entities reference '{stem}'"));
        }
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
                let meta = PathBuf::from(format!("{}.meta", target.display()));
                let _ = std::fs::remove_file(meta);
                self.selected_asset = None;
                self.refresh_assets();
                self.log("INFO", format!("Deleted asset '{}'", self.asset_rel(&target)));
            }
            Err(e) => self.log("ERR", format!("Delete failed: {e}")),
        }
    }

    pub fn create_asset_file(&mut self, kind: &str) {
        if kind == "script" { crate::inspector_panel::script_assets::create(self, false); return; }
        let base = if self.current_dir.is_dir() { self.current_dir.clone() } else { self.assets_root.clone() };
        let (stem, ext, content) = match kind {
            "folder" => {
                let mut idx = 1usize;
                loop {
                    let candidate = base.join(if idx == 1 { "NewFolder".into() } else { format!("NewFolder_{idx}") });
                    if !candidate.exists() {
                        match std::fs::create_dir_all(&candidate) {
                            Ok(()) => {
                                self.refresh_assets();
                                self.selected_asset = Some(candidate.clone());
                                self.log("INFO", format!("Created folder '{}'", self.asset_rel(&candidate)));
                            }
                            Err(e) => self.log("ERR", format!("Create folder failed: {e}")),
                        }
                        return;
                    }
                    idx += 1;
                }
            }
            "scene" => ("NewScene", "mscene.ron", "(\n    schema_version: 2,\n    name: \"NewScene\",\n    entities: [],\n)\n"),
            "material" => ("NewMaterial", "mat.ron", "(\n    base_color: (0.85, 0.85, 0.88, 1.0),\n    metallic: 0.1,\n    roughness: 0.45,\n    shading_model: 0,\n)\n"),
            "shader" => ("CustomSurface", "wgsl", "// MEngine Surface WGSL Template\n@fragment\nfn fs_custom(@location(2) uv: vec2<f32>) -> @location(0) vec4<f32> {\n    return vec4<f32>(uv.x, uv.y, 0.6, 1.0);\n}\n"),
            "prefab" => ("NewPrefab", "prefab.ron", ""),
            "physmat" => ("NewPhysicsMaterial", "physmat.ron", "(\n    dynamic_friction: 0.6,\n    static_friction: 0.6,\n    bounciness: 0.1,\n)\n"),
            "timeline" => ("NewTimeline", "timeline.ron", "(\n    duration: 4.0,\n    looping: true,\n    translation_keys: [],\n    rotation_keys: [],\n    scale_keys: [],\n    curve_mode: Smooth,\n)\n"),
            _ => return,
        };
        let mut idx = 1usize;
        loop {
            let fname = if idx == 1 { format!("{stem}.{ext}") } else { format!("{stem}_{idx}.{ext}") };
            let candidate = base.join(&fname);
            if !candidate.exists() && (kind != "prefab" || !AssetMeta::sidecar_path(&candidate).exists()) {
                let result = if kind == "prefab" {
                    let prefab_name = fname.trim_end_matches(".prefab.ron");
                    let version = me_scene::SCENE_SCHEMA_VERSION;
                    let content = format!(r#"(
    schema_version: {version}, name: "{prefab_name}",
    entities: [(stable_id: 1, name: "{prefab_name}", tag: "",
        translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0))],
)"#);
                    me_asset::create_prefab_asset(&self.project_root, &self.rel_path(&candidate), content.as_bytes())
                        .map(|_| ()).map_err(|err| err.to_string())
                } else {
                    std::fs::write(&candidate, content).map_err(|err| err.to_string())
                };
                match result {
                    Ok(()) => {
                        self.refresh_assets();
                        self.selected_asset = Some(candidate);
                        self.log("INFO", format!("Created asset '{fname}'"));
                    }
                    Err(e) => self.log("ERR", format!("Create asset failed: {e}")),
                }
                return;
            }
            idx += 1;
        }
    }

    pub fn save_material_from_entity(&mut self, app: &App) {
        let Some(e) = self.inspected_entity() else { return };
        let Some(mr) = app.world.get::<MeshRenderer>(e) else { return };
        let ent_name = app.world.get::<SceneName>(e).map(|n| n.0.as_str()).unwrap_or("Material");
        let dir = self.assets_root.join("Materials");
        let _ = std::fs::create_dir_all(&dir);
        let out = dir.join(format!("{ent_name}.mat.ron"));
        let body = format!(
            "(\n    base_color: ({:.3}, {:.3}, {:.3}, {:.3}),\n    metallic: {:.3},\n    roughness: {:.3},\n    emissive: ({:.3}, {:.3}, {:.3}),\n    shading_model: {},\n    uv_tiling: ({:.3}, {:.3}),\n    uv_offset: ({:.3}, {:.3}),\n)\n",
            mr.base_color[0], mr.base_color[1], mr.base_color[2], mr.base_color[3],
            mr.metallic, mr.roughness,
            mr.emissive[0], mr.emissive[1], mr.emissive[2],
            mr.shading_model,
            mr.uv_tiling[0], mr.uv_tiling[1], mr.uv_offset[0], mr.uv_offset[1],
        );
        match std::fs::write(&out, body) {
            Ok(()) => {
                self.refresh_assets();
                self.selected_asset = Some(out.clone());
                self.log("INFO", format!("Saved material -> '{}'", self.asset_rel(&out)));
            }
            Err(err) => self.log("ERR", format!("Save material failed: {err}")),
        }
    }

    pub fn assign_project_texture(
        &mut self,
        asset_idx: usize,
        is_normal: bool,
        app: &mut App,
        renderer: Option<&mut SceneRenderer>,
    ) {
        let Some(entry) = self.asset_index.get(asset_idx).cloned() else { return };
        let Some(e) = self.inspected_entity() else { return };
        let existing = self
            .custom_textures
            .iter()
            .find(|(n, _, nrm)| *n == entry.name && *nrm == is_normal)
            .map(|(_, lid, _)| *lid);
        let layer_id = if let Some(lid) = existing {
            lid
        } else if let Some(r) = renderer
            && let Ok(img) = image::open(&entry.path)
        {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            let lid = if is_normal {
                r.upload_normal_rgba(w, h, rgba.as_raw())
            } else {
                r.upload_albedo_rgba(w, h, rgba.as_raw())
            };
            self.custom_textures.push((entry.name.clone(), lid, is_normal));
            lid
        } else {
            return;
        };
        let key = if is_normal { "mesh.normal_tex" } else { "mesh.albedo_tex" };
        if crate::prefab_input::edit(self, app, e, key, &layer_id) { return; }
        if let Some(mut mr) = app.world.get_mut::<MeshRenderer>(e) {
            if is_normal {
                mr.normal_tex = layer_id;
            } else {
                mr.albedo_tex = layer_id;
            }
            self.scene_dirty = true;
            app.tick_edit_only();
            self.log("INFO", format!("Assigned texture '{}' (layer #{layer_id})", entry.name));
        }
    }

    pub fn show_in_explorer(&mut self) {
        let target = self.selected_asset.clone().unwrap_or_else(|| self.current_dir.clone());
        #[cfg(target_os = "windows")]
        {
            let _ = std::process::Command::new("explorer")
                .arg(format!("/select,{}", target.display()))
                .spawn();
        }
        self.log("INFO", format!("Revealed in Explorer: {}", self.rel_path(&target)));
    }

    pub fn open_asset(&mut self, path: &Path, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if path.is_dir() {
            self.open_folder(path.to_path_buf());
            return;
        }
        if ext == "mscene" || crate::scene_document::is_scene_document(path) {
            crate::scene_leave::request(crate::scene_leave::Action::Open(path.to_owned()), self, app, renderer);
        } else if name.ends_with(".prefab.ron") {
            if let Err(error) = self.open_prefab_asset(path, app, Vec3::new(0.6, 0.0, 0.4)) { self.log("ERR", format!("Instantiate Prefab '{name}' failed: {error}")); }
        } else if ext == "mmat" {
            #[derive(serde::Deserialize, Default)]
            struct JsonMmat {
                #[serde(default)]
                base_color: [f32; 4],
                #[serde(default)]
                metallic: f32,
                #[serde(default)]
                roughness: f32,
                #[serde(default)]
                emissive: [f32; 3],
                #[serde(default)]
                emissive_strength: f32,
            }
            if let Some(m) = std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str::<JsonMmat>(&s).ok()) {
                if let Some(e) = self.inspected_entity()
                    && let Some(mut mr) = app.world.get::<MeshRenderer>(e).copied()
                {
                    if m.base_color[3] > 0.0 {
                        mr.base_color = m.base_color;
                    }
                    mr.metallic = m.metallic.clamp(0.0, 1.0);
                    mr.roughness = m.roughness.clamp(0.04, 1.0);
                    let es = if m.emissive_strength > 0.0 { m.emissive_strength } else { 1.0 };
                    mr.emissive = [m.emissive[0] * es, m.emissive[1] * es, m.emissive[2] * es];
                    if crate::prefab_input::edit(self, app, e, "mesh", &me_scene::format::SerializedMeshRenderer::from(&mr)) { return; }
                    app.world.entity_mut(e).insert(mr);
                    self.scene_dirty = true;
                    app.tick_edit_only();
                    self.log("INFO", format!("Applied PBR material '{name}' to selected MeshRenderer"));
                } else {
                    self.open_dock_panel("inspector", "Inspector", &["lighting"]);
                    self.log("INFO", format!("Inspecting material '{name}' (select a Mesh to apply)"));
                }
            } else {
                self.log("ERR", format!("Invalid PBR material '{name}'"));
            }
        } else if name.ends_with(".mat.ron") {
            match std::fs::read_to_string(path).ok().and_then(|s| ron::from_str::<MaterialRonAsset>(&s).ok()) {
                Some(mat) => {
                    if let Some(e) = self.inspected_entity()
                        && let Some(mut mr) = app.world.get::<MeshRenderer>(e).copied()
                    {
                        mr.base_color = mat.base_color;
                        mr.metallic = mat.metallic;
                        mr.roughness = mat.roughness;
                        mr.emissive = mat.emissive;
                        mr.shading_model = mat.shading_model;
                        mr.uv_tiling = mat.uv_tiling;
                        mr.uv_offset = mat.uv_offset;
                        if crate::prefab_input::edit(self, app, e, "mesh", &me_scene::format::SerializedMeshRenderer::from(&mr)) { return; }
                        app.world.entity_mut(e).insert(mr);
                        self.scene_dirty = true;
                        app.tick_edit_only();
                        self.log("INFO", format!("Applied material '{name}' to selected MeshRenderer"));
                    } else {
                        self.log("WARN", format!("Select a Mesh GameObject first to apply '{name}'"));
                    }
                }
                None => self.log("ERR", format!("Invalid Material RON '{name}'")),
            }
        } else if me_asset::SpriteRig2DAsset::is_asset_path(path) {
            crate::control_actions::inspect_asset(self, path.to_owned());
            self.open_dock_panel("inspector", "Inspector", &["lighting"]);
            self.focus_panel = FocusPanel::Project;
        } else if name.ends_with(".anim2d.ron") {
            crate::timeline_2d_actions::open_clip(self, app, path);
        } else if name.ends_with(".timeline.ron") {
            self.anim2d.legacy = true;
            self.anim2d.exit_preview();
            match std::fs::read_to_string(path).ok().and_then(|s| ron::from_str::<TimelinePlayer>(&s).ok()) {
                Some(tl) => {
                    if let Some(e) = self.inspected_entity() {
                        app.world.entity_mut(e).insert(tl);
                        self.scene_dirty = true;
                        self.open_dock_panel("timeline", "Timeline", &["project", "console"]);
                        self.focus_panel = FocusPanel::Timeline;
                        app.tick_edit_only();
                        self.log("INFO", format!("Loaded Timeline clip '{name}' onto selected entity"));
                    } else {
                        self.log("WARN", format!("Select a GameObject first to attach '{name}'"));
                    }
                }
                None => self.log("ERR", format!("Invalid Timeline RON '{name}'")),
            }
        } else if name.ends_with(".controller.ron") {
            match std::fs::read_to_string(path).ok().and_then(|s| ron::from_str::<AnimatorController>(&s).ok()) {
                Some(ctrl) => {
                    if let Some(e) = self.inspected_entity() {
                        app.world.entity_mut(e).insert(ctrl);
                        me_scene::skinning_3d::invalidate_skinning_instance(&mut app.world, e);
                        self.sync_skinning_3d(app, None);
                        self.scene_dirty = true;
                        self.open_dock_panel("animator", "Animator", &["scene_view", "game_view"]);
                        self.focus_panel = FocusPanel::Animator;
                        app.tick_edit_only();
                        self.log("INFO", format!("Loaded AnimatorController '{name}' onto selected entity"));
                    } else {
                        self.log("WARN", format!("Select a GameObject first to attach '{name}'"));
                    }
                }
                None => self.log("ERR", format!("Invalid AnimatorController RON '{name}'")),
            }
        } else if ext == "glb" || ext == "gltf" {
            if let Some(renderer) = renderer { self.instantiate_model_3d(app, renderer, path, None); }
        } else if ext == "hdr" {
            if let Some(r) = renderer {
                let cache_root = self.project_root.join("Library/Cache");
                if let Some(blob) = crate::asset_cache::load_or_prepare_hdr_f16(&cache_root, path, "hdr_user_env", |_, _, _| {}) {
                    r.upload_environment_hdr_f16(&blob);
                    self.log("INFO", format!("Applied HDRI environment skybox '{name}'"));
                } else {
                    self.log("ERR", format!("Failed decoding HDRI '{name}'"));
                }
            }
        } else if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "tga") {
            let lower = name.to_ascii_lowercase();
            let is_normal = lower.contains("_norm") || lower.contains("_ddna") || lower.contains("normal");
            if let Some(idx) = self.asset_index.iter().position(|e| e.path == path)
                && self.inspected_entity().and_then(|e| app.world.get::<MeshRenderer>(e)).is_some()
            {
                self.assign_project_texture(idx, is_normal, app, renderer);
            } else {
                self.open_dock_panel("inspector", "Inspector", &["lighting"]);
                self.log("INFO", format!("Opened texture '{name}' in Inspector"));
            }
        } else if matches!(ext.as_str(), "js" | "ts" | "rs" | "wgsl" | "json" | "ron" | "md" | "txt") {
            let rel = self.rel_path(path);
            self.agent.sessions.active_mut().attach(ContextAttachment::File { path: rel.clone() });
            #[cfg(target_os = "windows")]
            {
                let _ = std::process::Command::new("cmd")
                    .args(["/C", "start", "", &path.display().to_string()])
                    .spawn();
            }
            self.log("INFO", format!("Opened '{rel}' in system editor & attached to AI context"));
        } else {
            self.open_dock_panel("inspector", "Inspector", &["lighting"]);
            self.log("INFO", format!("Opened '{name}' in Inspector"));
        }
    }

    pub(crate) fn open_prefab_asset(&mut self, path: &Path, app: &mut App, root_offset: Vec3) -> Result<(), String> {
        let (prefab, reference, source_path) = self.prepare_prefab_instance(path, app)?;
        let batch = me_scene::TransactionBatch { label: "Instantiate Prefab".into(), ops: vec![me_scene::SceneOp::InstantiatePrefab {
            prefab: Box::new(prefab.clone()), source: reference, root_offset: root_offset.to_array(), canvas_parent: None,
        }] };
        let spawned = self.commit_tx(app, batch).ok_or("Prefab instance transaction failed")?;
        let by_source = spawned.iter().map(|&entity| (app.world.get::<PrefabInstanceNode>(entity).unwrap().source_entity_id, entity)).collect();
        self.particle_inspector.prefab.register(&source_path, &prefab, &by_source);
        self.select_entity(spawned.first().copied(), app);
        self.log("INFO", format!("Instantiated Prefab '{}' ({} entities)", prefab.name, spawned.len()));
        Ok(())
    }

    pub(crate) fn prepare_prefab_instance(&self, path: &Path, app: &mut App) -> Result<(me_scene::PrefabAsset, PrefabSourceRef, std::path::PathBuf), String> {
        let index = PrefabAssetIndex::scan(&self.project_root).map_err(|error| error.to_string())?;
        let source = index.resolve(None, &self.rel_path(path)).map_err(|error| error.to_string())?.source;
        let reference = PrefabSourceRef::from(source);
        let mut registry = app.world.get_resource::<PrefabSourceRegistry>().cloned().unwrap_or_default();
        registry.reload_preserving(&self.project_root, |requested, _| requested != &reference).map_err(|error| error.to_string())?;
        let entry = registry.register(&reference);
        let prefab = entry.template.clone().ok_or_else(|| {
            if let Some(issue) = &entry.nested_issue { issue.to_string() }
            else { entry.variant_issue.as_ref().map_or_else(|| format!("{} · {:?}", reference.path, entry.state), ToString::to_string) }
        })?;
        app.world.insert_resource(registry);
        Ok((prefab, reference, source.path.clone()))
    }
}
