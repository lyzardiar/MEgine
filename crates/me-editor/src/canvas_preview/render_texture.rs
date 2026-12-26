use super::{App, CanvasPreview, CanvasResources, CanvasScreenPresentation, EditorState, GameScreenPlan, PaintOutput,
    ParticleDrawFrame2D, ParticleDrawFrame3D, ViewportTab};
use me_asset::RenderTextureAssetIndex;
use me_render::RenderTextureFrameState;
use me_script::{RenderTextureResizes, RenderTextureSizes};
use std::{path::PathBuf, sync::mpsc::{self, Receiver, TryRecvError}, thread, time::{Duration, Instant}};

const INDEX_REFRESH_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Default)]
pub(super) struct IndexRefresh {
    completed: Option<Instant>,
    pending: Option<IndexScan>,
}

struct IndexScan {
    project: PathBuf,
    mount: PathBuf,
    asset_revision: u64,
    authoring_revision: u64,
    valid: bool,
    result: Receiver<Option<RenderTextureAssetIndex>>,
}

impl IndexScan {
    fn new(state: &EditorState, result: Receiver<Option<RenderTextureAssetIndex>>) -> Self {
        Self { project: state.project_root.clone(), mount: state.assets_root.clone(), asset_revision: state.asset_index_revision,
            authoring_revision: state.render_texture.index_revision, valid: true, result }
    }

    fn matches(&self, state: &EditorState) -> bool {
        self.project == state.project_root && self.mount == state.assets_root && self.asset_revision == state.asset_index_revision
            && self.authoring_revision == state.render_texture.index_revision
    }
}

impl IndexRefresh {
    fn poll(&mut self, state: &mut EditorState, now: Instant) -> bool {
        let Some(scan) = &mut self.pending else { return false };
        scan.valid = scan.valid && self.completed.is_some() && scan.matches(state);
        let result = match scan.result.try_recv() {
            Err(TryRecvError::Empty) => return false,
            result => result,
        };
        let valid = scan.valid;
        self.pending = None;
        if self.completed.is_some() { self.completed = Some(now); }
        if valid && let Ok(Some(index)) = result {
            state.render_texture.index = index;
            return true;
        }
        false
    }

    fn update(&mut self, state: &mut EditorState, active: bool, now: Instant) {
        if !active { self.completed = None; }
        self.poll(state, now);
        if !active { return; }
        let Some(completed) = self.completed else {
            if let Ok(index) = RenderTextureAssetIndex::scan(&state.project_root) { state.render_texture.index = index; }
            self.completed = Some(Instant::now());
            return;
        };
        if self.pending.is_some() || now.saturating_duration_since(completed) < INDEX_REFRESH_INTERVAL { return; }

        let project = state.project_root.clone();
        let (send, receive) = mpsc::channel();
        if thread::Builder::new().name("render-texture-index".into()).spawn(move || {
            let _ = send.send(RenderTextureAssetIndex::scan(&project).ok());
        }).is_ok() {
            self.pending = Some(IndexScan::new(state, receive));
        } else {
            self.completed = Some(now);
        }
    }
}

#[cfg(test)]
#[path = "render_texture_tests.rs"]
mod tests;

impl CanvasPreview {
    pub(crate) fn poll_render_texture_index(&mut self, state: &mut EditorState, now: Instant) -> bool {
        self.render_texture_index.poll(state, now)
    }

    pub(super) fn prepare_render_textures(&mut self, app: &mut App, state: &mut EditorState, paint: &PaintOutput, resources: &mut CanvasResources<'_>,
        playing_particles: &ParticleDrawFrame2D, scene_particles_3d: &ParticleDrawFrame3D) {
        use me_ui_bridge::render_texture::{RenderTexturePreview, RT_PREVIEW_VIEW_ID, has_bindings};
        let preview_slot = paint.viewports.iter().any(|slot| slot.view_id == RT_PREVIEW_VIEW_ID);
        self.render_texture_preview = None;
        let active = preview_slot || has_bindings(&mut app.world);
        self.render_texture_index.update(state, active, Instant::now());
        let published = app.world.contains_resource::<RenderTextureFrameState>();
        let stopped = self.render_texture_logged.is_some_and(|(_, playing)| playing && !state.is_playing);
        if !active && !published && !stopped && !app.world.contains_resource::<RenderTextureResizes>() { return; }

        // Reconcile an inactive frame even when Play is paused on the same simulation frame.
        if !active { self.render_textures.invalidate(); }
        let index = &state.render_texture.index;
        if preview_slot {
            let explicit = app.world.get_resource::<RenderTexturePreview>().and_then(|preview| preview.0);
            self.render_texture_preview = explicit.or_else(|| {
                let path = state.selected_asset.as_deref()?;
                let relative = path.strip_prefix(&state.project_root).unwrap_or(path).to_string_lossy().replace('\\', "/");
                index.resolve(None, &relative).ok().flatten().map(|source| source.guid)
            });
        }
        self.render_texture_edit_frame = self.render_texture_edit_frame.wrapping_add(1);
        let frame = if state.is_playing { app.world.resource::<me_app::Time>().frame_count } else { self.render_texture_edit_frame };
        let mut scene = app.world.resource::<me_render::ExtractedScene>().clone();
        scene.particle_draws_2d = playing_particles.clone();
        scene.particle_draws_3d = scene_particles_3d.clone();
        scene.tilemaps.set_animation_clock(crate::tile_anim_scene_preview::view_clock(state, app, ViewportTab::Game));
        let textures = &self.textures;
        let viewport = state.canvas_reference(&mut app.world);
        self.render_textures.prepare(&mut app.world, &scene, resources.renderer, resources.gpu, resources.atlas,
            |guid, path, slice| textures.get(&(guid, slice))?.get(path)?.sprite.map(|sprite| sprite.texture),
            index, frame, state.is_playing, self.render_texture_preview, viewport);
        let target = app.world.get_resource::<GameScreenPlan>().and_then(|plan| plan.0.as_ref()).map(|screen| screen.plan.target());
        if let Some(target) = target {
            let screen = CanvasScreenPresentation::build(&mut app.world, &scene, target);
            app.world.insert_resource(GameScreenPlan(screen));
        }
        let published = app.world.resource::<RenderTextureFrameState>();
        let published_key = (if active { published.frame() } else { None }, state.is_playing);
        if !active || self.render_texture_logged != Some(published_key) {
            self.render_texture_logged = Some(published_key);
            for warning in &published.warnings_emitted { state.log("WARN", warning); }
        }
        if !active {
            app.world.remove_resource::<RenderTextureFrameState>();
            app.world.remove_resource::<RenderTextureSizes>();
            self.render_textures.invalidate();
        }
    }
}
