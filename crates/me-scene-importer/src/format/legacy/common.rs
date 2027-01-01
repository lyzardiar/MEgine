//! Shared payload layouts for frozen scene archives.

use me_audio::{AudioBus, AudioClipRef};
use super::super::{SceneFormatError, SerializedDirLight, SerializedMeshRenderer, SerializedPointLight};
use crate::{ButtonClickBinding, CanvasScaleMode, CanvasScaler, UiButton, UiText, UiTextAlignH, UiTextAlignV};
use me_base::SpriteDrawMode;
use me_render::{CameraClearFlags, CameraProjection};
use rkyv::{Archive, Deserialize, Serialize};

pub(super) fn binary_error(error: impl std::fmt::Display) -> SceneFormatError {
    SceneFormatError::Binary(error.to_string())
}

pub(super) fn require_schema_version(actual: u32, expected: u32) -> Result<(), SceneFormatError> {
    if actual == expected { Ok(()) } else { Err(SceneFormatError::UnsupportedVersion(actual)) }
}

macro_rules! from_bytes_checked {
    ($payload:expr, $scene:ty, $version:expr) => {{
        let scene = rkyv::from_bytes::<$scene, rkyv::rancor::Error>($payload)
            .map_err($crate::format::legacy::common::binary_error)?;
        $crate::format::legacy::common::require_schema_version(scene.schema_version, $version)?;
        scene
    }};
}
pub(super) use from_bytes_checked;

/// Listener payload used through MSCENE60. Keep the archived Option's unit layout.
#[derive(Archive, Deserialize, Serialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
pub(super) struct AudioListenerUnit;

impl From<AudioListenerUnit> for crate::SerializedAudioListener {
    fn from(_: AudioListenerUnit) -> Self { Self { enabled: true } }
}

#[derive(Archive, Deserialize, Serialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
pub(super) struct MeshRecord {
    mesh_id: u32,
    enabled: bool,
    base_color: [f32; 4],
    metallic: f32,
    roughness: f32,
    emissive: [f32; 3],
    shading_model: u32,
    albedo_tex: u32,
    normal_tex: u32,
    orm_tex: u32,
    emissive_tex: u32,
    alpha_cutoff: f32,
    double_sided: bool,
    transparent: bool,
    cast_shadows: u8,
    receive_shadows: bool,
    dynamic_occlusion: bool,
    normal_scale: f32,
    uv_tiling: [f32; 2],
    uv_offset: [f32; 2],
}

impl From<MeshRecord> for SerializedMeshRenderer {
    fn from(old: MeshRecord) -> Self {
        Self {
            mesh_id: old.mesh_id, enabled: old.enabled, base_color: old.base_color, metallic: old.metallic, roughness: old.roughness,
            emissive: old.emissive, shading_model: old.shading_model, albedo_tex: old.albedo_tex, normal_tex: old.normal_tex,
            orm_tex: old.orm_tex, emissive_tex: old.emissive_tex, alpha_cutoff: old.alpha_cutoff, double_sided: old.double_sided,
            transparent: old.transparent, cast_shadows: old.cast_shadows, receive_shadows: old.receive_shadows,
            dynamic_occlusion: old.dynamic_occlusion, normal_scale: old.normal_scale, uv_tiling: old.uv_tiling,
            uv_offset: old.uv_offset,
        }
    }
}

#[cfg(test)]
impl From<SerializedMeshRenderer> for MeshRecord {
    fn from(old: SerializedMeshRenderer) -> Self {
        Self {
            mesh_id: old.mesh_id, enabled: old.enabled, base_color: old.base_color, metallic: old.metallic, roughness: old.roughness,
            emissive: old.emissive, shading_model: old.shading_model, albedo_tex: old.albedo_tex, normal_tex: old.normal_tex,
            orm_tex: old.orm_tex, emissive_tex: old.emissive_tex, alpha_cutoff: old.alpha_cutoff, double_sided: old.double_sided,
            transparent: old.transparent, cast_shadows: old.cast_shadows, receive_shadows: old.receive_shadows,
            dynamic_occlusion: old.dynamic_occlusion, normal_scale: old.normal_scale, uv_tiling: old.uv_tiling,
            uv_offset: old.uv_offset,
        }
    }
}

