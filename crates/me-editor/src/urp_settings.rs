//! Unity URP (`UniversalRenderPipelineAsset` + `UniversalRendererData` SSAO + `Volume` Post-FX)
//! UI builders and interactive command/slider handlers for `Project Settings > Quality (URP)`
//! and `Lighting > Post-Processing`.

use crate::insp_widgets::{checkbox_row, component_header, inspector_available_width, property_rows, section_body, slider_row};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::bevy_ecs;
use me_project::quality_settings::{ProjectQualitySettings, QualityPresetDef};
use me_render::{
    AnisotropicMode, AntiAliasingMode, RenderPipelineAsset, ShadowResolution, TonemapMode,
    UpscalingFilter, UrpQualityTier,
};
use me_scene::SceneScriptHost;
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::path::PathBuf;

/// Editor-local editable copy of `ProjectSettings/QualitySettings.ron` scoped to the open project.
#[derive(me_ecs::Resource, Clone, Debug, PartialEq)]
pub struct EditorQualityPresets {
    pub root: PathBuf,
    pub settings: ProjectQualitySettings,
}

pub fn preset_to_pipeline(preset: &QualityPresetDef) -> RenderPipelineAsset {
    SceneScriptHost::pipeline_from_quality_preset(preset)
}

pub fn pipeline_to_preset(pipeline: &RenderPipelineAsset, existing: &QualityPresetDef) -> QualityPresetDef {
    SceneScriptHost::quality_preset_from_pipeline(pipeline, existing)
}

pub(crate) fn load_editor_presets(app: &App, state: &EditorState) -> ProjectQualitySettings {
    if let Some(cached) = app.world.get_resource::<EditorQualityPresets>()
        && cached.root == state.project_root
    {
        return cached.settings.clone();
    }
    ProjectQualitySettings::load(&state.project_root).unwrap_or_default()
}

fn ensure_editor_presets(app: &mut App, state: &EditorState) -> ProjectQualitySettings {
    let settings = load_editor_presets(app, state);
    app.world.insert_resource(EditorQualityPresets {
        root: state.project_root.clone(),
        settings: settings.clone(),
    });
    settings
}

