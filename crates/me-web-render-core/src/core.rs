//! Pure Rust scene state, math helpers, and 48-byte vertex decoding shared across targets.

use glam::{Mat3, Quat, Vec3};
use me_app::{App, CorePlugin};
use me_base::{CookedMesh, CookedVertex};
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_render::{
    Camera3D, CameraClearFlags, CameraProjection, DirectionalLight, ExtractedScene, MeshRenderer,
    PointLight, RenderPlugin,
};
use std::collections::HashMap;

pub const COOKED_VERTEX_BYTES: usize = core::mem::size_of::<CookedVertex>();
const _: () = assert!(COOKED_VERTEX_BYTES == 48);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum TextureRole {
    Albedo = 0,
    Normal = 1,
    Orm = 2,
    Emissive = 3,
}

impl TextureRole {
    pub fn from_u32(role: u32) -> Result<Self, String> {
        match role {
            0 => Ok(Self::Albedo),
            1 => Ok(Self::Normal),
            2 => Ok(Self::Orm),
            3 => Ok(Self::Emissive),
            _ => Err(format!("invalid texture role {role} (expected 0=albedo, 1=normal, 2=orm, 3=emissive)")),
        }
    }
}

pub fn vec3_or(slice: &[f32], default: [f32; 3]) -> Vec3 {
    if slice.len() >= 3 && slice[0].is_finite() && slice[1].is_finite() && slice[2].is_finite() {
        Vec3::new(slice[0], slice[1], slice[2])
    } else {
        Vec3::from_array(default)
    }
}

pub fn color3_or(slice: &[f32], default: [f32; 3]) -> [f32; 3] {
    if slice.len() >= 3 {
        [
            finite_or(slice[0], default[0]).max(0.0),
            finite_or(slice[1], default[1]).max(0.0),
            finite_or(slice[2], default[2]).max(0.0),
        ]
    } else {
        default
    }
}

pub fn color4_or(slice: &[f32], default: [f32; 4]) -> [f32; 4] {
    if slice.len() >= 4 {
        [
            finite_or(slice[0], default[0]).max(0.0),
            finite_or(slice[1], default[1]).max(0.0),
            finite_or(slice[2], default[2]).max(0.0),
            finite_or(slice[3], default[3]).clamp(0.0, 1.0),
        ]
    } else if slice.len() == 3 {
        [
            finite_or(slice[0], default[0]).max(0.0),
            finite_or(slice[1], default[1]).max(0.0),
            finite_or(slice[2], default[2]).max(0.0),
            default[3],
        ]
    } else {
        default
    }
}

pub fn quat_or(slice: &[f32]) -> Quat {
    if slice.len() >= 4 && slice[..4].iter().all(|v| v.is_finite()) {
        let q = Quat::from_xyzw(slice[0], slice[1], slice[2], slice[3]);
        let len_sq = q.length_squared();
        if len_sq > 1e-8 {
            return q / len_sq.sqrt();
        }
    }
    Quat::IDENTITY
}

/// Computes an orientation whose local `-Z` axis points along `forward`.
pub fn orientation_looking_along(forward: Vec3) -> Quat {
    let dir = forward.normalize_or_zero();
    let f = if dir.length_squared() < 1e-6 { -Vec3::Z } else { dir };
    let up_hint = if f.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
    let right = f.cross(up_hint).normalize_or_zero();
    let up = right.cross(f).normalize_or_zero();
    if right.length_squared() < 1e-6 || up.length_squared() < 1e-6 {
        return Quat::IDENTITY;
    }
    Quat::from_mat3(&Mat3::from_cols(right, up, -f)).normalize()
}

pub fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

