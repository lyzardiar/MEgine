//! Unity URP-aligned Render Pipeline Asset (`UniversalRenderPipelineAsset` + `UniversalRendererData`
//! SSAO Renderer Feature + Post-Processing Volume defaults) for `me-render`.
//!
//! Defaults out-of-the-box to the `Ultra` (4K Studio / Next-Gen Desktop) quality tier:
//! - `1.25x` supersampled offscreen viewport `render_scale` + integer pixel blit alignment
//! - `FidelityFX CAS` contrast-adaptive sharpening (`0.55`) + perceptual Luma `FXAA` anti-aliasing
//! - `2048x2048` PBR texture array cap + `16x` anisotropic filtering + `-0.35` crisp mip LOD bias
//! - `2048x1024` 11-mip GGX-convolved HDRI skybox & mirror reflection pyramid
//! - `4096x4096` tight directional shadow map + 8-slot `1024x1024` local light shadows
//! - Full-resolution depth-bilateral SSAO with URP `direct_lighting_strength = 0.05` (zero lit soot)
//! - `AgX Punchy` filmic tonemapping + clean HDR-only Bloom (`threshold = 1.45`).

use me_ecs::Resource;

/// Unity URP Quality Preset Tiers (`Project Settings > Quality > Render Pipeline Asset`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum UrpQualityTier {
    Performant = 0,
    Balanced = 1,
    HighFidelity = 2,
    #[default]
    Ultra = 3,
}

impl UrpQualityTier {
    pub fn label(self) -> &'static str {
        match self {
            Self::Performant => "Performant (Low)",
            Self::Balanced => "Balanced (Medium)",
            Self::HighFidelity => "High Fidelity",
            Self::Ultra => "Ultra (4K Default)",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Performant => "Low",
            Self::Balanced => "Medium",
            Self::HighFidelity => "High",
            Self::Ultra => "Ultra 4K",
        }
    }
}

/// URP Post-Processing Anti-Aliasing mode (`Camera / URP Asset > Anti-aliasing`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum AntiAliasingMode {
    Disabled = 0,
    FxaaQuality = 1,
    #[default]
    Msaa4x = 2,
    Taa = 3,
}

impl AntiAliasingMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Disabled => "None",
            Self::FxaaQuality => "FXAA (Quality Subpixel)",
            Self::Msaa4x => "MSAA 4x (Hardware + A2C)",
            Self::Taa => "TAA (Temporal)",
        }
    }
}

/// URP Upscaling / Sharpening filter (`URP Asset > Quality > Upscaling Filter`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum UpscalingFilter {
    Bilinear = 0,
    #[default]
    FidelityFxCas = 1,
}

impl UpscalingFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::Bilinear => "Linear",
            Self::FidelityFxCas => "FidelityFX CAS",
        }
    }
}

/// URP Main Light Shadowmap Resolution (`URP Asset > Shadows > Main Light > Shadow Resolution`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[repr(u32)]
pub enum ShadowResolution {
    Res1024 = 1024,
    Res2048 = 2048,
    #[default]
    Res4096 = 4096,
}

impl ShadowResolution {
    pub fn size(self) -> u32 {
        self as u32
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Res1024 => "1024",
            Self::Res2048 => "2048",
            Self::Res4096 => "4096",
        }
    }
}

/// URP Anisotropic Textures policy (`Quality > Textures > Anisotropic Textures`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum AnisotropicMode {
    Disabled = 1,
    PerTexture8x = 8,
    #[default]
    Forced16x = 16,
}

impl AnisotropicMode {
    pub fn clamp_count(self) -> u16 {
        self as u16
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Disabled => "Disabled (1x)",
            Self::PerTexture8x => "8x Aniso",
            Self::Forced16x => "Forced On (16x)",
        }
    }
}

/// URP Volume Tonemapping mode (`Volume > Post-processing > Tonemapping`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[repr(u32)]
pub enum TonemapMode {
    Neutral = 0,
    AgxBase = 1,
    AgxPunchy = 2,
    #[default]
    AcesFilmic = 3,
}

impl TonemapMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Neutral => "Neutral",
            Self::AgxBase => "AgX (Base)",
            Self::AgxPunchy => "AgX (Punchy)",
            Self::AcesFilmic => "ACES Filmic (Three.js)",
        }
    }
}

/// Complete Unity URP-aligned Render Pipeline configuration resource.
#[derive(Resource, Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RenderPipelineAsset {
    pub quality_tier: UrpQualityTier,
    // Quality & Upscaling
    pub hdr_enabled: bool,
    pub render_scale: f32,
    pub anti_aliasing: AntiAliasingMode,
    pub upscaling_filter: UpscalingFilter,
    pub cas_sharpness: f32,
    // Textures & Skybox Reflections
    pub max_texture_size: u32,
    pub anisotropic_filtering: AnisotropicMode,
    pub texture_mip_bias: f32,
    // Lighting & Shadows (Main Light + Additional Lights)
    pub main_light_shadow_resolution: ShadowResolution,
    pub shadow_distance: f32,
    pub soft_shadows: bool,
    pub shadow_softness: f32,
    /// Illuminate scenes without an authored directional light. Disable for photometry.
    pub fallback_directional_light: bool,
    pub additional_light_shadows: bool,
    // URP Renderer Feature: Screen-Space Ambient Occlusion (SSAO)
    pub ssao_full_resolution: bool,
    pub ssao_intensity: f32,
    pub ssao_direct_lighting_strength: f32,
    // URP Volume Post-Processing
    pub tonemap_mode: TonemapMode,
    // 3D Occlusion Culling (GPU Hi-Z pyramid with CPU coarse fallback)
    #[serde(default = "default_occlusion_culling")]
    pub occlusion_culling: bool,
    // Wave 9: Clustered Forward+ lighting & TAA history blend weight
    #[serde(default = "default_clustered_lighting")]
    pub clustered_lighting: bool,
    #[serde(default = "default_taa_history_weight")]
    pub taa_history_weight: f32,
}