fn build_project_quality_presets(tree: &mut UiTree, pane: UiNodeId, app: &App, state: &EditorState) {
    let presets = load_editor_presets(app, state);
    let width = inspector_available_width(tree, pane);
    let heading = kit::text(tree, "UrpPresets::heading", "Project Quality Presets", 12.0, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(pane, heading);

    let mut row = kit::row(tree, "UrpPresetRow", 24.0, 5.0, [0.0, 0.0]);
    let mut used = 0.0;
    for (index, preset) in presets.presets.iter().enumerate() {
        let active = index == presets.active_level;
        let btn_w = kit::text_btn_width(&preset.name, false, false);
        if index > 0 && used + btn_w > width {
            tree.add_child(pane, row);
            row = kit::row(tree, format!("UrpPresetRow::more{index}"), 24.0, 5.0, [0.0, 0.0]);
            used = 0.0;
        }
        used += btn_w + 5.0;
        let id = format!("UrpQualityPreset_{index}");
        let btn = kit::text_btn(tree, state, &id, None, &preset.name, false, 22.0, true, active, if active { pk::PINK } else { pk::TEXT });
        tree.add_child(row, btn);
    }
    tree.add_child(pane, row);

    let actions = kit::row(tree, "UrpQualityActions", 24.0, 5.0, [0.0, 0.0]);
    for (id, label) in [
        ("UrpQualityApplyBtn", "Apply Current"),
        ("UrpQualitySaveBtn", "Save Presets"),
        ("UrpQualityResetBtn", "Reset Defaults"),
    ] {
        let btn = kit::text_btn(tree, state, id, None, label, false, 22.0, true, false, pk::TEXT);
        tree.add_child(actions, btn);
    }
    tree.add_child(pane, actions);
    let divider = kit::hline(tree, "UrpPresets::line");
    tree.add_child(pane, divider);
}

fn pill_row<const N: usize>(
    tree: &mut UiTree,
    parent: UiNodeId,
    state: &EditorState,
    row_id: &str,
    label: &str,
    options: [(&str, &str, bool); N],
) {
    let quality = tree.get(parent).is_some_and(|node| node.name == "SettingsQualityContent");
    let width = if quality { inspector_available_width(tree, parent) } else { f32::INFINITY };
    let mut row = kit::row(tree, row_id, 24.0, 5.0, [0.0, 0.0]);
    let mut used = 0.0;
    if !label.is_empty() {
        let caption = if quality { crate::inspector_style::label_width(width) } else { 108.0 };
        let buttons: f32 = options.iter().map(|(_, text, _)| kit::text_btn_width(text, false, false) + 5.0).sum();
        let stack = quality && (caption + buttons > width || kit::measure(label, 11.5, FontKind::Sans) > caption);
        let lbl = kit::text(tree, format!("{row_id}::lbl"), label, 11.5, pk::TEXT, FontKind::Sans, (!stack).then_some(caption));
        tree.add_child(if stack { parent } else { row }, lbl);
        if !stack { used = caption + 5.0; }
    }
    for (index, (id, text, active)) in options.into_iter().enumerate() {
        let button = kit::text_btn_width(text, false, false);
        if index > 0 && used + button > width {
            tree.add_child(parent, row);
            row = kit::row(tree, format!("{row_id}::more{index}"), 24.0, 5.0, [0.0, 0.0]);
            used = 0.0;
        }
        used += button + 5.0;
        let b = kit::text_btn(
            tree,
            state,
            id,
            None,
            text,
            false,
            22.0,
            true,
            active,
            if active { pk::PINK } else { pk::TEXT },
        );
        tree.add_child(row, b);
    }
    tree.add_child(parent, row);
}

pub(crate) fn scroll_quality(state: &mut EditorState, tree: &UiTree, [x, y]: [f32; 2], lines: f32) -> bool {
    use crate::{state::{ActiveModal, SettingsCategory}, workspace::find_rect};
    if state.active_modal != ActiveModal::ProjectSettings || state.settings_category != SettingsCategory::QualityUrp { return false; }
    if let (Some(pane), Some(content)) = (find_rect(tree, "SettingsPane"), find_rect(tree, "SettingsQualityContent"))
        && pane.contains(x, y) && lines.is_finite() {
        let scroll = &state.preview_lighting.quality_scroll;
        scroll.set((scroll.get() - lines * 32.0).clamp(0.0, (content.height + 24.0 - pane.height).max(0.0)));
    }
    true
}

pub(crate) fn finalize_quality(tree: &mut UiTree, state: &EditorState) -> bool {
    use crate::state::{ActiveModal, SettingsCategory};
    if state.active_modal != ActiveModal::ProjectSettings || state.settings_category != SettingsCategory::QualityUrp { return false; }
    let Some((pane, rect)) = tree.iter().find(|(_, n)| n.name == "SettingsPane").map(|(id, n)| (id, n.computed_rect)) else { return false; };
    let Some((content, height, style)) = tree.iter().find(|(_, n)| n.name == "SettingsQualityContent").map(|(id, n)| (id, n.computed_rect.height + 24.0, n.style)) else { return false; };
    let max = (height - rect.height).max(0.0);
    let offset = &state.preview_lighting.quality_scroll;
    let scroll = offset.get().clamp(0.0, max);
    let changed = offset.replace(scroll) != scroll;
    if changed { tree.set_style(content, UiStyle { absolute_pos: Some([18.0, 12.0 - scroll]), ..style }); }
    if max <= 0.0 { return changed; }
    let track = rect.height - 12.0;
    let thumb = (track * rect.height / height).max(20.0);
    let mark = tree.spawn("SettingsQualityScroll", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([rect.width - 9.0, 6.0 + (track - thumb) * scroll / max]), width: Some(3.0), height: Some(thumb),
        corner_radius: 1.5, fill_color: pk::MUTED, hit_test_transparent: true, ..Default::default()
    });
    tree.add_child(pane, mark);
    true
}

fn shadow_actions(tree: &mut UiTree, pane: UiNodeId, app: &App, state: &EditorState) {
    let (status, save, reload) = crate::preview_lighting::project_shadow_status(state, app);
    let width = inspector_available_width(tree, pane);
    let row = kit::row(tree, "UrpRow_ShadowActions", 24.0, 6.0, [0.0, 0.0]);
    let label = kit::text(tree, "UrpShadowStatus", status, 11.5, pk::MUTED, FontKind::Sans, None);
    let compact = width < 365.0;
    if compact { tree.add_child(pane, label); }
    else { tree.add_child(row, label); }
    let space = kit::spacer(tree, "UrpShadowActions::space");
    tree.add_child(row, space);
    for (id, text, enabled) in [
        ("ReloadProjectShadows", "Reload", reload),
        ("SaveProjectShadows", if width < 200.0 { "Save" } else { "Save to Project" }, save),
    ] {
        let button = kit::text_btn(tree, state, id, None, text, false, 22.0, true, false, if enabled { pk::TEXT } else { pk::MUTED });
        if !enabled { tree.get_mut(button).unwrap().style.hit_test_transparent = true; }
        tree.add_child(row, button);
    }
    tree.add_child(pane, row);
}

