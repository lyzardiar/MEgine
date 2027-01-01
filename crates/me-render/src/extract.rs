//! Incremental ECS -> RenderWorld extraction (`Camera3D`, `MeshRenderer`, lights, `DebugViewMode`).

mod preview;
mod types;
pub use types::{
    Camera3D, CameraClearFlags, CameraProjection, DebugViewMode, DirectionalLight,
    ExtractedCamera, ExtractedDirLight, ExtractedMeshDraw, ExtractedPointLight, MeshRenderer,
    PointLight, SceneEnvironment, ShadowCastingMode,
};

use crate::pbr_resources::MAX_DRAWS;
use crate::lod_group::{ExtractedLodGroups, LodQueries};
#[cfg(all(feature = "anim", feature = "assets"))]
use crate::skinning_3d::{extract_skin, SkinAssetIdentity, SkinnedMesh3D};
#[cfg(feature = "anim")]
use me_anim::{MorphTargets3D, Skeleton, SkinMatrices, SkinMatrixGpu};

use crate::pipeline_asset::RenderPipelineAsset;
#[cfg(feature = "assets")]
use crate::QuadVisualOverrides2D;
#[cfg(all(feature = "anim", feature = "assets"))]
use crate::{SpriteRigAssets2D, SpriteSkin2D};
use crate::SpriteRenderer;
use crate::sprite_pass::{extract_sprites, ExtractedSprite, SpriteAdaptivePreview, SpriteQuery};
use crate::extract_lighting_2d::{ExtractedLighting2D, LightingQueries2D};
#[cfg(feature = "assets")]
use crate::tilemap::{ExtractedTilemaps, TilemapQueries};
use crate::lights_3d::{ExtractedSpotLight, LightingQueries3D, PointLightSource};
use me_base::{Mat4, Vec3};
use me_ecs::transform::RuntimeDisplayTransforms;
use me_ecs::{Entity, Or, Query, Res, ResMut, Resource, SceneHierarchy, SceneLayer, SceneRecordId, With, Without, World, WorldTransform};
use std::collections::HashMap;

/// Which scene layers a 3D light or decal projector affects. Missing masks affect all 32 layers.
#[derive(me_ecs::Component, Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct RenderTargetLayers3D { pub mask: u32 }

impl Default for RenderTargetLayers3D {
    fn default() -> Self { Self { mask: u32::MAX } }
}

#[derive(Resource, Clone)]
pub struct ExtractedScene {
    pub camera: ExtractedCamera,
    /// The active ECS camera, when one supplied the extracted camera matrices.
    pub active_camera: Option<Entity>,
    /// Set true for one frame on a camera cut to reset motion blur history.
    pub camera_cut: bool,
    /// Canvas and camera stacks use the same transform source as this extraction.
    pub uses_runtime_display: bool,
    pub aspect: f32,
    pub debug_mode: DebugViewMode,
    pub env: SceneEnvironment,
    /// Active `PostProcessVolume3D` components extracted for per-camera evaluation.
    pub post_process_volumes: Vec<(WorldTransform, crate::PostProcessVolume3D)>,
    pub pipeline: RenderPipelineAsset,
    pub dir_light: Option<ExtractedDirLight>,
    pub point_lights: Vec<ExtractedPointLight>,
    pub point_light_sources: Vec<PointLightSource>,
    pub spot_lights: Vec<ExtractedSpotLight>,
    pub draws: Vec<ExtractedMeshDraw>,
    pub decals: Vec<crate::ExtractedDecal>,
    pub water_surfaces: Vec<crate::ExtractedWaterSurface>,
    pub terrains: Vec<crate::terrain::ExtractedTerrain3D>,
    pub dynamic_meshes: Vec<crate::dynamic_mesh::ExtractedDynamicMesh3D>,
    pub lightmaps: HashMap<Entity, crate::lightmap_gpu::BakedLightmap3D>,
    pub reflection_probes: Vec<crate::reflection_probe::ExtractedReflectionProbe>,
    pub render_target_layers_3d: HashMap<Entity, RenderTargetLayers3D>,
    pub render_receiver_layers_3d: HashMap<Entity, SceneLayer>,
    #[cfg(feature = "assets")]
    pub preview_model_sections: Option<crate::pbr_pipeline::PreviewModelSections>,
    #[cfg(feature = "surface-shader")]
    pub surface_shaders: Option<std::sync::Arc<SurfaceShaderAssignments>>,
    /// Simulation time is snapshotted with the view, including during pause and fixed steps.
    pub surface_time: f32,
    /// Per-frame member ownership and availability candidates, shared by viewport snapshots.
    pub lod_groups: ExtractedLodGroups,
    pub sprites: Vec<ExtractedSprite>,
    #[cfg(feature = "assets")]
    pub sprite_masks: Vec<crate::ExtractedSpriteMask2D>,
    pub sprite_mask_receivers: std::collections::HashMap<Entity, crate::SpriteMaskInteraction>,
    #[cfg(feature = "assets")]
    pub sprite_shapes_2d: Vec<crate::ExtractedSpriteShape2D>,
    pub trails_2d: Vec<crate::trail_2d::ExtractedTrail2D>,
    pub lines_2d: Vec<crate::ExtractedLineRenderer2D>,
    /// Bounded validation messages from the latest extraction.
    pub line_diagnostics_2d: Vec<crate::LineRenderer2DDiagnostic>,
    pub sorting_groups_2d: crate::SortingGroups2D,
    #[cfg(feature = "vfx")]
    pub particle_draws_2d: crate::particle_2d_frame::ParticleDrawFrame2D,
    #[cfg(feature = "vfx")]
    pub particle_draws_3d: crate::particle_3d_frame::ParticleDrawFrame3D,
    #[cfg(feature = "assets")]
    pub tilemaps: ExtractedTilemaps,
    pub lighting_2d: ExtractedLighting2D,
    /// CPU pose candidates. Submission packs resident draws against the device limit.
    #[cfg(feature = "anim")]
    pub skin_matrices: Vec<SkinMatrixGpu>,
}

