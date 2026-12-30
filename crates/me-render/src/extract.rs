//! Incremental ECS -> RenderWorld extraction (`Camera3D`, `MeshRenderer`, lights, `DebugViewMode`).

mod preview;

use crate::pbr_resources::MAX_DRAWS;
use crate::lod_group::{ExtractedLodGroups, LodQueries};
#[cfg(all(feature = "anim", feature = "assets"))]
use crate::skinning_3d::{extract_skin, ExtractedSkin, SkinAssetIdentity, SkinnedMesh3D};
#[cfg(feature = "anim")]
use me_anim::{Skeleton, SkinMatrices, SkinMatrixGpu};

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
use me_base::{Mat4, Vec3};
use crate::lights_3d::{ExtractedSpotLight, LightingQueries3D, PointLightSource};
use me_ecs::transform::RuntimeDisplayTransforms;
use me_ecs::{Component, Entity, Query, Res, ResMut, Resource, SceneHierarchy, SceneRecordId, Without, World, WorldTransform};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u32)]
pub enum DebugViewMode {
    #[default]
    Lit = 0,
    Albedo = 1,
    Normal = 2,
    Depth = 3,
    Wireframe = 4,
    Overdraw = 5,
    ShadedWireframe = 6,
}

/// Unity-aligned shadow casting mode on `MeshRenderer`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum ShadowCastingMode {
    Off = 0,
    #[default]
    On = 1,
    TwoSided = 2,
    ShadowsOnly = 3,
}

