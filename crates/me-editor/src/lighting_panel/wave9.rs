//! Wave 9 Lighting Panel sections and persistence helpers for
//! Screen-Space Reflections (`SsrSettings`) and Volumetric Fog (`VolumetricFogSettings`).

use crate::insp_widgets::{checkbox_row, component_header, section_body, slider_row};
use crate::state::EditorState;
use crate::theme_ext::pk;
use crate::tool_state::ToolWindowState;
use me_project::environment_settings::{
    ProjectEnvironmentSettings, ProjectSsrSettings, ProjectVolumetricFogSettings,
};
use me_render::{SsrSettings, VolumetricFogSettings};
use me_ui::icons::lucide as ic;
use me_ui::{UiNodeId, UiTree};

pub(crate) fn build_sections(tree: &mut UiTree, body: UiNodeId, state: &EditorState) {
    let ssr = state.tools.ssr;
    let open_ssr = !state.tools.light_folded.contains("LightSec_Ssr");
    component_header(
        tree,
        state,
        body,
        "LightSec_Ssr",
        Some((ic::SPARKLES, pk::INFO)),
        "Screen-Space Reflections",
        open_ssr,
        None,
    );
    if open_ssr {
        let sec = section_body(tree, "LightSsrBody");
        checkbox_row(tree, sec, "LightSsrEnabledToggle", "SSR Enabled", ssr.enabled);
        slider_row(tree, sec, "Slider_SsrIntensity", "Intensity", ssr.intensity, 0.0, 2.0);
        slider_row(tree, sec, "Slider_SsrMaxDistance", "Max Distance", ssr.max_distance, 1.0, 256.0);
        slider_row(tree, sec, "Slider_SsrMaxRoughness", "Max Roughness", ssr.max_roughness, 0.05, 1.0);
        slider_row(tree, sec, "Slider_SsrThickness", "Thickness", ssr.thickness, 0.02, 5.0);
        slider_row(tree, sec, "Slider_SsrMaxSteps", "Max Steps", ssr.max_steps as f32, 8.0, 64.0);
        tree.add_child(body, sec);
    }

    let fog = state.tools.volumetric_fog;
    let open_fog = !state.tools.light_folded.contains("LightSec_VolumetricFog");
    component_header(
        tree,
        state,
        body,
        "LightSec_VolumetricFog",
        Some((ic::SPARKLES, pk::TEXT)),
        "Volumetric Fog",
        open_fog,
        None,
    );
    if open_fog {
        let sec = section_body(tree, "LightVolumetricFogBody");
        checkbox_row(tree, sec, "LightVolFogEnabledToggle", "Volumetric Fog Enabled", fog.enabled);
        slider_row(tree, sec, "Slider_VolFogDensity", "Density", fog.density, 0.0, 0.5);
        slider_row(tree, sec, "Slider_VolFogAnisotropy", "Anisotropy", fog.anisotropy, -0.9, 0.95);
        slider_row(tree, sec, "Slider_VolFogHeightFalloff", "Height Falloff", fog.height_falloff, 0.0, 2.0);
        slider_row(tree, sec, "Slider_VolFogBaseHeight", "Base Height", fog.base_height, -200.0, 200.0);
        slider_row(tree, sec, "Slider_VolFogMaxDistance", "Max Distance", fog.max_distance, 4.0, 512.0);
        slider_row(tree, sec, "Slider_VolFogSteps", "Steps", fog.step_count as f32, 8.0, 64.0);
        slider_row(tree, sec, "Slider_VolFogShadowStrength", "Shadow Strength", fog.shadow_strength, 0.0, 1.0);
        slider_row(tree, sec, "Slider_VolFogAmbient", "Ambient", fog.ambient_intensity, 0.0, 2.0);
        tree.add_child(body, sec);
    }
}

pub(crate) fn is_slider(id: &str) -> bool {
    matches!(
        id,
        "Slider_SsrIntensity"
            | "Slider_SsrMaxDistance"
            | "Slider_SsrMaxRoughness"
            | "Slider_SsrThickness"
            | "Slider_SsrMaxSteps"
            | "Slider_VolFogDensity"
            | "Slider_VolFogAnisotropy"
            | "Slider_VolFogHeightFalloff"
            | "Slider_VolFogBaseHeight"
            | "Slider_VolFogMaxDistance"
            | "Slider_VolFogSteps"
            | "Slider_VolFogShadowStrength"
            | "Slider_VolFogAmbient"
    )
}

