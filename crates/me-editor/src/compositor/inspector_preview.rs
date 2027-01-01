//! Reuse only the previous native Inspector attachment. No GPU object is
//! retained here. The compositor owns the target and invalidates on replacement.
use super::EditorCompositor;
use crate::state::{EditorState, PreviewMode};
use crate::tool_state::frame_debugger_actions::Status;
use me_ecs::{Entity, bevy_ecs::world::WorldId};
use me_render::{DebugViewMode, ExtractedCamera, ExtractedScene, MeshRenderer, RenderPipelineAsset, SceneEnvironment};

#[derive(PartialEq)]
pub(super) struct Key {
    world: WorldId,
    owner: Entity,
    mode: PreviewMode,
    asset_revision: u64,
    reset_epoch: u64,
    resources: [u64; 2],
    size: [u32; 2],
    format: me_gpu::wgpu::TextureFormat,
    quality: Option<(RenderPipelineAsset, SceneEnvironment)>,
    packet: Packet,
}

// Compare the actual submitted data, including the normalized model matrix,
// instead of using a path, a selection event or a hash of the UI controls.
#[derive(PartialEq)]
struct Packet {
    camera: ExtractedCamera,
    aspect: f32,
    debug_mode: DebugViewMode,
    environment: SceneEnvironment,
    pipeline: RenderPipelineAsset,
    sun: (me_base::Vec3, me_base::Vec3, f32, bool),
    points: [(me_base::Vec3, f32, me_base::Vec3, f32); 2],
    mesh: u32,
    dynamic_occlusion: bool,
    model: me_base::Mat4,
    material: [[f32; 4]; 6],
    advanced_pbr: [[f32; 4]; 3],
    custom_params: [[f32; 4]; 4],
    morph_weights: Vec<f32>,
}

fn cacheable_debug_mode(mode: DebugViewMode) -> bool {
    matches!(
        mode,
        DebugViewMode::Lit
            | DebugViewMode::Albedo
            | DebugViewMode::Normal
            | DebugViewMode::Roughness
            | DebugViewMode::Metallic
            | DebugViewMode::AmbientOcclusion
            | DebugViewMode::Emission
            | DebugViewMode::Wireframe
            | DebugViewMode::ShadedWireframe
    )
}

impl Packet {
    fn extract(scene: &ExtractedScene) -> Option<Self> {
        let [draw] = scene.draws.as_slice() else { return None; };
        let [a, b] = scene.point_lights.as_slice() else { return None; };
        let sun = scene.dir_light?;
        // Accept only the single static draw produced by interactive_preview.
        // Any extra render stream, LOD, skin, or nonstandard camera is a miss.
        if draw.entity != Entity::PLACEHOLDER || draw.stable_id.is_some() || draw.skin.is_some()
            || scene.skin_matrices.len() != 1 || !cacheable_debug_mode(scene.debug_mode)
            || scene.active_camera.is_some() || scene.uses_runtime_display
            || scene.camera.pixel_perfect_2d.is_some() || scene.camera.camera_follow_bounds.is_some()
            || sun.source.is_some() || !scene.point_light_sources.is_empty() || !scene.spot_lights.is_empty()
            || !scene.lod_groups.is_empty() || !scene.sprites.is_empty() || !scene.sprite_masks.is_empty()
            || !scene.sprite_mask_receivers.is_empty() || !scene.sprite_shapes_2d.is_empty()
            || !scene.trails_2d.is_empty() || !scene.lines_2d.is_empty() || !scene.sorting_groups_2d.is_empty()
            || !scene.particle_draws_2d.stats().is_empty() || scene.particle_draws_2d.draws().next().is_some()
            || !scene.particle_draws_3d.is_empty() || !scene.tilemaps.layers.is_empty()
            || scene.lighting_2d.active_lights() != 0
            || scene.surface_shaders.is_some()
        { return None; }
        let me_render::ExtractedMeshDraw {
            entity: _, stable_id: _, skin: _, mesh_id, dynamic_occlusion, static_occlusion: _, model, base_color,
            metallic_roughness_model, emissive, uv_scale_offset, render_flags, tex_extra, wind_sway: _,
            clearcoat_aniso, subsurface_color, subsurface_params, morph_weights, custom_params,
        } = draw;
        Some(Self {
            camera: scene.camera, aspect: scene.aspect, debug_mode: scene.debug_mode,
            environment: scene.env, pipeline: scene.pipeline,
            sun: (sun.direction, sun.color, sun.intensity, sun.cast_shadows),
            points: [a, b].map(|p| (p.position, p.range, p.color, p.intensity)),
            mesh: *mesh_id, dynamic_occlusion: *dynamic_occlusion, model: *model,
            material: [*base_color, *metallic_roughness_model, *emissive, *uv_scale_offset, *render_flags, *tex_extra],
            advanced_pbr: [*clearcoat_aniso, *subsurface_color, *subsurface_params],
            custom_params: *custom_params,
            morph_weights: morph_weights.clone(),
        })
    }
}

