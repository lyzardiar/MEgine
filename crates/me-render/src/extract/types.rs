#[cfg(all(feature = "anim", feature = "assets"))]
use crate::skinning_3d::ExtractedSkin;
use me_base::{Mat4, Vec3};
use me_ecs::{Component, Entity, WorldTransform};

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
    Roughness = 7,
    Metallic = 8,
    AmbientOcclusion = 9,
    Emission = 10,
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

#[derive(Clone, Debug)]
pub struct ExtractedMeshDraw {
    pub entity: Entity,
    pub stable_id: Option<u64>,
    /// The author enabled dynamic occlusion on a non-static scene object.
    pub dynamic_occlusion: bool,
    /// The author kept occlusion culling enabled on a static (`SceneStatic`) object.
    pub static_occlusion: bool,
    pub mesh_id: u32,
    pub model: Mat4,
    pub base_color: [f32; 4],
    pub metallic_roughness_model: [f32; 4],
    pub emissive: [f32; 4],
    pub uv_scale_offset: [f32; 4],
    pub render_flags: [f32; 4], // x=receive_shadows(1/0), y=normal_scale, z=cast_shadows_mode, w=transparent(1/0)
    pub tex_extra: [f32; 4],    // x=orm_tex, y=emissive_tex, z=alpha_cutoff, w=double_sided(1/0)
    pub wind_sway: [f32; 4],    // x=bend_amp, y=flutter_amp, z=height_pivot_y, w=phase_offset
    pub clearcoat_aniso: [f32; 4],   // x=clearcoat, y=clearcoat_roughness, z=anisotropy, w=anisotropy_rotation
    pub subsurface_color: [f32; 4],  // rgb=linear subsurface tint, w=subsurface_strength
    pub subsurface_params: [f32; 4], // x=wrap, y=thickness, z=clearcoat_normal_tex_layer, w=reserved
    #[cfg(all(feature = "anim", feature = "assets"))]
    pub skin: Option<ExtractedSkin>,
    pub morph_weights: Vec<f32>,
    pub custom_params: [[f32; 4]; 4],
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
    #[serde(default, skip_serializing_if = "crate::DofSettings::is_default")]
    pub dof: crate::DofSettings,
    #[serde(default, skip_serializing_if = "crate::MotionBlurSettings::is_default")]
    pub motion_blur: crate::MotionBlurSettings,
    #[serde(default, skip_serializing_if = "crate::ColorGradingSettings::is_default")]
    pub color_grading: crate::ColorGradingSettings,
    #[serde(default, skip_serializing_if = "crate::VignetteSettings::is_default")]
    pub vignette: crate::VignetteSettings,
    #[serde(default, skip_serializing_if = "crate::ProceduralSkySettings::is_default")]
    pub procedural_sky: crate::ProceduralSkySettings,
    #[serde(default, skip_serializing_if = "crate::FoliageWindSettings::is_default")]
    pub foliage_wind: crate::FoliageWindSettings,
    #[serde(default, skip_serializing_if = "crate::TransparencyMode::is_default")]
    pub transparency_mode: crate::TransparencyMode,
    #[serde(default, skip_serializing_if = "crate::SsrSettings::is_default")]
    pub ssr: crate::SsrSettings,
    #[serde(default, skip_serializing_if = "crate::VolumetricFogSettings::is_default")]
    pub volumetric_fog: crate::VolumetricFogSettings,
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
            dof: crate::DofSettings::default(),
            motion_blur: crate::MotionBlurSettings::default(),
            color_grading: crate::ColorGradingSettings::default(),
            vignette: crate::VignetteSettings::default(),
            procedural_sky: crate::ProceduralSkySettings::default(),
            foliage_wind: crate::FoliageWindSettings::default(),
            transparency_mode: crate::TransparencyMode::default(),
            ssr: crate::SsrSettings::default(),
            volumetric_fog: crate::VolumetricFogSettings::default(),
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

    #[cfg(feature = "ron-format")]
    #[test]
    fn scene_env_color_grading_and_vignette_omitted_when_default() {
        let env = SceneEnvironment::default();
        let text = ron::to_string(&env).unwrap();
        assert!(!text.contains("color_grading"));
        assert!(!text.contains("vignette"));
        assert_eq!(ron::from_str::<SceneEnvironment>(&text).unwrap(), env);
    }
}
