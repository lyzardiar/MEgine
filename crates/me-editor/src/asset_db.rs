//! Asset database half of `EditorState`: path helpers, cached directory scan / recursive index,
//! Unity `Assets > Create` (8 templates), `F2` rename with `.meta` sidecar preservation,
//! `Copy Path`, `Reimport`, `Find References In Scene`, `Save .mat`, and live project texture loading.

use crate::state::{AssetFavorite, AssetTypeFilter, DiskAssetEntry, EditorState, FocusPanel, FocusedInput};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind, PrefabAssetIndex, SpriteKey, SpriteMode, SpriteSlice};
use me_base::{AssetGuid, Vec3};
use me_ecs::Entity;
pub(crate) mod scene_refs;
pub(crate) mod project_refs;
pub(crate) mod transfer;
use me_render::{MeshRenderer, SceneRenderer};
use me_scene::{PrefabInstanceNode, PrefabSourceRef, PrefabSourceRegistry, SceneName, prefab_instance::RegisteredPrefabSource};
use me_scene::prefab_variant::{PREFAB_VARIANT_SCHEMA_VERSION, PrefabVariantDocument};
use std::cell::Ref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

mod project_results;
pub(crate) mod labels;
mod reimport;
pub(crate) use project_results::{Items as ProjectItems, ProjectResults};

pub(crate) mod creation;
pub(crate) mod refresh;
pub(crate) mod trash;
pub(crate) mod file_actions;
#[cfg(test)]
mod project_results_tests;
pub(crate) mod relocation;
pub(crate) mod typed_material;

pub(crate) struct ProjectSpriteSource {
    pub index: usize,
    pub guid: AssetGuid,
    pub slices: Vec<SpriteSlice>,
}

pub(crate) struct PrefabAssetInspection {
    project: PathBuf,
    path: PathBuf,
    revision: u64,
    generation: u64,
    pub(crate) entry: Option<RegisteredPrefabSource>,
    pub(crate) stored_patches: Option<usize>,
    pub(crate) recovery_base: Option<PathBuf>,
}

pub(crate) fn is_prefab_asset(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name.to_string_lossy().ends_with(".prefab.ron"))
}

pub(crate) const CREATE_PREFAB_VARIANT: &str = "AssetCreate_PrefabVariant_";

impl ProjectSpriteSource {
    fn key(&self, slice_id: u32) -> Option<SpriteKey> {
        self.slices.iter().any(|slice| slice.id == slice_id).then_some(SpriteKey { guid: self.guid, slice_id })
    }
}

fn applied_slices(path: &Path) -> Option<AssetMeta> {
    multiple_sprite_meta(crate::canvas_preview::asset_meta(path)?)
}

fn multiple_sprite_meta(mut meta: AssetMeta) -> Option<AssetMeta> {
    if meta.importer != ImporterKind::Sprite || meta.sprite.mode != SpriteMode::Multiple { return None; }
    meta.sprite.slices.retain(|slice| slice.id != 0);
    (!meta.sprite.slices.is_empty()).then_some(meta)
}

mod material;
mod material_authoring;
mod authored;
pub(crate) mod animation;
pub(crate) use material_authoring::{DiskAssetEntryMaterialExt, MaterialMapUi, inspector as material_inspector};
#[cfg(test)]
pub(crate) use material::roundtrip_for_test as material_snapshot_roundtrip_for_test;
#[cfg(test)]
pub(crate) use material_authoring::roundtrip_for_test as material_authoring_roundtrip_for_test;
pub(crate) use me_scene::MaterialMap;

pub trait ProjectTextureSlot {
    fn assign_to(self, state: &mut EditorState, asset_idx: usize, app: &mut App, renderer: Option<&mut SceneRenderer>);
}

impl ProjectTextureSlot for bool {
    fn assign_to(self, state: &mut EditorState, asset_idx: usize, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        state.assign_project_texture_bool(asset_idx, self, app, renderer);
    }
}

