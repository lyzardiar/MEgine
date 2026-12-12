//! Atlas authoring checks and the background publication job.

use crate::sprite_draft_feedback::check_bytes;
use crate::state::EditorState;
use me_asset::{AssetMeta, SpriteAssetIndex, bake_sprite_atlases, sprite_atlas::validate_atlas_draft};
use std::sync::mpsc::TryRecvError;

use super::AtlasDraft;
use me_asset::SpriteAtlas;
use me_ui::{UiNodeId, UiTree};

#[derive(Default)]
pub(super) struct History {
    undo: Vec<(SpriteAtlas, Option<String>)>,
    redo: Vec<(SpriteAtlas, Option<String>)>,
}

impl History {
    pub(super) fn build(&self, tree: &mut UiTree, state: &EditorState, body: UiNodeId, width: f32, packing: bool) {
        crate::sprite_authoring_ui::buttons_enabled(tree, state, body, "SpriteAtlasHistory", width, [
            ("SpriteAtlasUndoBtn", "Undo", !packing && !self.undo.is_empty()), ("SpriteAtlasRedoBtn", "Redo", !packing && !self.redo.is_empty()),
        ]);
    }
}

impl AtlasDraft {
    pub(super) fn checkpoint(&mut self) {
        self.history.undo.push((self.author.clone(), self.invalid_padding.clone()));
        self.history.redo.clear();
    }

    pub(super) fn turn_page(&mut self, forward: bool) {
        let last = self.packed.as_ref().map_or(0, |manifest| manifest.pages.len().saturating_sub(1) as u32);
        let page = if forward { (self.page + 1).min(last) } else { self.page.saturating_sub(1) };
        if page != self.page { self.selected = None; self.page = page; }
    }
}

pub(crate) fn history(state: &mut EditorState, redo: bool) -> bool {
    use crate::state::{FocusPanel, FocusedInput};
    if state.is_playing || state.inspector_locked || state.focused_input != FocusedInput::None ||
        !matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets | FocusPanel::SpriteAssetInspector) { return false; }
    let Some(draft) = state.sprite_atlas.as_mut().filter(|draft| state.selected_asset.as_deref() == Some(draft.path())) else { return false };
    if draft.packing() { return true; }
    let (source, target) = if redo { (&mut draft.history.redo, &mut draft.history.undo) } else { (&mut draft.history.undo, &mut draft.history.redo) };
    if let Some((author, invalid)) = source.pop() {
        if draft.author.entries != author.entries { draft.members = Default::default(); }
        target.push((std::mem::replace(&mut draft.author, author), std::mem::replace(&mut draft.invalid_padding, invalid)));
        draft.error = None;
    }
    true
}

pub(crate) fn commit_field(state: &mut EditorState, field: &str) -> bool {
    if field != "AtlasPadding" { return false; }
    if let Some(draft) = state.sprite_atlas.as_mut().filter(|draft| !draft.packing()) {
        if let Ok(padding) = state.numeric_draft.trim().parse() && SpriteAtlas::is_valid_padding(padding) {
            if draft.author.padding_px != padding || draft.invalid_padding.is_some() { draft.checkpoint(); }
            draft.author.padding_px = padding;
            draft.invalid_padding = None;
            draft.error = None;
        } else if draft.invalid_padding.as_deref() != Some(&state.numeric_draft) {
            draft.checkpoint();
            draft.invalid_padding = Some(state.numeric_draft.clone());
        }
    }
    true
}

pub(crate) fn save(state: &mut EditorState, pack: bool) -> bool {
    let Some(draft) = state.sprite_atlas.as_mut() else { return false };
    if !draft.can_apply() { return false; }
    let path = draft.path.clone();
    let result = (|| -> Result<(), String> {
        check_bytes(&path, "Atlas author file", &draft.original)?;
        check_bytes(&AssetMeta::sidecar_path(&path), "Atlas sidecar", &draft.original_meta)?;
        validate_atlas_draft(&state.project_root, &path, &draft.author, pack)
            .map_err(|err| format!("Validate {} inputs: {err}. Correct the parameters or members and retry.", if pack { "Pack" } else { "Apply" }))?;
        if draft.author != draft.applied {
            let scratch = path.parent().ok_or("Atlas has no parent directory")?;
            let sidecar = AssetMeta::sidecar_path(&path);
            let written = me_project::atomic_ron_checked(&path, scratch, &draft.author, true, || {
                check_bytes(&path, "Atlas author file", &draft.original)
                    .map_err(|reason| me_project::ProjectError::at("RevisionConflict", &path, reason))?;
                check_bytes(&sidecar, "Atlas sidecar", &draft.original_meta)
                    .map_err(|reason| me_project::ProjectError::at("RevisionConflict", &sidecar, reason))
            }).map_err(|err| format!("Save Atlas author file {}: {err}. Retry Apply.", path.display()))?;
            draft.original = Some(written);
            draft.applied = draft.author.clone();
            draft.stale = draft.packed.is_some();
        }
        Ok(())
    })();
    if let Err(error) = result {
        draft.error = Some(error.clone());
        state.log("ERR", format!("Sprite Atlas: {error}"));
        return false;
    }
    draft.error = None;
    if !pack { return true; }
    let project = state.project_root.clone();
    let Some(guid) = crate::canvas_preview::asset_meta(&path).map(|meta| meta.guid) else {
        draft.error = Some(format!("Start Pack: Atlas sidecar {} is missing or unreadable.", AssetMeta::sidecar_path(&path).display()));
        return false;
    };
    let (sender, receiver) = std::sync::mpsc::channel();
    let job = std::thread::Builder::new().name("sprite-atlas-pack".into()).spawn(move || {
        let result = bake_sprite_atlases(&project, false).map_err(|err| err.to_string()).and_then(|manifests| {
            manifests.into_iter().find(|manifest| manifest.atlas_guid == guid).ok_or_else(|| format!("Published Atlas {guid} is missing. Reload the author file and retry."))
        });
        let _ = sender.send(result);
    });
    if let Err(err) = job {
        draft.error = Some(format!("Start Pack: {err}. Retry Pack."));
        return false;
    }
    draft.pack_job = Some(receiver);
    true
}

pub(crate) fn poll_pack(state: &mut EditorState) {
    let Some(draft) = state.sprite_atlas.as_mut() else { return };
    let Some(receiver) = &draft.pack_job else { return };
    let result = match receiver.try_recv() {
        Ok(result) => result,
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => Err("Pack worker stopped. Retry Pack.".into()),
    };
    draft.pack_job = None;
    match result {
        Ok(manifest) => {
            let pages = manifest.pages.len();
            let path = draft.path.clone();
            draft.set_manifest(Some(manifest));
            draft.page_errors.clear();
            draft.publication_error = None;
            draft.stale = false;
            if let Ok(index) = SpriteAssetIndex::scan(&state.project_root) { draft.watch_inputs(&state.project_root, &index); }
            state.refresh_assets();
            state.log("INFO", format!("Packed Sprite Atlas ({} pages): {}", pages, state.rel_path(&path)));
        }
        Err(error) => {
            draft.error = Some(format!("{error}. Resolve the reported stage and retry Pack."));
            if error.contains("Out of date") { draft.stale = true; }
            state.log("ERR", format!("Sprite Atlas: {error}"));
        }
    }
}
