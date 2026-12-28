//! Frozen inline Image layout from MSCENE66 through MSCENE82.
use crate::UiImage;
use me_base::{AssetGuid, ImageFillConfig, SpriteDrawMode};
use rkyv::{Archive, Deserialize};

#[derive(Archive, Deserialize, rkyv::Serialize)]
pub(super) struct ImageV82 {
    sprite_guid: Option<AssetGuid>,
    sprite_path: String,
    sprite_slice_id: u32,
    draw_mode: SpriteDrawMode,
    color: [f32; 4],
    preserve_aspect: bool,
    corner_radius: f32,
    clip_children: bool,
    raycast_target: bool,
    fill: ImageFillConfig,
    alpha_hit_threshold: Option<f32>,
    render_texture_guid: Option<AssetGuid>,
    render_texture_path: String,
    linear_gradient: Option<crate::UiImageLinearGradient>,
}

impl From<ImageV82> for UiImage {
    fn from(image: ImageV82) -> Self {
        Self {
            sprite_guid: image.sprite_guid, sprite_path: image.sprite_path, sprite_slice_id: image.sprite_slice_id,
            draw_mode: image.draw_mode, color: image.color, preserve_aspect: image.preserve_aspect,
            corner_radius: image.corner_radius, clip_children: image.clip_children, raycast_target: image.raycast_target,
            fill: image.fill, alpha_hit_threshold: image.alpha_hit_threshold, render_texture_guid: image.render_texture_guid,
            render_texture_path: image.render_texture_path, linear_gradient: image.linear_gradient, raycast_padding: [0.0; 4],
            ..Self::default()
        }
    }
}

#[cfg(test)]
impl From<UiImage> for ImageV82 {
    fn from(image: UiImage) -> Self {
        Self {
            sprite_guid: image.sprite_guid, sprite_path: image.sprite_path, sprite_slice_id: image.sprite_slice_id,
            draw_mode: image.draw_mode, color: image.color, preserve_aspect: image.preserve_aspect,
            corner_radius: image.corner_radius, clip_children: image.clip_children, raycast_target: image.raycast_target,
            fill: image.fill, alpha_hit_threshold: image.alpha_hit_threshold, render_texture_guid: image.render_texture_guid,
            render_texture_path: image.render_texture_path, linear_gradient: image.linear_gradient,
        }
    }
}