pub(crate) fn apply_slider(id: &str, t: f32, tools: &mut ToolWindowState) -> bool {
    let t = t.clamp(0.0, 1.0);
    match id {
        "Slider_SsrIntensity" => tools.ssr.intensity = t * 2.0,
        "Slider_SsrMaxDistance" => tools.ssr.max_distance = 1.0 + t * 255.0,
        "Slider_SsrMaxRoughness" => tools.ssr.max_roughness = 0.05 + t * 0.95,
        "Slider_SsrThickness" => tools.ssr.thickness = 0.02 + t * 4.98,
        "Slider_SsrMaxSteps" => tools.ssr.max_steps = (8.0 + t * 56.0).round() as u32,
        "Slider_VolFogDensity" => tools.volumetric_fog.density = t * 0.5,
        "Slider_VolFogAnisotropy" => tools.volumetric_fog.anisotropy = -0.9 + t * 1.85,
        "Slider_VolFogHeightFalloff" => tools.volumetric_fog.height_falloff = t * 2.0,
        "Slider_VolFogBaseHeight" => tools.volumetric_fog.base_height = -200.0 + t * 400.0,
        "Slider_VolFogMaxDistance" => tools.volumetric_fog.max_distance = 4.0 + t * 508.0,
        "Slider_VolFogSteps" => tools.volumetric_fog.step_count = (8.0 + t * 56.0).round() as u32,
        "Slider_VolFogShadowStrength" => tools.volumetric_fog.shadow_strength = t,
        "Slider_VolFogAmbient" => tools.volumetric_fog.ambient_intensity = t * 2.0,
        _ => return false,
    }
    true
}

pub(crate) fn handle_command(id: &str, tools: &mut ToolWindowState) -> bool {
    match id {
        "LightSsrEnabledToggle" => tools.ssr.enabled = !tools.ssr.enabled,
        "LightVolFogEnabledToggle" => tools.volumetric_fog.enabled = !tools.volumetric_fog.enabled,
        _ => return false,
    }
    true
}

pub(crate) fn sync_to_project_environment(
    settings: &mut ProjectEnvironmentSettings,
    tools: &ToolWindowState,
) {
    let ssr = tools.ssr;
    settings.ssr = ProjectSsrSettings {
        enabled: ssr.enabled,
        intensity: ssr.intensity.clamp(0.0, 2.0),
        max_distance: ssr.max_distance.clamp(1.0, 256.0),
        max_roughness: ssr.max_roughness.clamp(0.05, 1.0),
        thickness: ssr.thickness.clamp(0.02, 5.0),
        max_steps: ssr.max_steps.clamp(8, 64),
    };
    let fog = tools.volumetric_fog;
    settings.volumetric_fog = ProjectVolumetricFogSettings {
        enabled: fog.enabled,
        density: fog.density.clamp(0.0, 0.5),
        anisotropy: fog.anisotropy.clamp(-0.9, 0.95),
        height_falloff: fog.height_falloff.clamp(0.0, 2.0),
        base_height: fog.base_height.clamp(-1000.0, 1000.0),
        max_distance: fog.max_distance.clamp(4.0, 512.0),
        step_count: fog.step_count.clamp(8, 64),
        scatter_color: fog.scatter_color.map(|c| c.clamp(0.0, 1.0)),
        ambient_intensity: fog.ambient_intensity.clamp(0.0, 2.0),
        shadow_strength: fog.shadow_strength.clamp(0.0, 1.0),
    };
}

pub(crate) fn apply_from_project_environment(
    tools: &mut ToolWindowState,
    settings: &ProjectEnvironmentSettings,
) {
    let ssr = settings.ssr;
    tools.ssr = SsrSettings {
        enabled: ssr.enabled,
        intensity: ssr.intensity,
        max_distance: ssr.max_distance,
        max_roughness: ssr.max_roughness,
        thickness: ssr.thickness,
        max_steps: ssr.max_steps,
    };
    let fog = settings.volumetric_fog;
    tools.volumetric_fog = VolumetricFogSettings {
        enabled: fog.enabled,
        density: fog.density,
        anisotropy: fog.anisotropy,
        height_falloff: fog.height_falloff,
        base_height: fog.base_height,
        max_distance: fog.max_distance,
        step_count: fog.step_count,
        scatter_color: fog.scatter_color,
        ambient_intensity: fog.ambient_intensity,
        shadow_strength: fog.shadow_strength,
    };
}
