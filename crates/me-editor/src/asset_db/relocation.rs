use super::{creation, trash};
use crate::state::EditorState;
use me_app::App;
use me_asset::AssetMeta;
use me_ecs::Entity;
use me_project::{cache_paths::is_reparse_or_symlink, pin_plain_directory, rename_exclusive};
use me_scene::{MaterialMap, MeshTextureRef, MeshTextureRefs, TransactionLog};
use me_ui::UiTree;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{Error, ErrorKind, Result},
    path::{Path, PathBuf},
};

mod history;
mod source;
pub(crate) use source::MoveSource;

const MOVES: &str = "ProjectMoves";

#[derive(Serialize, Deserialize)]
struct Receipt {
    source: PathBuf,
    destination: PathBuf,
    source_meta: PathBuf,
    destination_meta: PathBuf,
    paired: bool,
}

pub(crate) struct ProjectMove {
    source: PathBuf,
    destination: PathBuf,
    folder: bool,
    snapshot: history::Snapshot,
    texture_changes: Vec<TextureChange>,
}

struct TextureChange {
    map: MaterialMap,
    before: MeshTextureRef,
    after: MeshTextureRef,
}

pub(crate) fn has_project_history(state: &EditorState, app: &App, redo: bool) -> bool {
    matches!(state.focus_panel, crate::state::FocusPanel::Project | crate::state::FocusPanel::Assets)
        && app.world.get_resource::<TransactionLog>().is_some_and(|log| log.is_editor_history::<ProjectMove>(redo))
}

struct Recovery {
    path: PathBuf,
    _pins: Vec<File>,
}

impl Recovery {
    fn record(state: &EditorState, receipt: &Receipt) -> Result<Self> {
        let mut directory = state.project_root.clone();
        let mut pins = vec![pin_plain_directory(&directory)?];
        for part in ["Library", MOVES] {
            directory.push(part);
            match fs::create_dir(&directory) {
                Ok(()) => {}
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
            pins.push(pin_plain_directory(&directory)?);
        }
        let path = directory.join(format!(
            "{}.ron",
            me_project::unique_id().map_err(Error::other)?
        ));
        me_project::atomic_ron(&path, receipt, false).map_err(Error::other)?;
        Ok(Self { path, _pins: pins })
    }

    fn complete(self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub(super) fn rename_name(source: &Path, name: &str, directory: bool) -> Result<String> {
    let name = name.trim();
    if name.is_empty()
        || name.starts_with('.')
        || name.ends_with('.')
        || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|', '\0'])
        || Path::new(name)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("meta"))
    {
        return Err(Error::other(
            "Enter a valid asset name without a path or .meta suffix",
        ));
    }
    if directory {
        return Ok(name.into());
    }
    let (_, suffix, _) = creation::classify(source)?;
    if name
        .to_ascii_lowercase()
        .ends_with(&suffix.to_ascii_lowercase())
    {
        Ok(name.into())
    } else {
        Ok(format!("{name}{suffix}"))
    }
}

fn metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Ok(meta) if is_reparse_or_symlink(&meta) || !(meta.is_dir() || meta.is_file()) => {
            Err(Error::other(format!(
                "Unsupported link or special file at {}",
                path.display()
            )))
        }
        result => result.map(Some),
    }
}

fn blocked(state: &EditorState, source: &Path) -> Option<&'static str> {
    if state.is_playing || state.is_paused || state.code.debugger.paused.is_some() {
        return Some("Exit Play Mode before moving or renaming assets");
    }
    if let Some(reason) = crate::scene_document::prefab::asset_mutation_reason(state, source) {
        return Some(reason);
    }
    if trash::dirty_under(state, source) {
        return Some("Finish editing or packing this asset before moving it");
    }
    // GUID-backed scene lists locate moved assets. Legacy launch paths remain path-only.
    if let Ok(project) = me_project::Project::open(&state.project_root) {
        let fixed = [
            (project.manifest.scenes.is_none()).then_some(project.manifest.startup_scene.as_str()),
            (!project.manifest.script_entry.is_empty())
                .then_some(project.manifest.script_entry.as_str()),
        ];
        if fixed.into_iter().flatten().any(|value| {
            let Ok(path) = me_project::relative_path(Path::new(value)) else {
                return false;
            };
            [
                state.project_root.join(&path),
                state.assets_root.join(&path),
            ]
            .iter()
            .any(|path| path.starts_with(source))
        }) {
            return Some("Update the Project launch path before moving this asset");
        }
    }
    None
}

pub(super) fn move_asset(
    state: &mut EditorState,
    source: &Path,
    destination: &Path,
    folder: bool,
) -> Result<bool> {
    move_checked(state, source, destination, folder, |_, _| Ok(())).map(|result| result.is_some())
}