impl EditorCompositor {
    pub(super) fn inspector_preview_key(&self, app: &me_app::App, state: &EditorState,
        scenes: &[(u32, &ExtractedScene, u32, u32)], paint: &me_ui::PaintOutput) -> Option<Key>
    {
        let mut views = scenes.iter().filter(|v| v.0 == 1);
        let &(_, scene, w, h) = views.next()?;
        if w == 0 || h == 0 || views.next().is_some()
            || paint.viewports.iter().filter(|slot| slot.view_id == 1).count() != 1
            || !state.show_material_preview || state.is_playing || state.is_paused
            || state.tools.frame_dbg.status != Status::Disabled || state.tools.frame_dbg.session.is_some()
            || self.lod_draws.is_some()
            || !self.canvas.primitives(1).is_empty() || self.animation_preview_active
            || crate::legacy_animation::has_sampled_pose(state, app)
            || crate::inspector_skinned_3d::preview_model(state).is_some()
        { return None; }
        let owner = state.inspected_entity()?;
        let mesh = app.world.get::<MeshRenderer>(owner)?;
        if !mesh.enabled || !EditorState::is_entity_active(app, owner)
            || app.world.get::<me_render::SkinnedMesh3D>(owner).is_some() { return None; }
        let packet = Packet::extract(scene)?;
        let [_, metallic, emissive, _, _, extra] = packet.material;
        let resources = self.scene_renderer.static_preview_resources(
            packet.mesh, [metallic[3], emissive[3], extra[0], extra[1]],
        )?;
        Some(Key {
            world: app.world.id(), owner, mode: state.preview_mode, asset_revision: state.asset_index_revision,
            // Scene replacement clears the history even if the ECS world survives.
            reset_epoch: state.tools.gpu_profiler.epoch,
            resources, size: [w, h], format: self.output_format,
            quality: app.world.get_resource::<ExtractedScene>().map(|s| (s.pipeline, s.env)),
            packet,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspector_packet_tracks_draw_camera_lights_and_quality() {
        let source = ExtractedScene::material_preview(None, 1.0);
        let first = Packet::extract(&source).unwrap();
        assert!(Packet::extract(&source).as_ref() == Some(&first));
        let changed = |edit: fn(&mut ExtractedScene)| {
            let mut scene = source.clone();
            edit(&mut scene);
            let other = Packet::extract(&scene).unwrap();
            assert!(other != first);
        };
        changed(|s| s.camera.position.z += 0.1);
        changed(|s| s.draws[0].model = me_base::Mat4::IDENTITY);
        changed(|s| s.draws[0].mesh_id += 1);
        changed(|s| s.draws[0].base_color[0] += 0.1);
        changed(|s| s.draws[0].metallic_roughness_model[3] += 1.);
        changed(|s| s.draws[0].emissive[3] += 1.);
        changed(|s| s.draws[0].uv_scale_offset[2] += 0.1);
        changed(|s| s.draws[0].render_flags[1] += 0.1);
        changed(|s| s.draws[0].tex_extra[0] += 1.);
        changed(|s| s.draws[0].clearcoat_aniso[0] += 0.2);
        changed(|s| s.draws[0].subsurface_color[3] += 0.2);
        changed(|s| s.draws[0].subsurface_params[0] += 0.2);
        changed(|s| s.dir_light.as_mut().unwrap().intensity *= 0.5);
        changed(|s| s.point_lights[1].range += 1.);
        changed(|s| s.env.exposure_ev += 0.5);
        changed(|s| s.pipeline.soft_shadows = !s.pipeline.soft_shadows);
        changed(|s| s.draws[0].custom_params[0][1] += 0.25);
        changed(|s| s.debug_mode = DebugViewMode::Roughness);
        changed(|s| s.debug_mode = DebugViewMode::Metallic);
        changed(|s| s.debug_mode = DebugViewMode::AmbientOcclusion);
        changed(|s| s.debug_mode = DebugViewMode::Emission);
        changed(|s| s.debug_mode = DebugViewMode::Wireframe);
        changed(|s| s.debug_mode = DebugViewMode::ShadedWireframe);
    }

    #[test]
    fn inspector_packet_rejects_skin_and_unexpected_streams() {
        let mut scene = ExtractedScene::material_preview(None, 1.0);
        for mode in [
            DebugViewMode::Lit,
            DebugViewMode::Albedo,
            DebugViewMode::Normal,
            DebugViewMode::Roughness,
            DebugViewMode::Metallic,
            DebugViewMode::AmbientOcclusion,
            DebugViewMode::Emission,
            DebugViewMode::Wireframe,
            DebugViewMode::ShadedWireframe,
        ] {
            scene.debug_mode = mode;
            assert!(Packet::extract(&scene).is_some(), "{mode:?} should be cacheable");
        }
        for mode in [DebugViewMode::Depth, DebugViewMode::Overdraw] {
            scene.debug_mode = mode;
            assert!(Packet::extract(&scene).is_none(), "{mode:?} should not be cached");
        }
        scene.debug_mode = DebugViewMode::Lit;
        scene.draws.push(scene.draws[0].clone());
        assert!(Packet::extract(&scene).is_none());
        scene.draws.pop();
        scene.set_preview_skin_palette(&scene.skin_matrices.clone());
        assert!(Packet::extract(&scene).is_none());
        let mut custom = ExtractedScene::material_preview(None, 1.0);
        custom.surface_shaders = Some(std::sync::Arc::new(std::collections::HashMap::new()));
        assert!(Packet::extract(&custom).is_none());
    }
}