/// Decodes raw 48-byte `CookedVertex` records and triangle indices into a validated `CookedMesh`.
pub fn decode_cooked_mesh(vertices_48b: &[u8], indices: &[u32]) -> Result<CookedMesh, String> {
    if vertices_48b.is_empty() || !vertices_48b.len().is_multiple_of(COOKED_VERTEX_BYTES) {
        return Err(format!(
            "vertices byte length {} must be a positive multiple of {COOKED_VERTEX_BYTES}",
            vertices_48b.len()
        ));
    }
    if indices.is_empty() || !indices.len().is_multiple_of(3) {
        return Err(format!("index count {} must be a positive multiple of 3", indices.len()));
    }
    let vertex_count = vertices_48b.len() / COOKED_VERTEX_BYTES;
    if let Some(&bad) = indices.iter().find(|&&idx| idx as usize >= vertex_count) {
        return Err(format!("index {bad} is out of range for {vertex_count} vertices"));
    }

    let mut vertices = Vec::with_capacity(vertex_count);
    let mut aabb_min = Vec3::splat(f32::INFINITY);
    let mut aabb_max = Vec3::splat(f32::NEG_INFINITY);
    for chunk in vertices_48b.chunks_exact(COOKED_VERTEX_BYTES) {
        let v: CookedVertex = bytemuck::pod_read_unaligned(chunk);
        let p = Vec3::from_array(v.position);
        if !p.is_finite() {
            return Err("vertex position contains non-finite values".into());
        }
        aabb_min = aabb_min.min(p);
        aabb_max = aabb_max.max(p);
        vertices.push(v);
    }

    let sphere_center = (aabb_min + aabb_max) * 0.5;
    let mut sphere_radius_sq = 0.0f32;
    for v in &vertices {
        let dist_sq = (Vec3::from_array(v.position) - sphere_center).length_squared();
        sphere_radius_sq = sphere_radius_sq.max(dist_sq);
    }

    Ok(CookedMesh {
        vertices,
        indices: indices.to_vec(),
        aabb_min: aabb_min.to_array(),
        aabb_max: aabb_max.to_array(),
        sphere_center: sphere_center.to_array(),
        sphere_radius: sphere_radius_sq.sqrt().max(0.001),
    })
}

pub fn validate_rgba8(width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let expected = width
        .checked_mul(height)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| "texture dimensions overflow".to_string())?;
    if width == 0 || height == 0 || rgba.len() != expected as usize {
        return Err(format!("expected {width}x{height} RGBA8 ({expected} bytes), got {}", rgba.len()));
    }
    Ok(())
}

/// CPU-side ECS scene driver usable both on wasm32 and in native unit tests.
pub struct CoreScene {
    pub app: App,
    camera: Entity,
    dir_light: Option<Entity>,
    point_lights: HashMap<u32, Entity>,
    next_light_id: u32,
    meshes: HashMap<u32, Entity>,
    next_entity_id: u32,
}

impl Default for CoreScene {
    fn default() -> Self {
        Self::new()
    }
}

impl CoreScene {
    pub fn new() -> Self {
        let mut app = App::new();
        app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
        let camera = app
            .world
            .spawn((
                Camera3D {
                    projection: CameraProjection::Perspective,
                    clear_flags: CameraClearFlags::SolidColor,
                    clear_color: [0.08, 0.1, 0.14, 1.0],
                    fov_y_degrees: 50.0,
                    near: 0.1,
                    far: 500.0,
                    active: true,
                    ..Default::default()
                },
                LocalTransform {
                    translation: [2.8, 2.0, 3.6],
                    rotation: orientation_looking_along(Vec3::ZERO - Vec3::new(2.8, 2.0, 3.6)).to_array(),
                    scale: [1.0, 1.0, 1.0],
                    ..Default::default()
                },
                WorldTransform::default(),
            ))
            .id();
        Self {
            app,
            camera,
            dir_light: None,
            point_lights: HashMap::new(),
            next_light_id: 1,
            meshes: HashMap::new(),
            next_entity_id: 1,
        }
    }

    pub fn set_camera(
        &mut self,
        pos: &[f32],
        target: &[f32],
        fov_deg: f32,
        near: f32,
        far: f32,
        clear_rgba: &[f32],
    ) {
        let eye = vec3_or(pos, [0.0, 2.0, 5.0]);
        let tgt = vec3_or(target, [0.0, 0.0, 0.0]);
        let clear = color4_or(clear_rgba, [0.08, 0.1, 0.14, 1.0]);
        let near_clamped = finite_or(near, 0.1).max(0.01);
        let far_clamped = finite_or(far, 500.0).max(near_clamped + 0.1);
        if let Some(mut tr) = self.app.world.get_mut::<LocalTransform>(self.camera) {
            tr.translation = eye.to_array();
            tr.rotation = orientation_looking_along(tgt - eye).to_array();
            tr.scale = [1.0, 1.0, 1.0];
        }
        if let Some(mut cam) = self.app.world.get_mut::<Camera3D>(self.camera) {
            cam.projection = CameraProjection::Perspective;
            cam.clear_flags = CameraClearFlags::SolidColor;
            cam.clear_color = clear;
            cam.fov_y_degrees = finite_or(fov_deg, 50.0).clamp(15.0, 140.0);
            cam.near = near_clamped;
            cam.far = far_clamped;
            cam.active = true;
        }
    }

