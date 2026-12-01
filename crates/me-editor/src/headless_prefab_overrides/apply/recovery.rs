use super::{BLUE, Editor, FIELD, ORDER, RED, Result, color, order, require, source, source_from, source_member, sprite, ui, write_prefab, written};
use super::evidence::Observation;
use crate::inspector_panel::prefab::apply as editor_apply;
use serde_json::json;
use std::{fs, path::{Path, PathBuf}, time::{Duration, SystemTime}};
use winit::keyboard::KeyCode;

pub(super) fn read_only(editor: &mut Editor, observation: &mut Observation) -> Result {
    color(editor, 101, RED)?;
    let before = observation.capture(editor, "authored")?;
    let guard = RestorePermissions::set_read_only(&observation.path)?;
    FIELD.choose(editor)?;
    ui::blocked(editor, FIELD.action(), &["read-only", "read only", "readonly"])?;
    drop(guard);
    before.unchanged(&observation.capture(editor, "read_only_blocked")?)
}

pub(super) fn retry(editor: &mut Editor, observation: &mut Observation) -> Result { verify_retry(editor, observation, false) }
pub(super) fn retry_narrow(editor: &mut Editor, observation: &mut Observation) -> Result { verify_retry(editor, observation, true) }

fn verify_retry(editor: &mut Editor, observation: &mut Observation, narrow: bool) -> Result {
    let before = ui::prepare(editor, observation)?;
    let denial = WriteDenial::lock(&observation.path)?;
    ui::submit(editor)?;
    let after_error = observation.capture(editor, "write_denied")?;
    before.unchanged(&after_error)?;
    let text = ui::feedback(editor, observation, &["couldn’t write", "couldn't write", "could not write"])?;
    error_details(editor, observation, &text, &["denied", "used by another process", "sharing violation", "read-only", "permission", "拒绝访问"])?;
    if narrow { ui::geometry(editor, observation, &[ui::CANCEL, ui::RETRY])?; }
    ui::focus(editor, ui::FEEDBACK)?;
    editor.key(KeyCode::Tab);
    let focus = editor.state.prefab_ui.keyboard.as_deref();
    require(matches!(focus, Some(ui::CANCEL | ui::RETRY)), format!("Tab left recovery actions: {focus:?}"))?;
    drop(denial);
    editor.click(ui::RETRY)?;
    ui::drain_write(editor)?;
    let applied = observation.capture(editor, "retried")?;
    let mut expected = source_from(&before)?;
    source_member(&mut expected, 11)?.sprite.as_mut().ok_or("source sprite missing")?.color = RED;
    written(&before, &applied, expected, 1, editor)?;
    sprite(&applied, 101, RED, 0, &[])?;
    sprite(&applied, 201, RED, 0, &[])?;
    ui::focus(editor, "OpenColor_Sprite")
}

fn error_details(editor: &Editor, observation: &Observation, text: &str, reasons: &[&str]) -> Result {
    let path = observation.relative(editor)?;
    let compact = text.split_whitespace().collect::<String>().replace('\\', "/").to_ascii_lowercase();
    let text = text.to_ascii_lowercase();
    require(compact.contains(&path.to_ascii_lowercase()) && reasons.iter().any(|reason| text.contains(reason)),
        "Apply error lacks the source path or a readable cause")
}

pub(super) fn conflict(editor: &mut Editor, observation: &mut Observation) -> Result {
    let authored = ui::prepare(editor, observation)?;
    let mut external = source(&observation.path)?;
    source_member(&mut external, 11)?.sprite.as_mut().ok_or("source sprite missing")?.flip_x = true;
    write_prefab(&observation.path, &external)?;
    let edited = observation.capture(editor, "external_file_revision")?;
    require(edited.pair.source != authored.pair.source && edited.pair.meta == authored.pair.meta, "conflict fixture did not edit the source alone")?;
    ui::submit(editor)?;
    edited.unchanged(&observation.capture(editor, "conflict_no_write")?)?;
    ui::feedback(editor, observation, &["prefab or overrides changed"])?;
    editor.click(ui::REVIEW)?;
    ui::confirmation(editor, observation, "Apply Field")?;
    edited.unchanged(&observation.capture(editor, "review_requires_confirmation")?)?;
    ui::submit(editor)?;
    let applied = observation.capture(editor, "reviewed_apply")?;
    source_member(&mut external, 11)?.sprite.as_mut().ok_or("source sprite missing")?.color = RED;
    written(&authored, &applied, external, 1, editor)?;
    sprite(&applied, 101, RED, 0, &[])?;
    sprite(&applied, 201, RED, 0, &[])
}

pub(super) fn refresh(editor: &mut Editor, observation: &mut Observation) -> Result { verify_refresh(editor, observation, false) }
pub(super) fn refresh_narrow(editor: &mut Editor, observation: &mut Observation) -> Result { verify_refresh(editor, observation, true) }

