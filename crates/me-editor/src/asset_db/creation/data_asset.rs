//! Author and duplicate native typed project data through the paired Project publisher.

use crate::{menu_engine::{MenuEntry, item_ex}, state::{AssetTypeFilter, EditorState, FocusPanel}};
use me_asset::{AssetMeta, ImporterKind, project_data::{MAX_BYTES, MAX_PATH_BYTES, typed::{self, DataAsset, DataKind}}};
use me_ui::icons::lucide as ic;
use std::{fs, io::{Error, ErrorKind, Read, Result}, path::{Path, PathBuf}};

#[cfg(test)]
mod tests;

pub(crate) const COMMAND: &str = "AssetCreate_DataAsset";
pub(in crate::asset_db) use typed::SUFFIX;
const PLAY_NOTICE: &str = "Read-only while playing";

pub(crate) fn menu_entry(is_playing: bool) -> MenuEntry {
    item_ex(COMMAND, Some(ic::DATABASE), "Data Asset", if is_playing { PLAY_NOTICE } else { "" }, !is_playing, false)
}

fn editable(state: &EditorState) -> Result<()> {
    if state.is_playing || state.is_paused || state.code.debugger.paused.is_some() { return Err(Error::other(PLAY_NOTICE)); }
    if !native_mount(state) { return Err(Error::other("Data Assets require a native assets directory")); }
    Ok(())
}

pub(in crate::asset_db) fn native_mount(state: &EditorState) -> bool { state.assets_root == state.project_root.join("assets") }

pub(in crate::asset_db) fn validate_rename(state: &EditorState, source: &Path, target: &Path) -> Result<()> {
    if !typed::is_typed_path(&state.rel_path(target)) { return Err(Error::other("Invalid Data Asset path")); }
    let folder = source.parent().ok_or_else(|| Error::other("Missing Data Asset directory"))?;
    let target_name = target.file_name().expect("Data Asset name").to_string_lossy().to_lowercase();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().to_lowercase() == target_name && entry.path() != source {
            return Err(Error::new(ErrorKind::AlreadyExists, "The destination Data Asset name already exists"));
        }
    }
    Ok(())
}

fn project_relative(root: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?;
    let components = relative.iter().map(|part| part.to_str()).collect::<Option<Vec<_>>>()?;
    Some(components.join("/"))
}

fn data_room(root: &Path, folder: &Path) -> usize {
    let Some(path) = project_relative(root, folder) else { return 0; };
    if !typed::is_typed_path(&format!("{path}/x{SUFFIX}")) { return 0; }
    MAX_PATH_BYTES - path.len() - 1
}

fn validate_file_move(root: &Path, source: &Path, target: &Path) -> Result<()> {
    let typed_path = |path| project_relative(root, path).is_some_and(|path| typed::is_typed_path(&path));
    match (typed_path(source), typed_path(target)) {
        (true, false) => Err(Error::other(format!("Data Asset must remain at a supported assets/Data path: {}", source.display()))),
        (false, true) => Err(Error::other(format!("Moving {} would treat it as a Data Asset", source.display()))),
        _ => Ok(()),
    }
}

fn validate_folder_move(root: &Path, source: &Path, target: &Path) -> Result<()> {
    // Equal budgets preserve classification for every descendant, including long paths.
    if data_room(root, source) == data_room(root, target) { return Ok(()); }
    let _folder = me_project::pin_plain_directory(source)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)?;
        if me_project::cache_paths::is_reparse_or_symlink(&metadata) { continue; }
        let target = target.join(entry.file_name());
        if metadata.is_dir() { validate_folder_move(root, &path, &target)?; }
        else if metadata.is_file() { validate_file_move(root, &path, &target)?; }
    }
    Ok(())
}

pub(in crate::asset_db) fn validate_move(state: &EditorState, source: &Path, target: &Path, folder: bool) -> Result<()> {
    if !native_mount(state) { return Ok(()); }
    let touches_data = |path: &Path| path.strip_prefix(&state.assets_root).ok().and_then(|path| path.iter().next())
        .is_some_and(|part| part.eq_ignore_ascii_case("Data"));
    if !touches_data(source) && !touches_data(target) { return Ok(()); }
    let root = state.project_root.as_path();
    // Resolve existing Windows aliases while retaining the requested final name.
    #[cfg(windows)]
    let (actual_root, actual_source, actual_target) = (
        root.canonicalize()?, source.canonicalize()?,
        target.parent().expect("pinned Project folder").canonicalize()?.join(target.file_name().expect("Project asset name")),
    );
    #[cfg(windows)]
    let (root, source, target) = (actual_root.as_path(), actual_source.as_path(), actual_target.as_path());
    if folder { validate_folder_move(root, source, target) } else { validate_file_move(root, source, target) }
}

