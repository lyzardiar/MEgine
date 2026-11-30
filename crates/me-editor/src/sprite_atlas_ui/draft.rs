//! Atlas authoring checks and the background publication job.

use crate::sprite_draft_feedback::check_bytes;
use crate::state::EditorState;
use me_asset::{AssetMeta, SpriteAssetIndex, bake_sprite_atlases, sprite_atlas::validate_atlas_draft};
use std::sync::mpsc::TryRecvError;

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
            check_bytes(&path, "Atlas author file", &draft.original)?;
            check_bytes(&AssetMeta::sidecar_path(&path), "Atlas sidecar", &draft.original_meta)?;
            draft.author.write(&path).map_err(|err| format!("Save Atlas author file {}: {err}. Retry Apply.", path.display()))?;
            draft.original = std::fs::read(&path).ok();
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
