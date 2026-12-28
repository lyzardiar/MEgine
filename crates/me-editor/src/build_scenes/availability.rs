//! Shared enablement and command checks for the scene list.
use super::{Draft, EditorState, Entry, Path, UiNodeId, UiStyle, UiTree, WidgetKind, button, pk};
use std::{collections::HashSet, fs, path::PathBuf, time::SystemTime};

#[cfg(test)]
mod tests;

type Stamp = (u64, Option<SystemTime>);

pub(super) struct SceneProbe {
    path: PathBuf,
    scene: Stamp,
    meta: Stamp,
    revision: u64,
    result: Result<(), &'static str>,
}

// Replacing a stale GUID at the same path is a valid repair. Adding a
// second row for that path or taking another row's GUID is not.
pub(super) struct Relink<'a> {
    ids: HashSet<me_base::AssetGuid>,
    paths: HashSet<&'a str>,
}

impl<'a> Relink<'a> {
    pub(super) fn new(draft: &'a Draft) -> Self {
        Self {
            ids: draft.rows.iter().map(|row| row.guid).collect(),
            paths: draft.rows.iter().map(|row| row.path.as_str()).collect(),
        }
    }

    pub(super) fn allows(&self, target: &Entry, choice: &Entry) -> bool {
        !self.ids.contains(&choice.guid)
            && (choice.path == target.path || !self.paths.contains(choice.path.as_str()))
    }
}

fn stamp(path: &Path) -> Option<Stamp> {
    let metadata = fs::symlink_metadata(path).ok()?;
    (metadata.is_file() && !me_project::cache_paths::is_reparse_or_symlink(&metadata))
        .then(|| (metadata.len(), metadata.modified().ok()))
}

pub(super) fn readable(path: &Path) -> bool {
    if path.extension().is_some_and(|ext| ext == "bin") {
        me_scene_importer::load_scene_bin(path).is_ok()
    } else {
        me_scene_importer::load_scene_ron(path).is_ok()
    }
}

fn scene_source(root: &Path, row: &Entry) -> Result<PathBuf, &'static str> {
    let relative = me_project::relative_path(Path::new(&row.path)).map_err(|_| "Outside project")?;
    let path = root.join(relative);
    let actual = path.canonicalize().map_err(|_| "Scene missing")?;
    if !actual.starts_with(root.canonicalize().map_err(|_| "Project missing")?) { return Err("Outside project"); }
    let meta = me_asset::AssetMeta::sidecar_path(&path);
    if stamp(&meta).is_none() || stamp(&path).is_none() { return Err("Missing scene or meta"); }
    // Match the manifest scanner. AssetMeta::read also accepts legacy GUIDs
    // in malformed documents with no importer, which scene_choices ignores.
    #[derive(serde::Deserialize)]
    struct SceneMeta { importer: me_asset::ImporterKind, guid: me_base::AssetGuid }
    let text = fs::read_to_string(meta).map_err(|_| "Unreadable scene meta")?;
    let source: SceneMeta = ron::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| "Invalid scene meta")?;
    if source.guid != row.guid || source.importer != me_asset::ImporterKind::Scene || row.guid.is_zero() {
        return Err("Scene identity changed");
    }
    Ok(path)
}

fn check_files(root: &Path, row: &Entry) -> Result<(), &'static str> {
    readable(&scene_source(root, row)?).then_some(()).ok_or("Unreadable scene")
}

pub(super) fn validate_web_startup(root: &Path, row: &Entry) -> Result<(), String> {
    let path = scene_source(root, row).map_err(|error| format!("{}: {error}", row.path))?;
    let bytes = fs::read(path).map_err(|error| format!("{}: {error}", row.path))?;
    let scene: me_scene_importer::legacy_pbr::SceneFile = serde_json::from_slice(&bytes).map_err(|error| format!("{}: {error}", row.path))?;
    scene.validate_web().map_err(|error| format!("{}: {error}", row.path))
}

// Verify uniqueness on invocation only. A second scene can acquire the same
// GUID after the settings window was opened.
pub(super) fn validate(root: &Path, row: &Entry) -> Result<(), &'static str> {
    check_files(root, row)?;
    let choices = me_project::Project::open(root).and_then(|project| project.scene_choices()).map_err(|_| "Reopen project settings")?;
    if !choices.iter().any(|candidate| candidate.guid == row.guid && candidate.path == row.path) {
        return Err("Missing or duplicate GUID");
    }
    Ok(())
}

pub(super) fn current(state: &EditorState, execute: bool) -> Result<&Entry, &'static str> {
    let draft = &state.build_scenes;
    if draft.source.is_empty() { return Err("Open a project"); }
    let path = state.active_scene_path.as_deref().ok_or("Open or save a scene first")?;
    let relative = path.strip_prefix(&state.project_root).map_err(|_| "Outside project")?;
    let row = draft.choices.iter().find(|entry| Path::new(&entry.path) == relative).ok_or("No indexed scene")?;
    if draft.rows.iter().any(|entry| entry.guid == row.guid || entry.path == row.path) { return Err("In List"); }
    if execute {
        validate(&state.project_root, row)?;
    } else {
        let scene = stamp(path).ok_or("Scene missing")?;
        let meta = stamp(&me_asset::AssetMeta::sidecar_path(path)).ok_or("Missing scene meta")?;
        let mut probe = draft.scene_probe.borrow_mut();
        if let Some(cached) = probe.as_ref()
            && cached.revision == state.asset_index_revision && cached.path == path && cached.scene == scene && cached.meta == meta
        {
            cached.result?;
        } else {
            let result = check_files(&state.project_root, row);
            *probe = Some(SceneProbe { path: path.to_owned(), scene, meta, revision: state.asset_index_revision, result });
            result?;
        }
    }
    Ok(row)
}

pub(super) fn disabled(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, width: Option<f32>) {
    let node = tree.spawn(id, WidgetKind::Label { text: text.into(), font_size: 11.5 }, UiStyle {
        width, flex_grow: if width.is_none() { 1.0 } else { 0.0 }, height: Some(25.0), font_size: 11.5,
        text_color: pk::MUTED, hit_test_transparent: true, clip_children: true, ..Default::default()
    });
    tree.add_child(parent, node);
}

pub(super) fn action(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, width: Option<f32>, reason: Option<&str>) {
    if let Some(reason) = reason {
        if width.is_none() {
            disabled(tree, parent, id, &format!("{text}  ·  {reason}"), width);
        } else {
            disabled(tree, parent, id, reason, width);
        }
    }
    else { button(tree, parent, id, text, width, false); }
}
