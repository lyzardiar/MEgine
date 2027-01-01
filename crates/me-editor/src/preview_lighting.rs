use std::{collections::VecDeque, io, path::{Path, PathBuf}};
use crate::state::layout_file;

use me_app::App;
use me_render::{RenderPipelineAsset, SceneEnvironment, UrpQualityTier};
use me_ui::{UiNodeId, UiTree};
use serde::{Deserialize, Serialize};

use crate::{kit, state::EditorState, theme_ext::pk};

mod shadows;
pub(crate) use shadows::{bind_project_shadows, project_shadow_status, set_pipeline};

const FILE: &str = "Library/EditorLayouts/render-preview.ron";
const MAX_BYTES: u64 = 16 * 1024;
const HISTORY_LIMIT: usize = 64;
pub(crate) const MAX_SHADOW_DISTANCE: f32 = 160.0;
pub(crate) use me_project::MAX_BACKGROUND_INTENSITY;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
enum PreviewShadowDistance {
    #[default]
    Legacy,
    Scene,
    Override(f32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Snapshot {
    environment_overrides: EnvironmentOverrides,
    #[serde(skip)]
    hdr_override: Option<PathBuf>,
    pipeline: RenderPipelineAsset,
    #[serde(default)]
    shadow_distance: PreviewShadowDistance,
    #[serde(default)]
    main_light_shadows: Option<shadows::ShadowOverrides>,
}

#[derive(Deserialize)]
struct LegacySnapshot {
    environment: SceneEnvironment,
    fog_alpha: f32,
    pipeline: RenderPipelineAsset,
    #[serde(default = "legacy_environment_override")]
    environment_override: bool,
    #[serde(default)]
    shadow_distance: PreviewShadowDistance,
}

fn legacy_environment_override() -> bool { true }

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct EnvironmentOverrides {
    #[serde(skip_serializing_if = "Option::is_none")]
    background_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    background_intensity: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tone_mapping: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ambient_intensity: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ibl_intensity: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fog_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fog_color: Option<[f32; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fog_density: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    exposure_ev: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bloom_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bloom_intensity: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bloom_threshold: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ssao_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ssao_radius: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dof: Option<me_render::DofSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    motion_blur: Option<me_render::MotionBlurSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    color_grading: Option<me_render::ColorGradingSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    vignette: Option<me_render::VignetteSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    procedural_sky: Option<me_render::ProceduralSkySettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    foliage_wind: Option<me_render::FoliageWindSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ssr: Option<me_render::SsrSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    volumetric_fog: Option<me_render::VolumetricFogSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    transparency_mode: Option<me_render::TransparencyMode>,
}

impl EnvironmentOverrides {
    fn update(&mut self, before: PreviewEnvironment, after: PreviewEnvironment) {
        record_field(&mut self.ambient_intensity, before.settings.ambient_intensity, after.settings.ambient_intensity);
        record_field(&mut self.ibl_intensity, before.settings.ibl_intensity, after.settings.ibl_intensity);
        record_field(&mut self.fog_enabled, before.settings.fog_enabled, after.settings.fog_enabled);
        record_field(&mut self.fog_color, before.fog_rgba(), after.fog_rgba());
        record_field(&mut self.fog_density, before.settings.fog_density, after.settings.fog_density);
        record_field(&mut self.exposure_ev, before.settings.exposure_ev, after.settings.exposure_ev);
        record_field(&mut self.bloom_enabled, before.settings.bloom_enabled, after.settings.bloom_enabled);
        record_field(&mut self.bloom_intensity, before.settings.bloom_intensity, after.settings.bloom_intensity);
        record_field(&mut self.bloom_threshold, before.settings.bloom_threshold, after.settings.bloom_threshold);
        record_field(&mut self.ssao_enabled, before.settings.ssao_enabled, after.settings.ssao_enabled);
        record_field(&mut self.ssao_radius, before.settings.ssao_radius, after.settings.ssao_radius);
        record_field(&mut self.dof, before.settings.dof, after.settings.dof);
        record_field(&mut self.motion_blur, before.settings.motion_blur, after.settings.motion_blur);
        record_field(&mut self.color_grading, before.settings.color_grading, after.settings.color_grading);
        record_field(&mut self.vignette, before.settings.vignette, after.settings.vignette);
        record_field(&mut self.procedural_sky, before.settings.procedural_sky, after.settings.procedural_sky);
        record_field(&mut self.foliage_wind, before.settings.foliage_wind, after.settings.foliage_wind);
        record_field(&mut self.ssr, before.settings.ssr, after.settings.ssr);
        record_field(&mut self.volumetric_fog, before.settings.volumetric_fog, after.settings.volumetric_fog);
        record_field(&mut self.transparency_mode, before.settings.transparency_mode, after.settings.transparency_mode);
    }

    fn apply(self, scene: PreviewEnvironment) -> PreviewEnvironment {
        let [r, g, b, fog_alpha] = self.fog_color.unwrap_or_else(|| scene.fog_rgba());
        let settings = SceneEnvironment {
            ambient_intensity: self.ambient_intensity.unwrap_or(scene.settings.ambient_intensity),
            ibl_intensity: self.ibl_intensity.unwrap_or(scene.settings.ibl_intensity),
            fog_enabled: self.fog_enabled.unwrap_or(scene.settings.fog_enabled),
            fog_color: [r, g, b],
            fog_density: self.fog_density.unwrap_or(scene.settings.fog_density),
            exposure_ev: self.exposure_ev.unwrap_or(scene.settings.exposure_ev),
            bloom_enabled: self.bloom_enabled.unwrap_or(scene.settings.bloom_enabled),
            bloom_intensity: self.bloom_intensity.unwrap_or(scene.settings.bloom_intensity),
            bloom_threshold: self.bloom_threshold.unwrap_or(scene.settings.bloom_threshold),
            ssao_enabled: self.ssao_enabled.unwrap_or(scene.settings.ssao_enabled),
            ssao_radius: self.ssao_radius.unwrap_or(scene.settings.ssao_radius),
            dof: self.dof.unwrap_or(scene.settings.dof),
            motion_blur: self.motion_blur.unwrap_or(scene.settings.motion_blur),
            color_grading: self.color_grading.unwrap_or(scene.settings.color_grading),
            vignette: self.vignette.unwrap_or(scene.settings.vignette),
            procedural_sky: self.procedural_sky.unwrap_or(scene.settings.procedural_sky),
            foliage_wind: self.foliage_wind.unwrap_or(scene.settings.foliage_wind),
            ssr: self.ssr.unwrap_or(scene.settings.ssr),
            volumetric_fog: self.volumetric_fog.unwrap_or(scene.settings.volumetric_fog),
            transparency_mode: self.transparency_mode.unwrap_or(scene.settings.transparency_mode),
            ..scene.settings
        };
        PreviewEnvironment { settings, fog_alpha }
    }

    fn from_legacy(settings: SceneEnvironment, fog_alpha: f32) -> Self {
        Self {
            ambient_intensity: Some(settings.ambient_intensity),
            ibl_intensity: Some(settings.ibl_intensity),
            fog_enabled: Some(settings.fog_enabled),
            fog_color: Some(PreviewEnvironment { settings, fog_alpha }.fog_rgba()),
            fog_density: Some(settings.fog_density),
            exposure_ev: Some(settings.exposure_ev),
            bloom_enabled: Some(settings.bloom_enabled),
            bloom_intensity: Some(settings.bloom_intensity),
            bloom_threshold: Some(settings.bloom_threshold),
            ssao_enabled: Some(settings.ssao_enabled),
            ssao_radius: Some(settings.ssao_radius),
            ..Default::default()
        }
    }

    fn without_post_fx(self) -> Self {
        Self {
            ambient_intensity: self.ambient_intensity,
            fog_enabled: self.fog_enabled,
            fog_color: self.fog_color,
            fog_density: self.fog_density,
            procedural_sky: self.procedural_sky,
            foliage_wind: self.foliage_wind,
            ssr: self.ssr,
            volumetric_fog: self.volumetric_fog,
            transparency_mode: self.transparency_mode,
            ..Default::default()
        }
    }

    fn is_valid(self) -> bool {
        [
            (self.background_intensity, 0.0, MAX_BACKGROUND_INTENSITY),
            (self.ambient_intensity, 0.0, 8.0),
            (self.ibl_intensity, 0.0, 8.0),
            (self.fog_density, 0.0, 1.0),
            (self.exposure_ev, -12.0, 12.0),
            (self.bloom_intensity, 0.0, 8.0),
            (self.bloom_threshold, 0.0, 16.0),
            (self.ssao_radius, 0.0, 8.0),
        ].into_iter().all(|(value, min, max)| value.is_none_or(|value| (min..=max).contains(&value)))
            && self.dof.is_none_or(|d| d.is_valid())
            && self.motion_blur.is_none_or(|m| m.is_valid())
            && self.color_grading.is_none_or(|c| c.is_valid())
            && self.vignette.is_none_or(|v| v.is_valid())
            && self.fog_color.is_none_or(|rgba| rgba.into_iter().all(|c| (0.0..=1.0).contains(&c)))
    }
}

fn record_field<T: PartialEq>(slot: &mut Option<T>, before: T, after: T) {
    if before != after { *slot = Some(after); }
}

#[derive(Clone, Copy, PartialEq)]
struct PreviewEnvironment {
    settings: SceneEnvironment,
    fog_alpha: f32,
}

impl PreviewEnvironment {
    fn capture(state: &EditorState) -> Self {
        let tools = &state.tools;
        let [r, g, b, fog_alpha] = tools.fog_color;
        Self {
            settings: SceneEnvironment {
                ambient_intensity: tools.ambient_intensity,
                ibl_intensity: tools.ibl_intensity,
                fog_enabled: tools.fog_enabled,
                fog_color: [r, g, b],
                fog_density: tools.fog_density,
                exposure_ev: tools.exposure_ev,
                bloom_enabled: tools.bloom_enabled,
                bloom_intensity: tools.bloom_intensity,
                bloom_threshold: tools.bloom_threshold,
                ssao_enabled: tools.ssao_enabled,
                ssao_radius: tools.ssao_radius,
                dof: tools.dof,
                motion_blur: tools.motion_blur,
                color_grading: tools.color_grading,
                vignette: tools.vignette,
                procedural_sky: tools.procedural_sky,
                foliage_wind: tools.foliage_wind,
                ssr: tools.ssr,
                volumetric_fog: tools.volumetric_fog,
                transparency_mode: tools.transparency_mode,
                ..state.preview_lighting.scene_environment.map_or_else(SceneEnvironment::default, |scene| scene.settings)
            },
            fog_alpha,
        }
    }

    fn fog_rgba(self) -> [f32; 4] {
        let [r, g, b] = self.settings.fog_color;
        [r, g, b, self.fog_alpha]
    }

    fn install(self, state: &mut EditorState) {
        let env = self.settings;
        let tools = &mut state.tools;
        tools.ambient_intensity = env.ambient_intensity;
        tools.ibl_intensity = env.ibl_intensity;
        tools.fog_enabled = env.fog_enabled;
        tools.fog_color = self.fog_rgba();
        tools.fog_density = env.fog_density;
        tools.exposure_ev = env.exposure_ev;
        tools.bloom_enabled = env.bloom_enabled;
        tools.bloom_intensity = env.bloom_intensity;
        tools.bloom_threshold = env.bloom_threshold;
        tools.ssao_enabled = env.ssao_enabled;
        tools.ssao_radius = env.ssao_radius;
        tools.dof = env.dof;
        tools.motion_blur = env.motion_blur;
        tools.color_grading = env.color_grading;
        tools.vignette = env.vignette;
        tools.procedural_sky = env.procedural_sky;
        tools.foliage_wind = env.foliage_wind;
        tools.ssr = env.ssr;
        tools.volumetric_fog = env.volumetric_fog;
        tools.transparency_mode = env.transparency_mode;
    }
}

impl Snapshot {
    fn capture(state: &EditorState, app: &App) -> Self {
        let mut pipeline = app.world.get_resource::<RenderPipelineAsset>().copied().unwrap_or_default();
        shadows::apply(&mut pipeline, None, Default::default());
        Self {
            environment_overrides: state.preview_lighting.environment_overrides,
            hdr_override: state.preview_lighting.hdr_override.clone(),
            pipeline,
            shadow_distance: shadow_distance_override(state).map_or(PreviewShadowDistance::Scene, PreviewShadowDistance::Override),
            main_light_shadows: Some(state.preview_lighting.shadow_overrides),
        }
    }

    fn from_legacy(legacy: LegacySnapshot) -> Self {
        // Older layouts applied all saved environment values together.
        let environment_overrides = if legacy.environment_override {
            EnvironmentOverrides::from_legacy(legacy.environment, legacy.fog_alpha)
        } else {
            EnvironmentOverrides::default()
        };
        Self { environment_overrides, hdr_override: None, pipeline: legacy.pipeline, shadow_distance: legacy.shadow_distance, main_light_shadows: None }
    }

    fn migrate_shadows(&mut self) {
        if self.main_light_shadows.is_none() {
            self.main_light_shadows = Some(shadows::ShadowOverrides::from_legacy(self.pipeline));
            shadows::apply(&mut self.pipeline, None, Default::default());
        }
    }

    fn install(&self, state: &mut EditorState, app: &mut App) {
        state.preview_lighting.environment_overrides = self.environment_overrides;
        install_environment(state);
        if state.preview_lighting.hdr_override != self.hdr_override {
            state.preview_lighting.hdr_override.clone_from(&self.hdr_override);
            state.environment_hdr_pending = true;
        }
        let mut pipeline = self.pipeline;
        state.preview_lighting.shadow_distance_override = match self.shadow_distance {
            PreviewShadowDistance::Legacy => {
                // Older layouts lack an override flag. A preset from either version follows the scene distance.
                let saved_distance = pipeline.shadow_distance;
                // The original preview files predate the revised URP tier distances.
                let old_preset = match pipeline.quality_tier {
                    UrpQualityTier::Performant => 45.0,
                    UrpQualityTier::Balanced => 42.0,
                    UrpQualityTier::HighFidelity => 38.0,
                    UrpQualityTier::Ultra => 36.0,
                };
                pipeline.shadow_distance = RenderPipelineAsset::from_tier(pipeline.quality_tier).shadow_distance;
                (saved_distance != pipeline.shadow_distance && saved_distance != old_preset).then_some(saved_distance)
            }
            PreviewShadowDistance::Scene => None,
            PreviewShadowDistance::Override(distance) => Some(distance),
        };
        state.preview_lighting.shadow_overrides = self.main_light_shadows.unwrap_or_default();
        shadows::apply(&mut pipeline, shadows::project_shadows(state), state.preview_lighting.shadow_overrides);
        app.world.insert_resource(pipeline);
    }

    fn is_valid(&self) -> bool {
        let urp = self.pipeline;
        let valid_fields = [
            (urp.render_scale, 0.5, 2.0),
            (urp.cas_sharpness, 0.0, 1.0),
            (urp.texture_mip_bias, -1.0, 0.5),
            (urp.shadow_distance, 1.0, 128.0),
            (urp.shadow_softness, 0.2, 2.0),
            (urp.ssao_intensity, 0.0, 1.5),
            (urp.ssao_direct_lighting_strength, 0.0, 1.0),
        ];
        valid_fields.into_iter().all(|(value, min, max)| (min..=max).contains(&value))
            && self.environment_overrides.is_valid()
            && self.main_light_shadows.is_none_or(shadows::ShadowOverrides::is_valid)
            && (64..=2048).contains(&urp.max_texture_size)
            && match self.shadow_distance {
                PreviewShadowDistance::Legacy | PreviewShadowDistance::Scene => true,
                PreviewShadowDistance::Override(distance) => (0.0..=MAX_SHADOW_DISTANCE).contains(&distance),
            }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Gesture { Slider, FogColor }

#[derive(Default)]
pub(crate) struct History {
    enabled: bool,
    environment_overrides: EnvironmentOverrides,
    scene_environment: Option<PreviewEnvironment>,
    hdr_override: Option<PathBuf>,
    shadow_distance_override: Option<f32>,
    shadow_overrides: shadows::ShadowOverrides,
    project_shadows: Option<me_project::EnvironmentRevision>,
    project_shadows_reload_needed: bool,
    pub(crate) quality_scroll: std::cell::Cell<f32>,
    pending: Option<(Gesture, Snapshot, PreviewEnvironment)>,
    undo: VecDeque<(Snapshot, Snapshot)>,
    redo: Vec<(Snapshot, Snapshot)>,
}

pub(crate) fn restore(state: &mut EditorState, app: &mut App) {
    state.preview_lighting = History {
        enabled: true,
        scene_environment: Some(PreviewEnvironment::capture(state)),
        ..Default::default()
    };
    let result = (|| -> io::Result<Snapshot> {
        let data = layout_file::read(&state.project_root, FILE, MAX_BYTES)?;
        ron::from_str::<Snapshot>(&data).or_else(|error| {
            ron::from_str::<LegacySnapshot>(&data).map(Snapshot::from_legacy).map_err(|_| error)
        }).map_err(io::Error::other)
    })();
    match result {
        Ok(mut settings) => {
            settings.migrate_shadows();
            if settings.is_valid() { settings.install(state, app); }
            else { state.log("WARN", "Ignored out-of-range render preview settings"); }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => state.log("WARN", format!("Could not restore render preview settings: {error}")),
    }
    bind_project_shadows(state, app);
}

pub(crate) fn scene_environment(state: &EditorState) -> (SceneEnvironment, f32) {
    let scene = state.preview_lighting.scene_environment.unwrap_or_else(|| PreviewEnvironment::capture(state));
    (scene.settings, scene.fog_alpha)
}

pub(crate) fn set_scene_environment(state: &mut EditorState, settings: SceneEnvironment, fog_alpha: f32) {
    state.preview_lighting.scene_environment = Some(PreviewEnvironment { settings, fog_alpha });
    install_environment(state);
}

fn install_environment(state: &mut EditorState) {
    let scene = state.preview_lighting.scene_environment.unwrap_or_else(|| PreviewEnvironment::capture(state));
    state.preview_lighting.scene_environment = Some(scene);
    state.preview_lighting.environment_overrides.apply(scene).install(state);
}

pub(crate) fn shadow_distance_override(state: &EditorState) -> Option<f32> {
    state.preview_lighting.shadow_distance_override
}

pub(crate) fn viewport_environment(state: &EditorState) -> SceneEnvironment {
    let environment = PreviewEnvironment::capture(state).settings;
    let overrides = state.preview_lighting.environment_overrides;
    SceneEnvironment {
        background_enabled: overrides.background_enabled.unwrap_or(environment.background_enabled),
        background_intensity: overrides.background_intensity.or(environment.background_intensity),
        tone_mapping: overrides.tone_mapping.unwrap_or(environment.tone_mapping),
        ..environment
    }
}

pub(crate) fn background_intensity_override(state: &EditorState) -> Option<f32> {
    state.preview_lighting.environment_overrides.background_intensity
}

pub(crate) fn reset_scene_environment(state: &mut EditorState, app: &mut App) {
    if let Some((_, before, _)) = state.preview_lighting.pending.take() {
        before.install(state, app);
    }
    let history = &mut state.preview_lighting;
    history.hdr_override = None;
    for (before, after) in history.undo.iter_mut().chain(history.redo.iter_mut()) {
        before.hdr_override = None;
        after.hdr_override = None;
    }
    history.undo.retain(|(before, after)| before != after);
    history.redo.retain(|(before, after)| before != after);
    state.scene_environment_hdr = Default::default();
    state.environment_hdr_pending = true;
    set_scene_environment(state, SceneEnvironment::default(), 1.0);
}

pub(crate) fn hdr_override(state: &EditorState) -> Option<&Path> {
    state.preview_lighting.hdr_override.as_deref()
}

pub(crate) fn record_hdr_override(state: &mut EditorState, app: &mut App, path: PathBuf) {
    if let Some((_, before, previous)) = state.preview_lighting.pending.take() { record_changes(state, app, before, previous); }
    let before = Snapshot::capture(state, app);
    state.preview_lighting.hdr_override = Some(path);
    state.environment_hdr_pending = false;
    record(state, app, before);
}

pub(crate) fn clear_hdr_override(state: &mut EditorState) {
    let history = &mut state.preview_lighting;
    let Some(path) = history.hdr_override.take() else { return; };
    let clear = |snapshot: &mut Snapshot| {
        if snapshot.hdr_override.as_ref() == Some(&path) { snapshot.hdr_override = None; }
    };
    if let Some((_, before, _)) = &mut history.pending { clear(before); }
    for (before, after) in history.undo.iter_mut().chain(history.redo.iter_mut()) {
        clear(before);
        clear(after);
    }
    history.undo.retain(|(before, after)| before != after);
    history.redo.retain(|(before, after)| before != after);
}

fn save(state: &mut EditorState, before: &Snapshot, settings: &Snapshot) {
    if !state.preview_lighting.enabled || (before.environment_overrides == settings.environment_overrides
        && before.pipeline == settings.pipeline && before.shadow_distance == settings.shadow_distance
        && before.main_light_shadows == settings.main_light_shadows) { return; }
    let result = (|| -> io::Result<()> {
        let text = ron::to_string(settings).map_err(io::Error::other)?;
        layout_file::write(&state.project_root, FILE, &text)
    })();
    if let Err(error) = result {
        state.status_message = "Could not save render preview settings".into();
        state.log("WARN", format!("Could not save render preview settings: {error}"));
    }
}

fn record(state: &mut EditorState, app: &App, before: Snapshot) {
    let after = Snapshot::capture(state, app);
    if before == after { return; }
    save(state, &before, &after);
    let history = &mut state.preview_lighting;
    if history.undo.len() == HISTORY_LIMIT { history.undo.pop_front(); }
    history.undo.push_back((before, after));
    history.redo.clear();
}

fn record_changes(state: &mut EditorState, app: &App, before: Snapshot, previous: PreviewEnvironment) {
    let current = PreviewEnvironment::capture(state);
    state.preview_lighting.environment_overrides.update(previous, current);
    record(state, app, before);
}

pub(crate) fn change(state: &mut EditorState, app: &mut App, apply: impl FnOnce(&mut EditorState, &mut App)) {
    let before = state.preview_lighting.pending.is_none().then(|| (Snapshot::capture(state, app), PreviewEnvironment::capture(state)));
    if let Some((_, previous)) = before.as_ref() { state.preview_lighting.scene_environment.get_or_insert(*previous); }
    apply(state, app);
    if let Some((before, previous)) = before { record_changes(state, app, before, previous); }
}

pub(crate) fn begin(state: &mut EditorState, app: &App, gesture: Gesture) {
    let previous = PreviewEnvironment::capture(state);
    state.preview_lighting.scene_environment.get_or_insert(previous);
    state.preview_lighting.pending = Some((gesture, Snapshot::capture(state, app), previous));
}

pub(crate) fn finish(state: &mut EditorState, app: &mut App, gesture: Gesture, commit: bool) -> bool {
    let Some((_, before, previous)) = state.preview_lighting.pending.take_if(|(kind, _, _)| gesture == *kind) else { return false; };
    if commit { record_changes(state, app, before, previous); }
    else { before.install(state, app); }
    true
}

pub(crate) fn is_slider(id: &str) -> bool {
    matches!(id,
        "Slider_LightAmbient" | "Slider_FogDensity" | "Slider_IblIntensity" | "Slider_ExposureEv" | "Slider_BackgroundGain"
        | "Slider_BloomIntensity" | "Slider_BloomThreshold" | "Slider_SsaoRadius"
        | "Slider_DofFocus" | "Slider_DofAperture" | "Slider_DofMaxBlur"
        | "Slider_MotionBlurIntensity" | "Slider_MotionBlurSamples"
        | "Slider_ColorTemp" | "Slider_ColorTint" | "Slider_ColorContrast" | "Slider_ColorSaturation"
        | "Slider_VignetteIntensity" | "Slider_VignetteSmoothness" | "Slider_VignetteRoundness"
        | "Slider_SkyRayleigh" | "Slider_SkyMie" | "Slider_SkyAnisotropy"
        | "Slider_SkySunSize" | "Slider_SkySunIntensity" | "Slider_SkyExposure"
        | "Slider_SkyZenithR" | "Slider_SkyZenithG" | "Slider_SkyZenithB"
        | "Slider_SkyHorizonR" | "Slider_SkyHorizonG" | "Slider_SkyHorizonB"
        | "Slider_SkyGroundR" | "Slider_SkyGroundG" | "Slider_SkyGroundB"
        | "Slider_WindDirX" | "Slider_WindDirZ" | "Slider_WindSpeed" | "Slider_WindGust" | "Slider_WindTurbulence"
        | "Slider_UrpRenderScale" | "Slider_UrpCasSharp" | "Slider_UrpTaaHistory" | "Slider_UrpMipBias"
        | "Slider_UrpShadowDist" | "Slider_UrpShadowSoftness" | "Slider_UrpSsaoIntensity" | "Slider_UrpSsaoDirect")
        || crate::lighting_panel::wave9::is_slider(id)
}

pub(crate) fn slider(state: &mut EditorState, app: &mut App, id: &str, t: f32) -> bool {
    if !is_slider(id) { return false; }
    if !t.is_finite() { return true; }
    let t = t.clamp(0.0, 1.0);
    if id == "Slider_UrpShadowSoftness" {
        if let Some(mut pipeline) = app.world.get_resource::<RenderPipelineAsset>().copied() {
            pipeline.shadow_softness = (0.2 + t * 1.8).clamp(0.2, 2.0);
            set_pipeline(state, app, pipeline, false);
        }
        return true;
    }
    change(state, app, |state, app| match id {
        "Slider_LightAmbient" => state.tools.ambient_intensity = t * 3.0,
        "Slider_FogDensity" => state.tools.fog_density = t * 0.15,
        "Slider_IblIntensity" => state.tools.ibl_intensity = t * 2.5,
        "Slider_ExposureEv" => state.tools.exposure_ev = -3.0 + t * 6.0,
        "Slider_BackgroundGain" => {
            if let Some(gain) = &mut state.preview_lighting.environment_overrides.background_intensity {
                *gain = t * MAX_BACKGROUND_INTENSITY;
            }
        }
        "Slider_BloomIntensity" => state.tools.bloom_intensity = t * 1.5,
        "Slider_BloomThreshold" => state.tools.bloom_threshold = 0.4 + t * 2.6,
        "Slider_SsaoRadius" => state.tools.ssao_radius = 0.05 + t * 1.15,
        "Slider_DofFocus" => state.tools.dof.focus_distance = 0.5 + t * 49.5,
        "Slider_DofAperture" => state.tools.dof.aperture = 1.0 + t * 21.0,
        "Slider_DofMaxBlur" => state.tools.dof.max_blur = t * 24.0,
        "Slider_MotionBlurIntensity" => state.tools.motion_blur.intensity = t * 2.0,
        "Slider_MotionBlurSamples" => state.tools.motion_blur.sample_count = (2.0 + t * 14.0).round() as u32,
        "Slider_UrpShadowDist" => state.preview_lighting.shadow_distance_override = Some(t * MAX_SHADOW_DISTANCE),
        _ => {
            if !crate::lighting_panel::apply_env_slider(id, t, &mut state.tools)
                && !crate::lighting_panel::postfx_grading::apply_slider_to_tools(id, t, &mut state.tools)
            {
                crate::urp_settings::apply_urp_slider(id, t, app);
            }
        }
    });
    true
}

pub(crate) fn command(state: &mut EditorState, app: &mut App, id: &str) -> bool {
    match id {
        "SaveProjectShadows" => shadows::save_project(state, app),
        "ReloadProjectShadows" => shadows::reload_project(state, app),
        "RenderPreviewUndo" => {
            if let Some(entry) = state.preview_lighting.undo.pop_back() {
                entry.0.install(state, app);
                save(state, &entry.1, &entry.0);
                state.preview_lighting.redo.push(entry);
            }
        }
        "RenderPreviewRedo" => {
            if let Some(entry) = state.preview_lighting.redo.pop() {
                entry.1.install(state, app);
                save(state, &entry.0, &entry.1);
                state.preview_lighting.undo.push_back(entry);
            }
        }
        "UseSceneShadowDistance" => change(state, app, |state, _| state.preview_lighting.shadow_distance_override = None),
        "PreviewBackgroundToggle" => change(state, app, |state, _| {
            state.preview_lighting.environment_overrides.background_enabled = Some(!viewport_environment(state).background_enabled);
        }),
        "PreviewToneMappingToggle" => change(state, app, |state, _| {
            state.preview_lighting.environment_overrides.tone_mapping = Some(!viewport_environment(state).tone_mapping);
        }),
        "CustomizeBackgroundGain" => change(state, app, |state, _| {
            let gain = viewport_environment(state).sky_gain();
            state.preview_lighting.environment_overrides.background_intensity.get_or_insert(gain);
        }),
        "UseSceneBackgroundGain" => change(state, app, |state, _| state.preview_lighting.environment_overrides.background_intensity = None),
        "LightFogToggle" => change(state, app, |state, _| state.tools.fog_enabled = !state.tools.fog_enabled),
        "LightBloomToggle" => change(state, app, |state, _| state.tools.bloom_enabled = !state.tools.bloom_enabled),
        "LightSsaoToggle" => change(state, app, |state, _| state.tools.ssao_enabled = !state.tools.ssao_enabled),
        "LightDofToggle" => change(state, app, |state, _| state.tools.dof.enabled = !state.tools.dof.enabled),
        "LightMotionBlurToggle" => change(state, app, |state, _| state.tools.motion_blur.enabled = !state.tools.motion_blur.enabled),
        "LightColorGradingToggle" | "ResetColorGradingBtn" | "LightVignetteToggle" | "ResetVignetteBtn" => {
            change(state, app, |state, _| {
                crate::lighting_panel::postfx_grading::handle_command_on_tools(id, &mut state.tools);
            });
        }
        "LightSkyEnabledToggle" | "Btn_TransparencySortedAlpha" | "Btn_TransparencyWboit"
            | "LightSsrEnabledToggle" | "LightVolFogEnabledToggle" => {
            change(state, app, |state, _| {
                crate::lighting_panel::handle_env_command(id, &mut state.tools);
            });
        }
        "UseSceneEnvironment" => {
            if state.preview_lighting.pending.is_some() { return true; }
            let before = Snapshot::capture(state, app);
            state.preview_lighting.environment_overrides = EnvironmentOverrides::default();
            install_environment(state);
            if state.preview_lighting.hdr_override.take().is_some() { state.environment_hdr_pending = true; }
            record(state, app, before);
        }
        "ResetPostFxBtn" => {
            if state.preview_lighting.pending.is_some() { return true; }
            let before = Snapshot::capture(state, app);
            let default = RenderPipelineAsset::default();
            if let Some(mut urp) = app.world.get_resource_mut::<RenderPipelineAsset>() {
                urp.tonemap_mode = default.tonemap_mode;
                urp.render_scale = default.render_scale;
                urp.cas_sharpness = default.cas_sharpness;
                urp.upscaling_filter = default.upscaling_filter;
                urp.ssao_full_resolution = default.ssao_full_resolution;
                urp.ssao_intensity = default.ssao_intensity;
                urp.ssao_direct_lighting_strength = default.ssao_direct_lighting_strength;
            }
            state.preview_lighting.environment_overrides = state.preview_lighting.environment_overrides.without_post_fx();
            install_environment(state);
            record(state, app, before);
        }
        _ => return false,
    }
    true
}

pub(crate) fn build_controls(tree: &mut UiTree, parent: UiNodeId, state: &EditorState) {
    let overridden = state.preview_lighting.environment_overrides != EnvironmentOverrides::default() || hdr_override(state).is_some();
    let scope = if overridden { "Editor preview · Environment overridden" } else { "Editor preview · Scene environment" };
    let text = kit::text(tree, "RenderPreviewScope", scope, 11.0, pk::MUTED, me_ui::FontKind::Sans, None);
    tree.add_child(parent, text);
    let row = kit::row(tree, "RenderPreviewHistory", 24.0, 5.0, [0.0, 0.0]);
    for (id, label, enabled) in [
        ("RenderPreviewUndo", "Undo Preview", !state.preview_lighting.undo.is_empty()),
        ("RenderPreviewRedo", "Redo Preview", !state.preview_lighting.redo.is_empty()),
    ] {
        let button = kit::text_btn(tree, state, id, None, label, false, 22.0, true, false, if enabled { pk::TEXT } else { pk::MUTED });
        if !enabled {
            let style = tree.get(button).expect("preview history button").style;
            tree.set_style(button, me_ui::UiStyle { hit_test_transparent: true, ..style });
        }
        tree.add_child(row, button);
    }
    tree.add_child(parent, row);
    if overridden {
        let restore = kit::text_btn(tree, state, "UseSceneEnvironment", None, "Use Scene Environment", false, 22.0, true, false, pk::TEXT);
        tree.add_child(parent, restore);
    }
}

#[cfg(test)]
mod tests;