fn default_occlusion_culling() -> bool { true }
fn default_clustered_lighting() -> bool { true }
fn default_taa_history_weight() -> f32 { 0.90 }

impl Default for RenderPipelineAsset {
    fn default() -> Self {
        Self::from_tier(UrpQualityTier::Ultra)
    }
}

impl RenderPipelineAsset {
    /// Build a complete Unity URP preset tier (`Ultra` is the engine default).
    pub fn from_tier(tier: UrpQualityTier) -> Self {
        match tier {
            UrpQualityTier::Performant => Self {
                quality_tier: tier,
                hdr_enabled: true,
                render_scale: 1.0,
                anti_aliasing: AntiAliasingMode::Disabled,
                upscaling_filter: UpscalingFilter::Bilinear,
                cas_sharpness: 0.0,
                max_texture_size: 1024,
                anisotropic_filtering: AnisotropicMode::Disabled,
                texture_mip_bias: 0.0,
                main_light_shadow_resolution: ShadowResolution::Res1024,
                shadow_distance: 55.0,
                soft_shadows: false,
                shadow_softness: 0.45,
                fallback_directional_light: true,
                additional_light_shadows: false,
                ssao_full_resolution: false,
                ssao_intensity: 0.34,
                ssao_direct_lighting_strength: 0.02,
                tonemap_mode: TonemapMode::AcesFilmic,
                occlusion_culling: true,
                clustered_lighting: default_clustered_lighting(),
                taa_history_weight: default_taa_history_weight(),
            },
            UrpQualityTier::Balanced => Self {
                quality_tier: tier,
                hdr_enabled: true,
                render_scale: 1.0,
                anti_aliasing: AntiAliasingMode::FxaaQuality,
                upscaling_filter: UpscalingFilter::FidelityFxCas,
                cas_sharpness: 0.10,
                max_texture_size: 1024,
                anisotropic_filtering: AnisotropicMode::PerTexture8x,
                texture_mip_bias: 0.0,
                main_light_shadow_resolution: ShadowResolution::Res2048,
                shadow_distance: 64.0,
                soft_shadows: true,
                shadow_softness: 0.90,
                fallback_directional_light: true,
                additional_light_shadows: true,
                ssao_full_resolution: false,
                ssao_intensity: 0.36,
                ssao_direct_lighting_strength: 0.02,
                tonemap_mode: TonemapMode::AcesFilmic,
                occlusion_culling: true,
                clustered_lighting: default_clustered_lighting(),
                taa_history_weight: default_taa_history_weight(),
            },
            UrpQualityTier::HighFidelity => Self {
                quality_tier: tier,
                hdr_enabled: true,
                render_scale: 1.0,
                anti_aliasing: AntiAliasingMode::Msaa4x,
                upscaling_filter: UpscalingFilter::FidelityFxCas,
                cas_sharpness: 0.12,
                max_texture_size: 2048,
                anisotropic_filtering: AnisotropicMode::Forced16x,
                texture_mip_bias: 0.0,
                main_light_shadow_resolution: ShadowResolution::Res4096,
                shadow_distance: 72.0,
                soft_shadows: true,
                shadow_softness: 0.95,
                fallback_directional_light: true,
                additional_light_shadows: true,
                ssao_full_resolution: false,
                ssao_intensity: 0.38,
                ssao_direct_lighting_strength: 0.02,
                tonemap_mode: TonemapMode::AcesFilmic,
                occlusion_culling: true,
                clustered_lighting: default_clustered_lighting(),
                taa_history_weight: default_taa_history_weight(),
            },
            UrpQualityTier::Ultra => Self {
                quality_tier: tier,
                hdr_enabled: true,
                render_scale: 1.25,
                anti_aliasing: AntiAliasingMode::Msaa4x,
                upscaling_filter: UpscalingFilter::FidelityFxCas,
                cas_sharpness: 0.15,
                max_texture_size: 2048,
                anisotropic_filtering: AnisotropicMode::Forced16x,
                texture_mip_bias: -0.05,
                main_light_shadow_resolution: ShadowResolution::Res4096,
                shadow_distance: 72.0,
                soft_shadows: true,
                shadow_softness: 1.0,
                fallback_directional_light: true,
                additional_light_shadows: true,
                ssao_full_resolution: true,
                ssao_intensity: 0.38,
                ssao_direct_lighting_strength: 0.02,
                tonemap_mode: TonemapMode::AcesFilmic,
                occlusion_culling: true,
                clustered_lighting: default_clustered_lighting(),
                taa_history_weight: default_taa_history_weight(),
            },
        }
    }
}
