//! Shared image layout used by MSCENE46 and MSCENE48 through MSCENE57.
use crate::UiImage;
use me_base::AssetGuid;

#[derive(rkyv::Archive, rkyv::Deserialize)]
#[cfg_attr(test, derive(Clone, Default, rkyv::Serialize))]
pub(super) struct UiImageBeforeRenderTexture {
    pub(super) sprite_guid: Option<AssetGuid>,
    pub(super) sprite_path: String,
    pub(super) sprite_slice_id: u32,
    pub(super) draw_mode: me_base::SpriteDrawMode,
    pub(super) color: [f32; 4],
    pub(super) preserve_aspect: bool,
    pub(super) corner_radius: f32,
    pub(super) clip_children: bool,
    pub(super) raycast_target: bool,
    pub(super) fill: me_base::ImageFillConfig,
    pub(super) alpha_hit_threshold: Option<f32>,
}

impl From<UiImageBeforeRenderTexture> for UiImage {
    fn from(row: UiImageBeforeRenderTexture) -> Self {
        Self {
            sprite_guid: row.sprite_guid,
            sprite_path: row.sprite_path,
            sprite_slice_id: row.sprite_slice_id,
            draw_mode: row.draw_mode,
            color: row.color,
            preserve_aspect: row.preserve_aspect,
            corner_radius: row.corner_radius,
            clip_children: row.clip_children,
            raycast_target: row.raycast_target,
            fill: row.fill,
            alpha_hit_threshold: row.alpha_hit_threshold,
            ..Default::default()
        }
    }
}

#[cfg(test)]
impl From<UiImage> for UiImageBeforeRenderTexture {
    fn from(row: UiImage) -> Self {
        Self { sprite_guid: row.sprite_guid, sprite_path: row.sprite_path, sprite_slice_id: row.sprite_slice_id, draw_mode: row.draw_mode,
            color: row.color, preserve_aspect: row.preserve_aspect, corner_radius: row.corner_radius, clip_children: row.clip_children,
            raycast_target: row.raycast_target, fill: row.fill, alpha_hit_threshold: row.alpha_hit_threshold }
    }
}
