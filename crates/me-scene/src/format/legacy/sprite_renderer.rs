//! Frozen Sprite Renderer layouts through MSCENE74.

use crate::format::SerializedSpriteRenderer;
use me_base::{AssetGuid, SpriteDrawMode, SpriteTileMode};
use me_render::{LightMode2D, SpriteMaskInteraction};
use rkyv::{Archive, Deserialize, Serialize};

#[derive(Archive, Deserialize, Serialize)]
pub(super) struct LegacySpriteRenderer {
    enabled: bool,
    sprite_guid: Option<AssetGuid>,
    sprite_path: String,
    sprite_slice_id: u32,
    draw_mode: SpriteDrawMode,
    size: Option<[f32; 2]>,
    color: [f32; 4],
    flip_x: bool,
    flip_y: bool,
    sorting_layer: String,
    order_in_layer: i32,
    light_mode: LightMode2D,
    normal_scale: f32,
    mask_interaction: SpriteMaskInteraction,
}

impl From<LegacySpriteRenderer> for SerializedSpriteRenderer {
    fn from(sprite: LegacySpriteRenderer) -> Self {
        Self {
            enabled: sprite.enabled, sprite_guid: sprite.sprite_guid, sprite_path: sprite.sprite_path, sprite_slice_id: sprite.sprite_slice_id,
            draw_mode: sprite.draw_mode, size: sprite.size, color: sprite.color, flip_x: sprite.flip_x, flip_y: sprite.flip_y,
            sorting_layer: sprite.sorting_layer, order_in_layer: sprite.order_in_layer, light_mode: sprite.light_mode, normal_scale: sprite.normal_scale,
            mask_interaction: sprite.mask_interaction, ..Default::default()
        }
    }
}

#[cfg(test)]
impl From<SerializedSpriteRenderer> for LegacySpriteRenderer {
    fn from(sprite: SerializedSpriteRenderer) -> Self {
        Self {
            enabled: sprite.enabled, sprite_guid: sprite.sprite_guid, sprite_path: sprite.sprite_path, sprite_slice_id: sprite.sprite_slice_id,
            draw_mode: sprite.draw_mode, size: sprite.size, color: sprite.color, flip_x: sprite.flip_x, flip_y: sprite.flip_y,
            sorting_layer: sprite.sorting_layer, order_in_layer: sprite.order_in_layer, light_mode: sprite.light_mode, normal_scale: sprite.normal_scale,
            mask_interaction: sprite.mask_interaction,
        }
    }
}

#[cfg(test)]
impl<'de> serde::Deserialize<'de> for LegacySpriteRenderer {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <SerializedSpriteRenderer as serde::Deserialize>::deserialize(deserializer).map(Into::into)
    }
}

#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(Serialize))]
pub(super) struct AdaptiveSpriteRendererV74 {
    enabled: bool,
    sprite_guid: Option<AssetGuid>,
    sprite_path: String,
    sprite_slice_id: u32,
    draw_mode: SpriteDrawMode,
    size: Option<[f32; 2]>,
    color: [f32; 4],
    flip_x: bool,
    flip_y: bool,
    sorting_layer: String,
    order_in_layer: i32,
    light_mode: LightMode2D,
    normal_scale: f32,
    mask_interaction: SpriteMaskInteraction,
    tile_mode: SpriteTileMode,
    adaptive_threshold: f32,
}

impl From<AdaptiveSpriteRendererV74> for SerializedSpriteRenderer {
    fn from(sprite: AdaptiveSpriteRendererV74) -> Self {
        Self {
            enabled: sprite.enabled, sprite_guid: sprite.sprite_guid, sprite_path: sprite.sprite_path, sprite_slice_id: sprite.sprite_slice_id,
            draw_mode: sprite.draw_mode, size: sprite.size, color: sprite.color, flip_x: sprite.flip_x, flip_y: sprite.flip_y,
            sorting_layer: sprite.sorting_layer, order_in_layer: sprite.order_in_layer, light_mode: sprite.light_mode, normal_scale: sprite.normal_scale,
            mask_interaction: sprite.mask_interaction, tile_mode: sprite.tile_mode, adaptive_threshold: sprite.adaptive_threshold,
        }
    }
}

#[cfg(test)]
impl From<SerializedSpriteRenderer> for AdaptiveSpriteRendererV74 {
    fn from(sprite: SerializedSpriteRenderer) -> Self {
        Self {
            enabled: sprite.enabled, sprite_guid: sprite.sprite_guid, sprite_path: sprite.sprite_path, sprite_slice_id: sprite.sprite_slice_id,
            draw_mode: sprite.draw_mode, size: sprite.size, color: sprite.color, flip_x: sprite.flip_x, flip_y: sprite.flip_y,
            sorting_layer: sprite.sorting_layer, order_in_layer: sprite.order_in_layer, light_mode: sprite.light_mode, normal_scale: sprite.normal_scale,
            mask_interaction: sprite.mask_interaction, tile_mode: sprite.tile_mode, adaptive_threshold: sprite.adaptive_threshold,
        }
    }
}