impl Default for ExtractedScene {
    fn default() -> Self {
        Self {
            camera: ExtractedCamera::default(), active_camera: None, camera_cut: false, uses_runtime_display: false, aspect: 0.0,
            debug_mode: DebugViewMode::default(), env: SceneEnvironment::default(), post_process_volumes: Vec::new(), pipeline: RenderPipelineAsset::default(),
            dir_light: None, point_lights: Vec::new(), point_light_sources: Vec::new(), spot_lights: Vec::new(), draws: Vec::new(), decals: Vec::new(), water_surfaces: Vec::new(), terrains: Vec::new(), dynamic_meshes: Vec::new(), lightmaps: HashMap::new(), reflection_probes: Vec::new(), lod_groups: Default::default(), sprites: Vec::new(),
            render_target_layers_3d: HashMap::new(), render_receiver_layers_3d: HashMap::new(),
            #[cfg(feature = "assets")]
            preview_model_sections: None,
            #[cfg(feature = "surface-shader")]
            surface_shaders: None,
            surface_time: 0.0,
            #[cfg(feature = "assets")]
            sprite_masks: Vec::new(),
            sprite_mask_receivers: Default::default(),
            #[cfg(feature = "assets")]
            sprite_shapes_2d: Vec::new(),
            trails_2d: Vec::new(), lines_2d: Vec::new(), line_diagnostics_2d: Vec::new(), sorting_groups_2d: Default::default(),
            #[cfg(feature = "vfx")]
            particle_draws_2d: Default::default(),
            #[cfg(feature = "assets")]
            tilemaps: ExtractedTilemaps::default(),
            lighting_2d: ExtractedLighting2D::default(),
            #[cfg(feature = "vfx")]
            particle_draws_3d: Default::default(),
            #[cfg(feature = "anim")]
            skin_matrices: vec![SkinMatrixGpu::IDENTITY],
        }
    }
}

impl ExtractedScene {
    /// Evaluates extracted `PostProcessVolume3D` components over `self.env` at the camera position.
    pub fn effective_env(&self) -> SceneEnvironment {
        if self.post_process_volumes.is_empty() {
            return self.env;
        }
        let refs: Vec<(&WorldTransform, &crate::PostProcessVolume3D)> =
            self.post_process_volumes.iter().map(|(wt, vol)| (wt, vol)).collect();
        crate::evaluate_post_process_volumes(&self.env, self.camera.position.to_array(), &refs)
    }

    pub(crate) fn target_layers_3d(&self, entity: Option<Entity>) -> u32 {
        entity.and_then(|entity| self.render_target_layers_3d.get(&entity)).copied().unwrap_or_default().mask
    }

    pub(crate) fn receiver_layer_3d(&self, entity: Entity) -> u32 {
        self.render_receiver_layers_3d.get(&entity).copied().unwrap_or_default().mask()
    }

    /// Whether the extracted output requires 3D drawing, including live 3D particles, terrain, or water.
    pub fn has_3d_draws(&self) -> bool {
        #[cfg(feature = "vfx")]
        { return !self.draws.is_empty() || !self.water_surfaces.is_empty() || !self.terrains.is_empty() || !self.dynamic_meshes.is_empty() || !self.particle_draws_3d.is_empty(); }
        #[cfg(not(feature = "vfx"))]
        { !self.draws.is_empty() || !self.water_surfaces.is_empty() || !self.terrains.is_empty() || !self.dynamic_meshes.is_empty() }
    }

    /// Clears extracted 3D particle draws when 3D VFX is enabled.
    pub fn clear_particles_3d(&mut self) {
        #[cfg(feature = "vfx")]
        { self.particle_draws_3d = Default::default(); }
    }
}

