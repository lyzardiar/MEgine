//! Frozen v107 component layouts embedded in legacy `rkyv` scene archives (`v27..=v107`).
//!
//! `DecalProjector`, `Light2D`, `UiShadow`, and `UiText` gained fields in v108.
//! All legacy binary decoders that embedded these types directly must deserialize
//! these exact layouts to preserve bit-for-bit compatibility with existing archives.

use crate::format::{SerializedLight2D, SerializedUiText, UiShadow};
use me_base::FontAssetRef;
use me_render::{DECAL_CHANNEL_ALBEDO, DecalBlendMode, DecalProjector, Light2DKind, SortingLayerMask2D};
#[cfg(test)]
use me_render::Light2D;
use me_scene::{InlineSpriteBinding, UiImageLinearGradient, UiText, UiTextAlignH, UiTextAlignV, UiTextAutoSize, UiTextRenderMode};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};

#[derive(Clone, Debug, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
#[cfg_attr(test, serde(default))]
pub(in crate::format) struct DecalProjectorV107 {
    pub enabled: bool,
    pub size: [f32; 3],
    pub albedo_tex: u32,
    pub albedo_path: String,
    pub base_color: [f32; 4],
    pub opacity: f32,
    pub fade_angle: f32,
    pub sort_order: i32,
}

impl Default for DecalProjectorV107 {
    fn default() -> Self {
        Self {
            enabled: true,
            size: [2.0; 3],
            albedo_tex: 0,
            albedo_path: String::new(),
            base_color: [1.0; 4],
            opacity: 1.0,
            fade_angle: 0.15,
            sort_order: 0,
        }
    }
}

impl From<DecalProjectorV107> for DecalProjector {
    fn from(old: DecalProjectorV107) -> Self {
        Self {
            enabled: old.enabled,
            size: old.size,
            albedo_tex: old.albedo_tex,
            albedo_path: old.albedo_path,
            normal_tex: 0,
            normal_path: String::new(),
            orm_tex: 0,
            orm_path: String::new(),
            base_color: old.base_color,
            opacity: old.opacity,
            fade_angle: old.fade_angle,
            normal_strength: 1.0,
            roughness: 0.85,
            metallic: 0.0,
            channel_mask: DECAL_CHANNEL_ALBEDO,
            blend_mode: DecalBlendMode::Alpha,
            sort_order: old.sort_order,
        }
    }
}

