//! Incremental ECS -> RenderWorld extraction (`Camera3D`, `MeshRenderer`, lights, `DebugViewMode`).

use crate::pbr_resources::MAX_DRAWS;
use crate::lod_group::{ExtractedLodGroups, LodQueries};
use crate::skinning_3d::{extract_skin, ExtractedSkin, SkinAssetIdentity, SkinnedMesh3D};
use me_anim::{Skeleton, SkinMatrices, SkinMatrixGpu};

use crate::pipeline_asset::RenderPipelineAsset;
use crate::QuadVisualOverrides2D;
use crate::{SpriteRenderer, SpriteRigAssets2D, SpriteSkin2D};
use crate::sprite_pass::{extract_sprites, ExtractedSprite, SpriteQuery};
use crate::extract_lighting_2d::{ExtractedLighting2D, LightingQueries2D};
use crate::tilemap::{ExtractedTilemaps, TilemapQueries};
use me_base::{Mat4, Vec3, Vec4};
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

#[derive(Component, Clone, Copy, Debug)]
pub struct DirectionalLight {
    pub color: [f32; 3],
    pub intensity: f32,
    pub cast_shadows: bool,
}

impl Default for DirectionalLight {
    fn default() -> Self {
        Self {
            color: [1.0, 0.96, 0.88],
            intensity: 3.2,
            cast_shadows: true,
        }
    }
}

#[derive(Component, Clone, Copy, Debug)]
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
    pub shading_model: u32, // 0=PBR, 1=Toon, 2=Unlit, 3=Standard
    pub albedo_tex: u32,    // Layer index into MaterialTextureBank (0 = solid white)
    pub normal_tex: u32,    // Layer index into MaterialTextureBank (0 = flat normal)
    pub orm_tex: u32,       // Layer index into MaterialTextureBank (0 = AO=1, Rough=1, Metal=1)
    pub emissive_tex: u32,  // Layer index into MaterialTextureBank (0 = solid white)
    pub alpha_cutoff: f32,  // 0.0 = opaque; >0.0 = alpha cutout threshold (e.g. 0.5)
    pub double_sided: bool, // true = disable backface culling & flip back normal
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
    pub mesh_id: u32,
    pub model: Mat4,
    pub base_color: [f32; 4],
    pub metallic_roughness_model: [f32; 4],
    pub emissive: [f32; 4],
    pub uv_scale_offset: [f32; 4],
    pub render_flags: [f32; 4], // x=receive_shadows(1/0), y=normal_scale, z=cast_shadows_mode, w=transparent(1/0)
    pub tex_extra: [f32; 4],    // x=orm_tex, y=emissive_tex, z=alpha_cutoff, w=double_sided(1/0)
    pub skin: Option<ExtractedSkin>,
}