pub(super) fn move_asset_with_history(state: &mut EditorState, app: &mut App, source: &Path, destination: &Path, folder: bool, label: &str) -> Result<bool> {
    if app.world.get_resource::<TransactionLog>().is_none() { return Err(Error::other("Editor history is unavailable")); }
    let Some(snapshot) = move_checked(state, source, destination, folder, history::Snapshot::capture)? else { return Ok(false); };
    let (targets, texture_changes) = remap_mesh_textures(state, app, source, destination).into_iter().unzip();
    let entry = ProjectMove { source: source.to_owned(), destination: destination.to_owned(), folder, snapshot, texture_changes };
    app.world.resource_mut::<TransactionLog>().record_editor_history(label.into(), entry, targets);
    refresh_resources(state, app, destination, folder);
    Ok(true)
}

impl ProjectMove {
    pub(crate) fn replay(&self, state: &mut EditorState, app: &mut App, id: u64, targets: Vec<Entity>, redo: bool) -> Option<String> {
        let (source, destination, action) = if redo { (&self.source, &self.destination, "Redo") } else { (&self.destination, &self.source, "Undo") };
        let refs = targets.into_iter().zip(&self.texture_changes);
        if !refs.clone().all(|(target, change)| {
            let (from, _) = change.direction(redo);
            app.world.get::<MeshTextureRefs>(target).and_then(|refs| refs.get_map(change.map)) == Some(from)
        }) {
            state.log("WARN", format!("{action} Project move blocked. An affected scene texture reference changed."));
            return None;
        }
        if let Err(error) = move_checked(state, source, destination, self.folder, |project, receipt| self.snapshot.check(project, receipt, redo)) {
            state.log("WARN", format!("{action} Project move blocked ({} → {}): {error}", state.asset_rel(source), state.asset_rel(destination)));
            return None;
        }
        let label = app.world.resource_mut::<TransactionLog>().finish_editor_history(redo, id).expect("current Project history entry");
        for (target, change) in refs {
            let (_, to) = change.direction(redo);
            app.world.get_mut::<MeshTextureRefs>(target).expect("checked mesh texture references").set_map(change.map, Some(to.clone()));
            state.scene_dirty = true;
        }
        refresh_resources(state, app, destination, self.folder);
        if state.scene_dirty { state.check_scene_savepoint(app); }
        state.log("INFO", format!("{action} `{label}`"));
        Some(label)
    }
}

impl TextureChange {
    fn direction(&self, redo: bool) -> (&MeshTextureRef, &MeshTextureRef) {
        if redo { (&self.before, &self.after) } else { (&self.after, &self.before) }
    }
}

fn move_checked<T>(state: &mut EditorState, source: &Path, destination: &Path, folder: bool, check: impl FnOnce(&Path, &Receipt) -> Result<T>) -> Result<Option<T>> {
    if source == destination {
        return Ok(None);
    }
    if let Some(reason) = blocked(state, source) {
        return Err(Error::other(reason));
    }
    let _source = trash::pin_asset_parents(state, source)?;
    if folder
        && destination
            .parent()
            .is_some_and(|parent| parent.starts_with(source))
    {
        return Err(Error::other(
            "Cannot move a folder into itself or one of its children",
        ));
    }
    let _destination = trash::pin_asset_parents(state, destination)?;
    let source_metadata = metadata(source)?.ok_or_else(|| Error::other("Asset is missing"))?;
    if source_metadata.is_dir() != folder {
        return Err(Error::other("The asset changed on disk"));
    }
    // Check the resolved parents as well, including case-insensitive aliases on Windows.
    if folder
        && fs::canonicalize(destination.parent().unwrap())?.starts_with(fs::canonicalize(source)?)
    {
        return Err(Error::other(
            "Cannot move a folder into itself or one of its children",
        ));
    }
    let source_meta = AssetMeta::sidecar_path(source);
    let paired = match metadata(&source_meta)? {
        Some(meta) if meta.is_file() => true,
        Some(_) => return Err(Error::other("Expected a regular .meta file")),
        None => false,
    };
    let receipt = Receipt {
        source: source.to_owned(),
        destination: destination.to_owned(),
        source_meta,
        destination_meta: AssetMeta::sidecar_path(destination),
        paired,
    };
    if metadata(destination)?.is_some() || metadata(&receipt.destination_meta)?.is_some() {
        return Err(Error::new(
            ErrorKind::AlreadyExists,
            "The destination asset or its .meta already exists",
        ));
    }
    creation::data_asset::validate_move(state, source, destination, folder)?;
    let recovery = Recovery::record(state, &receipt)?;
    let checked = match check(&state.project_root, &receipt) {
        Ok(checked) => checked,
        Err(error) => {
            recovery.complete();
            return Err(error);
        }
    };
    move_pair(&receipt, recovery, rename_exclusive)?;
    update_paths(state, source, destination, folder);
    Ok(Some(checked))
}