impl ShadowCastingMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::On => "On",
            Self::TwoSided => "Two Sided",
            Self::ShadowsOnly => "Shadows Only",
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Off,
            2 => Self::TwoSided,
            3 => Self::ShadowsOnly,
            _ => Self::On,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum CameraProjection {
    #[default]
    Perspective,
    Orthographic,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum CameraClearFlags {
    #[default]
    Skybox,
    SolidColor,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct Camera3D {
    #[serde(default)]
    pub projection: CameraProjection,
    #[serde(default = "default_ortho_size")]
    pub orthographic_size: f32,
    #[serde(default)]
    pub clear_flags: CameraClearFlags,
    #[serde(default)]
    pub pixel_perfect_2d: Option<crate::PixelPerfectCamera2D>,
    pub fov_y_degrees: f32,
    pub near: f32,
    pub far: f32,
    pub clear_color: [f32; 4],
    pub active: bool,
}

fn default_ortho_size() -> f32 { 5.0 }

impl Default for Camera3D {
    fn default() -> Self {
        Self {
            projection: CameraProjection::default(),
            orthographic_size: default_ortho_size(),
            clear_flags: CameraClearFlags::default(),
            pixel_perfect_2d: None,
            fov_y_degrees: 60.0,
            near: 0.1,
            far: 500.0,
            clear_color: [0.06, 0.08, 0.12, 1.0],
            active: true,
        }
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(rename = "SerializedDirLight")]
pub struct DirectionalLight {
    pub color: [f32; 3],
    pub intensity: f32,
    pub cast_shadows: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_strength: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_distance: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_bias: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_normal_bias: Option<f32>,
}

impl Default for DirectionalLight {
    fn default() -> Self {
        Self {
            color: [1.0, 0.96, 0.88],
            intensity: 3.2,
            cast_shadows: true,
            shadow_strength: None,
            shadow_distance: None,
            shadow_bias: None,
            shadow_normal_bias: None,
        }
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct PointLight {
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
}

impl Default for PointLight {
    fn default() -> Self {
        Self {
            color: [1.0, 0.8, 0.5],
            intensity: 8.0,
            range: 12.0,
        }
    }
}

/// Identifies a mesh slot registered in `SceneRenderer`'s `MegaBuffer` + Unity MeshRenderer & Material parameters.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct MeshRenderer {
    pub mesh_id: u32,
    pub enabled: bool,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub shading_model: u32, // 0=PBR, 1=Toon, 2=Unlit, 3=Standard, 4=PBR Foliage
    pub albedo_tex: u32,    // Layer index into MaterialTextureBank (0 = solid white)
    pub normal_tex: u32,    // Layer index into MaterialTextureBank (0 = flat normal)
    pub orm_tex: u32,       // Layer index into MaterialTextureBank (0 = AO=1, Rough=1, Metal=1)
    pub emissive_tex: u32,  // Layer index into MaterialTextureBank (0 = solid white)
    pub alpha_cutoff: f32,  // 0.0 = opaque; >0.0 = alpha cutout threshold (e.g. 0.5)
    pub double_sided: bool, // true = disable backface culling
    pub transparent: bool,  // true = alpha-blended pass (depth write off, sorted after opaques)
    pub normal_scale: f32,
    pub uv_tiling: [f32; 2],
    pub uv_offset: [f32; 2],
    pub cast_shadows: ShadowCastingMode,
    pub receive_shadows: bool,
    pub dynamic_occlusion: bool,
}

impl Default for MeshRenderer {
    fn default() -> Self {
        Self {
            mesh_id: 0,
            enabled: true,
            base_color: [0.8, 0.8, 0.85, 1.0],
            metallic: 0.1,
            roughness: 0.45,
            emissive: [0.0; 3],
            shading_model: 0,
            albedo_tex: 0,
            normal_tex: 0,
            orm_tex: 0,
            emissive_tex: 0,
            alpha_cutoff: 0.0,
            double_sided: false,
            transparent: false,
            normal_scale: 1.0,
            uv_tiling: [1.0, 1.0],
            uv_offset: [0.0, 0.0],
            cast_shadows: ShadowCastingMode::On,
            receive_shadows: true,
            dynamic_occlusion: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtractedCamera {
    pub view: Mat4,
    pub proj: Mat4,
    pub position: Vec3,
    pub clear_color: [f32; 4],
    pub projection: CameraProjection,
    pub clear_flags: CameraClearFlags,
    pub pixel_perfect_2d: Option<crate::PixelPerfectCamera2D>,
    pub camera_follow_bounds: Option<me_base::camera_follow_2d::FollowBounds2D>,
}

impl ExtractedCamera {
    pub fn from_pose_perspective(pos: Vec3, forward: Vec3, up: Vec3, fov_deg: f32, aspect: f32, near: f32, far: f32) -> Self {
        Self {
            view: glam::camera::rh::view::look_at_mat4(pos, pos + forward, up),
            proj: glam::camera::rh::proj::directx::perspective(
                fov_deg.clamp(15.0, 140.0).to_radians(),
                aspect.clamp(0.25, 4.0),
                near.max(0.01),
                far.max(near + 1.0),
            ),
            position: pos,
            clear_color: [0.0, 0.0, 0.0, 0.0],
            projection: CameraProjection::Perspective,
            clear_flags: CameraClearFlags::Skybox,
            pixel_perfect_2d: None,
            camera_follow_bounds: None,
        }
    }

    pub fn from_pose_ortho(pos: Vec3, forward: Vec3, up: Vec3, half_h: f32, aspect: f32) -> Self {
        let hh = half_h.max(0.2);
        let hw = hh * aspect.clamp(0.25, 4.0);
        Self {
            view: glam::camera::rh::view::look_at_mat4(pos, pos + forward, up),
            proj: glam::camera::rh::proj::directx::orthographic(-hw, hw, -hh, hh, -200.0, 500.0),
            position: pos,
            clear_color: [0.0, 0.0, 0.0, 0.0],
            projection: CameraProjection::Orthographic,
            clear_flags: CameraClearFlags::Skybox,
            pixel_perfect_2d: None,
            camera_follow_bounds: None,
        }
    }

    pub fn from_component(cam: &Camera3D, wt: &WorldTransform, aspect: f32, camera_follow_bounds: Option<me_base::camera_follow_2d::FollowBounds2D>) -> Self {
        let m = wt.to_mat4();
        let pos = m.w_axis.truncate();
        let forward = -m.z_axis.truncate().normalize_or_zero();
        let up = m.y_axis.truncate().normalize_or_zero();
        let f = if forward.length_squared() < 1e-4 { -Vec3::Z } else { forward };
        let u = if up.length_squared() < 1e-4 { Vec3::Y } else { up };
        let near = cam.near.max(0.01);
        let far = cam.far.max(near + 0.01);
        let proj = match cam.projection {
            CameraProjection::Perspective => glam::camera::rh::proj::directx::perspective(cam.fov_y_degrees.clamp(15.0, 140.0).to_radians(), aspect, near, far),
            CameraProjection::Orthographic => {
                let hh = if camera_follow_bounds.is_some() { crate::camera_follow::orthographic_half_height(cam) } else { cam.orthographic_size.clamp(0.01, 10000.0) };
                let hw = hh * aspect.max(0.05);
                glam::camera::rh::proj::directx::orthographic(-hw, hw, -hh, hh, near, far)
            }
        };
        Self { view: glam::camera::rh::view::look_at_mat4(pos, pos + f, u), proj, position: pos,
            clear_color: cam.clear_color, projection: cam.projection, clear_flags: cam.clear_flags, pixel_perfect_2d: cam.pixel_perfect_2d, camera_follow_bounds }
    }

    /// Uses the actual render target aspect for scene orthographic cameras.
    pub(crate) fn projection_for_target(&self, width: u32, height: u32) -> Mat4 {
        let mut proj = self.proj;
        if self.projection == CameraProjection::Orthographic {
            let aspect = width as f32 / height.max(1) as f32;
            let aspect = if self.camera_follow_bounds.is_some() { aspect } else { aspect.max(0.05) };
            proj.x_axis.x = proj.y_axis.y / aspect;
        }
        proj
    }
}

impl Default for ExtractedCamera {
    fn default() -> Self {
        let eye = Vec3::new(4.0, 3.0, 6.0);
        Self {
            view: glam::camera::rh::view::look_at_mat4(eye, Vec3::ZERO, Vec3::Y),
            proj: glam::camera::rh::proj::directx::perspective(60.0f32.to_radians(), 16.0 / 9.0, 0.1, 500.0),
            position: eye,
            clear_color: [0.06, 0.08, 0.12, 1.0],
            projection: CameraProjection::Perspective,
            clear_flags: CameraClearFlags::Skybox,
            pixel_perfect_2d: None,
            camera_follow_bounds: None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ExtractedMeshDraw {
    pub entity: Entity,
    pub stable_id: Option<u64>,
    /// The author enabled dynamic occlusion on a non-static scene object.
    pub dynamic_occlusion: bool,
    pub mesh_id: u32,
    pub model: Mat4,
    pub base_color: [f32; 4],
    pub metallic_roughness_model: [f32; 4],
    pub emissive: [f32; 4],
    pub uv_scale_offset: [f32; 4],
    pub render_flags: [f32; 4], // x=receive_shadows(1/0), y=normal_scale, z=cast_shadows_mode, w=transparent(1/0)
    pub tex_extra: [f32; 4],    // x=orm_tex, y=emissive_tex, z=alpha_cutoff, w=double_sided(1/0)
    #[cfg(all(feature = "anim", feature = "assets"))]
    pub skin: Option<ExtractedSkin>,
}

impl ExtractedMeshDraw {
    pub fn is_transparent(&self) -> bool {
        self.render_flags[3] > 0.5
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ExtractedDirLight {
    /// ECS source of the main light, absent for built-in preview lights.
    pub source: Option<Entity>,
    pub direction: Vec3,
    pub color: Vec3,
    pub intensity: f32,
    pub cast_shadows: bool,
    pub shadow_strength: Option<f32>,
    pub shadow_distance: Option<f32>,
    pub shadow_bias: Option<f32>,
    pub shadow_normal_bias: Option<f32>,
}

#[derive(Clone, Copy, Debug)]
pub struct ExtractedPointLight {
    pub position: Vec3,
    pub range: f32,
    pub color: Vec3,
    pub intensity: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SceneEnvironment {
    #[serde(default = "default_enabled")]
    pub background_enabled: bool,
    /// None follows the legacy IBL-dependent sky brightness. Zero is a black HDR backdrop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_intensity: Option<f32>,
    #[serde(default = "default_enabled")]
    pub tone_mapping: bool,
    pub ambient_intensity: f32,
    pub ibl_intensity: f32,
    #[serde(default = "default_emissive_scale", skip_serializing_if = "is_default_emissive_scale")]
    pub emissive_scale: f32,
    pub fog_enabled: bool,
    pub fog_color: [f32; 3],
    pub fog_density: f32,
    pub exposure_ev: f32,
    pub bloom_enabled: bool,
    pub bloom_intensity: f32,
    pub bloom_threshold: f32,
    pub ssao_enabled: bool,
    pub ssao_radius: f32,
}

fn default_enabled() -> bool { true }
fn default_emissive_scale() -> f32 { 1.0 }
fn is_default_emissive_scale(scale: &f32) -> bool { *scale == default_emissive_scale() }

impl SceneEnvironment {
    /// Visible HDR radiance multiplier, independent of material reflections when authored.
    pub fn sky_gain(&self) -> f32 {
        if let Some(gain) = self.background_intensity.filter(|gain| gain.is_finite()) {
            gain.clamp(0.0, 16.0)
        } else if self.ibl_intensity <= 0.25 {
            self.ibl_intensity.clamp(0.04, 4.0)
        } else {
            (self.ibl_intensity * 1.05).clamp(0.35, 4.0)
        }
    }

    pub(crate) fn draw_emissive(&self, [r, g, b, normal_layer]: [f32; 4]) -> [f32; 4] {
        let scale = self.emissive_scale;
        [r * scale, g * scale, b * scale, normal_layer]
    }
}

impl Default for SceneEnvironment {
    fn default() -> Self {
        Self {
            background_enabled: true,
            background_intensity: None,
            tone_mapping: true,
            ambient_intensity: 1.0,
            ibl_intensity: 0.85,
            emissive_scale: default_emissive_scale(),
            fog_enabled: false,
            fog_color: [0.58, 0.72, 0.86],
            fog_density: 0.012,
            exposure_ev: 0.0,
            bloom_enabled: true,
            bloom_intensity: 0.22,
            bloom_threshold: 1.15,
            ssao_enabled: true,
            ssao_radius: 0.35,
        }
    }
}

#[cfg(test)]
mod environment_tests {
    use super::SceneEnvironment;

    #[cfg(feature = "ron-format")]
    #[test]
    fn legacy_sky_gain_is_used_only_for_absent_or_nonfinite_values() {
        let legacy = ron::to_string(&SceneEnvironment::default()).unwrap()
            .replace("background_enabled:true,", "").replace("tone_mapping:true,", "");
        let mut env: SceneEnvironment = ron::from_str(&legacy).unwrap();
        assert_eq!(env, SceneEnvironment::default());
        for (ibl, expected) in [(0.0, 0.04), (0.25, 0.25), (0.26, 0.35), (1.0, 1.05), (5.0, 4.0)] {
            env.ibl_intensity = ibl;
            for gain in [None, Some(f32::NAN), Some(f32::INFINITY)] {
                env.background_intensity = gain;
                assert_eq!(env.sky_gain(), expected);
            }
        }
        for (gain, expected) in [(-1.0, 0.0), (0.0, 0.0), (0.9, 0.9), (17.0, 16.0)] {
            env.background_intensity = Some(gain);
            assert_eq!(env.sky_gain(), expected);
        }
    }

    #[cfg(feature = "ron-format")]
    #[test]
    fn scene_emissive_scale_defaults_to_one_and_preserves_normal_texture_layer() {
        let env = SceneEnvironment::default();
        let emissive = [0.25, 0.5, 2.0, 17.0];
        let legacy = ron::to_string(&env).unwrap();
        assert!(!legacy.contains("emissive_scale"));
        assert_eq!(ron::from_str::<SceneEnvironment>(&legacy).unwrap().draw_emissive(emissive), emissive);
        let night = SceneEnvironment { emissive_scale: 1.25, ..env };
        let night = ron::from_str::<SceneEnvironment>(&ron::to_string(&night).unwrap()).unwrap();
        assert_eq!(night.draw_emissive(emissive), [0.3125, 0.625, 2.5, 17.0]);
    }
}

#[derive(Resource, Clone)]
pub struct ExtractedScene {
    pub camera: ExtractedCamera,
    /// The active ECS camera, when one supplied the extracted camera matrices.
    pub active_camera: Option<Entity>,
    /// Canvas and camera stacks use the same transform source as this extraction.
    pub uses_runtime_display: bool,
    pub aspect: f32,
    pub debug_mode: DebugViewMode,
    pub env: SceneEnvironment,
    pub pipeline: RenderPipelineAsset,
    pub dir_light: Option<ExtractedDirLight>,
    pub point_lights: Vec<ExtractedPointLight>,
    pub point_light_sources: Vec<PointLightSource>,
    pub spot_lights: Vec<ExtractedSpotLight>,
    pub draws: Vec<ExtractedMeshDraw>,
    #[cfg(feature = "assets")]
    pub preview_model_sections: Option<crate::pbr_pipeline::PreviewModelSections>,
    #[cfg(feature = "surface-shader")]
    pub surface_shaders: Option<std::sync::Arc<SurfaceShaderAssignments>>,
    /// Simulation time is snapshotted with the view, including during pause and fixed steps.
    #[cfg(feature = "surface-shader")]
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
            camera: ExtractedCamera::default(), active_camera: None, uses_runtime_display: false, aspect: 0.0,
            debug_mode: DebugViewMode::default(), env: SceneEnvironment::default(), pipeline: RenderPipelineAsset::default(),
            dir_light: None, point_lights: Vec::new(), point_light_sources: Vec::new(), spot_lights: Vec::new(), draws: Vec::new(), lod_groups: Default::default(), sprites: Vec::new(),
            #[cfg(feature = "assets")]
            preview_model_sections: None,
            #[cfg(feature = "surface-shader")]
            surface_shaders: None,
            #[cfg(feature = "surface-shader")]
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
    /// Whether the extracted output requires 3D drawing, including live 3D particles.
    pub fn has_3d_draws(&self) -> bool {
        #[cfg(feature = "vfx")]
        { return !self.draws.is_empty() || !self.particle_draws_3d.is_empty(); }
        #[cfg(not(feature = "vfx"))]
        { !self.draws.is_empty() }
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
    renderers: Query<'w, 's, (Entity, &'static MeshRenderer, &'static WorldTransform, Option<&'static SkinnedMesh3D>, Option<&'static SkinMatrices>, Option<&'static Skeleton>, Option<&'static SceneRecordId>, Option<&'static me_ecs::SceneStatic>)>,
    #[cfg(not(all(feature = "anim", feature = "assets")))]
    renderers: Query<'w, 's, (Entity, &'static MeshRenderer, &'static WorldTransform, Option<&'static SceneRecordId>, Option<&'static me_ecs::SceneStatic>)>,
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
    #[cfg(feature = "surface-shader")]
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
    meshes: MeshQueries<'w, 's>,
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
    let authority = authority.as_deref_mut().and_then(|authority| {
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
    extract_meshes(&mut out, authority, &queries.meshes, &queries.hierarchy, display);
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
    let authority = authority.as_deref_mut().and_then(|authority| {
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
    extract_meshes(&mut out, authority, &queries.meshes, &queries.hierarchy, display);
}

fn extract_view(out: &mut ExtractedScene, queries: &mut SceneQueries, display: Option<&RuntimeDisplayTransforms>, #[cfg(all(feature = "anim", feature = "assets"))] rigs: Option<&SpriteRigAssets2D>) {
    #[cfg(feature = "surface-shader")]
    { out.surface_time = queries.time.as_ref().map_or(0.0, |clock| clock.elapsed_seconds as f32); }
    let SceneQueries { hierarchy, cameras, lights_3d, sprites, adaptive_preview, lighting, trails, lines, trail_runtime, sorting_groups, .. } = queries;
    out.uses_runtime_display = display.is_some();
    let aspect = if out.aspect > 0.0 { out.aspect.max(0.05) } else { 16.0 / 9.0 };
    let active_camera = cameras.iter().find(|(entity, cam, _, _, virtual_camera)| {
        cam.active && hierarchy.is_active(*entity) && !virtual_camera.is_some_and(|camera| camera.enabled)
    });
    out.active_camera = active_camera.map(|(entity, ..)| entity);
    out.camera = active_camera.map_or_else(ExtractedCamera::default, |(entity, cam, wt, follow, _)| {
        ExtractedCamera::from_component(cam, display_transform(display, entity, wt), aspect, follow.and_then(|follow| follow.active_bounds(cam)))
    });

    lights_3d.extract(out, hierarchy, display);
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
    for (entity, mr, wt, skin, matrices, skeleton, stable_id, is_static) in &meshes.renderers {
        if !mr.enabled || mr.mesh_id == u32::MAX || !hierarchy.is_active(entity) {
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
        };
        if let Some(scene) = authority.as_mut() { scene.draws.push(ExtractedMeshDraw { model: wt.to_mat4(), ..draw }); }
        out.draws.push(draw);
    }
    #[cfg(not(all(feature = "anim", feature = "assets")))]
    for (entity, mr, wt, stable_id, is_static) in &meshes.renderers {
        if !mr.enabled || mr.mesh_id == u32::MAX || !hierarchy.is_active(entity) {
            continue;
        }
        let _ = &mut ordinary_draws;
        let draw = ExtractedMeshDraw {
            entity,
            stable_id: stable_id.map(|id| id.0),
            dynamic_occlusion: mr.dynamic_occlusion && !is_static.is_some_and(|flag| flag.0),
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
        };
        if let Some(scene) = authority.as_mut() { scene.draws.push(ExtractedMeshDraw { model: wt.to_mat4(), ..draw }); }
        out.draws.push(draw);
    }
    // LOD ownership only depends on hierarchy and renderer membership, so both views use the same palette ranges.
    #[cfg(feature = "anim")]
    if let Some(scene) = authority { scene.skin_matrices.clone_from(&out.skin_matrices); }
}

#[cfg(all(test, feature = "surface-shader"))]
mod surface_time_tests;

#[cfg(test)]
#[test]
fn mesh_extraction_keeps_runtime_and_authoritative_view_state() {
    use crate::lod_group::{LodGroup, LodMeshIdentity, LodPlanResources, plan_view};
    use me_base::Vec2;
    use me_ecs::transform::RuntimeDisplayBody2D;
    use me_ecs::{LocalTransform, ParentEntity, SceneActive, Schedule};
    use std::{collections::HashMap, sync::Arc};

    let mut world = World::new();
    world.insert_resource(ExtractedScene::default());
    world.insert_resource(AuthoritativeScene::default());
    let group = world.spawn((LodGroup::default(), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let inactive = world.spawn((SceneActive(false), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let hidden = world.spawn((MeshRenderer::default(), ParentEntity(inactive), WorldTransform::IDENTITY)).id();
    let palette = SkinMatrixGpu::from_mat4(Mat4::from_translation(Vec3::Z));
    let actor = world.spawn((MeshRenderer::default(), LocalTransform::IDENTITY, WorldTransform::IDENTITY, ParentEntity(group),
        SkinnedMesh3D::default(), SkinMatrices { palette: vec![palette], ..Default::default() })).id();
    let static_mesh = world.spawn((MeshRenderer::default(), WorldTransform::IDENTITY)).id();
    let camera = world.spawn((Camera3D { active: true, ..Default::default() }, LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let bodies = HashMap::from([(group, RuntimeDisplayBody2D { position: Vec2::new(3.0, 5.0), angle_delta: 0.0, interpolating: true })]);
    let display = RuntimeDisplayTransforms::sample(&mut world, 0.5, &bodies, &HashMap::from([(camera, Vec2::new(1.0, 2.0))]));
    world.insert_resource(display);
    let mut schedule = Schedule::default();
    schedule.add_systems(extract_scene_system);
    schedule.run(&mut world);

    let game = world.resource::<ExtractedScene>();
    let scene = AuthoritativeScene::get(&world);
    assert!(game.uses_runtime_display);
    assert!(!scene.uses_runtime_display);
    assert_eq!(game.camera.position, Vec3::new(1.0, 2.0, 0.0));
    assert_eq!(scene.camera.position, Vec3::ZERO);
    assert_eq!(game.draws.len(), 2);
    assert!(game.draws.iter().all(|draw| draw.entity != hidden));
    let lod_center = |scene: &ExtractedScene| {
        let resources = LodPlanResources { generation: Arc::new(()), mesh_slots: 1 };
        plan_view(scene, [640, 480], 4096, resources, None, |_| None, |mesh| LodMeshIdentity(u64::from(mesh))).selection(group).unwrap().world_sphere.unwrap().center
    };
    assert_eq!(lod_center(game), [3.0, 5.0, 0.0]);
    assert_eq!(lod_center(scene), [0.0; 3]);
    assert_eq!(scene.draws.len(), game.draws.len());
    for (game_draw, scene_draw) in game.draws.iter().zip(&scene.draws) {
        assert_eq!(game_draw.entity, scene_draw.entity);
        assert_eq!(scene_draw.model, Mat4::IDENTITY);
        if game_draw.entity == actor {
            assert_eq!(game_draw.model.w_axis.truncate(), Vec3::new(3.0, 5.0, 0.0));
            for (view, draw) in [(game, game_draw), (scene, scene_draw)] {
                let skin = draw.skin.unwrap();
                assert_eq!(skin.skin_info(), [1, 1, 0, 0]);
                assert_eq!(skin.draw_palette(&view.skin_matrices, Some(1)).unwrap()[0].cols, palette.cols);
            }
        } else {
            assert_eq!(game_draw.entity, static_mesh);
            assert_eq!(game_draw.model, Mat4::IDENTITY);
        }
    }

    world.get_mut::<MeshRenderer>(actor).unwrap().albedo_tex = 19;
    schedule.run(&mut world);
    for view in [world.resource::<ExtractedScene>(), AuthoritativeScene::get(&world)] {
        assert_eq!(view.draws.iter().find(|draw| draw.entity == actor).unwrap().metallic_roughness_model[3], 19.0);
    }
    world.remove_resource::<RuntimeDisplayTransforms>();
    world.get_mut::<MeshRenderer>(actor).unwrap().enabled = false;
    schedule.run(&mut world);
    let game = world.resource::<ExtractedScene>();
    assert!(!game.uses_runtime_display);
    assert!(std::ptr::eq(game, AuthoritativeScene::get(&world)));
    assert_eq!(game.draws.len(), 1);
    assert_eq!(game.draws[0].entity, static_mesh);
    assert_eq!(game.skin_matrices.len(), 1);
}

#[cfg(all(test, feature = "anim", feature = "assets"))]
#[test]
fn skinned_lod_extraction_selects_its_own_pose_and_material_and_handles_unavailable_skin() {
    use crate::lod_group::{LodGroup, LodLevel, LodMemberIssueKind, LodMemberRef, LodMeshIdentity, LodPlanResources, LodScenePreviewOverride, LodSelectionStatus, lod_skin_issue, plan_view};
    use me_ecs::{ParentEntity, Schedule};
    use std::sync::Arc;

    let mut world = World::new();
    world.insert_resource(ExtractedScene::default());
    let group = world.spawn(WorldTransform::IDENTITY).id();
    let matrix = |translation| WorldTransform { matrix: Mat4::from_translation(translation).to_cols_array() };
    let camera = world.spawn((Camera3D { active: true, fov_y_degrees: 90.0, ..Default::default() }, matrix(Vec3::Z * 1.5))).id();
    let colors = [[1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 1.0], [0.0, 0.0, 1.0, 1.0]];
    let poses = [Vec3::X, Vec3::Y].map(|axis| SkinMatrixGpu::from_mat4(Mat4::from_translation(axis)));
    let members: [Entity; 3] = std::array::from_fn(|index| {
        let mut row = world.spawn((WorldTransform::IDENTITY, ParentEntity(group), SceneRecordId(index as u64 + 1), MeshRenderer {
            mesh_id: index as u32 + 10, base_color: colors[index], albedo_tex: 20 + index as u32, ..Default::default()
        }));
        if let Some(&pose) = poses.get(index) {
            row.insert((SkinnedMesh3D::default(), SkinMatrices { palette: vec![pose; index + 1], ..Default::default() }));
        }
        row.id()
    });
    world.entity_mut(group).insert(LodGroup { local_center: [0.0; 3], local_diameter: 2.0,
        levels: [0.5, 0.25, 0.1].into_iter().enumerate().map(|(index, min_screen_height)| LodLevel {
            min_screen_height, members: vec![LodMemberRef::Resolved { entity: members[index], stable_id: index as u64 + 1 }],
        }).collect(),
    });
    let mut schedule = Schedule::default();
    schedule.add_systems(extract_scene_system);
    let plan = |scene: &ExtractedScene, preview, counts: [Option<u16>; 3]| {
        plan_view(scene, [640, 640], 4096, LodPlanResources { generation: Arc::new(()), mesh_slots: 13 }, preview,
            |draw| lod_skin_issue(scene, draw, counts[(draw.mesh_id - 10) as usize]), |mesh| LodMeshIdentity(u64::from(mesh)))
    };
    let counts = [Some(1), Some(2), None];
    for (index, distance) in [1.5, 3.0, 6.0].into_iter().enumerate() {
        world.entity_mut(camera).insert(matrix(Vec3::Z * distance));
        schedule.run(&mut world);
        let scene = world.resource::<ExtractedScene>();
        let plan = plan(scene, None, counts);
        assert_eq!(plan.selection(group).unwrap().effective_level, Some(index));
        let [draw] = plan.draws() else { panic!("expected one LOD draw"); };
        assert_eq!(draw.entity, members[index]);
        assert_eq!(draw.base_color, colors[index]);
        assert_eq!(draw.metallic_roughness_model[3], 20.0 + index as f32);
        if let Some(joints) = counts[index] {
            let palette = draw.skin.unwrap().draw_palette(&scene.skin_matrices, Some(joints)).unwrap();
            assert!(palette.iter().all(|matrix| matrix.cols == poses[index].cols));
        } else {
            assert!(draw.skin.is_none());
        }
    }

    let forced = Some(LodScenePreviewOverride::Level { group, level: 0 });
    for invalid in [[Some(2), Some(2), None], [None, Some(2), None]] {
        let fallback = plan(world.resource::<ExtractedScene>(), forced, invalid);
        let selection = fallback.selection(group).unwrap();
        assert_eq!((selection.effective_level, selection.status), (Some(1), LodSelectionStatus::Fallback));
        assert_eq!(selection.levels[0].member_issues[0].kind, LodMemberIssueKind::SkinUnavailable);
        assert_eq!(fallback.draws()[0].entity, members[1]);
    }
    world.get_mut::<SkinMatrices>(members[1]).unwrap().palette.clear();
    world.get_mut::<SkinMatrices>(members[0]).unwrap().palette.clear();
    schedule.run(&mut world);
    let fallback = plan(world.resource::<ExtractedScene>(), forced, counts);
    assert_eq!(fallback.selection(group).unwrap().effective_level, Some(2));
    assert_eq!(fallback.draws()[0].entity, members[2]);

    world.get_mut::<SkinnedMesh3D>(members[0]).unwrap().enabled = false;
    schedule.run(&mut world);
    let disabled = plan(world.resource::<ExtractedScene>(), forced, counts);
    assert_eq!(disabled.selection(group).unwrap().effective_level, Some(0));
    assert_eq!(disabled.draws()[0].skin.unwrap().status(), crate::SkinPaletteStatus::Disabled);

    world.get_mut::<SkinnedMesh3D>(members[0]).unwrap().enabled = true;
    world.get_mut::<SkinMatrices>(members[0]).unwrap().palette.push(poses[0]);
    world.entity_mut(group).insert(matrix(Vec3::X * 100.0));
    schedule.run(&mut world);
    let offscreen_reference = plan(world.resource::<ExtractedScene>(), forced, counts);
    assert_eq!(offscreen_reference.selection(group).unwrap().color_visible, Some(true));
    assert!(offscreen_reference.draw_source(members[0]).unwrap().1);
    let static_level = Some(LodScenePreviewOverride::Level { group, level: 2 });
    assert!(!plan(world.resource::<ExtractedScene>(), static_level, counts).draw_source(members[2]).unwrap().1);
}