impl ExtractedMeshDraw {
    pub fn is_transparent(&self) -> bool {
        self.render_flags[3] > 0.5
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ExtractedDirLight {
    pub direction: Vec3,
    pub color: Vec3,
    pub intensity: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct ExtractedPointLight {
    pub position: Vec3,
    pub range: f32,
    pub color: Vec3,
    pub intensity: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneEnvironment {
    pub ambient_intensity: f32,
    pub ibl_intensity: f32,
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

impl Default for SceneEnvironment {
    fn default() -> Self {
        Self {
            ambient_intensity: 1.0,
            ibl_intensity: 0.45,
            fog_enabled: false,
            fog_color: [0.42, 0.48, 0.58],
            fog_density: 0.015,
            exposure_ev: 0.0,
            bloom_enabled: true,
            bloom_intensity: 0.18,
            bloom_threshold: 1.45,
            ssao_enabled: true,
            ssao_radius: 0.38,
        }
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
    pub draws: Vec<ExtractedMeshDraw>,
    /// Per-frame member ownership and availability candidates, shared by viewport snapshots.
    pub lod_groups: ExtractedLodGroups,
    pub sprites: Vec<ExtractedSprite>,
    pub sprite_masks: Vec<crate::ExtractedSpriteMask2D>,
    pub sprite_mask_receivers: std::collections::HashMap<Entity, crate::SpriteMaskInteraction>,
    pub trails_2d: Vec<crate::trail_2d::ExtractedTrail2D>,
    pub lines_2d: Vec<crate::ExtractedLineRenderer2D>,
    /// Bounded validation messages from the latest extraction.
    pub line_diagnostics_2d: Vec<crate::LineRenderer2DDiagnostic>,
    pub sorting_groups_2d: crate::SortingGroups2D,
    pub particle_draws_2d: crate::particle_2d_frame::ParticleDrawFrame2D,
    pub particle_draws_3d: crate::particle_3d_frame::ParticleDrawFrame3D,
    pub tilemaps: ExtractedTilemaps,
    pub lighting_2d: ExtractedLighting2D,
    /// CPU pose candidates. Submission packs resident draws against the device limit.
    pub skin_matrices: Vec<SkinMatrixGpu>,
}

impl Default for ExtractedScene {
    fn default() -> Self {
        Self {
            camera: ExtractedCamera::default(), active_camera: None, uses_runtime_display: false, aspect: 0.0,
            debug_mode: DebugViewMode::default(), env: SceneEnvironment::default(), pipeline: RenderPipelineAsset::default(),
            dir_light: None, point_lights: Vec::new(), draws: Vec::new(), lod_groups: Default::default(), sprites: Vec::new(), sprite_masks: Vec::new(), sprite_mask_receivers: Default::default(),
            trails_2d: Vec::new(), lines_2d: Vec::new(), line_diagnostics_2d: Vec::new(), sorting_groups_2d: Default::default(),
            particle_draws_2d: Default::default(), tilemaps: ExtractedTilemaps::default(), lighting_2d: ExtractedLighting2D::default(),
            particle_draws_3d: Default::default(),
            skin_matrices: vec![SkinMatrixGpu::IDENTITY],
        }
    }
}

impl ExtractedScene {
    pub(crate) fn has_3d_draws(&self) -> bool { !self.draws.is_empty() || !self.particle_draws_3d.is_empty() }

    /// Standalone 3D PBR Material Preview Sphere scene for the Inspector `Preview` viewport.
    pub fn material_preview(mr: Option<MeshRenderer>, aspect: f32) -> Self {
        Self::interactive_preview(1, mr, 0.0, 0.18, 1.0, 0.5, Vec3::ZERO, DebugViewMode::Lit, aspect)
    }

    /// Interactive orbitable 3D Mesh / Material Preview scene auto-framed to `(center, radius)`.
    #[allow(clippy::too_many_arguments)]
    pub fn interactive_preview(
        mesh_id: u32,
        mr: Option<MeshRenderer>,
        yaw: f32,
        pitch: f32,
        zoom: f32,
        radius: f32,
        center: Vec3,
        debug_mode: DebugViewMode,
        aspect: f32,
    ) -> Self {
        let mat = mr.unwrap_or(MeshRenderer {
            mesh_id,
            base_color: [0.85, 0.84, 0.80, 1.0],
            metallic: 0.15,
            roughness: 0.42,
            ..Default::default()
        });
        let norm_scale = 0.58 / radius.max(0.05);
        let model = Mat4::from_scale(Vec3::splat(norm_scale))
            * Mat4::from_rotation_y(yaw)
            * Mat4::from_rotation_x(pitch)
            * Mat4::from_translation(-center);
        let dist = (2.25 * zoom).clamp(0.9, 8.0);
        let eye = Vec3::new(0.0, 0.16, dist);
        let view = glam::camera::rh::view::look_at_mat4(eye, Vec3::ZERO, Vec3::Y);
        let proj = glam::camera::rh::proj::directx::perspective(
            34.0f32.to_radians(),
            aspect.max(0.25),
            0.05,
            50.0,
        );
        Self {
            camera: ExtractedCamera {
                view,
                proj,
                position: eye,
                clear_color: [0.0012, 0.0015, 0.0022, 1.0],
                projection: CameraProjection::Perspective,
                clear_flags: CameraClearFlags::Skybox,
                pixel_perfect_2d: None,
                camera_follow_bounds: None,
            },
            active_camera: None,
            uses_runtime_display: false,
            aspect: aspect.max(0.25),
            debug_mode,
            env: SceneEnvironment {
                ibl_intensity: 0.55,
                bloom_enabled: false,
                fog_enabled: false,
                ..SceneEnvironment::default()
            },
            pipeline: RenderPipelineAsset {
                render_scale: 1.0,
                main_light_shadow_resolution: crate::pipeline_asset::ShadowResolution::Res1024,
                additional_light_shadows: false,
                ssao_full_resolution: false,
                ..RenderPipelineAsset::default()
            },
            dir_light: Some(ExtractedDirLight {
                direction: Vec3::new(-0.55, -0.72, -0.42).normalize(),
                color: Vec3::new(1.0, 0.97, 0.92),
                intensity: 3.4,
            }),
            point_lights: vec![
                ExtractedPointLight {
                    position: Vec3::new(-2.2, 1.2, 1.8),
                    range: 10.0,
                    color: Vec3::new(0.45, 0.68, 1.0),
                    intensity: 5.5,
                },
                ExtractedPointLight {
                    position: Vec3::new(2.0, -0.8, 1.5),
                    range: 10.0,
                    color: Vec3::new(1.0, 0.72, 0.52),
                    intensity: 4.2,
                },
            ],
            sprites: Vec::new(),
            sprite_masks: Vec::new(),
            sprite_mask_receivers: Default::default(),
            trails_2d: Vec::new(), lines_2d: Vec::new(), line_diagnostics_2d: Vec::new(), sorting_groups_2d: Default::default(),
            particle_draws_2d: Default::default(),
            particle_draws_3d: Default::default(),
            tilemaps: ExtractedTilemaps::default(),
            lighting_2d: ExtractedLighting2D::default(),
            skin_matrices: vec![SkinMatrixGpu::IDENTITY],
            lod_groups: Default::default(),
            draws: vec![ExtractedMeshDraw {
                entity: Entity::PLACEHOLDER,
                stable_id: None,
                mesh_id,
                skin: None,
                model,
                base_color: mat.base_color,
                metallic_roughness_model: [
                    mat.metallic.clamp(0.0, 1.0),
                    mat.roughness.clamp(0.04, 1.0),
                    mat.shading_model as f32,
                    mat.albedo_tex as f32,
                ],
                emissive: [mat.emissive[0], mat.emissive[1], mat.emissive[2], mat.normal_tex as f32],
                uv_scale_offset: [mat.uv_tiling[0], mat.uv_tiling[1], mat.uv_offset[0], mat.uv_offset[1]],
                render_flags: [
                    if mat.receive_shadows { 1.0 } else { 0.0 },
                    mat.normal_scale,
                    ShadowCastingMode::On as u8 as f32,
                    if mat.transparent { 1.0 } else { 0.0 },
                ],
                tex_extra: [
                    mat.orm_tex as f32,
                    mat.emissive_tex as f32,
                    mat.alpha_cutoff,
                    if mat.double_sided { 1.0 } else { 0.0 },
                ],
            }],
        }
    }

}

#[derive(me_ecs::bevy_ecs::system::SystemParam)]
#[doc(hidden)]
pub struct MeshQueries<'w, 's> {
    renderers: Query<'w, 's, (Entity, &'static MeshRenderer, &'static WorldTransform, Option<&'static SkinnedMesh3D>, Option<&'static SkinMatrices>, Option<&'static Skeleton>, Option<&'static SceneRecordId>)>,
    lod: LodQueries<'w, 's>,
}

/// Editor opt-in to retain an authoritative scene alongside the Game extraction during Play.
#[derive(Resource, Default)]
pub struct AuthoritativeScene(Option<ExtractedScene>);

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
    trails: crate::trail_2d::TrailQuery<'w, 's>,
    lines: crate::line_renderer_2d::LineQuery<'w, 's>,
    trail_runtime: Option<Res<'w, crate::TrailRuntime2D>>,
    sorting_groups: crate::sorting_group::SortingGroupQueries<'w, 's>,
    cameras: Query<'w, 's, (Entity, &'static Camera3D, &'static WorldTransform, Option<&'static crate::CameraFollow2D>), (Without<crate::VirtualCamera2D>, Without<crate::render_texture::CameraTargetTexture>)>,
    dir_lights: Query<'w, 's, (Entity, &'static DirectionalLight, &'static WorldTransform)>,
    point_lights: Query<'w, 's, (Entity, &'static PointLight, &'static WorldTransform)>,
    meshes: MeshQueries<'w, 's>,
    sprites: SpriteQuery<'w, 's>,
    masks: crate::sprite_mask::SpriteMaskQuery<'w, 's>,
    skins: Query<'w, 's, (Entity, &'static SpriteSkin2D, Option<&'static SpriteRenderer>)>,
    visuals: Option<Res<'w, QuadVisualOverrides2D>>,
    tilemaps: TilemapQueries<'w, 's>,
    lighting: LightingQueries2D<'w, 's>,
}

pub fn extract_scene_system(mut out: ResMut<ExtractedScene>, pipe: Option<Res<RenderPipelineAsset>>, mut queries: SceneQueries,
    display: Option<Res<RuntimeDisplayTransforms>>, authority: Option<ResMut<AuthoritativeScene>>, mut rigs: Option<ResMut<SpriteRigAssets2D>>,
) {
    me_base::profile_function!();
    if let Some(rigs) = &mut rigs { rigs.update_diagnostics(&queries.skins, true); }
    if let Some(p) = pipe {
        out.pipeline = *p;
    }
    let display = display.as_deref();
    extract_scene(&mut out, &mut queries, display, rigs.as_deref());
    queries.tilemaps.extract(&mut out.tilemaps, &queries.hierarchy, display);
    if let Some(mut authority) = authority {
        if display.is_some() {
            let scene = authority.0.get_or_insert_with(ExtractedScene::default);
            scene.aspect = out.aspect;
            scene.debug_mode = out.debug_mode;
            scene.pipeline = out.pipeline;
            extract_scene(scene, &mut queries, None, rigs.as_deref());
            scene.tilemaps.clone_from(&out.tilemaps);
            queries.tilemaps.restore_authoritative_geometry(&mut scene.tilemaps);
        } else { authority.0 = None; }
    }
}

fn extract_scene(out: &mut ExtractedScene, queries: &mut SceneQueries, display: Option<&RuntimeDisplayTransforms>, rigs: Option<&SpriteRigAssets2D>) {
    let SceneQueries { hierarchy, cameras, dir_lights, point_lights, meshes, sprites, masks, visuals, lighting, trails, lines, trail_runtime, sorting_groups, .. } = queries;
    out.uses_runtime_display = display.is_some();
    let aspect = if out.aspect > 0.0 { out.aspect.max(0.05) } else { 16.0 / 9.0 };
    let active_camera = cameras.iter().find(|(entity, cam, ..)| cam.active && hierarchy.is_active(*entity));
    out.active_camera = active_camera.map(|(entity, ..)| entity);
    out.camera = active_camera.map_or_else(ExtractedCamera::default, |(entity, cam, wt, follow)| {
        ExtractedCamera::from_component(cam, display_transform(display, entity, wt), aspect, follow.and_then(|follow| follow.active_bounds(cam)))
    });

    out.dir_light = dir_lights.iter().next().map(|(entity, dl, wt)| {
        let m = display_transform(display, entity, wt).to_mat4();
        let d = (m * Vec4::new(0.0, 0.0, -1.0, 0.0)).truncate();
        let dir = if d.length_squared() < 1e-4 || (d.x.abs() < 1e-3 && d.y.abs() < 1e-3) {
            Vec3::new(-0.45, -0.82, -0.35).normalize()
        } else {
            d.normalize()
        };
        ExtractedDirLight {
            direction: dir,
            color: Vec3::from_array(dl.color),
            intensity: if dl.cast_shadows { dl.intensity } else { dl.intensity * 0.9999 },
        }
    });

    out.point_lights.clear();
    for (entity, pl, wt) in point_lights.iter() {
        out.point_lights.push(ExtractedPointLight {
            position: display_transform(display, entity, wt).translation(),
            range: pl.range,
            color: Vec3::from_array(pl.color),
            intensity: pl.intensity,
        });
    }

    out.lod_groups = meshes.lod.extract(hierarchy, display);
    out.draws.clear();
    out.skin_matrices.clear();
    out.skin_matrices.push(SkinMatrixGpu::IDENTITY);
    let mut ordinary_draws = 0;
    for (entity, mr, wt, skin, matrices, skeleton, stable_id) in &meshes.renderers {
        if !mr.enabled || mr.mesh_id == u32::MAX || !hierarchy.is_active(entity) {
            continue;
        }
        let skin = skin.filter(|_| ordinary_draws < MAX_DRAWS).map(|binding| {
            let palette = matrices.map_or(&[][..], |matrices| matrices.palette.as_slice());
            let asset = SkinAssetIdentity::new(binding.model_guid, &binding.model_path);
            extract_skin(&mut out.skin_matrices, asset, binding.enabled, palette, skeleton.map(|skeleton| skeleton.joints.len()))
        });
        ordinary_draws += usize::from(!out.lod_groups.owns(entity));
        out.draws.push(ExtractedMeshDraw {
            entity,
            stable_id: stable_id.map(|id| id.0),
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
        });
    }
    extract_sprites(&mut out.sprites, &mut out.sprite_mask_receivers, sprites, hierarchy, display, visuals.as_deref(), rigs);
    crate::sprite_mask::extract_masks(&mut out.sprite_masks, masks, hierarchy, display);
    crate::trail_2d::extract_trails(&mut out.trails_2d, trails, trail_runtime.as_deref(), hierarchy);
    crate::line_renderer_2d::extract_lines(&mut out.lines_2d, &mut out.line_diagnostics_2d, lines, hierarchy, display);
    sorting_groups.extract(&mut out.sorting_groups_2d, hierarchy);
    let groups = &out.sorting_groups_2d;
    if !groups.is_empty() {
        use crate::{World2dDrawKind, World2dOrder};
        out.sprites.retain(|sprite| groups.includes(sprite.entity));
        let order = |sprite: &crate::ExtractedSprite| World2dOrder::new(sprite.sort_key, sprite.entity, World2dDrawKind::Sprite);
        out.sprites.sort_by(|a, b| groups.compare(order(a), order(b)));
    }
    out.particle_draws_2d = Default::default();
    out.particle_draws_3d = Default::default();
    lighting.extract(&mut out.lighting_2d, hierarchy, display);
}