impl ProjectTextureSlot for MaterialMap {
    fn assign_to(self, state: &mut EditorState, asset_idx: usize, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        state.assign_project_material_map(asset_idx, self, app, renderer);
    }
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
            static NEXT: AtomicU64 = AtomicU64::new(1);
            self.prefab_asset_inspection.replace(Some(PrefabAssetInspection {
                project: self.project_root.clone(), path: path.to_owned(), revision: self.asset_index_revision,
                generation: NEXT.fetch_add(1, Ordering::Relaxed), entry, stored_patches, recovery_base,
            }));
        }
        Ref::map(self.prefab_asset_inspection.borrow(), |cached| cached.as_ref().expect("selected Prefab was inspected"))
    }

    fn prefab_variant_creation_target(&self, path: &Path) -> Result<(PrefabSourceRef, u64), &'static str> {
        if self.is_playing { return Err("Read-only while playing"); }
        if self.project_sprite_slice != 0 || self.selected_asset.as_deref() != Some(path) || crate::project_panel::selection::has_foreign_target(self) {
            return Err("Select one Base Prefab in Project");
        }
        if !path.is_file() { return Err("Prefab source unavailable"); }
        let inspected = self.inspect_prefab_asset(path);
        let entry = inspected.entry.as_ref().ok_or("Prefab source unavailable")?;
        if entry.dependency_depth() >= me_scene::prefab_instance::nested::MAX_NESTED_DEPTH { return Err("Prefab dependency depth limit reached"); }
        if entry.template.is_none() { return Err("Prefab source unavailable"); }
        let expected = entry.state.resolved_source().filter(|source| source.guid.is_some()).ok_or("Base needs a Prefab asset GUID")?;
        if !AssetMeta::read(path, &expected.path, ImporterKind::Prefab).is_ok_and(|meta| Some(meta.guid) == expected.guid) {
            return Err("Prefab source changed. Re-scan the Project.");
        }
        Ok((expected, inspected.generation))
    }

    pub(crate) fn prefab_variant_creation_entry(&self, path: &Path) -> crate::menu_engine::MenuEntry {
        let (id, reason) = match self.prefab_variant_creation_target(path) {
            Ok((_, generation)) => (format!("{CREATE_PREFAB_VARIANT}{generation}"), ""),
            Err(reason) => (CREATE_PREFAB_VARIANT.to_owned(), reason),
        };
        crate::menu_engine::item_ex(id, Some(me_ui::icons::lucide::PACKAGE), "Create Prefab Variant", reason, reason.is_empty(), false)
    }

    pub(crate) fn create_prefab_variant(&mut self, generation: Option<u64>) -> Result<(), String> {
        let path = self.selected_asset.clone().filter(|path| is_prefab_asset(path)).ok_or("Select a Base Prefab")?;
        let (expected, current) = self.prefab_variant_creation_target(&path)?;
        if generation != Some(current) { return Err("Prefab selection changed. Open the Project menu again.".into()); }
        let index = PrefabAssetIndex::scan(&self.project_root).map_err(|error| error.to_string())?;
        let base = index.resolve_strict(expected.guid, &expected.path).map_err(|error| error.to_string())?;
        if !me_project::same_absolute_path(&base.path, &path) { return Err("Prefab path changed. Select the source again.".into()); }
        let identity = PrefabSourceRef::from(base);
        let revision = base.read_revision().map_err(|error| error.to_string())?;
        let mut registry = PrefabSourceRegistry::scan(&self.project_root).map_err(|error| error.to_string())?;
        let entry = registry.register(&identity);
        if entry.dependency_depth() >= me_scene::prefab_instance::nested::MAX_NESTED_DEPTH { return Err("Prefab dependency depth limit reached".into()); }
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
        entry.check_dependencies(&index).map_err(|error| error.to_string())?;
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

    #[cfg(any(test, feature = "qa-harness"))]
    pub fn navigate_to_subdir(&mut self, rel: &str) {
        let dir = if rel.is_empty() { self.assets_root.clone() } else { self.assets_root.join(rel) };
        if dir.is_dir() {
            self.open_folder(dir);
        }
    }

    pub fn dir_entries(&self, dir: &Path) -> Vec<DiskAssetEntry> {
        self.asset_children.get(dir).into_iter().flatten().filter_map(|&i| self.asset_index.get(i).cloned()).collect()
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
        crate::project_panel::pathnav::record(self, &dir);
        self.enter_project_folder(dir);
    }

    pub(crate) fn enter_project_folder(&mut self, dir: PathBuf) {
        self.reset_project_scroll();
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
        self.project_folders.reveal_current();
        self.refresh_disk_entries();
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub fn project_items(&self) -> Vec<DiskAssetEntry> {
        let results = self.project_matches();
        self.project_view(results.as_deref()).iter().cloned().collect()
    }

    pub(crate) fn project_item(&self, index: usize) -> Option<DiskAssetEntry> {
        let results = self.project_matches();
        self.project_view(results.as_deref()).get(index).cloned()
    }

    pub(crate) fn reset_project_scroll(&mut self) {
        crate::project_panel::rows::reset(self);
        self.tile_palette.take_project_reveal_offset();
        self.script_ui.project_scroll.set(None);
        self.script_ui.project_reveal.set(false);
        self.project_scroll = 0.0;
    }

    fn project_asset_rename_reason(&self) -> Option<&'static str> {
        let Some(path) = self.selected_asset.as_deref() else { return Some("Select an asset to rename"); };
        if path == self.assets_root.as_path() || self.project_sprite_slice != 0 { return Some("Select an asset to rename"); }
        crate::scene_document::prefab::asset_mutation_reason(self, path)
    }

    pub(crate) fn rename_menu_entry(&self) -> crate::menu_engine::MenuEntry {
        let reason = self.project_asset_rename_reason();
        crate::menu_engine::item_ex("AssetRenameBtn", Some(me_ui::icons::lucide::PENCIL), "Rename", reason.unwrap_or("F2"),
            reason.is_none() && !crate::project_panel::selection::has_foreign_target(self), false)
    }

    pub fn begin_rename_selected_asset(&mut self) {
        if let Some(reason) = self.project_asset_rename_reason() {
            self.log("WARN", reason);
            return;
        }
        let Some(ref p) = self.selected_asset else { return };
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        self.rename_asset_source = match relocation::MoveSource::capture(self, p) {
            Ok(source) => Some(source),
            Err(error) => {
                self.log("ERR", format!("Cannot rename asset: {error}"));
                return;
            }
        };
        self.rename_asset_path = Some(p.clone());
        self.asset_rename_draft = if p.is_file() && creation::data_asset::native_mount(self) && me_asset::project_data::typed::is_typed_path(&self.rel_path(p)) {
            name[..name.len() - creation::data_asset::SUFFIX.len()].to_owned()
        } else if let Some((ext, _)) = authored::format(p).filter(|_| p.is_file()) {
            name[..name.len() - ext.len()].to_owned()
        } else if crate::localization_actions::is_table(p) { crate::localization_actions::table_stem(&name).to_owned() } else if me_asset::SpriteRig2DAsset::is_asset_path(p) { name.trim_end_matches(".spriterig.ron").to_owned() } else { name };
        crate::name_edit::begin(self, FocusedInput::ProjectRename);
    }

    /// Rename one asset as part of an operation that maintains its own history.
    pub fn commit_asset_rename(&mut self) -> bool {
        self.commit_asset_rename_inner(None)
    }

    pub(crate) fn commit_asset_rename_with_history(&mut self, app: &mut App) -> bool {
        self.commit_asset_rename_inner(Some(app))
    }

    fn commit_asset_rename_inner(&mut self, app: Option<&mut App>) -> bool {
        self.focused_input = FocusedInput::None;
        let original = self.rename_asset_source.take();
        let Some(source) = self.rename_asset_path.take() else {
            if let Some(original) = original && let Err(error) = labels::save(self, original) {
                self.log("ERR", format!("Could not save asset labels: {error}"));
            }
            return false;
        };
        if self.project_sprite_slice != 0 || self.selected_asset.as_ref() != Some(&source) { return false; }
        if !original.is_some_and(|original| original.current(self, &source)) {
            self.log("WARN", "Asset or metadata changed on disk. Rename cancelled.");
            return false;
        }
        let folder = source.is_dir();
        let relative = self.rel_path(&source);
        let typed = !folder && creation::data_asset::native_mount(self) && me_asset::project_data::typed::is_typed_path(&relative);
        let name_source = if typed { Path::new(&relative) } else { &source };
        let result = relocation::rename_name(name_source, &self.asset_rename_draft, folder)
            .and_then(|name| {
                let target = source.with_file_name(name);
                if typed { creation::data_asset::validate_rename(self, &source, &target)?; }
                let changed = if let Some(app) = app {
                    relocation::move_asset_with_history(self, app, &source, &target, folder, "Rename Asset")?
                } else {
                    relocation::move_asset(self, &source, &target, folder)?
                };
                Ok((target, changed))
            });
        match result {
            Ok((path, true)) => {
                self.log("INFO", format!("Renamed asset to '{}'", self.asset_rel(&path)));
                true
            }
            Ok((_, false)) => {
                if crate::inspector_panel::script_assets::is_script(&source) {
                    let _ = self.script_ui.schema(&self.project_root, None, &self.rel_path(&source), None);
                }
                false
            }
            Err(error) => {
                self.log("ERR", format!("Rename failed: {error}"));
                false
            }
        }
    }

    pub(crate) fn reimport_menu_entry(&self, enabled: bool) -> crate::menu_engine::MenuEntry {
        let import = self.selected_asset.as_deref().is_some_and(|path| path.is_file()
            && (crate::state::audio::is_audio(path) || crate::inspector_skinned_3d::is_model(path)));
        crate::menu_engine::item_ex("AssetReimportBtn", Some(me_ui::icons::lucide::ROTATE_CW),
            if import { "Reimport" } else { "Refresh Asset Index" }, "", enabled && !(import && self.is_playing), false)
    }

    pub fn reimport_selected_asset(&mut self) -> bool {
        if !self.refresh_asset_index_now() { return false; }
        if self.tools.frame_dbg.session.is_some() { self.close_frame_debugger(Some("Asset index refreshed")); }
        self.inspected_glb_meta.borrow_mut().take();
        self.log("INFO", format!("Refreshed asset index ({} entries)", self.asset_index.len()));
        true
    }

    pub(crate) fn duplicate_selected_asset_live(&mut self, app: &mut me_app::App) {
        let original = self.selected_asset.clone();
        self.duplicate_selected_asset();
        if self.selected_asset != original
            && let Some(path) = self.selected_asset.as_deref().filter(|path| crate::state::audio::is_audio(path))
        {
            crate::state::audio::production::index_source(app, &self.project_root, path);
        }
    }

    pub fn duplicate_selected_asset(&mut self) {
        let Some(source) = self.selected_asset.clone() else { return };
        if self.project_sprite_slice != 0 {
            self.log("WARN", "Select the source texture to duplicate it, or edit slices in the Sprite Editor");
            return;
        }
        match creation::duplicate(self, &source) {
            Ok(path) => {
                self.refresh_assets();
                self.log("INFO", format!("Duplicated asset '{}'", self.asset_rel(&path)));
                crate::control_actions::inspect_asset(self, path);
            }
            Err(error) => self.log("ERR", format!("Duplicate failed: {error}")),
        }
    }

    pub fn create_asset_file(&mut self, kind: &str) {
        if kind == "script" { crate::inspector_panel::script_assets::create(self, false); return; }
        if kind == "data_asset" { creation::data_asset::create_and_select(self); return; }
        let shader;
        let base = if self.current_dir.is_dir() { &self.current_dir } else { &self.assets_root };
        let (stem, ext, content) = match kind {
            "folder" => ("NewFolder", "", ""),
            "material_graph" => {
                use me_asset::surface_shader::graph::{Graph, compile_graph};
                if self.is_playing || self.is_paused || self.code.debugger.paused.is_some() {
                    self.log("WARN", "Stop Play mode before creating a Material Graph.");
                    return;
                }
                shader = match compile_graph(&Graph::default()) {
                    Ok(compiled) => compiled.source,
                    Err(error) => { self.log("ERR", error); return; }
                };
                ("MaterialGraph", "wgsl", shader.as_str())
            }
            "material_subgraph" => {
                use me_asset::surface_shader::graph::SubGraphAsset;
                if self.is_playing || self.is_paused || self.code.debugger.paused.is_some() {
                    self.log("WARN", "Stop Play mode before creating a Material SubGraph.");
                    return;
                }
                shader = match SubGraphAsset::default().to_ron() {
                    Ok(ron) => ron,
                    Err(error) => { self.log("ERR", error); return; }
                };
                ("SubGraph", "mgraph.ron", shader.as_str())
            }
            "scene" => ("NewScene", "mscene.ron", ""),
            "material" => ("NewMaterial", "mat.ron", "(\n    base_color: (0.85, 0.85, 0.88, 1.0),\n    metallic: 0.1,\n    roughness: 0.45,\n    shading_model: 0,\n)\n"),
            "shader" => ("CustomSurface", "wgsl", "// MEngine UV Fragment Preview. Compile explicitly in Inspector.\n@fragment\nfn fs_custom(@location(2) uv: vec2<f32>) -> @location(0) vec4<f32> {\n    return vec4<f32>(uv.x, uv.y, 0.6, 1.0);\n}\n"),
            "prefab" => ("NewPrefab", "prefab.ron", ""),
            "physmat" => ("NewPhysicsMaterial", "physmat.ron", "(\n    dynamic_friction: 0.6,\n    static_friction: 0.6,\n    bounciness: 0.1,\n)\n"),
            "timeline" => ("NewTimeline", "timeline.ron", "(\n    duration: 4.0,\n    looping: true,\n    translation_keys: [],\n    rotation_keys: [],\n    scale_keys: [],\n    curve_mode: Smooth,\n)\n"),
            "mtimeline" => {
                shader = match me_anim::TimelineAsset::default().to_ron() {
                    Ok(ron) => ron,
                    Err(error) => { self.log("ERR", error); return; }
                };
                ("NewTimeline", "mtimeline.ron", shader.as_str())
            }
            "mbt" => {
                shader = match me_ai::BehaviorTreeAsset::patrol_and_chase_preset().to_ron_string() {
                    Ok(ron) => ron,
                    Err(error) => { self.log("ERR", error.to_string()); return; }
                };
                ("NewBehaviorTree", "mbt.ron", shader.as_str())
            }
            _ => return,
        };
        match creation::template(self, base, stem, ext, content) {
            Ok(path) => {
                self.project_sprite_slice = 0;
                self.refresh_assets();
                self.log("INFO", format!("Created {kind} '{}'", self.asset_rel(&path)));
                if matches!(kind, "material" | "material_graph" | "material_subgraph") {
                    self.focus_panel = FocusPanel::Project;
                    crate::control_actions::inspect_asset(self, path);
                } else {
                    self.selected_asset = Some(path);
                }
            }
            Err(error) => self.log("ERR", format!("Create {kind} failed: {error}")),
        }
    }

    #[cfg(test)]
    pub fn save_material_from_entity(&mut self, app: &App) {
        match self.export_material(app) {
            Ok(out) => {
                self.refresh_assets();
                self.selected_asset = Some(out.clone());
                self.log("INFO", format!("Saved material '{}'. Undo does not delete exported files.", self.asset_rel(&out)));
            }
            Err(error) => self.log("ERR", format!("Save material failed: {error}")),
        }
    }

    pub fn assign_project_texture(
        &mut self,
        asset_idx: usize,
        slot: impl ProjectTextureSlot,
        app: &mut App,
        renderer: Option<&mut SceneRenderer>,
    ) {
        slot.assign_to(self, asset_idx, app, renderer);
    }

    pub(crate) fn assign_project_texture_bool(
        &mut self,
        asset_idx: usize,
        is_normal: bool,
        app: &mut App,
        renderer: Option<&mut SceneRenderer>,
    ) {
        let Some(entry) = self.asset_index.get(asset_idx) else { return };
        if entry.is_dir || !crate::canvas_ops::mesh_texture_asset(&entry.path) { return; }
        let Some(e) = self.inspected_entity().filter(|&e| crate::inspector_actions::material::editable(self, app, e)) else { return };
        let path = self.rel_path(&entry.path);
        let mut reference = me_scene::MeshTextureRef { guid: self.asset_refresh.sprite_guid(asset_idx), path };
        if self.project_map_path(&reference).as_ref() != Some(&reference.path) {
            self.log("WARN", "Ambiguous texture identity. Material unchanged.");
            return;
        }
        let layer = if let Some(renderer) = renderer {
            let upload = me_asset::mesh_texture::read_selected(&self.project_root, reference.guid, &reference.path)
                .and_then(|source| {
                    if source.guid != reference.guid { return Err("Texture identity changed. Refresh Project.".into()); }
                    reference.path = source.path.clone();
                    me_scene::mesh_textures::runtime::upload(renderer, &source, is_normal)
                });
            let id = match upload {
                Ok(id) => id,
                Err(error) => { self.log("WARN", format!("Material unchanged. {error}")); return; }
            };
            self.remember_map(reference.path.clone(), id, is_normal);
            id
        } else if let Some((_, id, _)) = self.custom_textures.iter().find(|(n, layer, kind)| *n == reference.path && *kind == is_normal && *layer != 0) {
            *id
        } else {
            self.log("WARN", "Could not load the texture. Material unchanged.");
            return;
        };
        crate::inspector_actions::material::set_project_map(self, app, e, is_normal, layer, Some(reference));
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
        } else if typed_material::is_asset(path) {
            typed_material::open(self, path);
        } else if name.ends_with(".mat.ron") {
            let is_editor_schema = std::fs::read_to_string(path).is_ok_and(|text| {
                text.contains("schema_version") || text.contains("details:")
            });
            if is_editor_schema {
                self.apply_editor_material(path, app, renderer);
            } else if let Err(err) = self.apply_material(path, app, renderer) {
                self.log("ERR", format!("Apply '{name}' failed: {err}"));
            }
        } else if material_inspector::recognizes(path) {
            if let Err(err) = self.apply_material(path, app, renderer) { self.log("ERR", format!("Apply '{name}' failed: {err}")); }
        } else if me_asset::SpriteRig2DAsset::is_asset_path(path) {
            crate::control_actions::inspect_asset(self, path.to_owned());
            self.open_dock_panel("inspector", "Inspector", &["lighting"]);
            self.focus_panel = FocusPanel::Project;
        } else if name.ends_with(".anim2d.ron") {
            crate::timeline_2d_actions::open_clip(self, app, path);
        } else if let Some(kind) = animation::kind(path) {
            let Some(e) = self.inspected_entity() else { self.log("WARN", format!("Select a GameObject first to attach '{name}'")); return; };
            if let Err(err) = self.apply_animation(e, kind, path, app, animation::Destination::Open) { self.log("ERR", format!("Apply '{name}' failed: {err}")); }
        } else if matches!(ext.as_str(), "glb" | "gltf" | "obj" | "fbx") {
            if let Some(renderer) = renderer { self.instantiate_model_3d(app, renderer, path, None); }
        } else if ext == "hdr" {
            if let Some(r) = renderer {
                let cache_root = self.project_root.join("Library/Cache");
                if let Some(blob) = crate::asset_cache::load_or_prepare_hdr_f16(&cache_root, path, "hdr_user_env", |_, _, _| {}) {
                    r.upload_environment_hdr_f16(&blob);
                    crate::preview_lighting::record_hdr_override(self, app, path.to_owned());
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
                self.assign_project_texture(idx, if is_normal { MaterialMap::Normal } else { MaterialMap::Base }, app, renderer);
            } else {
                self.open_dock_panel("inspector", "Inspector", &["lighting"]);
                self.log("INFO", format!("Opened texture '{name}' in Inspector"));
            }
        } else if file_actions::is_text(path) {
            if ext == "js" {
                let relative = self.rel_path(path);
                if crate::inspector_panel::script::creator_source::act(self, &relative, false) { return; }
            }
            crate::code_editor::open(self, path);
        } else {
            self.open_dock_panel("inspector", "Inspector", &["lighting"]);
            self.log("INFO", format!("Opened '{name}' in Inspector"));
        }
    }

    pub(crate) fn open_prefab_asset(&mut self, path: &Path, app: &mut App, root_offset: Vec3) -> Result<(), String> {
        self.instantiate_project_prefab(path, app, root_offset, false)
    }

    pub(crate) fn place_prefab_asset(&mut self, path: &Path, app: &mut App, point: Vec3) -> Result<(), String> {
        self.instantiate_project_prefab(path, app, point, true)
    }

    fn instantiate_project_prefab(&mut self, path: &Path, app: &mut App, offset_or_point: Vec3, at_point: bool) -> Result<(), String> {
        let (prefab, reference, source_path) = self.prepare_prefab_instance(path, app)?;
        let root_offset = if at_point {
            let root = prefab.entities.first().ok_or("Prefab has no root")?;
            offset_or_point - Vec3::from_array(root.translation)
        } else { offset_or_point };
        if !root_offset.is_finite() { return Err("Invalid Prefab placement".into()); }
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
