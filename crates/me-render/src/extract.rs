//! Incremental ECS -> RenderWorld extraction (`Camera3D`, `MeshRenderer`, lights, `DebugViewMode`).

use me_base::{Mat4, Vec3, Vec4};
use me_ecs::{Component, Entity, Query, ResMut, Resource, WorldTransform};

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
}

#[derive(Component, Clone, Copy, Debug)]
pub struct Camera3D {
    pub fov_y_degrees: f32,
    pub near: f32,
    pub far: f32,
    pub clear_color: [f32; 4],
    pub active: bool,
}

impl Default for Camera3D {
    fn default() -> Self {
        Self {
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

/// Identifies a mesh slot registered in `SceneRenderer`'s `MegaBuffer` + PBR material parameters.
#[derive(Component, Clone, Copy, Debug)]
pub struct MeshRenderer {
    pub mesh_id: u32,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub shading_model: u32, // 0=PBR, 1=Toon, 2=Unlit
    pub albedo_tex: u32,    // Layer index into MaterialTextureBank (0 = solid white)
    pub normal_tex: u32,    // Layer index into MaterialTextureBank (0 = flat normal)
}

impl Default for MeshRenderer {
    fn default() -> Self {
        Self {
            mesh_id: 0,
            base_color: [0.8, 0.8, 0.85, 1.0],
            metallic: 0.1,
            roughness: 0.45,
            emissive: [0.0; 3],
            shading_model: 0,
            albedo_tex: 0,
            normal_tex: 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ExtractedCamera {
    pub view: Mat4,
    pub proj: Mat4,
    pub position: Vec3,
    pub clear_color: [f32; 4],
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
        }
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
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ExtractedMeshDraw {
    pub entity: Entity,
    pub mesh_id: u32,
    pub model: Mat4,
    pub base_color: [f32; 4],
    pub metallic_roughness_model: [f32; 4],
    pub emissive: [f32; 4],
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

#[derive(Resource, Clone, Default)]
pub struct ExtractedScene {
    pub camera: ExtractedCamera,
    pub aspect: f32,
    pub debug_mode: DebugViewMode,
    pub dir_light: Option<ExtractedDirLight>,
    pub point_lights: Vec<ExtractedPointLight>,
    pub draws: Vec<ExtractedMeshDraw>,
}

impl ExtractedScene {
    /// Standalone 3D PBR Material Preview Sphere scene for the Inspector `Preview` viewport.
    pub fn material_preview(mr: Option<MeshRenderer>, aspect: f32) -> Self {
        let mat = mr.unwrap_or(MeshRenderer {
            mesh_id: 1,
            base_color: [0.85, 0.84, 0.80, 1.0],
            metallic: 0.15,
            roughness: 0.42,
            ..Default::default()
        });
        let eye = Vec3::new(0.0, 0.16, 2.30);
        let view = glam::camera::rh::view::look_at_mat4(eye, Vec3::ZERO, Vec3::Y);
        let proj = glam::camera::rh::proj::directx::perspective(
            34.0f32.to_radians(),
            aspect.max(0.25),
            0.1,
            50.0,
        );
        Self {
            camera: ExtractedCamera {
                view,
                proj,
                position: eye,
                clear_color: [0.0012, 0.0015, 0.0022, 1.0],
            },
            aspect: aspect.max(0.25),
            debug_mode: DebugViewMode::Lit,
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
            draws: vec![ExtractedMeshDraw {
                entity: Entity::PLACEHOLDER,
                mesh_id: 1,
                model: Mat4::from_scale(Vec3::splat(1.15)),
                base_color: mat.base_color,
                metallic_roughness_model: [
                    mat.metallic.clamp(0.0, 1.0),
                    mat.roughness.clamp(0.04, 1.0),
                    mat.shading_model as f32,
                    mat.albedo_tex as f32,
                ],
                emissive: [
                    mat.emissive[0],
                    mat.emissive[1],
                    mat.emissive[2],
                    mat.normal_tex as f32,
                ],
            }],
        }
    }
}

pub fn extract_scene_system(
    mut extracted: ResMut<ExtractedScene>,
    q_cams: Query<(&Camera3D, &WorldTransform)>,
    q_dir: Query<(&DirectionalLight, &WorldTransform)>,
    q_pts: Query<(&PointLight, &WorldTransform)>,
    q_meshes: Query<(Entity, &MeshRenderer, &WorldTransform)>,
) {
    me_base::profile_function!();
    let aspect = if extracted.aspect > 0.01 {
        extracted.aspect
    } else {
        16.0 / 9.0
    };

    for (cam, wt) in q_cams.iter() {
        if !cam.active {
            continue;
        }
        let mat = wt.to_mat4();
        let pos = wt.translation();
        let forward = (mat * Vec4::new(0.0, 0.0, -1.0, 0.0)).truncate().normalize_or_zero();
        let up = (mat * Vec4::new(0.0, 1.0, 0.0, 0.0)).truncate().normalize_or_zero();
        let forward = if forward.length_squared() < 1e-4 { -Vec3::Z } else { forward };
        let up = if up.length_squared() < 1e-4 { Vec3::Y } else { up };
        extracted.camera = ExtractedCamera {
            view: glam::camera::rh::view::look_at_mat4(pos, pos + forward, up),
            proj: glam::camera::rh::proj::directx::perspective(
                cam.fov_y_degrees.clamp(10.0, 150.0).to_radians(),
                aspect,
                cam.near.max(0.01),
                cam.far.max(cam.near + 1.0),
            ),
            position: pos,
            clear_color: cam.clear_color,
        };
        break;
    }

    extracted.dir_light = q_dir.iter().next().map(|(l, wt)| {
        let dir = (wt.to_mat4() * Vec4::new(0.0, 0.0, -1.0, 0.0))
            .truncate()
            .normalize_or_zero();
        ExtractedDirLight {
            direction: if dir.length_squared() < 1e-4 {
                Vec3::new(-0.4, -0.8, -0.4).normalize()
            } else {
                dir
            },
            color: Vec3::from_array(l.color),
            intensity: l.intensity,
        }
    });

    extracted.point_lights.clear();
    for (pt, wt) in q_pts.iter() {
        extracted.point_lights.push(ExtractedPointLight {
            position: wt.translation(),
            range: pt.range.max(0.1),
            color: Vec3::from_array(pt.color),
            intensity: pt.intensity,
        });
    }

    extracted.draws.clear();
    for (entity, mr, wt) in q_meshes.iter() {
        extracted.draws.push(ExtractedMeshDraw {
            entity,
            mesh_id: mr.mesh_id,
            model: wt.to_mat4(),
            base_color: mr.base_color,
            metallic_roughness_model: [
                mr.metallic.clamp(0.0, 1.0),
                mr.roughness.clamp(0.04, 1.0),
                mr.shading_model as f32,
                mr.albedo_tex as f32,
            ],
            emissive: [
                mr.emissive[0],
                mr.emissive[1],
                mr.emissive[2],
                mr.normal_tex as f32,
            ],
        });
    }
}