#[derive(Archive, Deserialize, Serialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
pub(super) struct DirLightRecord {
    color: [f32; 3],
    intensity: f32,
    cast_shadows: bool,
}

impl From<DirLightRecord> for SerializedDirLight {
    fn from(old: DirLightRecord) -> Self {
        Self {
            color: old.color, intensity: old.intensity, cast_shadows: old.cast_shadows, ..Default::default()
        }
    }
}

#[cfg(test)]
impl From<SerializedDirLight> for DirLightRecord {
    fn from(light: SerializedDirLight) -> Self {
        Self { color: light.color, intensity: light.intensity, cast_shadows: light.cast_shadows }
    }
}

#[derive(Archive, Deserialize, Serialize)]
pub(super) struct PointLightRecord {
    color: [f32; 3],
    intensity: f32,
    range: f32,
}

impl From<PointLightRecord> for SerializedPointLight {
    fn from(old: PointLightRecord) -> Self {
        Self {
            color: old.color, intensity: old.intensity, range: old.range,
        }
    }
}

#[derive(Archive, Deserialize)]
pub(super) enum ScaleModeV4 {
    ScaleWithScreenSize,
    ConstantPixelSize,
}

impl From<ScaleModeV4> for CanvasScaleMode {
    fn from(old: ScaleModeV4) -> Self {
        match old {
            ScaleModeV4::ScaleWithScreenSize => Self::ScaleWithScreenSize,
            ScaleModeV4::ConstantPixelSize => Self::ConstantPixelSize,
        }
    }
}

#[derive(Archive, Deserialize)]
pub(super) struct ScalerV4 {
    scale_mode: ScaleModeV4,
    reference_resolution: [f32; 2],
    match_width_or_height: f32,
    scale_factor: f32,
}

impl From<ScalerV4> for CanvasScaler {
    fn from(old: ScalerV4) -> Self {
        Self {
            scale_mode: old.scale_mode.into(), reference_resolution: old.reference_resolution,
            match_width_or_height: old.match_width_or_height, scale_factor: old.scale_factor,
        }
    }
}

#[derive(Archive, Deserialize, rkyv::Serialize)]
pub(super) enum TextAlignHV4 {
    Left,
    Center,
    Right,
}

impl From<TextAlignHV4> for UiTextAlignH {
    fn from(old: TextAlignHV4) -> Self {
        match old {
            TextAlignHV4::Left => Self::Left,
            TextAlignHV4::Center => Self::Center,
            TextAlignHV4::Right => Self::Right,
        }
    }
}

#[derive(Archive, Deserialize, rkyv::Serialize)]
pub(super) enum TextAlignVV4 {
    Top,
    Middle,
    Bottom,
}

impl From<TextAlignVV4> for UiTextAlignV {
    fn from(old: TextAlignVV4) -> Self {
        match old {
            TextAlignVV4::Top => Self::Top,
            TextAlignVV4::Middle => Self::Middle,
            TextAlignVV4::Bottom => Self::Bottom,
        }
    }
}

#[derive(Archive, Deserialize, rkyv::Serialize)]
pub(super) struct TextV4 {
    text: String,
    font_size: f32,
    line_height_scale: f32,
    color: [f32; 4],
    h_align: TextAlignHV4,
    v_align: TextAlignVV4,
    wrap: bool,
    raycast_target: bool,
}

impl From<TextV4> for UiText {
    fn from(old: TextV4) -> Self {
        Self {
            text: old.text, font_size: old.font_size, line_height_scale: old.line_height_scale, color: old.color,
            h_align: old.h_align.into(), v_align: old.v_align.into(), wrap: old.wrap, raycast_target: old.raycast_target,
            font: None, fallback_fonts: Vec::new(), ..Default::default()
        }
    }
}

#[derive(Archive, Deserialize)]
enum ClickBindingV4 {
    None,
    SetText { target_name: String, template: String },
    ToggleEntityActive { target_name: String },
    DemoCounterAndSwapSpriteOrder { counter_text_name: String, sprite_entity_name: String, alt_order: i32 },
    ScriptCallback { fn_name: String },
}