/// Build the `Edit > Project Settings > Quality (URP)` inspector pane modeled after Unity URP.
pub fn build_urp_project_settings(tree: &mut UiTree, pane: UiNodeId, app: &App, state: &EditorState) {
    let urp = app
        .world
        .get_resource::<RenderPipelineAsset>()
        .copied()
        .unwrap_or_default();

    let hdr = kit::text(
        tree,
        "SetUrp::hdr",
        "Render Quality (URP Preview)",
        13.0,
        pk::HI,
        FontKind::SansSemibold,
        None,
    );
    tree.add_child(pane, hdr);
    crate::preview_lighting::build_controls(tree, pane, state);
    build_project_quality_presets(tree, pane, app, state);

    pill_row(
        tree,
        pane,
        state,
        "UrpRow_Tier",
        "Quality Tier",
        [
            ("UrpTier_Low", "Low", urp.quality_tier == UrpQualityTier::Performant),
            ("UrpTier_Med", "Medium", urp.quality_tier == UrpQualityTier::Balanced),
            ("UrpTier_High", "High", urp.quality_tier == UrpQualityTier::HighFidelity),
            ("UrpTier_Ultra", "Ultra 4K", urp.quality_tier == UrpQualityTier::Ultra),
        ],
    );

    slider_row(tree, pane, "Slider_UrpRenderScale", "Render Scale", urp.render_scale, 0.5, 2.0);

    pill_row(
        tree,
        pane,
        state,
        "UrpRow_Upscale",
        "Upscaling & AA",
        [
            ("UrpUpscale_Linear", "Linear", urp.upscaling_filter == UpscalingFilter::Bilinear),
            ("UrpUpscale_Cas", "FidelityFX CAS", urp.upscaling_filter == UpscalingFilter::FidelityFxCas),
            ("UrpAa_Toggle", match urp.anti_aliasing {
                AntiAliasingMode::Disabled => "AA: OFF",
                AntiAliasingMode::FxaaQuality => "AA: FXAA",
                AntiAliasingMode::Msaa4x => "AA: MSAA 4x",
                AntiAliasingMode::Taa => "AA: TAA",
            }, urp.anti_aliasing != AntiAliasingMode::Disabled),
        ],
    );

    slider_row(tree, pane, "Slider_UrpCasSharp", "CAS Sharpness", urp.cas_sharpness, 0.0, 1.0);
    slider_row(tree, pane, "Slider_UrpTaaHistory", "TAA History", urp.taa_history_weight, 0.0, 0.98);
    slider_row(tree, pane, "Slider_UrpMipBias", "Mip LOD Bias", urp.texture_mip_bias, -1.0, 0.5);

    let line = kit::hline(tree, "UrpShadows::line");
    tree.add_child(pane, line);
    let title = kit::text(tree, "UrpShadows::heading", "Main Light Shadows", 12.0, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(pane, title);
    pill_row(
        tree,
        pane,
        state,
        "UrpRow_ShadowRes",
        "Resolution",
        [
            ("UrpShadow_1024", "1024", urp.main_light_shadow_resolution == ShadowResolution::Res1024),
            ("UrpShadow_2048", "2048", urp.main_light_shadow_resolution == ShadowResolution::Res2048),
            ("UrpShadow_4096", "4096", urp.main_light_shadow_resolution == ShadowResolution::Res4096),
            ("UrpSoftShadowsBtn", "Soft Shadows", urp.soft_shadows),
        ],
    );
    slider_row(tree, pane, "Slider_UrpShadowSoftness", "Softness", urp.shadow_softness, 0.2, 2.0);
    shadow_actions(tree, pane, app, state);
    let line = kit::hline(tree, "UrpScenePreview::line");
    tree.add_child(pane, line);

    let preview_distance = crate::preview_lighting::shadow_distance_override(state);
    let shadow_distance = preview_distance
        .or_else(|| crate::viewport_scene::authored_shadow_distance(app))
        .unwrap_or(urp.shadow_distance);
    slider_row(tree, pane, "Slider_UrpShadowDist", "Shadow Dist (m)", shadow_distance, 0.0, crate::preview_lighting::MAX_SHADOW_DISTANCE);
    if preview_distance.is_some() {
        let clear = kit::text_btn(tree, state, "UseSceneShadowDistance", Some(ic::ROTATE_CCW), "Use Scene Shadow Distance", false, 22.0, true, false, pk::TEXT);
        tree.add_child(pane, clear);
    }

    pill_row(tree, pane, state, "UrpRow_Flags", "Preview", [
        ("UrpLocalShadowsBtn", "8-Light Shadows", urp.additional_light_shadows),
        ("UrpSsaoFullBtn", "Full-Res SSAO", urp.ssao_full_resolution),
        ("UrpOcclusionCullingBtn", "Occlusion Culling", urp.occlusion_culling),
        ("UrpClusteredLighting_Toggle", if urp.clustered_lighting { "Clustered Lights: ON" } else { "Clustered Lights: OFF" }, urp.clustered_lighting),
    ]);

    pill_row(
        tree,
        pane,
        state,
        "UrpRow_Aniso",
        "Anisotropic Filter",
        [
            ("UrpAniso_Off", "Off", urp.anisotropic_filtering == AnisotropicMode::Disabled),
            ("UrpAniso_8x", "8x", urp.anisotropic_filtering == AnisotropicMode::PerTexture8x),
            ("UrpAniso_16x", "16x", urp.anisotropic_filtering == AnisotropicMode::Forced16x),
        ],
    );

    let summary = format!("Material texture cap on scene import: {} px", urp.max_texture_size);
    let info = kit::text(tree, "SetUrp::info", &summary, 11.0, pk::MUTED, FontKind::Sans, None);
    tree.add_child(pane, info);
}

/// Build the Unity URP Post-Processing Volume & Renderer Feature controls inside `Lighting > Post-FX`.
pub fn build_urp_lighting_postfx_sections(tree: &mut UiTree, body: UiNodeId, app: &App, state: &EditorState) {
    let urp = app
        .world
        .get_resource::<RenderPipelineAsset>()
        .copied()
        .unwrap_or_default();

    let open_tm = !state.tools.light_folded.contains("PostSec_Ibl");
    component_header(tree, state, body, "PostSec_Ibl", Some((ic::GLOBE, pk::INFO)), "HDR Background & Post FX", open_tm, None);
    if open_tm {
        let sec = section_body(tree, "PostIblBody");
        let narrow = inspector_available_width(tree, body) < 360.0;
        let environment = crate::preview_lighting::viewport_environment(state);
        checkbox_row(tree, sec, "PreviewToneMappingToggle", if environment.tone_mapping { "Tone Mapping" } else { "Tone Mapping (Off)" }, environment.tone_mapping);
        if environment.tone_mapping {
            let options = [
                ("UrpTm_Neutral", "Neutral", urp.tonemap_mode == TonemapMode::Neutral),
                ("UrpTm_AgxBase", "AgX Base", urp.tonemap_mode == TonemapMode::AgxBase),
                ("UrpTm_AgxPunchy", "AgX Punchy", urp.tonemap_mode == TonemapMode::AgxPunchy),
                ("UrpTm_Aces", "ACES Filmic", urp.tonemap_mode == TonemapMode::AcesFilmic),
            ];
            if narrow {
                pill_row(tree, sec, state, "UrpPost_Tonemap", "", [options[0], options[1]]);
                pill_row(tree, sec, state, "UrpPost_TonemapMore", "", [options[2], options[3]]);
            } else {
                pill_row(tree, sec, state, "UrpPost_Tonemap", "", options);
            }
        }
        checkbox_row(tree, sec, "PreviewBackgroundToggle", "HDR Background", environment.background_enabled);
        if let Some(gain) = crate::preview_lighting::background_intensity_override(state) {
            slider_row(tree, sec, "Slider_BackgroundGain", "Background Gain", gain, 0.0, crate::preview_lighting::MAX_BACKGROUND_INTENSITY);
            let restore = kit::text_btn(tree, state, "UseSceneBackgroundGain", None, "Use Scene Gain", false, 22.0, true, false, pk::TEXT);
            tree.add_child(sec, restore);
        } else {
            let gain = format!("{} {:.2}", if environment.background_intensity.is_some() { "Scene" } else { "IBL" }, environment.sky_gain());
            let (_, row) = property_rows(tree, sec, "PostBackgroundGain", "Background Gain", 155.0, 5.0);
            let readout = kit::text_grow(tree, "PostBackgroundGainValue", &gain, 11.5, pk::MUTED, FontKind::Sans);
            tree.add_child(row, readout);
            let customize = kit::text_btn(tree, state, "CustomizeBackgroundGain", None, "Customize", false, 22.0, true, false, pk::TEXT);
            tree.add_child(row, customize);
        }
        slider_row(tree, sec, "Slider_IblIntensity", "IBL Reflections", state.tools.ibl_intensity, 0.0, 2.5);
        slider_row(tree, sec, "Slider_ExposureEv", "Exposure (EV)", state.tools.exposure_ev, -3.0, 3.0);
        slider_row(tree, sec, "Slider_UrpRenderScale", "Render Scale", urp.render_scale, 0.5, 2.0);
        if narrow {
            let label = kit::text(tree, "UrpPost_Upscale::lbl", "Upscaling", 11.5, pk::TEXT, FontKind::Sans, None);
            tree.add_child(sec, label);
        }
        pill_row(tree, sec, state, "UrpPost_Upscale", if narrow { "" } else { "Upscaling" }, [
            ("UrpUpscale_Linear", "Linear", urp.upscaling_filter == UpscalingFilter::Bilinear),
            ("UrpUpscale_Cas", "FidelityFX CAS", urp.upscaling_filter == UpscalingFilter::FidelityFxCas),
        ]);
        slider_row(tree, sec, "Slider_UrpCasSharp", "CAS Sharpness", urp.cas_sharpness, 0.0, 1.0);
        tree.add_child(body, sec);
    }

    let open_blm = !state.tools.light_folded.contains("PostSec_Bloom");
    component_header(tree, state, body, "PostSec_Bloom", Some((ic::SPARKLES, pk::PINK)), "Bloom (URP Dual-Kawase HDR)", open_blm, None);
    if open_blm {
        let blm = section_body(tree, "PostBloomBody");
        checkbox_row(tree, blm, "LightBloomToggle", "Bloom Enabled", state.tools.bloom_enabled);
        slider_row(tree, blm, "Slider_BloomIntensity", "Intensity", state.tools.bloom_intensity, 0.0, 1.5);
        slider_row(tree, blm, "Slider_BloomThreshold", "HDR Threshold", state.tools.bloom_threshold, 0.4, 3.0);
        tree.add_child(body, blm);
    }

    let open_ao = !state.tools.light_folded.contains("PostSec_Ssao");
    component_header(tree, state, body, "PostSec_Ssao", Some((ic::LAYERS, pk::OK)), "Screen Space Ambient Occlusion (URP)", open_ao, None);
    if open_ao {
        let ao = section_body(tree, "PostSsaoBody");
        checkbox_row(tree, ao, "LightSsaoToggle", "SSAO Enabled", state.tools.ssao_enabled);
        checkbox_row(tree, ao, "UrpSsaoFullBtn", "Full Resolution", urp.ssao_full_resolution);
        slider_row(tree, ao, "Slider_SsaoRadius", "Radius (m)", state.tools.ssao_radius, 0.05, 1.2);
        slider_row(tree, ao, "Slider_UrpSsaoIntensity", "Intensity", urp.ssao_intensity, 0.0, 1.5);
        slider_row(tree, ao, "Slider_UrpSsaoDirect", "Direct Strength", urp.ssao_direct_lighting_strength, 0.0, 1.0);
        let rst = kit::text_btn(tree, state, "ResetPostFxBtn", Some(ic::ROTATE_CCW), "Reset Post FX Preview", false, 24.0, true, false, pk::TEXT);
        tree.add_child(ao, rst);
        tree.add_child(body, ao);
    }

    let open_dof = !state.tools.light_folded.contains("PostSec_Dof");
    component_header(tree, state, body, "PostSec_Dof", Some((ic::SPARKLES, pk::ACCENT)), "Depth of Field", open_dof, None);
    if open_dof {
        let dof = section_body(tree, "PostDofBody");
        checkbox_row(tree, dof, "LightDofToggle", "DOF Enabled", state.tools.dof.enabled);
        slider_row(tree, dof, "Slider_DofFocus", "Focus Distance (m)", state.tools.dof.focus_distance, 0.5, 50.0);
        slider_row(tree, dof, "Slider_DofAperture", "Aperture (f-stop)", state.tools.dof.aperture, 1.0, 22.0);
        slider_row(tree, dof, "Slider_DofMaxBlur", "Max Blur (px)", state.tools.dof.max_blur, 0.0, 24.0);
        tree.add_child(body, dof);
    }

    let open_mb = !state.tools.light_folded.contains("PostSec_MotionBlur");
    component_header(tree, state, body, "PostSec_MotionBlur", Some((ic::SPARKLES, pk::WARN)), "Motion Blur (Camera)", open_mb, None);
    if open_mb {
        let mb = section_body(tree, "PostMotionBlurBody");
        checkbox_row(tree, mb, "LightMotionBlurToggle", "Motion Blur Enabled", state.tools.motion_blur.enabled);
        slider_row(tree, mb, "Slider_MotionBlurIntensity", "Intensity", state.tools.motion_blur.intensity, 0.0, 2.0);
        slider_row(tree, mb, "Slider_MotionBlurSamples", "Samples", state.tools.motion_blur.sample_count as f32, 2.0, 16.0);
        tree.add_child(body, mb);
    }
}

pub fn apply_urp_slider(id: &str, t: f32, app: &mut App) -> bool {
    let Some(mut urp) = app.world.get_resource_mut::<RenderPipelineAsset>() else {
        return false;
    };
    match id {
        "Slider_UrpRenderScale" => urp.render_scale = (0.5 + t * 1.5).clamp(0.5, 2.0),
        "Slider_UrpCasSharp" => urp.cas_sharpness = t,
        "Slider_UrpTaaHistory" => urp.taa_history_weight = (t * 0.98).clamp(0.0, 0.98),
        "Slider_UrpMipBias" => urp.texture_mip_bias = -1.0 + t * 1.5,
        "Slider_UrpSsaoIntensity" => urp.ssao_intensity = t * 1.5,
        "Slider_UrpSsaoDirect" => urp.ssao_direct_lighting_strength = t.clamp(0.0, 1.0),
        _ => return false,
    }
    true
}

pub fn handle_urp_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == "SettingsCat_Quality" || name == "SetCat_Quality" {
        state.preview_lighting.quality_scroll.set(0.0);
        state.settings_category = crate::state::SettingsCategory::QualityUrp;
        return true;
    }
    if let Some(index) = name.strip_prefix("UrpQualityPreset_").and_then(|s| s.parse::<usize>().ok()) {
        let mut settings = ensure_editor_presets(app, state);
        if !settings.set_active_level(index) {
            return true;
        }
        let preset = settings.active_preset().clone();
        let pipeline = preset_to_pipeline(&preset);
        app.world.insert_resource(EditorQualityPresets { root: state.project_root.clone(), settings });
        crate::preview_lighting::set_pipeline(state, app, pipeline, true);
        crate::preview_lighting::change(state, app, |state, _| {
            state.tools.ssao_enabled = preset.ssao_enabled;
            state.tools.bloom_enabled = preset.bloom_enabled;
        });
        state.status_message = format!("Quality preset: {}", preset.name);
        return true;
    }
    match name {
        "UrpQualityApplyBtn" => {
            let mut settings = ensure_editor_presets(app, state);
            if let Some(urp) = app.world.get_resource::<RenderPipelineAsset>().copied() {
                let mut updated = pipeline_to_preset(&urp, settings.active_preset());
                updated.ssao_enabled = state.tools.ssao_enabled;
                updated.bloom_enabled = state.tools.bloom_enabled;
                state.status_message = format!("Updated quality preset: {}", updated.name);
                *settings.active_preset_mut() = updated;
                app.world.insert_resource(EditorQualityPresets { root: state.project_root.clone(), settings });
            }
            return true;
        }
        "UrpQualitySaveBtn" => {
            let settings = ensure_editor_presets(app, state);
            match settings.save(&state.project_root) {
                Ok(()) => state.status_message = "Saved ProjectSettings/QualitySettings.ron".into(),
                Err(error) => {
                    state.status_message = format!("Could not save quality presets: {error}");
                    state.log("WARN", format!("Could not save quality presets: {error}"));
                }
            }
            return true;
        }
        "UrpQualityResetBtn" => {
            let settings = ProjectQualitySettings::default();
            let preset = settings.active_preset().clone();
            let pipeline = preset_to_pipeline(&preset);
            app.world.insert_resource(EditorQualityPresets { root: state.project_root.clone(), settings });
            crate::preview_lighting::set_pipeline(state, app, pipeline, true);
            crate::preview_lighting::change(state, app, |state, _| {
                state.tools.ssao_enabled = preset.ssao_enabled;
                state.tools.bloom_enabled = preset.bloom_enabled;
            });
            state.status_message = "Reset quality presets to defaults".into();
            return true;
        }
        _ => {}
    }
    let Some(mut urp) = app.world.get_resource::<RenderPipelineAsset>().copied() else {
        return false;
    };
    match name {
        "UrpTier_Low" => urp = RenderPipelineAsset::from_tier(UrpQualityTier::Performant),
        "UrpTier_Med" => urp = RenderPipelineAsset::from_tier(UrpQualityTier::Balanced),
        "UrpTier_High" => urp = RenderPipelineAsset::from_tier(UrpQualityTier::HighFidelity),
        "UrpTier_Ultra" => urp = RenderPipelineAsset::from_tier(UrpQualityTier::Ultra),
        "UrpUpscale_Linear" => urp.upscaling_filter = UpscalingFilter::Bilinear,
        "UrpUpscale_Cas" => urp.upscaling_filter = UpscalingFilter::FidelityFxCas,
        "UrpAa_Toggle" => {
            urp.anti_aliasing = match urp.anti_aliasing {
                AntiAliasingMode::Disabled => AntiAliasingMode::FxaaQuality,
                AntiAliasingMode::FxaaQuality => AntiAliasingMode::Msaa4x,
                AntiAliasingMode::Msaa4x => AntiAliasingMode::Taa,
                AntiAliasingMode::Taa => AntiAliasingMode::Disabled,
            };
        }
        "UrpClusteredLighting_Toggle" => urp.clustered_lighting = !urp.clustered_lighting,
        "UrpShadow_1024" => urp.main_light_shadow_resolution = ShadowResolution::Res1024,
        "UrpShadow_2048" => urp.main_light_shadow_resolution = ShadowResolution::Res2048,
        "UrpShadow_4096" => urp.main_light_shadow_resolution = ShadowResolution::Res4096,
        "UrpSoftShadowsBtn" => urp.soft_shadows = !urp.soft_shadows,
        "UrpLocalShadowsBtn" => urp.additional_light_shadows = !urp.additional_light_shadows,
        "UrpSsaoFullBtn" => urp.ssao_full_resolution = !urp.ssao_full_resolution,
        "UrpOcclusionCullingBtn" => urp.occlusion_culling = !urp.occlusion_culling,
        "UrpTm_Neutral" | "UrpTm_AgxBase" | "UrpTm_AgxPunchy" | "UrpTm_Aces"
            if !crate::preview_lighting::viewport_environment(state).tone_mapping => return true,
        "UrpTm_Neutral" => urp.tonemap_mode = TonemapMode::Neutral,
        "UrpTm_AgxBase" => urp.tonemap_mode = TonemapMode::AgxBase,
        "UrpTm_AgxPunchy" => urp.tonemap_mode = TonemapMode::AgxPunchy,
        "UrpTm_Aces" => urp.tonemap_mode = TonemapMode::AcesFilmic,
        "UrpAniso_Off" => urp.anisotropic_filtering = AnisotropicMode::Disabled,
        "UrpAniso_8x" => urp.anisotropic_filtering = AnisotropicMode::PerTexture8x,
        "UrpAniso_16x" => urp.anisotropic_filtering = AnisotropicMode::Forced16x,
        "UrpAniso_Cycle" => {
            urp.anisotropic_filtering = match urp.anisotropic_filtering {
                AnisotropicMode::Disabled => AnisotropicMode::PerTexture8x,
                AnisotropicMode::PerTexture8x => AnisotropicMode::Forced16x,
                AnisotropicMode::Forced16x => AnisotropicMode::Disabled,
            };
        }
        _ => return false,
    }
    crate::preview_lighting::set_pipeline(state, app, urp, name.starts_with("UrpTier_"));
    true
}
