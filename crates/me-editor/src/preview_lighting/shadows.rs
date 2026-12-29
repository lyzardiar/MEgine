use super::{Snapshot, change, save};
use crate::state::EditorState;
use me_app::App;
use me_project::{EnvironmentRevision, MainLightShadows};
use me_render::{RenderPipelineAsset, ShadowResolution};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct ShadowOverrides {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resolution: Option<ShadowResolution>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    soft_shadows: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    softness: Option<f32>,
}

impl ShadowOverrides {
    pub(super) fn from_legacy(mut pipeline: RenderPipelineAsset) -> Self {
        if (0.0..0.2).contains(&pipeline.shadow_softness) { pipeline.shadow_softness = 0.2; }
        let tier = RenderPipelineAsset::from_tier(pipeline.quality_tier);
        let mut overrides = Self::default();
        overrides.update(&tier, &pipeline, &tier);
        overrides
    }

    pub(super) fn is_valid(self) -> bool { self.softness.is_none_or(|value| (0.2..=2.0).contains(&value)) }

    fn update(&mut self, before: &RenderPipelineAsset, after: &RenderPipelineAsset, baseline: &RenderPipelineAsset) {
        fn update_field<T: Copy + PartialEq>(field: &mut Option<T>, before: T, after: T, baseline: T) {
            if before != after { *field = (after != baseline).then_some(after); }
        }
        update_field(&mut self.resolution, before.main_light_shadow_resolution, after.main_light_shadow_resolution, baseline.main_light_shadow_resolution);
        update_field(&mut self.soft_shadows, before.soft_shadows, after.soft_shadows, baseline.soft_shadows);
        update_field(&mut self.softness, before.shadow_softness, after.shadow_softness, baseline.shadow_softness);
    }
}

fn values(pipeline: &RenderPipelineAsset) -> MainLightShadows {
    MainLightShadows { resolution: pipeline.main_light_shadow_resolution.size(), soft_shadows: pipeline.soft_shadows, softness: pipeline.shadow_softness }
}

pub(super) fn project_shadows(state: &EditorState) -> Option<MainLightShadows> {
    state.preview_lighting.project_shadows.as_ref().and_then(EnvironmentRevision::shadows)
}

pub(super) fn apply(pipeline: &mut RenderPipelineAsset, project: Option<MainLightShadows>, overrides: ShadowOverrides) {
    let tier = RenderPipelineAsset::from_tier(pipeline.quality_tier);
    me_scene::apply_main_light_shadows(pipeline, project.unwrap_or_else(|| values(&tier)));
    pipeline.main_light_shadow_resolution = overrides.resolution.unwrap_or(pipeline.main_light_shadow_resolution);
    pipeline.soft_shadows = overrides.soft_shadows.unwrap_or(pipeline.soft_shadows);
    pipeline.shadow_softness = overrides.softness.unwrap_or(pipeline.shadow_softness);
}

fn install(state: &EditorState, app: &mut App) {
    if let Some(mut pipeline) = app.world.get_resource_mut::<RenderPipelineAsset>() {
        apply(&mut pipeline, project_shadows(state), state.preview_lighting.shadow_overrides);
    }
}

pub(crate) fn bind_project_shadows(state: &mut EditorState, app: &mut App) {
    match EnvironmentRevision::read(&state.project_root) {
        Ok(revision) => {
            state.preview_lighting.project_shadows = Some(revision);
            state.preview_lighting.project_shadows_reload_needed = false;
        }
        Err(error) => {
            state.preview_lighting.project_shadows = None;
            state.preview_lighting.project_shadows_reload_needed = true;
            state.log("WARN", format!("Could not load project shadows: {error}"));
        }
    }
    install(state, app);
}

pub(crate) fn set_pipeline(state: &mut EditorState, app: &mut App, mut value: RenderPipelineAsset, reset_shadows: bool) {
    change(state, app, |state, app| {
        let project = project_shadows(state);
        let overrides = &mut state.preview_lighting.shadow_overrides;
        if reset_shadows {
            *overrides = ShadowOverrides::default();
        } else if let Some(before) = app.world.get_resource::<RenderPipelineAsset>() {
            let mut baseline = value;
            apply(&mut baseline, project, Default::default());
            overrides.update(before, &value, &baseline);
        }
        apply(&mut value, project, *overrides);
        app.world.insert_resource(value);
    });
}

pub(crate) fn project_shadow_status(state: &EditorState, app: &App) -> (&'static str, bool, bool) {
    let history = &state.preview_lighting;
    let available = !state.is_playing && history.pending.is_none();
    if history.project_shadows_reload_needed { return ("Reload needed", false, available); }
    let Some(revision) = &history.project_shadows else { return ("Read only", false, available); };
    let project = revision.shadows();
    let pipeline = app.world.get_resource::<RenderPipelineAsset>();
    let differs = pipeline.is_some_and(|pipeline| {
        let mut baseline = *pipeline;
        apply(&mut baseline, project, Default::default());
        values(pipeline) != values(&baseline)
    });
    let writable = revision.writable();
    let status = match (writable, differs, project.is_some()) {
        (false, true, _) => "Local preview · read only",
        (false, false, _) => "Read only",
        (true, true, _) => "Local preview",
        (true, false, true) => "Project",
        (true, false, false) => "Follow tier",
    };
    (status, available && writable && pipeline.is_some_and(|pipeline| values(pipeline).is_valid()), available)
}

pub(super) fn save_project(state: &mut EditorState, app: &mut App) {
    if !project_shadow_status(state, app).1 { return; }
    let Some(revision) = &state.preview_lighting.project_shadows else { return; };
    let Some(pipeline) = app.world.get_resource::<RenderPipelineAsset>() else { return; };
    match revision.save_shadows(&state.project_root, values(pipeline)) {
        Ok(revision) => {
            let before = Snapshot::capture(state, app);
            state.preview_lighting.project_shadows = Some(revision);
            state.preview_lighting.shadow_overrides = ShadowOverrides::default();
            install(state, app);
            state.status_message = "Saved project shadows".into();
            let after = Snapshot::capture(state, app);
            save(state, &before, &after);
        }
        Err(error) => {
            state.preview_lighting.project_shadows_reload_needed = true;
            state.status_message = "Could not save project shadows. Reload before saving.".into();
            state.log("WARN", format!("Could not save project shadows: {error}"));
        }
    }
}

pub(super) fn reload_project(state: &mut EditorState, app: &mut App) {
    if !project_shadow_status(state, app).2 { return; }
    match EnvironmentRevision::read(&state.project_root) {
        Ok(revision) => {
            state.preview_lighting.project_shadows = Some(revision);
            state.preview_lighting.project_shadows_reload_needed = false;
            state.status_message = "Reloaded project shadows".into();
            change(state, app, |state, app| {
                state.preview_lighting.shadow_overrides = ShadowOverrides::default();
                install(state, app);
            });
        }
        Err(error) => {
            state.preview_lighting.project_shadows_reload_needed = true;
            state.status_message = "Could not reload project shadows".into();
            state.log("WARN", format!("Could not reload project shadows: {error}"));
        }
    }
}
