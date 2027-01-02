//! MEngine v2 Layer-3 Scene Renderer built cleanly on `me-gpu::RenderGraph` + `me-ecs`.

mod virtual_camera_2d;
pub use virtual_camera_2d::*;
mod camera_follow;
mod camera_follow_data;
mod camera_stack_2d;
pub mod extract;
mod material_property_block;
pub use material_property_block::{IntoMaterialPropertyId, MaterialPropertyBlock, MAX_MATERIAL_CUSTOM_FLOATS};
#[cfg(feature = "assets")]
pub mod render_texture;
#[cfg(feature = "assets")]
pub use render_texture::{CameraTargetTexture, RenderTextureFrameState, RenderTextureState, RenderTextureStatus};
mod extract_lighting_2d;
mod lights_3d;
mod local_lights;
pub use lights_3d::{ExtractedSpotLight, PointLightShadows, PointLightSource, SpotLight, spot_light_world_direction};
pub use local_lights::{LocalLightShadowState, LocalLightShadowStatus, PointShadowStatus};
mod lighting_frame_2d;
mod lighting_frame_debug;
mod frame_2d;
mod frame_camera;
pub mod lighting_2d;
pub mod lod_group;
#[cfg(feature = "editor-gizmos")]
pub mod lod_draw_evidence;
#[cfg(feature = "editor-gizmos")]
pub mod frame_debugger;
pub mod gpu_profiler;
pub mod gpu_profiler_stats;
pub mod render_cpu_profile;
#[cfg(feature = "editor-gizmos")]
mod frame_debug_preview;
pub mod gizmo;
#[cfg(feature = "editor-gizmos")]
mod gizmo_mesh;
#[cfg(feature = "editor-gizmos")]
pub mod overlay;
#[cfg(all(feature = "nav", feature = "editor-gizmos"))]
mod nav_gizmo;
#[cfg(all(feature = "nav", feature = "editor-gizmos"))]
pub use nav_gizmo::{NavAgentBodyGizmo, NavAgentGizmo, NavMeshGizmo, NavPathGizmo};
#[cfg(feature = "editor-gizmos")]
mod overlay_physics_3d;
#[cfg(feature = "editor-gizmos")]
pub use overlay_physics_3d::{ColliderOutline3D, ColliderOutlineShape3D};
mod passes;
pub mod pbr_pipeline;
mod pbr_resources;
#[cfg(feature = "surface-shader")]
mod surface_graph;
pub mod pipeline_asset;
mod pixel_perfect;
#[cfg(feature = "assets")]
mod quad_visuals;
pub mod post_fx;
pub mod custom_pass;
pub use custom_pass::{
    CustomRenderPass, CustomRenderPassContext, CustomRenderPassRegistry, RenderPassInjectionPoint,
};
pub mod decal;
pub use decal::{
    DECAL_CHANNEL_ALBEDO, DECAL_CHANNEL_ALL, DECAL_CHANNEL_METALLIC, DECAL_CHANNEL_NORMAL,
    DECAL_CHANNEL_ROUGHNESS, DecalBlendMode, DecalProjector, ExtractedDecal, project_decal_uv,
};
pub mod dynamic_mesh;
pub use dynamic_mesh::{DynamicMesh3D, ExtractedDynamicMesh3D};
pub mod advanced_pbr;
pub use advanced_pbr::AdvancedPbr3D;
mod clustered_lights;
pub mod morph_targets;
pub use morph_targets::{MorphDeltaGpu, MorphMeshEntry, MAX_MORPH_DELTAS, MAX_MORPH_TARGETS, MAX_MORPH_WEIGHTS};
mod wave9_settings;
pub use wave9_settings::{SsrSettings, VolumetricFogSettings};
mod foliage;
pub use foliage::{
    FoliageInstance3D, FoliageSway3D, InstancedFoliage3D, MAX_FOLIAGE_INSTANCES,
};
pub mod sky;
pub use sky::{
    FoliageWindSettings, ProceduralSkySettings, TransparencyMode, evaluate_procedural_sky_cpu,
};
pub mod water;
pub use water::{
    ExtractedWaterSurface, WaterSurface3D, build_water_plane_mesh,
};
pub mod terrain;
pub use terrain::{
    DEFAULT_TERRAIN_RESOLUTION, ExtractedTerrain3D, MAX_TERRAIN_FOLIAGE_INSTANCES,
    MAX_TERRAIN_RESOLUTION, MIN_TERRAIN_RESOLUTION, TERRAIN_LAYER_COUNT, Terrain3D,
    TerrainBrush3D, TerrainBrushMode, TerrainChunkInstance, TerrainFoliageInstance3D,
    TerrainFoliageMeshes3D, TerrainFoliagePrototype3D, TerrainLayer3D, TerrainRayHit,
    TerrainRuntimeTextures3D, apply_terrain_brush, build_terrain_patch_mesh, select_terrain_chunks,
};
pub mod lightmap_gpu;
pub use lightmap_gpu::{BakedLightmap3D, LightmapTextureBank};
pub mod lightmap_baker;
pub use lightmap_baker::{
    BakeLightInput, BakeLightKind, BakeMeshInput, BakeProgress, BakeSceneInput, BakeSkyInput,
    BakedEntityLightmap, BakedLightmapAtlas, LightmapBakeMode, LightmapBakeSettings,
    bake_scene_lightmaps, decode_melm01, encode_melm01,
};
pub mod post_fx_settings;
pub use post_fx_settings::{
    ColorGradingGpuUniforms, ColorGradingSettings, DofSettings, MotionBlurSettings,
    PostProcessVolume3D, PostProcessVolumeShape, VignetteSettings, apply_color_grading_cpu,
    apply_vignette_cpu, compute_dof_coc, compute_reprojected_velocity,
    evaluate_post_process_volumes,
};
pub mod reflection_probe;
pub use reflection_probe::{
    ActiveProbeJob, ExtractedReflectionProbe, MAX_EXTRACTED_REFLECTION_PROBES,
    ProbeUpdatePhase, RealtimeProbeScheduler, RealtimeProbeStats,
    ReflectionProbe3D, ReflectionProbeMode, ReflectionProbeRefreshMode,
    ReflectionProbeTimeSlicing, probe_box_weight, project_reflection_box,
};
pub mod primitives;
#[cfg(all(feature = "vfx", feature = "assets"))]
pub mod particle_2d_assets;
#[cfg(feature = "vfx")]
pub mod particle_2d_frame;
#[cfg(feature = "vfx")]
pub mod particle_gpu_2d;
#[cfg(feature = "vfx")]
pub mod particle_3d_frame;
#[cfg(feature = "assets")]
pub mod sprite_assets;
#[cfg(feature = "assets")]
pub mod sprite_shape_2d;
#[cfg(feature = "assets")]
mod sprite_shape_mesh;
#[cfg(feature = "assets")]
mod sprite_shape_pass;
#[cfg(feature = "assets")]
pub use sprite_shape_2d::{EdgeUvMode, SplineEndCapMode2D, SpriteShape2D, SpriteShapeColliderSync};
#[cfg(feature = "assets")]
pub use sprite_shape_pass::{ExtractedSpriteShape2D, validate_sprite_shape_transform};
#[cfg(feature = "assets")]
pub use sprite_assets::sprite_normal_assets;
#[cfg(feature = "assets")]
pub mod tilemap;
#[cfg(feature = "assets")]
pub mod tile_assets;
#[cfg(all(feature = "anim", feature = "assets"))]
pub mod skinning_3d;
mod sprite_pass;
#[cfg(feature = "assets")]
mod sprite_mask;
#[cfg(all(feature = "anim", feature = "assets"))]
pub mod sprite_skin;
#[cfg(feature = "anim")]
pub mod sprite_ik;
pub mod textures;

