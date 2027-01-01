//! Shared authored Canvas components. Pointer and button state belong to the runtime bridge.

use crate::{CanvasEntityBinding, RuntimeCanvasEntityBinding, canvas_navigation::default_focused_color};
use me_base::{AssetGuid, FontAssetRef};
use me_ecs::{Component, Entity, LocalTransform, WorldTransform};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum CanvasRenderMode {
    #[default]
    ScreenSpaceOverlay,
    ScreenSpaceCamera,
    WorldSpace,
}

pub use crate::canvas_navigation::{CanvasEntityBinding as CanvasCameraBinding, RuntimeCanvasEntityBinding as RuntimeCanvasCameraBinding};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum CanvasScaleMode {
    #[default]
    ScaleWithScreenSize,
    ConstantPixelSize,
    ConstantPhysicalSize,
    /// Keep at least the entire reference area visible, extending the other axis.
    Expand,
    /// Keep both logical extents within the reference area.
    Shrink,
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[require(RectTransform, CanvasScaler)]
pub struct UiCanvas {
    pub render_mode: CanvasRenderMode,
    pub sorting_order: i32,
    pub pixel_perfect: bool,
    pub camera_binding: RuntimeCanvasCameraBinding,
    pub plane_distance: f32,
    pub world_pixels_per_unit: f32,
    pub first_selected: RuntimeCanvasEntityBinding,
    pub send_navigation_events: bool,
}

impl Default for UiCanvas {
    fn default() -> Self {
        Self {
            render_mode: CanvasRenderMode::default(), sorting_order: 0, pixel_perfect: true,
            camera_binding: RuntimeCanvasCameraBinding::Unassigned, plane_distance: 1.0, world_pixels_per_unit: 100.0,
            first_selected: RuntimeCanvasEntityBinding::Unassigned, send_navigation_events: default_true(),
        }
    }
}

fn default_screen_dpi() -> f32 { 96.0 }
fn default_pixels_per_unit() -> f32 { 100.0 }
fn default_fade_duration() -> f32 { 0.1 }
fn is_default_fade_duration(value: &f32) -> bool { *value == 0.1 }
fn default_color_multiplier() -> f32 { 1.0 }
fn is_default_color_multiplier(value: &f32) -> bool { *value == 1.0 }
fn is_zero_vec2(value: &[f32; 2]) -> bool { *value == [0.0; 2] }
fn is_zero_vec4(value: &[f32; 4]) -> bool { *value == [0.0; 4] }

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct CanvasScaler {
    pub scale_mode: CanvasScaleMode,
    pub reference_resolution: [f32; 2],
    pub match_width_or_height: f32,
    pub scale_factor: f32,
    #[serde(default = "default_screen_dpi")]
    pub fallback_screen_dpi: f32,
    #[serde(default = "default_screen_dpi")]
    pub default_sprite_dpi: f32,
    #[serde(default = "default_pixels_per_unit")]
    pub reference_pixels_per_unit: f32,
}

impl Default for CanvasScaler {
    fn default() -> Self {
        Self {
            scale_mode: CanvasScaleMode::default(),
            reference_resolution: [1920.0, 1080.0],
            match_width_or_height: 0.5,
            scale_factor: 1.0,
            fallback_screen_dpi: default_screen_dpi(),
            default_sprite_dpi: default_screen_dpi(),
            reference_pixels_per_unit: default_pixels_per_unit(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct SerializedUiCanvas {
    pub render_mode: CanvasRenderMode,
    pub sorting_order: i32,
    pub pixel_perfect: bool,
    pub scale_mode: CanvasScaleMode,
    pub reference_resolution: [f32; 2],
    pub match_width_or_height: f32,
    pub scale_factor: f32,
    #[serde(default = "default_screen_dpi")]
    pub fallback_screen_dpi: f32,
    #[serde(default = "default_screen_dpi")]
    pub default_sprite_dpi: f32,
    #[serde(default = "default_pixels_per_unit")]
    pub reference_pixels_per_unit: f32,
    pub camera_binding: CanvasCameraBinding,
    pub plane_distance: f32,
    pub world_pixels_per_unit: f32,
    #[serde(default)]
    pub first_selected: CanvasEntityBinding,
    #[serde(default = "default_true")]
    pub send_navigation_events: bool,
}

fn default_true() -> bool { true }

impl Default for SerializedUiCanvas {
    fn default() -> Self {
        Self::from_components(UiCanvas::default(), CanvasScaler::default(), |_| None)
    }
}

impl SerializedUiCanvas {
    pub(crate) fn from_components(canvas: UiCanvas, scaler: CanvasScaler, id_of: impl Fn(Entity) -> Option<u64>) -> Self {
        Self {
            render_mode: canvas.render_mode,
            sorting_order: canvas.sorting_order,
            pixel_perfect: canvas.pixel_perfect,
            scale_mode: scaler.scale_mode,
            reference_resolution: scaler.reference_resolution,
            match_width_or_height: scaler.match_width_or_height,
            scale_factor: scaler.scale_factor,
            fallback_screen_dpi: scaler.fallback_screen_dpi,
            default_sprite_dpi: scaler.default_sprite_dpi,
            reference_pixels_per_unit: scaler.reference_pixels_per_unit,
            camera_binding: canvas.camera_binding.serialize_with(&id_of),
            first_selected: canvas.first_selected.serialize_with(id_of),
            send_navigation_events: canvas.send_navigation_events,
            plane_distance: canvas.plane_distance,
            world_pixels_per_unit: canvas.world_pixels_per_unit,
        }
    }

    pub(crate) fn into_components(self) -> (UiCanvas, CanvasScaler) {
        let canvas = UiCanvas {
            render_mode: self.render_mode, sorting_order: self.sorting_order, pixel_perfect: self.pixel_perfect,
            plane_distance: self.plane_distance, world_pixels_per_unit: self.world_pixels_per_unit,
            send_navigation_events: self.send_navigation_events, ..UiCanvas::default()
        };
        (canvas, self.scaler())
    }

    /// Extract the authored scaler for both runtime instantiation and asset previews.
    pub fn scaler(&self) -> CanvasScaler {
        CanvasScaler {
            scale_mode: self.scale_mode,
            reference_resolution: self.reference_resolution,
            match_width_or_height: self.match_width_or_height,
            scale_factor: self.scale_factor,
            fallback_screen_dpi: self.fallback_screen_dpi,
            default_sprite_dpi: self.default_sprite_dpi,
            reference_pixels_per_unit: self.reference_pixels_per_unit,
        }
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct RectTransform {
    pub anchor_min: [f32; 2],
    pub anchor_max: [f32; 2],
    pub pivot: [f32; 2],
    pub anchored_position: [f32; 2],
    pub size_delta: [f32; 2],
    pub rotation_degrees: f32,
}

impl Default for RectTransform {
    fn default() -> Self {
        Self { anchor_min: [0.5; 2], anchor_max: [0.5; 2], pivot: [0.5; 2], anchored_position: [0.0; 2], size_delta: [100.0; 2], rotation_degrees: 0.0 }
    }
}

impl RectTransform {
    pub(crate) fn rotation_needs_normalization(self) -> bool {
        self.rotation_degrees.is_finite() && !(-180.0..180.0).contains(&self.rotation_degrees)
    }

    pub(crate) fn normalized(mut self) -> Self {
        if self.rotation_needs_normalization() {
            let angle = self.rotation_degrees % 360.0;
            self.rotation_degrees = if angle >= 180.0 { angle - 360.0 } else if angle < -180.0 { angle + 360.0 } else { angle };
        }
        self
    }
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default)]
pub struct UiImage {
    pub sprite_guid: Option<AssetGuid>,
    pub sprite_path: String,
    pub sprite_slice_id: u32,
    pub draw_mode: me_base::SpriteDrawMode,
    pub color: [f32; 4],
    pub preserve_aspect: bool,
    pub corner_radius: f32,
    pub clip_children: bool,
    pub raycast_target: bool,
    /// Left, bottom, right, top in local canvas units. Negative values expand the hit area.
    #[serde(default, skip_serializing_if = "no_raycast_padding")]
    pub raycast_padding: [f32; 4],
    #[serde(default, skip_serializing_if = "me_base::ImageFillConfig::is_default")]
    pub fill: me_base::ImageFillConfig,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha_hit_threshold: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_texture_guid: Option<AssetGuid>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub render_texture_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linear_gradient: Option<crate::UiImageLinearGradient>,
    /// Draw the center region of a sliced or tiled sprite.
    #[serde(skip_serializing_if = "fill_center_is_default")]
    pub fill_center: bool,
    /// Scale sprite pixel density for sliced borders and tiled regions.
    #[serde(skip_serializing_if = "default_pixel_density")]
    pub pixels_per_unit_multiplier: f32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip_x: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip_y: bool,
}

fn fill_center_is_default(value: &bool) -> bool { *value }

fn default_pixel_density(value: &f32) -> bool { *value == 1.0 }

fn no_raycast_padding(padding: &[f32; 4]) -> bool { *padding == [0.0; 4] }

impl Default for UiImage {
    fn default() -> Self {
        Self {
            sprite_guid: None, sprite_path: String::new(), sprite_slice_id: 0, draw_mode: me_base::SpriteDrawMode::Simple,
            color: [1.0; 4], preserve_aspect: false, corner_radius: 0.0, clip_children: false, raycast_target: true,
            raycast_padding: [0.0; 4], fill: me_base::ImageFillConfig::DEFAULT, alpha_hit_threshold: None,
            render_texture_guid: None, render_texture_path: String::new(), linear_gradient: None,
            fill_center: true, pixels_per_unit_multiplier: 1.0,
            flip_x: false, flip_y: false,
        }
    }
}

impl UiImage {
    pub const PIXELS_PER_UNIT_MULTIPLIER_RANGE: std::ops::RangeInclusive<f32> = 0.01..=100.0;

    /// Use a safe density without rewriting invalid source values on load.
    pub fn effective_pixels_per_unit_multiplier(&self) -> f32 {
        let value = self.pixels_per_unit_multiplier;
        if Self::PIXELS_PER_UNIT_MULTIPLIER_RANGE.contains(&value) { value } else { 1.0 }
    }

    pub fn render_texture(&self) -> me_asset::RenderTextureRef {
        me_asset::RenderTextureRef { guid: self.render_texture_guid, path: self.render_texture_path.clone() }
    }

    pub fn has_render_texture(&self) -> bool {
        self.render_texture_guid.is_some_and(|guid| !guid.is_zero()) || !self.render_texture_path.trim().is_empty()
    }

    pub fn set_render_texture(&mut self, reference: me_asset::RenderTextureRef) {
        self.render_texture_guid = reference.guid.filter(|guid| !guid.is_zero());
        self.render_texture_path = reference.path.trim().into();
    }

    pub fn normalized(mut self) -> Self {
        self.fill = self.fill.normalized();
        self.set_render_texture(self.render_texture());
        self
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum UiTextAlignH {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum UiTextAlignV {
    Top,
    #[default]
    Middle,
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum UiTextRenderMode {
    #[default]
    Bitmap,
    Sdf,
}

impl UiTextRenderMode {
    pub fn is_default(&self) -> bool { *self == Self::Bitmap }
}

fn is_zero_f32(value: &f32) -> bool { *value == 0.0 }

/// Authored Canvas units. The chosen size is frame-local and never replaces font_size.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct UiTextAutoSize {
    pub enabled: bool,
    pub min: f32,
    pub max: f32,
}

impl Default for UiTextAutoSize {
    fn default() -> Self { Self { enabled: false, min: 12.0, max: 36.0 } }
}

impl UiTextAutoSize {
    fn is_default(&self) -> bool { *self == Self::default() }

    pub fn bounds(self) -> [f32; 2] {
        let min = if self.min.is_finite() { self.min.clamp(1.0, 512.0) } else { Self::default().min };
        let max = if self.max.is_finite() { self.max } else { Self::default().max };
        [min, max.clamp(min, 512.0)]
    }
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default)]
pub struct UiText {
    pub text: String,
    #[serde(default, deserialize_with = "crate::format::font::deserialize_primary", skip_serializing_if = "Option::is_none")]
    pub font: Option<FontAssetRef>,
    #[serde(default, deserialize_with = "crate::format::font::deserialize_fallbacks", skip_serializing_if = "Vec::is_empty")]
    pub fallback_fonts: Vec<FontAssetRef>,
    pub font_size: f32,
    #[serde(default, skip_serializing_if = "UiTextAutoSize::is_default")]
    pub auto_size: UiTextAutoSize,
    pub line_height_scale: f32,
    pub color: [f32; 4],
    pub h_align: UiTextAlignH,
    pub v_align: UiTextAlignV,
    pub wrap: bool,
    pub raycast_target: bool,
    /// Left, bottom, right, top in local canvas units. Negative values expand the hit area.
    #[serde(default, skip_serializing_if = "no_raycast_padding")]
    pub raycast_padding: [f32; 4],
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rich_text: bool,
    /// Whole-text decoration, independent of rich markup and link hit testing.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub underline: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub strikethrough: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub inline_sprites_enabled: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub inline_sprite_bindings: Vec<crate::InlineSpriteBinding>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub linear_gradient: Option<crate::UiImageLinearGradient>,
    /// Ignore rich-text color tags while retaining the other text styles.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub override_color_tags: bool,
    #[serde(default, skip_serializing_if = "UiTextRenderMode::is_default")]
    pub render_mode: UiTextRenderMode,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub sdf_dilation: f32,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub sdf_softness: f32,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub character_spacing: f32,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub word_spacing: f32,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub paragraph_spacing: f32,
    #[serde(default, skip_serializing_if = "is_zero_vec4")]
    pub sdf_outline_color: [f32; 4],
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub sdf_outline_width: f32,
    #[serde(default, skip_serializing_if = "is_zero_vec4")]
    pub sdf_underlay_color: [f32; 4],
    #[serde(default, skip_serializing_if = "is_zero_vec2")]
    pub sdf_underlay_offset: [f32; 2],
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub sdf_underlay_softness: f32,
}

impl Default for UiText {
    fn default() -> Self {
        Self {
            text: "New Text".into(), font: None, fallback_fonts: Vec::new(), font_size: 24.0, auto_size: UiTextAutoSize::default(), line_height_scale: 1.3, color: [0.95, 0.96, 0.98, 1.0],
            h_align: UiTextAlignH::Left, v_align: UiTextAlignV::Middle, wrap: true, raycast_target: false, raycast_padding: [0.0; 4], rich_text: false,
            underline: false, strikethrough: false,
            inline_sprites_enabled: false, inline_sprite_bindings: Vec::new(),
            linear_gradient: None, override_color_tags: false,
            render_mode: UiTextRenderMode::Bitmap, sdf_dilation: 0.0, sdf_softness: 0.0,
            character_spacing: 0.0, word_spacing: 0.0, paragraph_spacing: 0.0,
            sdf_outline_color: [0.0; 4], sdf_outline_width: 0.0,
            sdf_underlay_color: [0.0; 4], sdf_underlay_offset: [0.0; 2], sdf_underlay_softness: 0.0,
        }
    }
}

impl UiText {
    pub const SDF_DILATION_RANGE: std::ops::RangeInclusive<f32> = -0.5..=0.5;
    pub const SDF_SOFTNESS_RANGE: std::ops::RangeInclusive<f32> = 0.0..=0.5;

    pub fn sdf_needs_normalization(&self) -> bool {
        !Self::SDF_DILATION_RANGE.contains(&self.sdf_dilation)
            || !Self::SDF_SOFTNESS_RANGE.contains(&self.sdf_softness)
            || (self.sdf_dilation == 0.0 && self.sdf_dilation.is_sign_negative())
            || (self.sdf_softness == 0.0 && self.sdf_softness.is_sign_negative())
    }

    pub fn normalized_sdf(mut self) -> Self {
        let dilation = if self.sdf_dilation.is_finite() { self.sdf_dilation.clamp(-0.5, 0.5) } else { 0.0 };
        let softness = if self.sdf_softness.is_finite() { self.sdf_softness.clamp(0.0, 0.5) } else { 0.0 };
        self.sdf_dilation = if dilation == 0.0 { 0.0 } else { dilation };
        self.sdf_softness = if softness == 0.0 { 0.0 } else { softness };
        self
    }
}

/// Authored overflow for an ordinary UiText. An absent component uses Legacy.
#[derive(Component, Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum UiTextOverflow {
    #[default]
    Legacy,
    Clip,
    Ellipsis,
}

impl UiTextOverflow {
    pub(crate) fn canonical(value: Option<Self>) -> Option<Self> { value.filter(|&mode| mode != Self::Legacy) }

    pub(crate) fn omit(value: &Option<Self>) -> bool { Self::canonical(*value).is_none() }

    pub(crate) fn deserialize_optional<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Option<Self>, D::Error> {
        Option::<Self>::deserialize(de).map(Self::canonical)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ButtonClickBinding {
    #[default]
    None,
    SetText { target_name: String, template: String },
    ToggleEntityActive { target_name: String },
    DemoCounterAndSwapSpriteOrder { counter_text_name: String, sprite_entity_name: String, alt_order: i32 },
    ScriptCallback { fn_name: String },
    SetButtonInteractable { target_name: String, interactable: bool },
    SetCanvasGroupState {
        target_name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        alpha: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        interactable: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        blocks_raycasts: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ignore_parent_groups: Option<bool>,
    },
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default)]
pub struct UiButton {
    pub interactable: bool,
    pub normal_color: [f32; 4],
    pub hovered_color: [f32; 4],
    #[serde(default = "default_focused_color")]
    pub focused_color: [f32; 4],
    pub pressed_color: [f32; 4],
    pub disabled_color: [f32; 4],
    pub on_click: ButtonClickBinding,
    #[serde(skip_serializing_if = "crate::SelectableTransition::is_default")]
    pub transition: crate::SelectableTransition,
    #[serde(skip_serializing_if = "crate::CanvasSpriteSlots::is_empty")]
    pub sprites: crate::CanvasSpriteSlots,
    #[serde(default = "default_fade_duration", skip_serializing_if = "is_default_fade_duration")]
    pub fade_duration: f32,
    #[serde(default = "default_color_multiplier", skip_serializing_if = "is_default_color_multiplier")]
    pub color_multiplier: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_clicks: Vec<ButtonClickBinding>,
}

impl Default for UiButton {
    fn default() -> Self {
        Self {
            interactable: true, normal_color: [1.0; 4], hovered_color: [0.92, 0.95, 1.0, 1.0], focused_color: default_focused_color(),
            pressed_color: [0.76, 0.80, 0.88, 1.0], disabled_color: [0.55, 0.55, 0.58, 0.65], on_click: ButtonClickBinding::None,
            transition: Default::default(), sprites: Default::default(),
            fade_duration: default_fade_duration(), color_multiplier: default_color_multiplier(), extra_clicks: Vec::new(),
        }
    }
}

impl UiButton {
    pub fn all_click_bindings(&self) -> impl Iterator<Item = &ButtonClickBinding> {
        std::iter::once(&self.on_click)
            .chain(self.extra_clicks.iter())
            .filter(|binding| !matches!(binding, ButtonClickBinding::None))
    }
}
