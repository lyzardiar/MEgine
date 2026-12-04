//! The resource publication for one authored inline Sprite reference.

use super::{LoadedSprite, SamplingUse, SpriteAssets, SpriteReference, SpriteSampling, file_stamp};
use crate::SceneRenderer;
use me_asset::SpriteAtlasCatalog;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub enum InlineSpriteState {
    Ready { sprite: LoadedSprite, sampling: SpriteSampling },
    Missing { reason: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct InlineSpriteSample {
    /// Monotonic within this SpriteAssets instance. Stable while the binding and its pixels are unchanged.
    pub generation: u64,
    pub state: InlineSpriteState,
}

#[derive(Default)]
pub(super) struct InlineSpriteCache {
    generation: u64,
    samples: HashMap<SpriteReference, (Option<u64>, InlineSpriteSample)>,
}

impl SpriteAssets {
    /// Poll once per publication before resolving the frame's inline references. Refresh both indices on change.
    pub fn inline_sprite_sources_changed(&self) -> bool {
        file_stamp(&SpriteAtlasCatalog::index_path(&self.project)) != self.catalog_stamp
            || self.atlas_pages_changed() || self.flipbook_sources_changed()
    }

    /// Resolve the draw binding for callers that keep their own publication epoch.
    pub fn resolve_canvas_inline_sample(&mut self, renderer: &mut SceneRenderer, reference: &SpriteReference) -> Result<(LoadedSprite, SpriteSampling), String> {
        match self.resolve_inline_sprite(renderer, reference).state {
            InlineSpriteState::Ready { sprite, sampling } => Ok((sprite, sampling)),
            InlineSpriteState::Missing { reason } => Err(reason),
        }
    }

    /// Use the normal Sprite draw binding without changing world or layout state.
    /// Missing references keep their identity at the call site so the Bridge can draw the authored box.
    pub fn resolve_inline_sprite(&mut self, renderer: &mut SceneRenderer, reference: &SpriteReference) -> InlineSpriteSample {
        let (gpu_generation, state) = match self.resolve_sample(renderer, reference, SamplingUse::Inline) {
            Ok((sprite, sampling, _)) => (renderer.frame_2d.sprite_slot_generations.get(&sprite.texture.texture).copied(), InlineSpriteState::Ready { sprite, sampling }),
            Err(error) => (None, InlineSpriteState::Missing { reason: error.reason }),
        };
        if let Some((published_gpu, published)) = self.inline.samples.get(reference)
            && *published_gpu == gpu_generation && published.state == state {
            return published.clone();
        }
        self.inline.generation += 1;
        let sample = InlineSpriteSample { generation: self.inline.generation, state };
        self.inline.samples.insert(reference.clone(), (gpu_generation, sample.clone()));
        sample
    }
}
