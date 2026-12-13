//! Per-document choices belong to this leave request. Discard never clears a
//! live document because the next confirmation or project switch can fail.
use crate::{inspector_anim2d as animator, state::EditorState, timeline_2d_actions as timeline};
use me_asset::ImporterKind;
use me_base::AssetGuid;
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Document {
    Clip(AssetGuid),
    Controller(AssetGuid),
}

impl Document {
    pub(super) fn next(state: &EditorState, discarded: &BTreeSet<Self>) -> Option<Self> {
        timeline::dirty_clips(state).into_iter().map(Self::Clip)
            .chain(animator::dirty_controllers(state).into_iter().map(Self::Controller))
            .filter(|doc| !discarded.contains(doc)).min()
    }

    pub(super) fn name(self, state: &EditorState) -> String {
        let (guid, kind) = match self {
            Self::Clip(guid) => (guid, ImporterKind::Animation2DClip),
            Self::Controller(guid) => (guid, ImporterKind::AnimatorController),
        };
        // Resolve once per prompt. Saving performs a fresh identity check.
        timeline::motion_path(state, guid, "", kind)
            .map(|path| state.rel_path(&path)).unwrap_or_else(|_| guid.to_string())
    }

    pub(super) fn save(self, state: &mut EditorState) -> Result<(), String> {
        match self {
            Self::Clip(guid) => timeline::save_clip_document(state, guid),
            Self::Controller(guid) => animator::save_controller_document(state, guid),
        }
    }
}