    pub fn set_directional_light(
        &mut self,
        dir: &[f32],
        color: &[f32],
        intensity: f32,
        cast_shadows: bool,
    ) {
        let light_dir = vec3_or(dir, DirectionalLight::default_direction().to_array());
        let component = DirectionalLight {
            color: color3_or(color, [1.0, 0.96, 0.88]),
            intensity: finite_or(intensity, 3.2).max(0.0),
            cast_shadows,
            ..Default::default()
        };
        let transform = LocalTransform {
            translation: [0.0, 0.0, 0.0],
            rotation: orientation_looking_along(light_dir).to_array(),
            scale: [1.0, 1.0, 1.0],
            ..Default::default()
        };
        if let Some(entity) = self.dir_light {
            if let Some(mut light) = self.app.world.get_mut::<DirectionalLight>(entity) {
                *light = component;
            }
            if let Some(mut tr) = self.app.world.get_mut::<LocalTransform>(entity) {
                *tr = transform;
            }
        } else {
            let entity = self.app.world.spawn((component, transform, WorldTransform::default())).id();
            self.dir_light = Some(entity);
        }
    }

    pub fn add_point_light(&mut self, pos: &[f32], color: &[f32], intensity: f32, range: f32) -> u32 {
        let id = self.next_light_id;
        self.next_light_id = self.next_light_id.saturating_add(1);
        let entity = self
            .app
            .world
            .spawn((
                PointLight {
                    color: color3_or(color, [1.0, 1.0, 1.0]),
                    intensity: finite_or(intensity, 8.0).max(0.0),
                    range: finite_or(range, 12.0).max(0.1),
                },
                LocalTransform {
                    translation: vec3_or(pos, [0.0, 2.0, 0.0]).to_array(),
                    rotation: Quat::IDENTITY.to_array(),
                    scale: [1.0, 1.0, 1.0],
                    ..Default::default()
                },
                WorldTransform::default(),
            ))
            .id();
        self.point_lights.insert(id, entity);
        id
    }

    pub fn clear_lights(&mut self) {
        if let Some(entity) = self.dir_light.take() {
            let _ = self.app.world.despawn(entity);
        }
        for (_, entity) in self.point_lights.drain() {
            let _ = self.app.world.despawn(entity);
        }
    }

    pub fn set_environment(&mut self, ambient: f32, ibl: f32, exposure: f32) {
        let mut scene = self.app.world.resource_mut::<ExtractedScene>();
        scene.env.ambient_intensity = finite_or(ambient, 1.0).max(0.0);
        scene.env.ibl_intensity = finite_or(ibl, 0.85).max(0.0);
        scene.env.exposure_ev = finite_or(exposure, 0.0).clamp(-10.0, 10.0);
    }

    pub fn spawn_mesh(
        &mut self,
        mesh_id: u32,
        base_color: &[f32],
        metallic: f32,
        roughness: f32,
        albedo_tex: u32,
    ) -> u32 {
        let id = self.next_entity_id;
        self.next_entity_id = self.next_entity_id.saturating_add(1);
        let entity = self
            .app
            .world
            .spawn((
                MeshRenderer {
                    mesh_id,
                    base_color: color4_or(base_color, [0.85, 0.85, 0.9, 1.0]),
                    metallic: finite_or(metallic, 0.0).clamp(0.0, 1.0),
                    roughness: finite_or(roughness, 0.5).clamp(0.04, 1.0),
                    albedo_tex,
                    ..Default::default()
                },
                LocalTransform::default(),
                WorldTransform::default(),
            ))
            .id();
        self.meshes.insert(id, entity);
        id
    }

    pub fn set_transform(
        &mut self,
        entity_id: u32,
        pos: &[f32],
        rot_quat: &[f32],
        scale: &[f32],
    ) -> bool {
        let Some(&entity) = self.meshes.get(&entity_id) else {
            return false;
        };
        let Some(mut tr) = self.app.world.get_mut::<LocalTransform>(entity) else {
            return false;
        };
        tr.translation = vec3_or(pos, tr.translation).to_array();
        tr.rotation = quat_or(rot_quat).to_array();
        tr.scale = vec3_or(scale, tr.scale).to_array();
        true
    }

    pub fn remove_entity(&mut self, entity_id: u32) -> bool {
        let Some(entity) = self.meshes.remove(&entity_id) else {
            return false;
        };
        self.app.world.despawn(entity)
    }

    pub fn extract(&mut self, width: u32, height: u32) -> &ExtractedScene {
        let aspect = width.max(1) as f32 / height.max(1) as f32;
        self.app.world.resource_mut::<ExtractedScene>().aspect = aspect;
        self.app.tick_edit_only();
        self.app.world.resource::<ExtractedScene>()
    }

    pub fn mesh_count(&self) -> usize {
        self.meshes.len()
    }

