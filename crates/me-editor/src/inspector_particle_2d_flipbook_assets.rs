//! Keep Inspector slot feedback on the same Sprite resolutions as the viewport.

use super::{reference, references};
use crate::state::EditorState;
use me_app::App;
use me_base::AssetGuid;
use me_render::{SceneRenderer, sprite_assets::{SpriteAssets, SpriteReference, SpriteSampling}};
use me_vfx::ParticleFlipbookFrame2D;
use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct FrameAssets(HashMap<SpriteReference, FrameAssetProblem>);

pub(crate) enum FrameAssetProblem {
    Ready,
    Atlas,
    Missing(String),
    Fallback(AssetGuid, String),
}

impl FrameAssets {
    pub(crate) fn clear(&mut self) { self.0.clear(); }
    pub(crate) fn get(&self, frame: &ParticleFlipbookFrame2D) -> Option<&FrameAssetProblem> { self.0.get(&reference(frame)) }

    #[cfg(test)]
    pub(crate) fn update(&mut self, problems: impl IntoIterator<Item = (SpriteReference, FrameAssetProblem)>) { self.0 = problems.into_iter().collect(); }
}

pub(crate) fn sync_frame_assets(state: &mut EditorState, app: &App, renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>) {
    let frames = references(state, app);
    let cache = &mut state.particle_inspector.frame_assets.0;
    cache.retain(|reference, _| frames.binary_search(reference).is_ok());
    for reference in frames {
        cache.entry(reference).or_insert_with_key(|reference| {
            let assets = assets.get_or_insert_with(|| SpriteAssets::open(&state.project_root));
            match assets.as_mut().map_err(|reason| reason.clone()).and_then(|assets| assets.resolve_flipbook_sample(renderer, reference)) {
                Ok((_, SpriteSampling::Atlas(_))) => FrameAssetProblem::Atlas,
                Ok((_, SpriteSampling::SourceFallback { atlas, reason, .. })) => FrameAssetProblem::Fallback(atlas.guid, reason),
                Ok((_, SpriteSampling::Source { .. })) => FrameAssetProblem::Ready,
                Err(reason) => FrameAssetProblem::Missing(reason),
            }
        });
    }
}
