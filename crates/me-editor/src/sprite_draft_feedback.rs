//! Shared authoring diagnostics for Sprite Atlas and Sprite Importer drafts.

use crate::inspector_2d::{action, field};
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree};
use std::io::ErrorKind;
use std::path::Path;
use std::time::SystemTime;

pub(super) type FileStamp = Option<(SystemTime, u64)>;

pub(super) fn file_stamp(path: &Path) -> FileStamp {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

pub(super) fn read_optional(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub(super) fn check_bytes(path: &Path, kind: &str, original: &Option<Vec<u8>>) -> Result<(), String> {
    let current = read_optional(path).map_err(|err| format!("Read {kind} {}: {err}. Retry or discard the draft to reload.", path.display()))?;
    if &current == original { return Ok(()); }
    let change = if current.is_none() { "is missing" } else { "changed on disk" };
    Err(format!("{kind} {} {change}. Restore the original and retry, or discard the draft to reload from disk.", path.display()))
}

/// Check after serialization and again if a Windows sharing violation delays the rename.
pub(super) fn publish_draft(
    path: &Path,
    value: &impl serde::Serialize,
    replace: bool,
    check: impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    let parent = path.parent().filter(|dir| !dir.as_os_str().is_empty()).unwrap_or(Path::new("."));
    me_project::atomic_ron_checked(path, parent, value, replace, || {
        check().map_err(|reason| me_project::ProjectError::at("RevisionConflict", path, reason))
    }).map(|_| ()).map_err(|err| err.to_string())
}

pub(super) fn issue(tree: &mut UiTree, parent: UiNodeId, id: &str, reason: &str, width: f32) {
    crate::canvas_binding_ui::wrapped_label(tree, parent, id, &format!("⚠ {reason}"), pk::WARN, width.max(30.0));
}

pub(super) fn guarded_action(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, caption: &str, enabled: bool) {
    if enabled { action(tree, state, parent, id, caption); }
    else {
        let label = crate::kit::text(tree, format!("{id}::disabled"), caption, 11.0, pk::DIM, FontKind::Sans, None);
        tree.add_child(parent, label);
    }
}

pub(super) fn edit_field(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, value: &str, invalid: bool) {
    let row = field(tree, state, parent, id, label, value, 24.0);
    if invalid && let Some(&input) = tree.get(row).and_then(|node| node.children.last()) {
        tree.set_style(input, UiStyle { border_color: pk::ERR, ..tree.get(input).unwrap().style });
    }
}