    pub fn point_light_count(&self) -> usize {
        self.point_lights.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_render::primitives::{create_cube_mesh, create_plane_mesh, create_sphere_mesh};

    #[test]
    fn decode_cooked_mesh_round_trips_primitives_and_rejects_bad_input() {
        let cube = create_cube_mesh(0.5);
        let bytes = bytemuck::cast_slice::<CookedVertex, u8>(&cube.vertices);
        let decoded = decode_cooked_mesh(bytes, &cube.indices).unwrap();
        assert_eq!(decoded.vertices.len(), cube.vertices.len());
        assert_eq!(decoded.indices, cube.indices);
        assert_eq!(decoded.aabb_min, [-0.5; 3]);
        assert_eq!(decoded.aabb_max, [0.5; 3]);

        // Unaligned slice must still decode cleanly.
        let mut shifted = vec![0u8; bytes.len() + 1];
        shifted[1..].copy_from_slice(bytes);
        assert_eq!(decode_cooked_mesh(&shifted[1..], &cube.indices).unwrap().vertices.len(), 24);

        assert!(decode_cooked_mesh(&bytes[..47], &cube.indices).is_err());
        assert!(decode_cooked_mesh(bytes, &[0, 1]).is_err());
        assert!(decode_cooked_mesh(bytes, &[0, 1, 999]).is_err());
        assert!(decode_cooked_mesh(&[], &[0, 1, 2]).is_err());

        let plane = create_plane_mesh(5.0);
        assert_eq!(plane.vertices.len(), 121);
        let sphere = create_sphere_mesh(0.5, 8, 12);
        assert_eq!(sphere.indices.len() % 3, 0);
    }

    #[test]
    fn core_scene_manages_camera_lights_entities_and_extract() {
        let mut scene = CoreScene::new();
        scene.set_camera(&[0.0, 2.0, 5.0], &[0.0, 0.0, 0.0], 60.0, 0.1, 100.0, &[0.1, 0.2, 0.3, 1.0]);
        scene.set_directional_light(&[-0.5, -1.0, -0.5], &[1.0, 0.9, 0.8], 2.5, true);
        let p1 = scene.add_point_light(&[1.0, 2.0, 3.0], &[0.2, 0.5, 1.0], 6.0, 10.0);
        assert_eq!(p1, 1);
        scene.set_environment(0.7, 0.9, 0.25);

        let e1 = scene.spawn_mesh(0, &[0.9, 0.2, 0.1, 1.0], 0.8, 0.2, 0);
        assert!(scene.set_transform(e1, &[1.0, 0.5, -2.0], &[0.0, 0.0, 0.0, 1.0], &[1.0, 2.0, 1.0]));
        assert!(!scene.set_transform(999, &[0.0; 3], &[0.0, 0.0, 0.0, 1.0], &[1.0; 3]));

        let extracted = scene.extract(1280, 720);
        assert_eq!(extracted.draws.len(), 1);
        assert!((extracted.draws[0].model.w_axis.x - 1.0).abs() < 1e-5);
        assert!((extracted.draws[0].model.w_axis.y - 0.5).abs() < 1e-5);
        assert!((extracted.draws[0].model.w_axis.z - (-2.0)).abs() < 1e-5);
        assert_eq!(extracted.point_lights.len(), 1);
        assert!((extracted.point_lights[0].position - Vec3::new(1.0, 2.0, 3.0)).length() < 1e-5);
        assert!(extracted.dir_light.is_some());
        assert!((extracted.camera.position - Vec3::new(0.0, 2.0, 5.0)).length() < 1e-5);
        assert_eq!(extracted.camera.clear_color, [0.1, 0.2, 0.3, 1.0]);
        assert!((extracted.env.exposure_ev - 0.25).abs() < 1e-6);

        assert!(scene.remove_entity(e1));
        assert!(!scene.remove_entity(e1));
        scene.clear_lights();
        let extracted = scene.extract(1280, 720);
        assert_eq!(extracted.draws.len(), 0);
        assert_eq!(extracted.point_lights.len(), 0);
        assert!(extracted.dir_light.is_none());
    }

    #[test]
    fn texture_role_and_rgba_validation() {
        assert_eq!(TextureRole::from_u32(0).unwrap(), TextureRole::Albedo);
        assert_eq!(TextureRole::from_u32(3).unwrap(), TextureRole::Emissive);
        assert!(TextureRole::from_u32(4).is_err());
        assert!(validate_rgba8(2, 2, &[0u8; 16]).is_ok());
        assert!(validate_rgba8(2, 2, &[0u8; 12]).is_err());
        assert!(validate_rgba8(0, 2, &[]).is_err());
    }
}
