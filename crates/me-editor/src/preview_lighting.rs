use std::{collections::VecDeque, io};
use crate::state::layout_file;

use me_app::App;
use me_render::{RenderPipelineAsset, SceneEnvironment, UrpQualityTier};
use me_ui::{UiNodeId, UiTree};
use serde::{Deserialize, Serialize};

use crate::{kit, state::EditorState, theme_ext::pk};

const FILE: &str = "Library/EditorLayouts/render-preview.ron";
const MAX_BYTES: u64 = 16 * 1024;
const HISTORY_LIMIT: usize = 64;
pub(crate) const MAX_SHADOW_DISTANCE: f32 = 160.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
enum PreviewShadowDistance {
    #[default]
    Legacy,
    Scene,
    Override(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Snapshot {
    environment: SceneEnvironment,
    fog_alpha: f32,
    pipeline: RenderPipelineAsset,
    // Existing files applied their saved environment to every scene.
    #[serde(default = "legacy_environment_override")]
    environment_override: bool,
    #[serde(default)]
    shadow_distance: PreviewShadowDistance,
}

fn legacy_environment_override() -> bool { true }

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
                ..Default::default()
            },
            fog_alpha,
        }
    }

    fn install(self, state: &mut EditorState) {
        let env = self.settings;
        let tools = &mut state.tools;
        tools.ambient_intensity = env.ambient_intensity;
        tools.ibl_intensity = env.ibl_intensity;
        tools.fog_enabled = env.fog_enabled;
        let [r, g, b] = env.fog_color;
        tools.fog_color = [r, g, b, self.fog_alpha];
        tools.fog_density = env.fog_density;
        tools.exposure_ev = env.exposure_ev;
        tools.bloom_enabled = env.bloom_enabled;
        tools.bloom_intensity = env.bloom_intensity;
        tools.bloom_threshold = env.bloom_threshold;
        tools.ssao_enabled = env.ssao_enabled;
        tools.ssao_radius = env.ssao_radius;
    }
}

impl Snapshot {
    fn capture(state: &EditorState, app: &App) -> Self {
        let env = PreviewEnvironment::capture(state);
        Self {
            environment: env.settings,
            fog_alpha: env.fog_alpha,
            pipeline: app.world.get_resource::<RenderPipelineAsset>().copied().unwrap_or_default(),
            environment_override: state.preview_lighting.environment_override,
            shadow_distance: shadow_distance_override(state).map_or(PreviewShadowDistance::Scene, PreviewShadowDistance::Override),
        }
    }

    fn environment(self) -> PreviewEnvironment {
        PreviewEnvironment { settings: self.environment, fog_alpha: self.fog_alpha }
    }

    fn install(self, state: &mut EditorState, app: &mut App) {
        let environment = if self.environment_override {
            self.environment()
        } else {
            state.preview_lighting.scene_environment.unwrap_or_else(|| self.environment())
        };
        environment.install(state);
        state.preview_lighting.environment_override = self.environment_override;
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
        app.world.insert_resource(pipeline);
    }

    fn is_valid(self) -> bool {
        let env = self.environment;
        let urp = self.pipeline;
        let valid_fields = [
            (env.ambient_intensity, 0.0, 8.0),
            (env.ibl_intensity, 0.0, 8.0),
            (env.fog_density, 0.0, 1.0),
            (env.exposure_ev, -12.0, 12.0),
            (env.bloom_intensity, 0.0, 8.0),
            (env.bloom_threshold, 0.0, 16.0),
            (env.ssao_radius, 0.0, 8.0),
            (urp.render_scale, 0.5, 2.0),
            (urp.cas_sharpness, 0.0, 1.0),
            (urp.texture_mip_bias, -1.0, 0.5),
            (urp.shadow_distance, 1.0, 128.0),
            (urp.shadow_softness, 0.0, 1.0),
            (urp.ssao_intensity, 0.0, 1.5),
            (urp.ssao_direct_lighting_strength, 0.0, 1.0),
        ];
        valid_fields.into_iter().all(|(value, min, max)| (min..=max).contains(&value))
            && env.fog_color.into_iter().chain([self.fog_alpha]).all(|c| (0.0..=1.0).contains(&c))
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
    environment_override: bool,
    scene_environment: Option<PreviewEnvironment>,
    shadow_distance_override: Option<f32>,
    pending: Option<(Gesture, Snapshot)>,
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
        ron::from_str::<Snapshot>(&data).map_err(io::Error::other)
    })();
    match result {
        Ok(settings) if settings.is_valid() => settings.install(state, app),
        Ok(_) => state.log("WARN", "Ignored out-of-range render preview settings"),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => state.log("WARN", format!("Could not restore render preview settings: {error}")),
    }
}

pub(crate) fn set_scene_environment(state: &mut EditorState, settings: SceneEnvironment, fog_alpha: f32) {
    let environment = PreviewEnvironment { settings, fog_alpha };
    state.preview_lighting.scene_environment = Some(environment);
    if !state.preview_lighting.environment_override {
        environment.install(state);
    }
}

pub(crate) fn shadow_distance_override(state: &EditorState) -> Option<f32> {
    state.preview_lighting.shadow_distance_override
}

pub(crate) fn viewport_environment(state: &EditorState) -> SceneEnvironment {
    SceneEnvironment {
        emissive_scale: state.preview_lighting.scene_environment.map_or(1.0, |env| env.settings.emissive_scale),
        ..PreviewEnvironment::capture(state).settings
    }
}

pub(crate) fn reset_scene_environment(state: &mut EditorState, app: &mut App) {
    if let Some((_, before)) = state.preview_lighting.pending.take() {
        before.install(state, app);
    }
    set_scene_environment(state, SceneEnvironment::default(), 1.0);
}