fn move_pair(
    receipt: &Receipt,
    recovery: Recovery,
    rename: impl Fn(&Path, &Path) -> Result<()>,
) -> Result<()> {
    if let Err(error) = rename(&receipt.source, &receipt.destination) {
        recovery.complete();
        return Err(error);
    }
    let meta = if receipt.paired {
        rename(&receipt.source_meta, &receipt.destination_meta)
    } else {
        metadata(&receipt.destination_meta).and_then(|destination_meta| {
            if destination_meta.is_none() && metadata(&receipt.source_meta)?.is_none() {
                Ok(())
            } else {
                Err(Error::new(
                    ErrorKind::AlreadyExists,
                    "A .meta appeared during the move",
                ))
            }
        })
    };
    if let Err(error) = meta {
        match rename(&receipt.destination, &receipt.source) {
            Ok(()) => {
                recovery.complete();
                return Err(Error::other(format!(
                    "Could not complete the metadata step. Asset moved back: {error}"
                )));
            }
            Err(rollback) => {
                return Err(Error::other(format!(
                    "Could not complete the metadata step ({error}) or move the asset back ({rollback}). Both were kept. Recover using {}",
                    recovery.path.display()
                )));
            }
        }
    }
    recovery.complete();
    Ok(())
}

fn replacement(path: &Path, source: &Path, destination: &Path) -> Option<PathBuf> {
    let suffix = path.strip_prefix(source).ok()?;
    Some(if suffix.as_os_str().is_empty() {
        destination.to_owned()
    } else {
        destination.join(suffix)
    })
}

fn update_paths(state: &mut EditorState, source: &Path, destination: &Path, folder: bool) {
    crate::scene_document::open_recent::remap(state, source, destination);
    if folder { crate::project_panel::favorites::remap_folder(state, source, destination); }
    state.material_assets.renamed(source, destination);
    let moved = |path: &Path| replacement(path, source, destination);
    if state.inspector_locked && let Some(asset) = &mut state.locked_asset
        && let Some(path) = moved(&asset.path)
    {
        asset.path = path;
    }
    let old_relative = state.rel_path(source);
    let new_relative = state.rel_path(destination);
    for (path, _, _) in &mut state.custom_textures {
        if let Some(new_path) = replacement(
            Path::new(path),
            Path::new(&old_relative),
            Path::new(&new_relative),
        ) {
            *path = new_path.to_string_lossy().replace('\\', "/");
        }
    }
    if let Some((path, _)) = &mut state.scene_document.scene_disk_revision && let Some(next) = moved(path) {
        *path = next;
    }
    if let Some((path, _)) = &mut state.scene_document.scene_meta_identity && let Some(next) = moved(path) {
        *path = next;
    }
    if let Some((path, _)) = &mut state.scene_document.opened_scene_title && let Some(next) = moved(path) {
        *path = next;
    }
    if let Some(scene) = state.active_scene_path.as_deref().and_then(moved) {
        state.active_scene_name = scene
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        state.active_scene_path = Some(scene);
    }
    if let Some(directory) = moved(&state.current_dir) {
        state.current_dir = directory;
        state.project_folders.reveal_current();
    }
    state.expanded_dirs = state
        .expanded_dirs
        .drain()
        .map(|path| moved(&path).unwrap_or(path))
        .collect();
    for parent in state
        .current_dir
        .ancestors()
        .take_while(|path| path.starts_with(&state.assets_root))
    {
        state.expanded_dirs.insert(parent.to_owned());
    }
    if let Some(path) = state.rename_asset_path.as_deref().and_then(moved) {
        state.rename_asset_path = Some(path);
    }

    if state
        .tile_palette
        .project_reveal()
        .as_deref()
        .is_some_and(|path| moved(path).is_some())
    {
        state.tile_palette.take_project_reveal_offset();
    }
    if folder || crate::font_importer::recognizes(source) {
        state.font_import.renamed(source, destination);
        state.font_watcher.request();
    }
    if let Some(draft) = &mut state.audio.draft
        && let Some(path) = moved(&draft.path)
    {
        draft.path = path;
    }
    if let Some(crate::state::audio::Owner::Asset(path)) = &mut state.audio.preview_owner
        && let Some(replacement) = moved(path)
    {
        *path = replacement;
    }
    if let Some((path, _)) = &mut state.prefab_ui.ping
        && let Some(replacement) = moved(path)
    {
        *path = replacement;
    }
    let selected = state.selected_asset.as_deref().and_then(moved);
    if let Some(path) = &selected {
        state.selected_asset = Some(path.clone());
    }
    state.pending_prefab_reload |= folder || super::is_prefab_asset(source);
    state.refresh_assets();
    if let Some(path) = selected {
        let slice = state.project_sprite_slice;
        crate::control_actions::inspect_asset(state, path);
        state.project_sprite_slice = slice;
    }
    if crate::inspector_panel::script_assets::is_script(destination) {
        let _ = state.script_ui.schema(
            &state.project_root,
            None,
            &state.rel_path(destination),
            None,
        );
    }
}