#[cfg(test)]
impl From<DecalProjector> for DecalProjectorV107 {
    fn from(d: DecalProjector) -> Self {
        Self {
            enabled: d.enabled,
            size: d.size,
            albedo_tex: d.albedo_tex,
            albedo_path: d.albedo_path,
            base_color: d.base_color,
            opacity: d.opacity,
            fade_angle: d.fade_angle,
            sort_order: d.sort_order,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
pub(in crate::format) enum Light2DKindV107 {
    Global,
    #[default]
    Point,
}

impl From<Light2DKindV107> for Light2DKind {
    fn from(kind: Light2DKindV107) -> Self {
        match kind {
            Light2DKindV107::Global => Self::Global,
            Light2DKindV107::Point => Self::Point,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
#[cfg_attr(test, serde(default))]
pub(in crate::format) struct Light2DV107 {
    pub enabled: bool,
    pub kind: Light2DKindV107,
    pub color: [f32; 3],
    pub intensity: f32,
    pub target_sorting_layers: SortingLayerMask2D,
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub falloff_exponent: f32,
    pub shadows_enabled: bool,
    pub shadow_strength: f32,
    pub height: f32,
}

impl Default for Light2DV107 {
    fn default() -> Self {
        Self {
            enabled: true,
            kind: Light2DKindV107::Point,
            color: [1.0; 3],
            intensity: 1.0,
            target_sorting_layers: SortingLayerMask2D::All,
            inner_radius: 0.5,
            outer_radius: 5.0,
            falloff_exponent: 1.0,
            shadows_enabled: true,
            shadow_strength: 1.0,
            height: 1.0,
        }
    }
}

impl From<Light2DV107> for SerializedLight2D {
    fn from(old: Light2DV107) -> Self {
        Self {
            enabled: old.enabled,
            kind: old.kind.into(),
            color: old.color,
            intensity: old.intensity,
            target_sorting_layers: old.target_sorting_layers,
            inner_radius: old.inner_radius,
            outer_radius: old.outer_radius,
            falloff_exponent: old.falloff_exponent,
            shadows_enabled: old.shadows_enabled,
            shadow_strength: old.shadow_strength,
            height: old.height,
            inner_angle_deg: 30.0,
            outer_angle_deg: 60.0,
            shape_vertices: Vec::new(),
            falloff_distance: 1.0,
            shadow_softness: 0.0,
            global_normal_dir: [0.0, 0.0, 1.0],
        }
    }
}

#[cfg(test)]
impl From<Light2D> for Light2DV107 {
    fn from(l: Light2D) -> Self {
        let kind = match l.kind {
            Light2DKind::Global => Light2DKindV107::Global,
            _ => Light2DKindV107::Point,
        };
        Self {
            enabled: l.enabled,
            kind,
            color: l.color,
            intensity: l.intensity,
            target_sorting_layers: l.target_sorting_layers,
            inner_radius: l.inner_radius,
            outer_radius: l.outer_radius,
            falloff_exponent: l.falloff_exponent,
            shadows_enabled: l.shadows_enabled,
            shadow_strength: l.shadow_strength,
            height: l.height,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
#[cfg_attr(test, serde(default))]
pub(in crate::format) struct UiShadowV107 {
    pub enabled: bool,
    pub color: [f32; 4],
    pub offset: [f32; 2],
}

impl Default for UiShadowV107 {
    fn default() -> Self {
        Self { enabled: true, color: [0.0, 0.0, 0.0, 0.5], offset: [2.0, 2.0] }
    }
}

impl From<UiShadowV107> for UiShadow {
    fn from(old: UiShadowV107) -> Self {
        Self { enabled: old.enabled, color: old.color, offset: old.offset, softness: 0.0 }
    }
}

#[cfg(test)]
impl From<UiShadow> for UiShadowV107 {
    fn from(s: UiShadow) -> Self {
        Self { enabled: s.enabled, color: s.color, offset: s.offset }
    }
}

#[derive(Clone, Debug, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
#[cfg_attr(test, serde(default))]
pub(in crate::format) struct UiTextV107 {
    pub text: String,
    pub font: Option<FontAssetRef>,
    pub fallback_fonts: Vec<FontAssetRef>,
    pub font_size: f32,
    pub auto_size: UiTextAutoSize,
    pub line_height_scale: f32,
    pub color: [f32; 4],
    pub h_align: UiTextAlignH,
    pub v_align: UiTextAlignV,
    pub wrap: bool,
    pub raycast_target: bool,
    pub raycast_padding: [f32; 4],
    pub rich_text: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub inline_sprites_enabled: bool,
    pub inline_sprite_bindings: Vec<InlineSpriteBinding>,
    pub linear_gradient: Option<UiImageLinearGradient>,
    pub override_color_tags: bool,
}

impl Default for UiTextV107 {
    fn default() -> Self {
        Self::from(UiText::default())
    }
}

impl From<UiTextV107> for SerializedUiText {
    fn from(old: UiTextV107) -> Self {
        Self {
            text: old.text,
            font: old.font,
            fallback_fonts: old.fallback_fonts,
            font_size: old.font_size,
            auto_size: old.auto_size,
            line_height_scale: old.line_height_scale,
            color: old.color,
            h_align: old.h_align,
            v_align: old.v_align,
            wrap: old.wrap,
            raycast_target: old.raycast_target,
            raycast_padding: old.raycast_padding,
            rich_text: old.rich_text,
            underline: old.underline,
            strikethrough: old.strikethrough,
            inline_sprites_enabled: old.inline_sprites_enabled,
            inline_sprite_bindings: old.inline_sprite_bindings,
            linear_gradient: old.linear_gradient,
            override_color_tags: old.override_color_tags,
            render_mode: UiTextRenderMode::Bitmap,
            sdf_dilation: 0.0,
            sdf_softness: 0.0,
        }
    }
}

impl From<UiText> for UiTextV107 {
    fn from(t: UiText) -> Self {
        Self {
            text: t.text,
            font: t.font,
            fallback_fonts: t.fallback_fonts,
            font_size: t.font_size,
            auto_size: t.auto_size,
            line_height_scale: t.line_height_scale,
            color: t.color,
            h_align: t.h_align,
            v_align: t.v_align,
            wrap: t.wrap,
            raycast_target: t.raycast_target,
            raycast_padding: t.raycast_padding,
            rich_text: t.rich_text,
            underline: t.underline,
            strikethrough: t.strikethrough,
            inline_sprites_enabled: t.inline_sprites_enabled,
            inline_sprite_bindings: t.inline_sprite_bindings,
            linear_gradient: t.linear_gradient,
            override_color_tags: t.override_color_tags,
        }
    }
}