fn save(state: &mut EditorState, settings: Snapshot) {
    if !state.preview_lighting.enabled { return; }
    let result = (|| -> io::Result<()> {
        let text = ron::to_string(&settings).map_err(io::Error::other)?;
        layout_file::write(&state.project_root, FILE, &text)
    })();
    if let Err(error) = result {
        state.status_message = "Could not save render preview settings".into();
        state.log("WARN", format!("Could not save render preview settings: {error}"));
    }
}

fn record(state: &mut EditorState, app: &App, before: Snapshot) {
    let mut after = Snapshot::capture(state, app);
    if before == after { return; }
    let history = &mut state.preview_lighting;
    if before.environment() != after.environment() {
        history.scene_environment.get_or_insert_with(|| before.environment());
        history.environment_override = true;
        after.environment_override = true;
    }
    if history.undo.len() == HISTORY_LIMIT { history.undo.pop_front(); }
    history.undo.push_back((before, after));
    history.redo.clear();
    save(state, after);
}

pub(crate) fn change(state: &mut EditorState, app: &mut App, apply: impl FnOnce(&mut EditorState, &mut App)) {
    let before = state.preview_lighting.pending.is_none().then(|| Snapshot::capture(state, app));
    apply(state, app);
    if let Some(before) = before { record(state, app, before); }
}

pub(crate) fn begin(state: &mut EditorState, app: &App, gesture: Gesture) {
    state.preview_lighting.pending = Some((gesture, Snapshot::capture(state, app)));
}

pub(crate) fn finish(state: &mut EditorState, app: &mut App, gesture: Gesture, commit: bool) -> bool {
    let Some((kind, before)) = state.preview_lighting.pending else { return false; };
    if gesture != kind { return false; }
    state.preview_lighting.pending = None;
    if commit { record(state, app, before); }
    else { before.install(state, app); }
    true
}

pub(crate) fn is_slider(id: &str) -> bool {
    matches!(id,
        "Slider_LightAmbient" | "Slider_FogDensity" | "Slider_IblIntensity" | "Slider_ExposureEv"
        | "Slider_BloomIntensity" | "Slider_BloomThreshold" | "Slider_SsaoRadius"
        | "Slider_UrpRenderScale" | "Slider_UrpCasSharp" | "Slider_UrpMipBias"
        | "Slider_UrpShadowDist" | "Slider_UrpSsaoIntensity" | "Slider_UrpSsaoDirect")
}

pub(crate) fn slider(state: &mut EditorState, app: &mut App, id: &str, t: f32) -> bool {
    if !is_slider(id) { return false; }
    if !t.is_finite() { return true; }
    let t = t.clamp(0.0, 1.0);
    change(state, app, |state, app| match id {
        "Slider_LightAmbient" => state.tools.ambient_intensity = t * 3.0,
        "Slider_FogDensity" => state.tools.fog_density = t * 0.15,
        "Slider_IblIntensity" => state.tools.ibl_intensity = t * 2.5,
        "Slider_ExposureEv" => state.tools.exposure_ev = -3.0 + t * 6.0,
        "Slider_BloomIntensity" => state.tools.bloom_intensity = t * 1.5,
        "Slider_BloomThreshold" => state.tools.bloom_threshold = 0.4 + t * 2.6,
        "Slider_SsaoRadius" => state.tools.ssao_radius = 0.05 + t * 1.15,
        "Slider_UrpShadowDist" => state.preview_lighting.shadow_distance_override = Some(t * MAX_SHADOW_DISTANCE),
        _ => { crate::urp_settings::apply_urp_slider(id, t, app); }
    });
    true
}

pub(crate) fn command(state: &mut EditorState, app: &mut App, id: &str) -> bool {
    match id {
        "RenderPreviewUndo" => {
            if let Some(entry) = state.preview_lighting.undo.pop_back() {
                state.preview_lighting.redo.push(entry);
                entry.0.install(state, app);
                save(state, entry.0);
            }
        }
        "RenderPreviewRedo" => {
            if let Some(entry) = state.preview_lighting.redo.pop() {
                state.preview_lighting.undo.push_back(entry);
                entry.1.install(state, app);
                save(state, entry.1);
            }
        }
        "UseSceneShadowDistance" => change(state, app, |state, _| state.preview_lighting.shadow_distance_override = None),
        "LightFogToggle" => change(state, app, |state, _| state.tools.fog_enabled = !state.tools.fog_enabled),
        "LightBloomToggle" => change(state, app, |state, _| state.tools.bloom_enabled = !state.tools.bloom_enabled),
        "LightSsaoToggle" => change(state, app, |state, _| state.tools.ssao_enabled = !state.tools.ssao_enabled),
        "ResetPostFxBtn" => change(state, app, |state, app| {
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
            let env = SceneEnvironment::default();
            state.tools.ibl_intensity = env.ibl_intensity;
            state.tools.exposure_ev = env.exposure_ev;
            state.tools.bloom_enabled = env.bloom_enabled;
            state.tools.bloom_intensity = env.bloom_intensity;
            state.tools.bloom_threshold = env.bloom_threshold;
            state.tools.ssao_enabled = env.ssao_enabled;
            state.tools.ssao_radius = env.ssao_radius;
        }),
        _ => return false,
    }
    true
}

pub(crate) fn build_controls(tree: &mut UiTree, parent: UiNodeId, state: &EditorState) {
    let text = kit::text(tree, "RenderPreviewScope", "Editor preview · Local to this project", 11.0, pk::MUTED, me_ui::FontKind::Sans, None);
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
}

#[cfg(test)]
mod tests;