fn remap_mesh_textures(state: &mut EditorState, app: &mut App, source: &Path, destination: &Path) -> Vec<(Entity, TextureChange)> {
    use crate::inspector_panel::script_assets;
    use me_ecs::{With, Without};
    use me_scene::TransientSceneEntity;
    let source = PathBuf::from(state.rel_path(source));
    let destination = PathBuf::from(state.rel_path(destination));
    let mut targets = std::collections::HashMap::new();
    let mut changes = Vec::new();
    let mut query = app.world.query_filtered::<(Entity, &mut MeshTextureRefs), (With<me_render::MeshRenderer>, Without<TransientSceneEntity>)>();
    for (entity, mut textures) in query.iter_mut(&mut app.world) {
        for map in MaterialMap::ALL {
            let Some(reference) = textures.get_map(map) else { continue; };
            let Some(next) = replacement(Path::new(&reference.path), &source, &destination) else { continue; };
            // Read each affected destination at most once. A reused hint must not retarget another GUID.
            let target = targets.entry(next).or_insert_with_key(|path| {
                let relative = state.rel_path(path);
                let file = script_assets::safe_asset(state, &relative)?;
                let guid = script_assets::safe_meta(state, &file).map(|meta| meta.guid);
                Some((relative, guid))
            });
            if let Some((path, guid)) = target && (reference.guid.is_none() || reference.guid == *guid) {
                let mut relocated = reference.clone();
                relocated.path.clone_from(path);
                changes.push((entity, TextureChange { map, before: reference.clone(), after: relocated.clone() }));
                textures.set_map(map, Some(relocated));
            }
        }
    }
    state.scene_dirty |= !changes.is_empty();
    changes
}

pub(crate) fn refresh_live(state: &mut EditorState, app: &mut App, source: &Path, path: &Path, folder: bool) {
    remap_mesh_textures(state, app, source, path);
    refresh_resources(state, app, path, folder);
}

fn refresh_resources(state: &mut EditorState, app: &mut App, path: &Path, folder: bool) {
    if folder || me_asset::physics_material_2d::is_material_path(path) {
        crate::physics_material_2d::refresh(state, app);
    }
    if state.audio.indexed_paths.is_some() || crate::state::audio::is_audio(path) {
        crate::state::audio::input::index_project(state, app);
    }
    if folder || crate::localization_actions::is_table(path) {
        crate::localization_actions::reload_authored_catalog(app);
    }
}

fn drop_directory(
    tree: &UiTree,
    state: &EditorState,
    point: [f32; 2],
    name: &str,
) -> Option<PathBuf> {
    use crate::controls_ctx::region_at;
    if region_at(tree, point[0], point[1], &["ProjectBody"]).is_none()
        || !crate::project_panel::hit::current(tree, point, name, state)
    {
        return None;
    }
    if matches!(name, "ProjDir_Root" | "AssetFold_Root")
        && region_at(tree, point[0], point[1], &["ProjectFolders"]).is_some()
    {
        return Some(state.assets_root.clone());
    }
    if let Some(index) = name
        .strip_prefix("AssetFold_")
        .and_then(|id| id.parse::<usize>().ok())
        && region_at(tree, point[0], point[1], &["ProjectFolders"]).is_some()
    {
        return state
            .asset_index
            .get(index)
            .filter(|entry| entry.is_dir)
            .map(|entry| entry.path.clone());
    }
    crate::canvas_ops::project_drag_asset(state, name)
        .filter(|entry| entry.is_dir)
        .map(|entry| entry.path)
}

pub(crate) fn drop_in_project(
    tree: &UiTree,
    state: &mut EditorState,
    app: &mut App,
    point: [f32; 2],
    name: &str,
    source: &Path,
    folder: bool,
    original: Option<&MoveSource>,
) -> bool {
    let Some(directory) = drop_directory(tree, state, point, name) else {
        return false;
    };
    let Some(file_name) = source.file_name() else {
        return true;
    };
    if !original.is_some_and(|original| original.current(state, source)) {
        state.log("WARN", "Asset or metadata changed or unavailable. Move cancelled.");
        return true;
    }
    let destination = directory.join(file_name);
    match move_asset_with_history(state, app, source, &destination, folder, "Move Asset") {
        Ok(true) => {
            state.log(
                "INFO",
                format!("Moved asset to '{}'", state.asset_rel(&destination)),
            );
        }
        Ok(false) => {}
        Err(error) => state.log("ERR", format!("Move failed: {error}")),
    }
    true
}

#[cfg(test)]
mod tests;
