use super::{App, CanvasPreview, CanvasResources, CanvasScreenPresentation, EditorState, GameScreenPlan, PaintOutput,
    ParticleDrawFrame2D, ParticleDrawFrame3D, ViewportTab};

impl CanvasPreview {
    pub(super) fn prepare_render_textures(&mut self, app: &mut App, state: &mut EditorState, paint: &PaintOutput, resources: &mut CanvasResources<'_>,
        playing_particles: &ParticleDrawFrame2D, scene_particles_3d: &ParticleDrawFrame3D) {
        use me_ui_bridge::render_texture::{RenderTexturePreview, RT_PREVIEW_VIEW_ID, has_bindings};
        let preview_slot = paint.viewports.iter().any(|slot| slot.view_id == RT_PREVIEW_VIEW_ID);
        self.render_texture_preview = None;
        if preview_slot || has_bindings(&mut app.world) || app.world.contains_resource::<me_render::RenderTextureFrameState>() {
            let index = me_asset::RenderTextureAssetIndex::scan(&state.project_root).unwrap_or_default();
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
                &index, frame, state.is_playing, self.render_texture_preview, viewport);
            let target = app.world.get_resource::<GameScreenPlan>().and_then(|plan| plan.0.as_ref()).map(|screen| screen.plan.target());
            if let Some(target) = target {
                let screen = CanvasScreenPresentation::build(&mut app.world, &scene, target);
                app.world.insert_resource(GameScreenPlan(screen));
            }
            let published = app.world.resource::<me_render::RenderTextureFrameState>();
            let published_key = (published.frame(), state.is_playing);
            if self.render_texture_logged != Some(published_key) {
                self.render_texture_logged = Some(published_key);
                for warning in &published.warnings_emitted { state.log("WARN", warning); }
            }
        }
    }
}