pub use camera_follow::{CameraFollowRuntimeState2D, CameraFollowViewport2D, CameraPolygonStatus2D, supports_polygon_view};
pub use camera_follow_data::{CameraFollow2D, CameraFollow2DData, CameraFollowBoundsShape, RuntimeEntityBinding, SceneEntityBinding, SerializedCameraFollow2D};
pub use camera_stack_2d::*;
pub use extract::{
    display_transform, extract_scene_system, AuthoritativeScene, Camera3D, CameraClearFlags, CameraProjection, DebugViewMode, DirectionalLight, ExtractedCamera,
    ExtractedDirLight, ExtractedMeshDraw, ExtractedPointLight, ExtractedScene, MaterialPreviewOptions, MeshRenderer,
    PointLight, PreviewLightPreset, RenderTargetLayers3D, SceneEnvironment, ShadowCastingMode,
};
pub use frame_2d::{CanvasDraw, CanvasOverlay, Frame2dStats, FrameTarget, GeometryFrameStats, World2dDraw};
pub use frame_camera::FrameCamera;
pub use lod_group::{LodDrawSource, LodFadeMode, LodGroup, LodLevel, LodLevelAvailability, LodMemberIssue, LodMemberIssueKind, LodMemberRef, LodMeshIdentity, LodScenePreviewOverride, LodSelection, LodSelectionIssue, LodSelectionStatus, LodViewDiagnostics, LodViewPlan, LodWorldSphere};
pub use extract_lighting_2d::{ExtractedLighting2D, LightingQueries2D, TilemapShadowOutlines2D};
pub use lighting_frame_2d::{Lighting2DPreview, Lighting2DStats};
pub use lighting_2d::{Light2D, Light2DIssue, Light2DKind, LightMode2D, ShadowCaster2D, ShadowCaster2DIssue, ShadowShape2D, SortingLayerMask2D, SORTING_LAYERS_2D, sorting_layer_bit, sorting_layer_rank};
#[cfg(feature = "editor-gizmos")]
pub use frame_debugger::*;
pub use gizmo::{
    pick_entity_ray, pick_entity_ray_filtered, pick_gizmo_axis, ray_line_closest,
    ray_plane_intersect, screen_to_world_ray, GizmoAxis, GizmoMode,
};
#[cfg(feature = "editor-gizmos")]
pub use overlay::{EditorOverlayRenderer, LodReferenceOverlay, OverlayDrawDesc};
pub use pbr_pipeline::{CaptureStats, OcclusionBackend, OcclusionFrameStats, SceneRenderer};
#[cfg(all(feature = "anim", feature = "assets"))]
pub use skinning_3d::{SkinInstanceTelemetry, SkinMeshKey, SkinPaletteStatus, SkinnedMesh3D};
pub use pipeline_asset::{
    AnisotropicMode, AntiAliasingMode, RenderPipelineAsset, ShadowResolution, TonemapMode,
    UpscalingFilter, UrpQualityTier,
};
pub use pixel_perfect::{PixelPerfectCamera2D, PixelPerfectLayout};
pub use sprite_pass::sprite_pixel_grid_issue;
#[cfg(feature = "assets")]
pub use quad_visuals::{QuadChannel2D, QuadVisualOverrides2D};
pub use post_fx::{PostFxPipelines, PostFxSettings};
#[cfg(feature = "anim")]
pub use sprite_ik::{BendDirection2D, IkEffector2D, IkFault2D, IkMirrorMode, RuntimeIkTargetBinding, SerializedIkTargetBinding, SpriteIk2D, TwoBoneIkChain2D};
#[cfg(all(feature = "anim", feature = "assets"))]
pub use sprite_skin::{SharedSpriteSkeleton2D, SpritePartMember2D, SpriteRigAssets2D, SpriteSkin2D, SpriteSkinPose2D};
mod sorting_group;
pub use sorting_group::{SortingGroup, SortingGroups2D, World2dSortStep, World2dStepKind};
pub mod trail_2d;
mod line_renderer_2d;
pub use line_renderer_2d::{ExtractedLineRenderer2D, LineBeveledJoin2D, LineGeometry2D, LineRenderer2D, LineRenderer2DDiagnostic};
pub use trail_2d::{TrailRenderer2D, TrailRuntime2D};
pub use sprite_pass::{ExtractedSprite, SpriteAdaptivePreview, SpriteGeometryReadout, SpriteRenderer, SpriteSortKey, SpriteTexture, World2dDrawKind, World2dOrder, World2dSortKey, world_sort_key};
#[cfg(feature = "assets")]
pub use sprite_mask::{ExtractedSpriteMask2D, SpriteMask2D, SpriteMaskBoundary2D, SpriteMaskDiagnostic, SpriteMaskGeometry, SpriteMaskInteraction, SpriteMaskIssue, SpriteMaskPreviewSample, SpriteMaskRange2D, SpriteMaskSampleInfo, SpriteMaskSortPair};
#[cfg(not(feature = "assets"))]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum SpriteMaskInteraction { #[default] None, VisibleInside, VisibleOutside }
#[cfg(not(feature = "assets"))]
impl SpriteMaskInteraction {
    pub fn is_none(&self) -> bool { *self == Self::None }
}
pub use primitives::{
    builtin_mesh_aabb, builtin_mesh_metadata, builtin_meshes, create_capsule_mesh, create_cube_mesh, create_cylinder_mesh,
    create_plane_mesh, create_quad_mesh, create_sphere_mesh, extract_wireframe_indices,
    MeshMetadata,
};
#[cfg(feature = "env-ibl")]
pub use textures::{
    decode_radiance_hdr_rgba32f, prepare_environment_hdr_f16, prepare_environment_hdr_f16_with_sun_exclusion,
};
pub use textures::{
    prepare_texture_mips_rgba, prepared_env_hdr_byte_len, prepared_mip_chain_byte_len, MaterialTextureBank,
};

use me_app::{App, Plugin, Stage};

pub struct RenderPlugin;

impl Plugin for RenderPlugin {
    fn name(&self) -> &'static str {
        "me.render"
    }

    fn build(&self, app: &mut App) {
        lighting_2d::register_reflection(app);
        app.insert_resource(RenderPipelineAsset::default())
            .insert_resource(ExtractedScene::default());
        #[cfg(feature = "vfx")]
        app.insert_resource(particle_2d_frame::ExtractedParticles2D::default())
            .add_systems(Stage::RenderExtract, particle_2d_frame::extract_particles_2d);
        app.add_systems(Stage::RenderExtract, extract_scene_system);
    }
}
