//! MEngine v2 Layer-3 Scene Renderer built cleanly on `me-gpu::RenderGraph` + `me-ecs`.

mod virtual_camera_2d;
pub use virtual_camera_2d::*;
mod camera_follow;
mod camera_follow_data;
mod camera_stack_2d;
pub mod extract;
pub mod render_texture;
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
pub mod lod_draw_evidence;
pub mod frame_debugger;
pub mod gpu_profiler;
pub mod gpu_profiler_stats;
mod frame_debug_preview;
pub mod gizmo;
mod gizmo_mesh;
pub mod overlay;
mod nav_gizmo;
pub use nav_gizmo::{NavAgentBodyGizmo, NavAgentGizmo, NavMeshGizmo, NavPathGizmo};
mod overlay_physics_3d;
pub use overlay_physics_3d::{ColliderOutline3D, ColliderOutlineShape3D};
mod passes;
pub mod pbr_pipeline;
mod pbr_resources;
pub mod pipeline_asset;
mod pixel_perfect;
mod quad_visuals;
pub mod post_fx;
pub mod primitives;
pub mod particle_2d_assets;
pub mod particle_2d_frame;
pub mod particle_3d_frame;
pub mod sprite_assets;
pub mod sprite_shape_2d;
mod sprite_shape_mesh;
mod sprite_shape_pass;
pub use sprite_shape_2d::{EdgeUvMode, SpriteShape2D};
pub use sprite_shape_pass::{ExtractedSpriteShape2D, validate_sprite_shape_transform};
pub use sprite_assets::sprite_normal_assets;
pub mod tilemap;
pub mod tile_assets;
pub mod skinning_3d;
mod sprite_pass;
mod sprite_mask;
pub mod sprite_skin;
pub mod sprite_ik;
pub mod textures;

pub use camera_follow::{CameraFollowRuntimeState2D, CameraFollowViewport2D, CameraPolygonStatus2D, supports_polygon_view};
pub use camera_follow_data::{CameraFollow2D, CameraFollow2DData, CameraFollowBoundsShape, RuntimeEntityBinding, SceneEntityBinding, SerializedCameraFollow2D};
pub use camera_stack_2d::*;
pub use extract::{
    display_transform, extract_scene_system, AuthoritativeScene, Camera3D, CameraClearFlags, CameraProjection, DebugViewMode, DirectionalLight, ExtractedCamera,
    ExtractedDirLight, ExtractedMeshDraw, ExtractedPointLight, ExtractedScene, MeshRenderer,
    PointLight, SceneEnvironment, ShadowCastingMode,
};
pub use frame_2d::{CanvasDraw, CanvasOverlay, Frame2dStats, FrameTarget, GeometryFrameStats, World2dDraw};
pub use frame_camera::FrameCamera;
pub use lod_group::{LodDrawSource, LodGroup, LodLevel, LodLevelAvailability, LodMemberIssue, LodMemberIssueKind, LodMemberRef, LodMeshIdentity, LodScenePreviewOverride, LodSelection, LodSelectionIssue, LodSelectionStatus, LodViewDiagnostics, LodViewPlan, LodWorldSphere};
pub use extract_lighting_2d::{ExtractedLighting2D, LightingQueries2D, TilemapShadowOutlines2D};
pub use lighting_frame_2d::{Lighting2DPreview, Lighting2DStats};
pub use lighting_2d::{Light2D, Light2DIssue, Light2DKind, LightMode2D, ShadowCaster2D, ShadowCaster2DIssue, ShadowShape2D, SortingLayerMask2D, SORTING_LAYERS_2D, sorting_layer_bit, sorting_layer_rank};
pub use frame_debugger::*;
pub use gizmo::{
    pick_entity_ray, pick_entity_ray_filtered, pick_gizmo_axis, ray_line_closest,
    ray_plane_intersect, screen_to_world_ray, GizmoAxis, GizmoMode,
};
pub use overlay::{EditorOverlayRenderer, LodReferenceOverlay, OverlayDrawDesc};
pub use pbr_pipeline::{CaptureStats, SceneRenderer};
pub use skinning_3d::{SkinInstanceTelemetry, SkinMeshKey, SkinPaletteStatus, SkinnedMesh3D};
pub use pipeline_asset::{
    AnisotropicMode, AntiAliasingMode, RenderPipelineAsset, ShadowResolution, TonemapMode,
    UpscalingFilter, UrpQualityTier,
};
pub use pixel_perfect::{PixelPerfectCamera2D, PixelPerfectLayout};
pub use sprite_pass::sprite_pixel_grid_issue;
pub use quad_visuals::{QuadChannel2D, QuadVisualOverrides2D};
pub use post_fx::{PostFxPipelines, PostFxSettings};
pub use sprite_ik::{BendDirection2D, IkEffector2D, IkFault2D, IkMirrorMode, RuntimeIkTargetBinding, SerializedIkTargetBinding, SpriteIk2D, TwoBoneIkChain2D};
pub use sprite_skin::{SharedSpriteSkeleton2D, SpritePartMember2D, SpriteRigAssets2D, SpriteSkin2D, SpriteSkinPose2D};
mod sorting_group;
pub use sorting_group::{SortingGroup, SortingGroups2D, World2dSortStep, World2dStepKind};
pub mod trail_2d;
mod line_renderer_2d;
pub use line_renderer_2d::{ExtractedLineRenderer2D, LineBeveledJoin2D, LineGeometry2D, LineRenderer2D, LineRenderer2DDiagnostic};
pub use trail_2d::{TrailRenderer2D, TrailRuntime2D};
pub use sprite_pass::{ExtractedSprite, SpriteAdaptivePreview, SpriteGeometryReadout, SpriteRenderer, SpriteSortKey, SpriteTexture, World2dDrawKind, World2dOrder, World2dSortKey, world_sort_key};
pub use sprite_mask::{ExtractedSpriteMask2D, SpriteMask2D, SpriteMaskBoundary2D, SpriteMaskDiagnostic, SpriteMaskGeometry, SpriteMaskInteraction, SpriteMaskIssue, SpriteMaskPreviewSample, SpriteMaskRange2D, SpriteMaskSampleInfo, SpriteMaskSortPair};
pub use primitives::{
    builtin_mesh_aabb, builtin_mesh_metadata, builtin_meshes, create_capsule_mesh, create_cube_mesh, create_cylinder_mesh,
    create_plane_mesh, create_quad_mesh, create_sphere_mesh, extract_wireframe_indices,
    MeshMetadata,
};
pub use textures::{
    decode_radiance_hdr_rgba32f, prepare_environment_hdr_f16, prepare_environment_hdr_f16_with_sun_exclusion, prepare_texture_mips_rgba,
    prepared_env_hdr_byte_len, prepared_mip_chain_byte_len, MaterialTextureBank,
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
            .insert_resource(ExtractedScene::default())
            .insert_resource(particle_2d_frame::ExtractedParticles2D::default())
            .add_systems(Stage::RenderExtract, particle_2d_frame::extract_particles_2d)
            .add_systems(Stage::RenderExtract, extract_scene_system);
    }
}