#[derive(me_ecs::bevy_ecs::system::SystemParam)]
#[doc(hidden)]
pub struct MeshQueries<'w, 's> {
    #[cfg(all(feature = "anim", feature = "assets"))]
    renderers: Query<'w, 's, (Entity, &'static MeshRenderer, &'static WorldTransform, Option<&'static SkinnedMesh3D>, Option<&'static SkinMatrices>, Option<&'static Skeleton>, Option<&'static SceneRecordId>, Option<&'static me_ecs::SceneStatic>, Option<&'static crate::FoliageSway3D>, Option<&'static crate::InstancedFoliage3D>, Option<&'static crate::AdvancedPbr3D>, Option<&'static MorphTargets3D>)>,
    #[cfg(all(feature = "anim", not(feature = "assets")))]
    renderers: Query<'w, 's, (Entity, &'static MeshRenderer, &'static WorldTransform, Option<&'static SceneRecordId>, Option<&'static me_ecs::SceneStatic>, Option<&'static crate::FoliageSway3D>, Option<&'static crate::InstancedFoliage3D>, Option<&'static crate::AdvancedPbr3D>, Option<&'static MorphTargets3D>)>,
    #[cfg(not(feature = "anim"))]
    renderers: Query<'w, 's, (Entity, &'static MeshRenderer, &'static WorldTransform, Option<&'static SceneRecordId>, Option<&'static me_ecs::SceneStatic>, Option<&'static crate::FoliageSway3D>, Option<&'static crate::InstancedFoliage3D>, Option<&'static crate::AdvancedPbr3D>)>,
    lod: LodQueries<'w, 's>,
}

/// Editor opt-in to retain an authoritative scene alongside the Game extraction during Play.
#[derive(Resource, Default)]
pub struct AuthoritativeScene(Option<ExtractedScene>);

#[cfg(feature = "surface-shader")]
pub type SurfaceShaderAssignments = std::collections::HashMap<Entity, std::sync::Arc<me_asset::surface_shader::Program>>;

#[cfg(feature = "surface-shader")]
pub fn apply_surface_shaders(world: &mut World, assignments: Option<std::sync::Arc<SurfaceShaderAssignments>>) {
    if let Some(mut scene) = world.get_resource_mut::<ExtractedScene>() {
        scene.surface_shaders = assignments.clone();
    }
    if let Some(mut authority) = world.get_resource_mut::<AuthoritativeScene>()
        && let Some(scene) = &mut authority.0
    {
        scene.surface_shaders = assignments;
    }
}

impl AuthoritativeScene {
    pub fn get(world: &World) -> &ExtractedScene {
        world.get_resource::<Self>().and_then(|scene| scene.0.as_ref()).unwrap_or_else(|| world.resource::<ExtractedScene>())
    }
}

pub fn display_transform<'a>(display: Option<&'a RuntimeDisplayTransforms>, entity: Entity, authority: &'a WorldTransform) -> &'a WorldTransform {
    display.and_then(|display| display.get(entity)).unwrap_or(authority)
}

#[derive(me_ecs::bevy_ecs::system::SystemParam)]
#[doc(hidden)]
pub struct SceneQueries<'w, 's> {
    hierarchy: SceneHierarchy<'w, 's>,
    time: Option<Res<'w, me_app::Time>>,
    #[cfg(feature = "assets")]
    shapes: crate::sprite_shape_pass::ShapeQuery<'w, 's>,
    trails: crate::trail_2d::TrailQuery<'w, 's>,
    lines: crate::line_renderer_2d::LineQuery<'w, 's>,
    trail_runtime: Option<Res<'w, crate::TrailRuntime2D>>,
    sorting_groups: crate::sorting_group::SortingGroupQueries<'w, 's>,
    #[cfg(feature = "assets")]
    cameras: Query<'w, 's, (Entity, &'static Camera3D, &'static WorldTransform, Option<&'static crate::CameraFollow2D>, Option<&'static crate::VirtualCamera2D>), Without<crate::render_texture::CameraTargetTexture>>,
    #[cfg(not(feature = "assets"))]
    cameras: Query<'w, 's, (Entity, &'static Camera3D, &'static WorldTransform, Option<&'static crate::CameraFollow2D>, Option<&'static crate::VirtualCamera2D>)>,
    lights_3d: LightingQueries3D<'w, 's>,
    post_process_volumes: Query<'w, 's, (Entity, &'static WorldTransform, &'static crate::PostProcessVolume3D)>,
    meshes: MeshQueries<'w, 's>,
    decals: crate::decal::DecalQuery<'w, 's>,
    water_surfaces: Query<'w, 's, (Entity, &'static crate::WaterSurface3D, &'static WorldTransform)>,
    terrains: Query<'w, 's, (Entity, &'static crate::terrain::Terrain3D, &'static WorldTransform, Option<&'static crate::terrain::TerrainRuntimeTextures3D>, Option<&'static crate::terrain::TerrainFoliageMeshes3D>)>,
    dynamic_meshes: Query<'w, 's, (Entity, &'static WorldTransform, &'static crate::dynamic_mesh::DynamicMesh3D)>,
    lightmaps: Query<'w, 's, (Entity, &'static crate::lightmap_gpu::BakedLightmap3D)>,
    reflection_probes: Query<'w, 's, (Entity, &'static crate::reflection_probe::ReflectionProbe3D, &'static WorldTransform)>,
    targets_3d: Query<'w, 's, (Entity, &'static RenderTargetLayers3D)>,
    receivers_3d: Query<'w, 's, (Entity, &'static SceneLayer), Or<(With<MeshRenderer>, With<crate::dynamic_mesh::DynamicMesh3D>)>>,
    sprites: SpriteQuery<'w, 's>,
    #[cfg(feature = "assets")]
    masks: crate::sprite_mask::SpriteMaskQuery<'w, 's>,
    #[cfg(all(feature = "anim", feature = "assets"))]
    skins: Query<'w, 's, (Entity, &'static SpriteSkin2D, Option<&'static SpriteRenderer>)>,
    #[cfg(feature = "assets")]
    visuals: Option<Res<'w, QuadVisualOverrides2D>>,
    adaptive_preview: Option<Res<'w, SpriteAdaptivePreview>>,
    #[cfg(feature = "assets")]
    tilemaps: TilemapQueries<'w, 's>,
    lighting: LightingQueries2D<'w, 's>,
}

#[cfg(all(feature = "anim", feature = "assets"))]
pub fn extract_scene_system(mut out: ResMut<ExtractedScene>, pipe: Option<Res<RenderPipelineAsset>>, mut queries: SceneQueries,
    display: Option<Res<RuntimeDisplayTransforms>>, mut authority: Option<ResMut<AuthoritativeScene>>, mut rigs: Option<ResMut<SpriteRigAssets2D>>,
) {
    me_base::profile_function!();
    if let Some(rigs) = &mut rigs { rigs.update_diagnostics(&queries.skins, true); }
    if let Some(p) = pipe {
        out.pipeline = *p;
    }
    let display = display.as_deref();
    extract_view(&mut out, &mut queries, display, rigs.as_deref());
    queries.tilemaps.extract(&mut out.tilemaps, &queries.hierarchy, display);
    let mut authority = authority.as_deref_mut().and_then(|authority| {
        if display.is_none() {
            authority.0 = None;
            return None;
        }
        let scene = authority.0.get_or_insert_with(ExtractedScene::default);
        scene.aspect = out.aspect;
        scene.debug_mode = out.debug_mode;
        scene.pipeline = out.pipeline;
        extract_view(scene, &mut queries, None, rigs.as_deref());
        scene.tilemaps.clone_from(&out.tilemaps);
        queries.tilemaps.restore_authoritative_geometry(&mut scene.tilemaps);
        Some(scene)
    });
    extract_meshes(&mut out, authority.as_deref_mut(), &queries.meshes, &queries.hierarchy, display);
    crate::dynamic_mesh::extract_dynamic_meshes_query(&mut out, authority.as_deref_mut(), &queries.dynamic_meshes, &queries.hierarchy, display);
    crate::terrain::extract_terrains(&mut out, authority, &queries.terrains, &queries.hierarchy, display);
}

#[cfg(not(all(feature = "anim", feature = "assets")))]
pub fn extract_scene_system(mut out: ResMut<ExtractedScene>, pipe: Option<Res<RenderPipelineAsset>>, mut queries: SceneQueries,
    display: Option<Res<RuntimeDisplayTransforms>>, mut authority: Option<ResMut<AuthoritativeScene>>,
) {
    me_base::profile_function!();
    if let Some(p) = pipe {
        out.pipeline = *p;
    }
    let display = display.as_deref();
    extract_view(&mut out, &mut queries, display);
    #[cfg(feature = "assets")]
    queries.tilemaps.extract(&mut out.tilemaps, &queries.hierarchy, display);
    let mut authority = authority.as_deref_mut().and_then(|authority| {
        if display.is_none() {
            authority.0 = None;
            return None;
        }
        let scene = authority.0.get_or_insert_with(ExtractedScene::default);
        scene.aspect = out.aspect;
        scene.debug_mode = out.debug_mode;
        scene.pipeline = out.pipeline;
        extract_view(scene, &mut queries, None);
        #[cfg(feature = "assets")]
        {
            scene.tilemaps.clone_from(&out.tilemaps);
            queries.tilemaps.restore_authoritative_geometry(&mut scene.tilemaps);
        }
        Some(scene)
    });
    extract_meshes(&mut out, authority.as_deref_mut(), &queries.meshes, &queries.hierarchy, display);
    crate::dynamic_mesh::extract_dynamic_meshes_query(&mut out, authority.as_deref_mut(), &queries.dynamic_meshes, &queries.hierarchy, display);
    crate::terrain::extract_terrains(&mut out, authority, &queries.terrains, &queries.hierarchy, display);
}

fn extract_view(out: &mut ExtractedScene, queries: &mut SceneQueries, display: Option<&RuntimeDisplayTransforms>, #[cfg(all(feature = "anim", feature = "assets"))] rigs: Option<&SpriteRigAssets2D>) {
    out.surface_time = queries.time.as_ref().map_or(0.0, |clock| clock.elapsed_seconds as f32);
    let SceneQueries { hierarchy, cameras, lights_3d, post_process_volumes, decals, water_surfaces, reflection_probes, sprites, adaptive_preview, lighting, trails, lines, trail_runtime, sorting_groups, .. } = queries;
    out.uses_runtime_display = display.is_some();
    let aspect = if out.aspect > 0.0 { out.aspect.max(0.05) } else { 16.0 / 9.0 };
    let active_camera = cameras.iter().find(|(entity, cam, _, _, virtual_camera)| {
        cam.active && hierarchy.is_active(*entity) && !virtual_camera.is_some_and(|camera| camera.enabled)
    });
    out.active_camera = active_camera.map(|(entity, ..)| entity);
    out.camera = active_camera.map_or_else(ExtractedCamera::default, |(entity, cam, wt, follow, _)| {
        ExtractedCamera::from_component(cam, display_transform(display, entity, wt), aspect, follow.and_then(|follow| follow.active_bounds(cam)))
    });

    out.render_target_layers_3d.clear();
    out.render_target_layers_3d.extend(queries.targets_3d.iter().map(|(entity, mask)| (entity, *mask)));
    out.post_process_volumes.clear();
    for (entity, wt, volume) in post_process_volumes.iter() {
        if volume.enabled && hierarchy.is_active(entity) {
            out.post_process_volumes.push((*display_transform(display, entity, wt), *volume));
        }
    }
    lights_3d.extract(out, hierarchy, display);
    decals.extract(&mut out.decals, hierarchy, display);
    out.water_surfaces.clear();
    for (entity, water, wt) in water_surfaces.iter() {
        if water.enabled && hierarchy.is_active(entity) {
            out.water_surfaces.push(crate::ExtractedWaterSurface {
                entity,
                model: display_transform(display, entity, wt).to_mat4(),
                settings: *water,
            });
        }
    }
    out.lightmaps.clear();
    for (entity, lm) in queries.lightmaps.iter() {
        if lm.enabled && hierarchy.is_active(entity) {
            out.lightmaps.insert(entity, *lm);
        }
    }
    out.reflection_probes.clear();
    for (entity, probe, wt) in reflection_probes.iter() {
        if probe.enabled && hierarchy.is_active(entity) {
            let pos = display_transform(display, entity, wt).to_mat4().w_axis.truncate().to_array();
            out.reflection_probes.push(crate::reflection_probe::ExtractedReflectionProbe {
                entity,
                position: pos,
                probe: probe.normalized(),
            });
        }
    }
    out.reflection_probes.sort_by_key(|item| (-item.probe.importance, item.probe.slot, item.entity.to_bits()));
    out.reflection_probes.truncate(crate::reflection_probe::MAX_EXTRACTED_REFLECTION_PROBES);
    out.render_receiver_layers_3d.clear();
    out.render_receiver_layers_3d.extend(queries.receivers_3d.iter().filter(|(_, layer)| layer.0 != 0).map(|(entity, layer)| (entity, *layer)));
    #[cfg(all(feature = "anim", feature = "assets"))]
    extract_sprites(&mut out.sprites, &mut out.sprite_mask_receivers, sprites, hierarchy, display, queries.visuals.as_deref(), rigs, adaptive_preview.as_deref());
    #[cfg(not(all(feature = "anim", feature = "assets")))]
    extract_sprites(&mut out.sprites, &mut out.sprite_mask_receivers, sprites, hierarchy, display, adaptive_preview.as_deref());
    #[cfg(feature = "assets")]
    {
        crate::sprite_mask::extract_masks(&mut out.sprite_masks, &queries.masks, hierarchy, display);
        crate::sprite_shape_pass::extract_shapes(&mut out.sprite_shapes_2d, &queries.shapes, hierarchy, display);
    }
    crate::trail_2d::extract_trails(&mut out.trails_2d, trails, trail_runtime.as_deref(), hierarchy);
    crate::line_renderer_2d::extract_lines(&mut out.lines_2d, &mut out.line_diagnostics_2d, lines, hierarchy, display);
    sorting_groups.extract(&mut out.sorting_groups_2d, hierarchy);
    let groups = &out.sorting_groups_2d;
    if !groups.is_empty() {
        use crate::{World2dDrawKind, World2dOrder};
        out.sprites.retain(|sprite| groups.includes(sprite.entity));
        let order = |sprite: &crate::ExtractedSprite| World2dOrder::new(sprite.sort_key, sprite.entity, World2dDrawKind::Sprite);
        me_base::sort::sort_by(&mut out.sprites, |a, b| groups.compare(order(a), order(b)));
    }
    #[cfg(feature = "vfx")]
    {
        out.particle_draws_2d = Default::default();
        out.particle_draws_3d = Default::default();
    }
    lighting.extract(&mut out.lighting_2d, hierarchy, display);
}

fn extract_meshes(out: &mut ExtractedScene, mut authority: Option<&mut ExtractedScene>, meshes: &MeshQueries, hierarchy: &SceneHierarchy, display: Option<&RuntimeDisplayTransforms>) {
    out.lod_groups = meshes.lod.extract(hierarchy, display);
    if let Some(scene) = authority.as_mut() {
        scene.lod_groups = meshes.lod.extract(hierarchy, None);
        scene.draws.clear();
    }
    out.draws.clear();
    #[cfg(feature = "anim")]
    {
        out.skin_matrices.clear();
        out.skin_matrices.push(SkinMatrixGpu::IDENTITY);
    }
    let mut ordinary_draws = 0;
    #[cfg(all(feature = "anim", feature = "assets"))]
    for (entity, mr, wt, skin, matrices, skeleton, stable_id, is_static, sway, instanced, advanced_pbr, morph) in &meshes.renderers {
        if !mr.enabled || mr.mesh_id == u32::MAX || !hierarchy.is_active(entity) {
            continue;
        }
        let base_sway = sway.map_or([0.0; 4], crate::FoliageSway3D::to_gpu_vec4);
        let (clearcoat_aniso, subsurface_color, subsurface_params) = advanced_pbr
            .map_or(([0.0; 4], [0.0; 4], [0.0; 4]), crate::AdvancedPbr3D::to_gpu_vecs);
        if let Some(inst) = instanced.filter(|c| c.enabled && !c.instances.is_empty()) {
            let parent_disp = display_transform(display, entity, wt).to_mat4();
            let parent_auth = wt.to_mat4();
            for item in inst.effective_instances() {
                let local = item.to_local_mat4();
                let mut wind_sway = base_sway;
                wind_sway[3] += item.phase_offset;
                let draw = ExtractedMeshDraw {
                    entity,
                    stable_id: stable_id.map(|id| id.0),
                    dynamic_occlusion: mr.dynamic_occlusion && !is_static.is_some_and(|flag| flag.0),
                    static_occlusion: mr.dynamic_occlusion && is_static.is_some_and(|flag| flag.0),
                    mesh_id: mr.mesh_id,
                    skin: None,
                    model: parent_disp * local,
                    base_color: mr.base_color,
                    metallic_roughness_model: [mr.metallic.clamp(0.0, 1.0), mr.roughness.clamp(0.04, 1.0), mr.shading_model as f32, mr.albedo_tex as f32],
                    emissive: [mr.emissive[0], mr.emissive[1], mr.emissive[2], mr.normal_tex as f32],
                    uv_scale_offset: [mr.uv_tiling[0], mr.uv_tiling[1], mr.uv_offset[0], mr.uv_offset[1]],
                    render_flags: [if mr.receive_shadows { 1.0 } else { 0.0 }, mr.normal_scale, mr.cast_shadows as u8 as f32, if mr.transparent { 1.0 } else { 0.0 }],
                    tex_extra: [mr.orm_tex as f32, mr.emissive_tex as f32, mr.alpha_cutoff, if mr.double_sided { 1.0 } else { 0.0 }],
                    wind_sway,
                    clearcoat_aniso,
                    subsurface_color,
                    subsurface_params,
                    morph_weights: Vec::new(),
                };
                if let Some(scene) = authority.as_mut() { scene.draws.push(ExtractedMeshDraw { model: parent_auth * local, ..draw.clone() }); }
                out.draws.push(draw);
            }
            continue;
        }
        let skin = skin.filter(|_| ordinary_draws < MAX_DRAWS).map(|binding| {
            let palette = matrices.map_or(&[][..], |matrices| matrices.palette.as_slice());
            let asset = SkinAssetIdentity::new(binding.model_guid, &binding.model_path);
            extract_skin(&mut out.skin_matrices, asset, binding.enabled, palette, skeleton.map(|skeleton| skeleton.joints.len()))
        });
        ordinary_draws += usize::from(!out.lod_groups.owns(entity));
        let draw = ExtractedMeshDraw {
            entity,
            stable_id: stable_id.map(|id| id.0),
            dynamic_occlusion: mr.dynamic_occlusion && !is_static.is_some_and(|flag| flag.0),
            static_occlusion: mr.dynamic_occlusion && is_static.is_some_and(|flag| flag.0),
            mesh_id: mr.mesh_id,
            skin,
            model: display_transform(display, entity, wt).to_mat4(),
            base_color: mr.base_color,
            metallic_roughness_model: [
                mr.metallic.clamp(0.0, 1.0),
                mr.roughness.clamp(0.04, 1.0),
                mr.shading_model as f32,
                mr.albedo_tex as f32,
            ],
            emissive: [mr.emissive[0], mr.emissive[1], mr.emissive[2], mr.normal_tex as f32],
            uv_scale_offset: [mr.uv_tiling[0], mr.uv_tiling[1], mr.uv_offset[0], mr.uv_offset[1]],
            render_flags: [
                if mr.receive_shadows { 1.0 } else { 0.0 },
                mr.normal_scale,
                mr.cast_shadows as u8 as f32,
                if mr.transparent { 1.0 } else { 0.0 },
            ],
            tex_extra: [
                mr.orm_tex as f32,
                mr.emissive_tex as f32,
                mr.alpha_cutoff,
                if mr.double_sided { 1.0 } else { 0.0 },
            ],
            wind_sway: base_sway,
            clearcoat_aniso,
            subsurface_color,
            subsurface_params,
            #[cfg(feature = "anim")]
            morph_weights: morph.filter(|m| !m.weights.is_empty()).map_or_else(Vec::new, |m| m.weights.clone()),
            #[cfg(not(feature = "anim"))]
            morph_weights: Vec::new(),
        };
        if let Some(scene) = authority.as_mut() { scene.draws.push(ExtractedMeshDraw { model: wt.to_mat4(), ..draw.clone() }); }
        out.draws.push(draw);
    }
    #[cfg(all(feature = "anim", not(feature = "assets")))]
    for (entity, mr, wt, stable_id, is_static, sway, instanced, advanced_pbr, morph) in &meshes.renderers {
        if !mr.enabled || mr.mesh_id == u32::MAX || !hierarchy.is_active(entity) {
            continue;
        }
        let _ = &mut ordinary_draws;
        let base_sway = sway.map_or([0.0; 4], crate::FoliageSway3D::to_gpu_vec4);
        let (clearcoat_aniso, subsurface_color, subsurface_params) = advanced_pbr
            .map_or(([0.0; 4], [0.0; 4], [0.0; 4]), crate::AdvancedPbr3D::to_gpu_vecs);
        if let Some(inst) = instanced.filter(|c| c.enabled && !c.instances.is_empty()) {
            let parent_disp = display_transform(display, entity, wt).to_mat4();
            let parent_auth = wt.to_mat4();
            for item in inst.effective_instances() {
                let local = item.to_local_mat4();
                let mut wind_sway = base_sway;
                wind_sway[3] += item.phase_offset;
                let draw = ExtractedMeshDraw {
                    entity, stable_id: stable_id.map(|id| id.0),
                    dynamic_occlusion: mr.dynamic_occlusion && !is_static.is_some_and(|flag| flag.0),
                    static_occlusion: mr.dynamic_occlusion && is_static.is_some_and(|flag| flag.0),
                    mesh_id: mr.mesh_id, model: parent_disp * local, base_color: mr.base_color,
                    metallic_roughness_model: [mr.metallic.clamp(0.0, 1.0), mr.roughness.clamp(0.04, 1.0), mr.shading_model as f32, mr.albedo_tex as f32],
                    emissive: [mr.emissive[0], mr.emissive[1], mr.emissive[2], mr.normal_tex as f32],
                    uv_scale_offset: [mr.uv_tiling[0], mr.uv_tiling[1], mr.uv_offset[0], mr.uv_offset[1]],
                    render_flags: [if mr.receive_shadows { 1.0 } else { 0.0 }, mr.normal_scale, mr.cast_shadows as u8 as f32, if mr.transparent { 1.0 } else { 0.0 }],
                    tex_extra: [mr.orm_tex as f32, mr.emissive_tex as f32, mr.alpha_cutoff, if mr.double_sided { 1.0 } else { 0.0 }],
                    wind_sway, clearcoat_aniso, subsurface_color, subsurface_params, morph_weights: Vec::new(),
                };
                if let Some(scene) = authority.as_mut() { scene.draws.push(ExtractedMeshDraw { model: parent_auth * local, ..draw.clone() }); }
                out.draws.push(draw);
            }
            continue;
        }
        let draw = ExtractedMeshDraw {
            entity, stable_id: stable_id.map(|id| id.0),
            dynamic_occlusion: mr.dynamic_occlusion && !is_static.is_some_and(|flag| flag.0),
            static_occlusion: mr.dynamic_occlusion && is_static.is_some_and(|flag| flag.0),
            mesh_id: mr.mesh_id, model: display_transform(display, entity, wt).to_mat4(), base_color: mr.base_color,
            metallic_roughness_model: [mr.metallic.clamp(0.0, 1.0), mr.roughness.clamp(0.04, 1.0), mr.shading_model as f32, mr.albedo_tex as f32],
            emissive: [mr.emissive[0], mr.emissive[1], mr.emissive[2], mr.normal_tex as f32],
            uv_scale_offset: [mr.uv_tiling[0], mr.uv_tiling[1], mr.uv_offset[0], mr.uv_offset[1]],
            render_flags: [if mr.receive_shadows { 1.0 } else { 0.0 }, mr.normal_scale, mr.cast_shadows as u8 as f32, if mr.transparent { 1.0 } else { 0.0 }],
            tex_extra: [mr.orm_tex as f32, mr.emissive_tex as f32, mr.alpha_cutoff, if mr.double_sided { 1.0 } else { 0.0 }],
            wind_sway: base_sway, clearcoat_aniso, subsurface_color, subsurface_params,
            morph_weights: morph.filter(|m| !m.weights.is_empty()).map_or_else(Vec::new, |m| m.weights.clone()),
        };
        if let Some(scene) = authority.as_mut() { scene.draws.push(ExtractedMeshDraw { model: wt.to_mat4(), ..draw.clone() }); }
        out.draws.push(draw);
    }
    #[cfg(not(feature = "anim"))]
    for (entity, mr, wt, stable_id, is_static, sway, instanced, advanced_pbr) in &meshes.renderers {
        if !mr.enabled || mr.mesh_id == u32::MAX || !hierarchy.is_active(entity) {
            continue;
        }
        let _ = &mut ordinary_draws;
        let base_sway = sway.map_or([0.0; 4], crate::FoliageSway3D::to_gpu_vec4);
        let (clearcoat_aniso, subsurface_color, subsurface_params) = advanced_pbr
            .map_or(([0.0; 4], [0.0; 4], [0.0; 4]), crate::AdvancedPbr3D::to_gpu_vecs);
        if let Some(inst) = instanced.filter(|c| c.enabled && !c.instances.is_empty()) {
            let parent_disp = display_transform(display, entity, wt).to_mat4();
            let parent_auth = wt.to_mat4();
            for item in inst.effective_instances() {
                let local = item.to_local_mat4();
                let mut wind_sway = base_sway;
                wind_sway[3] += item.phase_offset;
                let draw = ExtractedMeshDraw {
                    entity,
                    stable_id: stable_id.map(|id| id.0),
                    dynamic_occlusion: mr.dynamic_occlusion && !is_static.is_some_and(|flag| flag.0),
                    static_occlusion: mr.dynamic_occlusion && is_static.is_some_and(|flag| flag.0),
                    mesh_id: mr.mesh_id,
                    model: parent_disp * local,
                    base_color: mr.base_color,
                    metallic_roughness_model: [mr.metallic.clamp(0.0, 1.0), mr.roughness.clamp(0.04, 1.0), mr.shading_model as f32, mr.albedo_tex as f32],
                    emissive: [mr.emissive[0], mr.emissive[1], mr.emissive[2], mr.normal_tex as f32],
                    uv_scale_offset: [mr.uv_tiling[0], mr.uv_tiling[1], mr.uv_offset[0], mr.uv_offset[1]],
                    render_flags: [if mr.receive_shadows { 1.0 } else { 0.0 }, mr.normal_scale, mr.cast_shadows as u8 as f32, if mr.transparent { 1.0 } else { 0.0 }],
                    tex_extra: [mr.orm_tex as f32, mr.emissive_tex as f32, mr.alpha_cutoff, if mr.double_sided { 1.0 } else { 0.0 }],
                    wind_sway,
                    clearcoat_aniso,
                    subsurface_color,
                    subsurface_params,
                    morph_weights: Vec::new(),
                };
                if let Some(scene) = authority.as_mut() { scene.draws.push(ExtractedMeshDraw { model: parent_auth * local, ..draw.clone() }); }
                out.draws.push(draw);
            }
            continue;
        }
        let draw = ExtractedMeshDraw {
            entity,
            stable_id: stable_id.map(|id| id.0),
            dynamic_occlusion: mr.dynamic_occlusion && !is_static.is_some_and(|flag| flag.0),
            static_occlusion: mr.dynamic_occlusion && is_static.is_some_and(|flag| flag.0),
            mesh_id: mr.mesh_id,
            model: display_transform(display, entity, wt).to_mat4(),
            base_color: mr.base_color,
            metallic_roughness_model: [
                mr.metallic.clamp(0.0, 1.0),
                mr.roughness.clamp(0.04, 1.0),
                mr.shading_model as f32,
                mr.albedo_tex as f32,
            ],
            emissive: [mr.emissive[0], mr.emissive[1], mr.emissive[2], mr.normal_tex as f32],
            uv_scale_offset: [mr.uv_tiling[0], mr.uv_tiling[1], mr.uv_offset[0], mr.uv_offset[1]],
            render_flags: [
                if mr.receive_shadows { 1.0 } else { 0.0 },
                mr.normal_scale,
                mr.cast_shadows as u8 as f32,
                if mr.transparent { 1.0 } else { 0.0 },
            ],
            tex_extra: [
                mr.orm_tex as f32,
                mr.emissive_tex as f32,
                mr.alpha_cutoff,
                if mr.double_sided { 1.0 } else { 0.0 },
            ],
            wind_sway: base_sway,
            clearcoat_aniso,
            subsurface_color,
            subsurface_params,
            #[cfg(feature = "anim")]
            morph_weights: morph.filter(|m| !m.weights.is_empty()).map_or_else(Vec::new, |m| m.weights.clone()),
            #[cfg(not(feature = "anim"))]
            morph_weights: Vec::new(),
        };
        if let Some(scene) = authority.as_mut() { scene.draws.push(ExtractedMeshDraw { model: wt.to_mat4(), ..draw.clone() }); }
        out.draws.push(draw);
    }
    // LOD ownership only depends on hierarchy and renderer membership, so both views use the same palette ranges.
    #[cfg(feature = "anim")]
    if let Some(scene) = authority { scene.skin_matrices.clone_from(&out.skin_matrices); }
}

#[cfg(test)]
mod surface_time_tests;

#[cfg(test)]
mod tests;
