use crate::lighting_frame_2d::quad_visible;
use crate::sprite_pass::{SpriteTexture, texel_center_bounds};
use me_base::Mat4;
use me_gpu::{BindlessTextureTable, OrderedQuad, QuadFilter, QuadNormal};

#[cfg(test)]
mod tests;

/// Source edges are independent of atlas placement and retain their mirrored orientation.
pub(crate) fn apply(quad: OrderedQuad, texture: SpriteTexture, scale: f32, flip: [bool; 2], source: [f32; 4], sample: [f32; 4]) -> OrderedQuad {
    let [x, y, ..] = texture.rect_px;
    let (uv_rect, uv_clamp, texel_origin) = if texture.filter == QuadFilter::Nearest {
        (source, texel_center_bounds(sample), Some([x, y]))
    } else {
        (texture.uv_for_source(source), texture.uv_clamp(sample), None)
    };
    quad.with_sprite_normal(QuadNormal { texture: texture.texture, uv_rect, uv_clamp, filter: texture.filter, texel_origin, scale, flip })
}

pub(crate) fn visible(quad: &OrderedQuad, textures: &BindlessTextureTable, view_proj: Mat4) -> bool {
    quad.normal_world_bounds(textures).is_some_and(|(origin, axes)| quad_visible(view_proj, origin, axes))
}
