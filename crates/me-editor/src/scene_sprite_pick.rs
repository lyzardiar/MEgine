//! CPU picking shares the immutable source/atlas Alpha published by CanvasPreview.
//! A cache miss retains the geometry fallback for solid quads and missing assets.
use me_base::{AssetGuid, SpriteDrawMode, SpriteTileMode, Vec2, sprite_geometry::SpriteGeometry};
use me_render::{ExtractedSprite, SpriteTexture, sprite_assets::SpriteReference};
use me_ui::image_mask::CpuMaskSampler;
use std::{collections::HashMap, sync::Arc};

type Paths = HashMap<String, Sample>;

#[derive(Default)]
pub(crate) struct Samples(HashMap<(Option<AssetGuid>, u32), Paths>);

pub(super) struct Sample {
    pub(super) texture: SpriteTexture,
    sampler: Option<CpuMaskSampler>,
}

impl Samples {
    pub(crate) fn publish(&mut self, reference: &SpriteReference, texture: SpriteTexture, alpha: Arc<[u8]>) {
        let sampler = CpuMaskSampler::new(alpha, texture.texture_size, texture.rect_px, texture.filter);
        self.0.entry((reference.guid, reference.slice_id)).or_default()
            .insert(reference.path.clone(), Sample { texture, sampler });
    }

    pub(crate) fn remove(&mut self, reference: &SpriteReference) {
        if let Some(paths) = self.0.get_mut(&(reference.guid, reference.slice_id)) {
            paths.remove(&reference.path);
        }
    }

    pub(crate) fn clear(&mut self) { self.0.clear(); }

    pub(super) fn get(&self, sprite: &ExtractedSprite) -> Option<&Sample> {
        if sprite.missing_texture { return None; }
        self.0.get(&(sprite.sprite_guid, sprite.sprite_slice_id))?.get(&sprite.sprite_path)
    }
}

impl Sample {
    /// Coordinates start at the top left of the quad, independent of the authored pivot.
    pub(super) fn covers(&self, sprite: &ExtractedSprite, point: Vec2, size: Vec2) -> bool {
        let Some(sampler) = &self.sampler else { return true; };
        let tex = self.texture;
        let flip = [sprite.flip_x, sprite.flip_y];
        // Simple is the common case. Avoid building geometry or allocating on a click.
        if matches!(sprite.draw_mode, SpriteDrawMode::Simple | SpriteDrawMode::Filled) {
            let mut uv = point / size;
            if flip[0] { uv.x = 1.0 - uv.x; }
            if flip[1] { uv.y = 1.0 - uv.y; }
            let source = uv * Vec2::from_array(tex.size().map(|n| n as f32));
            return sampler.sample(source.to_array(), tex.source_rect()) > 0.0;
        }
        let geometry = if sprite.draw_mode == SpriteDrawMode::Tiled && sprite.tile_mode == SpriteTileMode::Adaptive {
            SpriteGeometry::build_adaptive(size.to_array(), tex.size(), tex.border, tex.pixels_per_unit, flip, sprite.adaptive_threshold)
        } else {
            SpriteGeometry::build(sprite.draw_mode, size.to_array(), tex.size(), tex.border, [1.0 / tex.pixels_per_unit.max(1.0); 2], flip)
        };
        sampler.alpha_at(point.to_array(), &geometry.quads) > 0.0
    }
}