fn verify_refresh(editor: &mut Editor, observation: &mut Observation, narrow: bool) -> Result {
    editor.select(201)?;
    editor.field("Fold_Sprite", "CanvasEdit_OrderInLayer")?;
    order(editor)?;
    let before = ui::prepare(editor, observation)?;
    editor.click(ui::SUBMIT)?;
    require(editor_apply::writing(&editor.state), "Apply did not schedule the confirmed source write")?;
    let reason = "Injected scene refresh failure after Prefab source publication. The scene view could not be refreshed.";
    editor_apply::fail_next_refresh_after_write(&mut editor.state, reason);
    ui::drain_write(editor)?;
    let partial = observation.capture(editor, "source_published_before_refresh")?;
    require(source_pending(editor)?, "Editor did not reach the post-publication refresh failure")?;
    require(partial.pair.source != before.pair.source && partial.pair.meta == before.pair.meta && partial.inventory == before.inventory,
        "post-publication failure did not write precisely the source file")?;
    require(partial.scene == before.scene && partial.history == before.history, "failed scene refresh published partial scene changes")?;
    let written_source = source_from(&partial)?;
    require(written_source.entities.iter().find(|row| row.stable_id == 11).and_then(|row| row.sprite.as_ref()).is_some_and(|sprite| sprite.color == RED),
        "published source did not contain the confirmed color")?;
    let text = ui::feedback(editor, observation, &["prefab saved. scene refresh failed"])?;
    require(text.split_whitespace().collect::<Vec<_>>().join(" ").contains("Injected scene refresh failure"), "did not surface the injected refresh error")?;
    if narrow {
        ui::wrapped_error(editor, observation, reason)?;
        ui::geometry(editor, observation, &[ui::CANCEL, ui::RESCAN])?;
    }
    require(super::super::editor::find(&editor.tree(), ui::RETRY).is_none(), "source publication retry offered after the source was written")?;
    sprite(&partial, 101, RED, 0, &[super::COLOR])?;
    sprite(&partial, 201, BLUE, 5, &[ORDER])?;
    editor.click(ui::CANCEL)?;
    editor.select(201)?;
    ui::Entry::All.choose(editor)?;
    ui::blocked(editor, ui::Entry::All.action(), &["re-scan before applying"])?;
    editor.key(KeyCode::Escape);
    // Stamp the published file, then hold a real replacement denial during the rescan.
    let sentinel = SystemTime::UNIX_EPOCH + Duration::from_secs(1_577_836_800);
    fs::OpenOptions::new().write(true).open(&observation.path)?.set_modified(sentinel)?;
    let stamped = fs::metadata(&observation.path)?.modified()?;
    let denial = WriteDenial::lock(&observation.path)?;
    ui::rescan(editor)?;
    let same_stamp = fs::metadata(&observation.path)?.modified()? == stamped;
    #[cfg(windows)]
    let denied_atomic_replace = true;
    #[cfg(not(windows))]
    let denied_atomic_replace = false;
    let rescanned = observation.capture(editor, "rescanned")?;
    observation.entries.push(json!({"step": "rescan_no_republication", "same_source_and_sidecar": rescanned.pair == partial.pair,
        "same_source_mtime": same_stamp, "replacement_denied_during_rescan": denied_atomic_replace}));
    drop(denial);
    require(rescanned.pair == partial.pair && rescanned.inventory == partial.inventory && same_stamp, "rescan rewrote source bytes, metadata or sidecar")?;
    require(rescanned.history["undo_stack"] == before.history["undo_stack"] && rescanned.history["redo_stack"] == before.history["redo_stack"],
        "rescan produced an extra scene transaction")?;
    sprite(&rescanned, 101, RED, 0, &[])?;
    sprite(&rescanned, 201, RED, 5, &[ORDER])?;
    require(!source_pending(editor)? && !ui::visible_text(&editor.tree()).contains("Scene refresh failed"), "scene remains pending after successful rescan")
}

fn source_pending(editor: &mut Editor) -> Result<bool> {
    let entity = editor.entity(101)?;
    let link = editor.node(entity)?;
    Ok(editor_apply::preserve_source(&editor.state, &link.source, &link.source_state, None))
}

struct RestorePermissions {
    path: PathBuf,
    original: fs::Permissions,
}

impl RestorePermissions {
    fn set_read_only(path: &Path) -> Result<Self> {
        let original = fs::metadata(path)?.permissions();
        let mut restricted = original.clone();
        restricted.set_readonly(true);
        fs::set_permissions(path, restricted)?;
        Ok(Self { path: path.into(), original })
    }
}

impl Drop for RestorePermissions {
    fn drop(&mut self) { let _ = fs::set_permissions(&self.path, self.original.clone()); }
}

#[cfg(windows)]
struct WriteDenial { _handle: fs::File }

#[cfg(windows)]
impl WriteDenial {
    fn lock(path: &Path) -> Result<Self> {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ permits previews and refuses deletion/replacement of the live source.
        Ok(Self { _handle: fs::OpenOptions::new().read(true).share_mode(1).open(path)? })
    }
}

#[cfg(not(windows))]
struct WriteDenial { _read_only: RestorePermissions }

#[cfg(not(windows))]
impl WriteDenial {
    fn lock(path: &Path) -> Result<Self> { Ok(Self { _read_only: RestorePermissions::set_read_only(path)? }) }
}