fn exact_entry(parent: &Path, name: &str) -> Result<bool> {
    for entry in fs::read_dir(parent)? {
        if entry?.file_name() == name { return Ok(true); }
    }
    Ok(false)
}

fn create(state: &EditorState) -> Result<PathBuf> {
    editable(state)?;
    me_project::Project::open(&state.project_root).map_err(Error::other)?;
    let _assets = super::pin_folder(state, &state.assets_root)?;
    let root = state.assets_root.join("Data");
    if !exact_entry(&state.project_root, "assets")? || super::occupied(&root)? && !exact_entry(&state.assets_root, "Data")? {
        return Err(Error::other("Use the exact assets/Data directory name"));
    }
    let root = super::export_folder(state, "Data")?;
    let folder = if state.current_dir.starts_with(&root) { &state.current_dir } else { &root };
    let _folder = super::pin_folder(state, folder)?;
    let catalog = typed::catalog(&state.project_root).map_err(Error::other)?;
    for index in 1..=u32::MAX {
        let schema = if index == 1 { "NewData".to_owned() } else { format!("NewData_{index}") };
        let path = folder.join(format!("{schema}{SUFFIX}"));
        let relative = state.rel_path(&path);
        if !typed::is_typed_path(&relative) { return Err(Error::other("Invalid Data Asset directory")); }
        if catalog.iter().any(|entry| entry.asset.schema == schema || entry.path.eq_ignore_ascii_case(&relative)) { continue; }
        let asset = DataAsset {
            version: 1, schema,
            fields: [("active".into(), DataKind::Bool)].into(),
            values: [("active".into(), serde_json::Value::Bool(true))].into(),
        };
        match super::create(state, &path, &asset.encode().map_err(Error::other)?, ImporterKind::Raw) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(Error::other("No available Data Asset name"))
}

fn read(path: &Path) -> Result<Vec<u8>> {
    let file = me_project::open_plain_single_link_file(path)?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_BYTES { return Err(Error::other("Data Asset or its .meta exceeds 1 MiB")); }
    Ok(bytes)
}

pub(super) fn duplicate(state: &EditorState, source: &Path, relative: &str) -> Result<PathBuf> {
    editable(state)?;
    let _parents = super::pin_asset_parents(state, source)?;
    let revision = super::super::relocation::MoveSource::capture(state, source)?;
    let bytes = read(source)?;
    let meta = AssetMeta::parse_bytes(&read(&AssetMeta::sidecar_path(source))?).map_err(Error::other)?;
    let asset = DataAsset::parse(&bytes).map_err(Error::other)?;
    let catalog = typed::catalog(&state.project_root).map_err(Error::other)?;
    if meta.importer != ImporterKind::Raw || !catalog.iter().any(|entry| entry.path == relative && entry.guid == meta.guid && entry.asset == asset) {
        return Err(Error::other("Data Asset requires a current Raw registration"));
    }
    let (stem, suffix, _) = super::classify(Path::new(relative))?;
    let folder = source.parent().ok_or_else(|| Error::other("Missing Data Asset directory"))?;
    let new_meta = super::encoded(meta)?;
    for index in 1..=u32::MAX {
        let path = folder.join(format!("{stem}_Copy{index}{suffix}"));
        let relative = state.rel_path(&path);
        if !typed::is_typed_path(&relative) { return Err(Error::other("Copy name exceeds Data Asset path limits")); }
        let folded = relative.to_lowercase();
        if catalog.iter().any(|entry| entry.path.to_lowercase() == folded) { continue; }
        if !revision.current(state, source) { return Err(Error::other("Data Asset or its .meta changed on disk")); }
        match super::publish(&path, bytes.as_slice(), Some(&new_meta)) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(Error::other("No available Data Asset copy name"))
}

pub(in crate::asset_db) fn create_and_select(state: &mut EditorState) {
    let path = match create(state) {
        Ok(path) => path,
        Err(error) => { state.log("WARN", format!("Create Data Asset failed: {error}")); return; }
    };
    state.refresh_assets();
    state.open_folder(path.parent().expect("Data Asset directory").to_owned());
    state.project_search.clear();
    state.project_type_filter = AssetTypeFilter::All;
    state.focus_panel = FocusPanel::Project;
    state.insp_scroll = 0.0;
    crate::project_panel::selection::clear(state);
    state.project_keyboard_cursor = Some(crate::project_panel::rows::Cursor::Asset(path.clone()));
    state.script_ui.project_reveal.set(true);
    state.log("INFO", format!("Created Data Asset '{}'", state.asset_rel(&path)));
    crate::control_actions::inspect_asset(state, path);
}
