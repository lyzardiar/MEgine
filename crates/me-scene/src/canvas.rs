//! Shared authored Canvas components. Pointer and button state belong to the runtime bridge.

use me_base::AssetGuid;
use me_ecs::{Component, LocalTransform, WorldTransform};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum CanvasRenderMode {
    #[default]
    ScreenSpaceOverlay,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum CanvasScaleMode {
    #[default]
    ScaleWithScreenSize,
    ConstantPixelSize,
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[require(RectTransform, CanvasScaler)]
pub struct UiCanvas {
    pub render_mode: CanvasRenderMode,
    pub sorting_order: i32,
    pub pixel_perfect: bool,
}

impl Default for UiCanvas {
    fn default() -> Self {
        Self { render_mode: CanvasRenderMode::default(), sorting_order: 0, pixel_perfect: true }
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct CanvasScaler {
    pub scale_mode: CanvasScaleMode,
    pub reference_resolution: [f32; 2],
    pub match_width_or_height: f32,
    pub scale_factor: f32,
}

impl Default for CanvasScaler {
    fn default() -> Self {
        Self { scale_mode: CanvasScaleMode::default(), reference_resolution: [1920.0, 1080.0], match_width_or_height: 0.5, scale_factor: 1.0 }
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
}

impl Default for SerializedUiCanvas {
    fn default() -> Self {
        Self::from_components(UiCanvas::default(), CanvasScaler::default())
    }
}

impl SerializedUiCanvas {
    pub(crate) fn from_components(canvas: UiCanvas, scaler: CanvasScaler) -> Self {
        Self {
            render_mode: canvas.render_mode,
            sorting_order: canvas.sorting_order,
            pixel_perfect: canvas.pixel_perfect,
            scale_mode: scaler.scale_mode,
            reference_resolution: scaler.reference_resolution,
            match_width_or_height: scaler.match_width_or_height,
            scale_factor: scaler.scale_factor,
        }
    }

    pub(crate) fn into_components(self) -> (UiCanvas, CanvasScaler) {
        let canvas = UiCanvas { render_mode: self.render_mode, sorting_order: self.sorting_order, pixel_perfect: self.pixel_perfect };
        let scaler = CanvasScaler {
            scale_mode: self.scale_mode,
            reference_resolution: self.reference_resolution,
            match_width_or_height: self.match_width_or_height,
            scale_factor: self.scale_factor,
        };
        (canvas, scaler)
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
}

impl Default for RectTransform {
    fn default() -> Self {
        Self { anchor_min: [0.5; 2], anchor_max: [0.5; 2], pivot: [0.5; 2], anchored_position: [0.0; 2], size_delta: [100.0; 2] }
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
}

impl Default for UiImage {
    fn default() -> Self {
        Self { sprite_guid: None, sprite_path: String::new(), sprite_slice_id: 0, draw_mode: me_base::SpriteDrawMode::Simple, color: [1.0; 4], preserve_aspect: false, corner_radius: 0.0, clip_children: false, raycast_target: true }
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

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default)]
pub struct UiText {
    pub text: String,
    pub font_size: f32,
    pub line_height_scale: f32,
    pub color: [f32; 4],
    pub h_align: UiTextAlignH,
    pub v_align: UiTextAlignV,
    pub wrap: bool,
    pub raycast_target: bool,
}

impl Default for UiText {
    fn default() -> Self {
        Self {
            text: "New Text".into(), font_size: 24.0, line_height_scale: 1.3, color: [0.95, 0.96, 0.98, 1.0],
            h_align: UiTextAlignH::Left, v_align: UiTextAlignV::Middle, wrap: true, raycast_target: false,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ButtonClickBinding {
    #[default]
    None,
    SetText { target_name: String, template: String },
    ToggleEntityActive { target_name: String },
    DemoCounterAndSwapSpriteOrder { counter_text_name: String, sprite_entity_name: String, alt_order: i32 },
    ScriptCallback { fn_name: String },
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default)]
pub struct UiButton {
    pub interactable: bool,
    pub normal_color: [f32; 4],
    pub hovered_color: [f32; 4],
    pub pressed_color: [f32; 4],
    pub disabled_color: [f32; 4],
    pub on_click: ButtonClickBinding,
}

impl Default for UiButton {
    fn default() -> Self {
        Self {
            interactable: true, normal_color: [1.0; 4], hovered_color: [0.92, 0.95, 1.0, 1.0],
            pressed_color: [0.76, 0.80, 0.88, 1.0], disabled_color: [0.55, 0.55, 0.58, 0.65], on_click: ButtonClickBinding::None,
        }
    }
}