impl From<ClickBindingV4> for ButtonClickBinding {
    fn from(old: ClickBindingV4) -> Self {
        match old {
            ClickBindingV4::None => Self::None,
            ClickBindingV4::SetText { target_name, template } => Self::SetText { target_name, template },
            ClickBindingV4::ToggleEntityActive { target_name } => Self::ToggleEntityActive { target_name },
            ClickBindingV4::DemoCounterAndSwapSpriteOrder { counter_text_name, sprite_entity_name, alt_order } => Self::DemoCounterAndSwapSpriteOrder { counter_text_name, sprite_entity_name, alt_order },
            ClickBindingV4::ScriptCallback { fn_name } => Self::ScriptCallback { fn_name },
        }
    }
}

#[derive(Archive, Deserialize)]
pub(super) struct ButtonV4 {
    interactable: bool,
    normal_color: [f32; 4],
    hovered_color: [f32; 4],
    pressed_color: [f32; 4],
    disabled_color: [f32; 4],
    on_click: ClickBindingV4,
}

impl From<ButtonV4> for UiButton {
    fn from(old: ButtonV4) -> Self {
        Self {
            interactable: old.interactable, normal_color: old.normal_color, hovered_color: old.hovered_color,
            pressed_color: old.pressed_color, disabled_color: old.disabled_color, on_click: old.on_click.into(), ..Self::default()
        }
    }
}

#[derive(Archive, Deserialize)]
pub(super) enum ProjectionV4 {
    Perspective,
    Orthographic,
}

impl From<ProjectionV4> for CameraProjection {
    fn from(old: ProjectionV4) -> Self {
        match old {
            ProjectionV4::Perspective => Self::Perspective,
            ProjectionV4::Orthographic => Self::Orthographic,
        }
    }
}

#[derive(Archive, Deserialize)]
pub(super) enum ClearFlagsV4 {
    Skybox,
    SolidColor,
}

impl From<ClearFlagsV4> for CameraClearFlags {
    fn from(old: ClearFlagsV4) -> Self {
        match old {
            ClearFlagsV4::Skybox => Self::Skybox,
            ClearFlagsV4::SolidColor => Self::SolidColor,
        }
    }
}

#[derive(Archive, Deserialize)]
pub(super) enum DrawModeV4 {
    Simple,
    Sliced,
    Tiled,
}

impl From<DrawModeV4> for SpriteDrawMode {
    fn from(old: DrawModeV4) -> Self {
        match old {
            DrawModeV4::Simple => Self::Simple,
            DrawModeV4::Sliced => Self::Sliced,
            DrawModeV4::Tiled => Self::Tiled,
        }
    }
}

/// Audio source layout shared by historical archives through MSCENE51.
#[derive(Archive, Deserialize, Serialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
pub(super) struct AudioSourceV51 {
    pub(super) clip: AudioClipRef,
    pub(super) bus: AudioBus,
    pub(super) volume: f32,
    pub(super) pitch: f32,
    pub(super) looping: bool,
    pub(super) loop_region: Option<[u64; 2]>,
    pub(super) priority: u8,
    pub(super) play_on_awake: bool,
    pub(super) spatial: bool,
    pub(super) min_distance: f32,
    pub(super) max_distance: f32,
}

impl From<AudioSourceV51> for crate::SerializedAudioSource {
    fn from(source: AudioSourceV51) -> Self {
        Self {
            clip: source.clip, bus: source.bus, volume: source.volume, pitch: source.pitch,
            looping: source.looping, loop_region: source.loop_region, priority: source.priority,
            play_on_awake: source.play_on_awake, spatial: source.spatial,
            min_distance: source.min_distance, max_distance: source.max_distance, output_group: None,
        }
    }
}

#[cfg(test)]
impl Default for AudioSourceV51 {
    fn default() -> Self { crate::SerializedAudioSource::default().into() }
}

#[cfg(test)]
impl From<crate::SerializedAudioSource> for AudioSourceV51 {
    fn from(source: crate::SerializedAudioSource) -> Self {
        Self {
            clip: source.clip, bus: source.bus, volume: source.volume, pitch: source.pitch,
            looping: source.looping, loop_region: source.loop_region, priority: source.priority,
            play_on_awake: source.play_on_awake, spatial: source.spatial,
            min_distance: source.min_distance, max_distance: source.max_distance,
        }
    }
}
