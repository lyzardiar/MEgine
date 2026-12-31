//! Shared Project labels follow the GUID through moves, trash and reimport.
use super::{EditorState, FocusedInput, relocation::MoveSource, reimport};
use crate::project_panel::selection;
use me_asset::project_scan::Catalog;
use me_base::AssetGuid;
use me_project::{open_plain_file, pin_plain_directory};
use std::{collections::{BTreeMap, BTreeSet, HashMap, HashSet}, fs, io::{self, Error, ErrorKind, Read}, path::Path, sync::atomic::AtomicBool};

const FILE: &str = "ProjectSettings/AssetLabels.ron";
type Names = BTreeSet<String>;
type Labels = BTreeMap<AssetGuid, Names>;

fn load(root: &Path) -> io::Result<Labels> {
    let _root = pin_plain_directory(root)?;
    let read = || -> io::Result<Labels> {
        let _settings = pin_plain_directory(&root.join("ProjectSettings"))?;
        let mut data = String::new();
        open_plain_file(&root.join(FILE), false, false)?.read_to_string(&mut data)?;
        ron::from_str(&data).map_err(Error::other)
    };
    match read() {
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(Labels::new()),
        result => result,
    }
}

#[derive(Default)]
pub(crate) struct Index {
    rows: HashMap<usize, Names>,
    ambiguous: HashSet<AssetGuid>,
    error: Option<String>,
}

impl Index {
    pub(super) fn scan(root: &Path, catalog: &Catalog, images: &HashMap<usize, AssetGuid>, cancel: &AtomicBool) -> io::Result<Self> {
        let owners = reimport::owners(root, catalog, images, cancel)?;
        let ambiguous = owners.iter().filter_map(|(&guid, row)| row.is_none().then_some(guid)).collect();
        let mut index = Self { ambiguous, ..Self::default() };
        match load(root) {
            Ok(labels) => for (guid, names) in labels {
                if let Some(&Some(row)) = owners.get(&guid) { index.rows.insert(row, names); }
            },
            Err(err) => index.error = Some(err.to_string()),
        }
        Ok(index)
    }

    pub(super) fn contains(&self, index: usize, label: &str) -> bool {
        self.rows.get(&index).is_some_and(|names| names.contains(label))
    }

    pub(super) fn error(&self) -> Option<&str> { self.error.as_deref() }
}

fn target(state: &EditorState) -> io::Result<(usize, &Path)> {
    if state.is_playing || state.is_paused || state.asset_refresh.running() || state.project_sprite_slice != 0
        || !state.project_asset_index_is_current() || selection::has_foreign_target(state)
    {
        return Err(Error::other("Select one file and finish refreshing or playing before editing labels"));
    }
    let path = state.selected_asset.as_deref().ok_or_else(|| Error::other("Select a file"))?;
    let index = state.asset_index.iter().position(|entry| !entry.is_dir && entry.path == path)
        .ok_or_else(|| Error::other("Refresh Project and select a file"))?;
    Ok((index, path))
}

// Share the Project IME input and Escape handling. Keep the source guard but
// leave the rename path empty, so a label draft can never rename the file.
pub(crate) fn editing(state: &EditorState) -> bool {
    state.focused_input == FocusedInput::ProjectRename && state.rename_asset_path.is_none() && state.rename_asset_source.is_some()
}

pub(crate) fn begin(state: &mut EditorState) -> io::Result<()> {
    let (index, path) = target(state)?;
    let source = MoveSource::capture(state, path)?;
    let meta = reimport::metadata(&state.project_root, path)?
        .ok_or_else(|| Error::other("Run Reimport All first. This file has no .meta GUID."))?;
    let labels = load(&state.project_root)?;
    if state.asset_refresh.labels.ambiguous.contains(&meta.guid) || labels.get(&meta.guid) != state.asset_refresh.labels.rows.get(&index) {
        return Err(Error::other("Labels changed or GUID is ambiguous. Refresh Project first."));
    }
    state.asset_rename_draft = labels.get(&meta.guid).map(|names| names.iter().cloned().collect::<Vec<_>>().join(" ")).unwrap_or_default();
    state.rename_asset_source = Some(source);
    state.rename_asset_path = None;
    crate::name_edit::begin(state, FocusedInput::ProjectRename);
    state.status_message = "Separate labels with spaces or commas. Enter to save, Esc to cancel. Search with t:prefab l:ui.".into();
    Ok(())
}

pub(super) fn save(state: &mut EditorState, source: MoveSource) -> io::Result<()> {
    let (index, path) = target(state)?;
    let root = &state.project_root;
    let _pins = super::trash::pin_asset_parents(state, path)?;
    if !source.current(state, path) { return Err(Error::other("Asset or metadata changed. Edit labels again.")); }
    let guid = reimport::metadata(root, path)?.ok_or_else(|| Error::other("Missing .meta GUID"))?.guid;
    let names: Names = state.asset_rename_draft.split(|c: char| c.is_whitespace() || c == ',' || c == '，')
        .filter(|s| !s.is_empty()).map(str::to_lowercase).collect();
    let settings = root.join("ProjectSettings");
    if let Err(err) = fs::create_dir(&settings) && err.kind() != ErrorKind::AlreadyExists { return Err(err); }
    let _settings = pin_plain_directory(&settings)?;
    let mut labels = load(root)?;
    if state.asset_refresh.labels.ambiguous.contains(&guid) || labels.get(&guid) != state.asset_refresh.labels.rows.get(&index) {
        return Err(Error::other("Labels changed. Refresh Project before editing."));
    }
    if names.is_empty() { labels.remove(&guid); } else { labels.insert(guid, names.clone()); }
    me_project::atomic_ron(&root.join(FILE), &labels, true).map_err(Error::other)?;
    let rows = &mut state.asset_refresh.labels.rows;
    if names.is_empty() { rows.remove(&index); } else { rows.insert(index, names); }
    state.project_results.get_mut().take();
    state.reset_project_scroll();
    state.log("INFO", "Asset labels saved");
    Ok(())
}
