use std::sync::Arc;

use bevy_ecs::prelude::Component;
use me_base::{AssetGuid, CookedMesh, CookedVertex, Vec3};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
#[cfg(feature = "physics-3d")]
use me_base::Quat;
#[cfg(feature = "physics-3d")]
use me_ecs::Entity;
#[cfg(feature = "physics-3d")]
use me_physics::{ColliderShape3D, PhysicsWorld3D, QueryFilter3D};

use crate::{FlipbookStartPhase2D, ParticleFlipbook2D, ParticleValidationError, config::check_number, sampling::sample_unit};

/// Persistent author settings for the optional 3D particle modules.
#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct SerializedParticleModules3D {
    pub mesh_guid: Option<AssetGuid>,
    pub mesh_path: String,
    /// Draw the same mesh used for emission, with the particle's size, color and Sprite UVs.
    pub render_mesh: bool,
    pub stretch: f32,
    pub collision: ParticleCollision3D,
    pub flipbook: ParticleFlipbook2D,
}

impl SerializedParticleModules3D {
    pub fn mesh_is_bound(&self) -> bool { self.mesh_guid.is_some_and(|guid| !guid.is_zero()) || !self.mesh_path.is_empty() }

    pub fn validate(&self) -> Result<(), ParticleValidationError> {
        validate_settings(self.stretch, self.collision, &self.flipbook)
    }

    /// Use the same resolved geometry for emission and optional mesh rendering.
    pub fn to_runtime(&self, mesh: Option<&CookedMesh>) -> ParticleModules3D {
        ParticleModules3D {
            mesh: mesh.and_then(ParticleEmissionMesh3D::from_cooked).map(Arc::new),
            render_mesh: mesh.filter(|_| self.render_mesh).and_then(ParticleRenderMesh3D::from_cooked).map(Arc::new),
            stretch: self.stretch, collision: self.collision, flipbook: self.flipbook.clone(),
        }
    }
}

/// Registered runtime modules for an existing `ParticleSystem3D` emitter.
#[derive(Component, Clone, Debug, Default)]
pub struct ParticleModules3D {
    pub mesh: Option<Arc<ParticleEmissionMesh3D>>,
    pub render_mesh: Option<Arc<ParticleRenderMesh3D>>,
    /// Seconds of projected particle travel added to its billboard length.
    pub stretch: f32,
    pub collision: ParticleCollision3D,
    pub flipbook: ParticleFlipbook2D,
}

impl PartialEq for ParticleModules3D {
    fn eq(&self, other: &Self) -> bool {
        self.mesh.as_ref().map(Arc::as_ptr) == other.mesh.as_ref().map(Arc::as_ptr)
            && self.render_mesh.as_ref().map(Arc::as_ptr) == other.render_mesh.as_ref().map(Arc::as_ptr)
            && self.stretch == other.stretch && self.collision == other.collision && self.flipbook == other.flipbook
    }
}

/// Indexed, unlit particle geometry with validated vertices and local bounds.
#[derive(Debug)]
pub struct ParticleRenderMesh3D {
    vertices: Vec<CookedVertex>,
    indices: Vec<u32>,
    bounds: [Vec3; 2],
}

impl ParticleRenderMesh3D {
    pub fn from_cooked(mesh: &CookedMesh) -> Option<Self> {
        if mesh.indices.is_empty() || mesh.indices.len() > u32::MAX as usize || mesh.indices.len() % 3 != 0 { return None; }
        let mut bounds = [Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)];
        for &index in &mesh.indices {
            let vertex = mesh.vertices.get(index as usize)?;
            let position = Vec3::from_array(vertex.position);
            if !position.is_finite() || !vertex.uv.iter().all(|uv| uv.is_finite()) { return None; }
            bounds = [bounds[0].min(position), bounds[1].max(position)];
        }
        Some(Self { vertices: mesh.vertices.clone(), indices: mesh.indices.clone(), bounds })
    }

    pub fn vertices(&self) -> &[CookedVertex] { &self.vertices }
    pub fn indices(&self) -> &[u32] { &self.indices }
    pub fn bounds(&self) -> [Vec3; 2] { self.bounds }
}

impl ParticleModules3D {
    pub fn validate(&self) -> Result<(), ParticleValidationError> {
        validate_settings(self.stretch, self.collision, &self.flipbook)
    }

    pub(crate) fn frame(&self, seed: u32, ordinal: u64, age: u64, life: u64, dt: f64) -> Option<u8> {
        let flipbook = &self.flipbook;
        if !flipbook.is_active() { return None; }
        let offset = match flipbook.start_phase {
            FlipbookStartPhase2D::FixedFrame(index) => index as u8,
            FlipbookStartPhase2D::RandomFrame => (sample_unit(seed, ordinal, 8) * flipbook.frames.len() as f64) as u8,
        };
        flipbook.frame_index(offset, age, life, dt)
    }
}

fn validate_settings(stretch: f32, collision: ParticleCollision3D, flipbook: &ParticleFlipbook2D) -> Result<(), ParticleValidationError> {
    check_number(stretch, &(0.0..=10.0), "[0, 10]", "stretch")?;
    check_number(collision.radius_scale, &(0.0..=4.0), "[0, 4]", "collision.radius_scale")?;
    check_number(collision.restitution, &(0.0..=1.0), "[0, 1]", "collision.restitution")?;
    flipbook.validate()
}

/// Area-weighted emitter-local triangle surface prepared from an imported mesh.
#[derive(Debug)]
pub struct ParticleEmissionMesh3D {
    triangles: Vec<([Vec3; 3], f64)>,
    area: f64,
}

impl ParticleEmissionMesh3D {
    pub fn from_cooked(mesh: &CookedMesh) -> Option<Self> {
        Self::from_triangles(mesh.indices.chunks_exact(3).filter_map(|indices| {
            let [a, b, c] = [indices[0], indices[1], indices[2]].map(|index| mesh.vertices.get(index as usize));
            Some([a?, b?, c?].map(|vertex| Vec3::from_array(vertex.position)))
        }))
    }

    pub fn from_triangles(triangles: impl IntoIterator<Item = [Vec3; 3]>) -> Option<Self> {
        let mut area = 0.0;
        let triangles = triangles.into_iter().filter_map(|triangle| {
            let [a, b, c] = triangle.map(|point| point.as_dvec3());
            let weight = (b - a).cross(c - a).length() * 0.5;
            if !weight.is_finite() || weight <= 0.0 { return None; }
            area += weight;
            Some((triangle, area))
        }).collect();
        (area > 0.0).then_some(Self { triangles, area })
    }

    pub(crate) fn sample(&self, seed: u32, ordinal: u64) -> Vec3 {
        let area = sample_unit(seed, ordinal, 0) * self.area;
        let index = self.triangles.partition_point(|&(_, end)| end <= area).min(self.triangles.len() - 1);
        let [a, b, c] = self.triangles[index].0.map(|point| point.as_dvec3());
        let r = sample_unit(seed, ordinal, 1).sqrt();
        let s = sample_unit(seed, ordinal, 2);
        (a * (1.0 - r) + b * (r * (1.0 - s)) + c * (r * s)).as_vec3()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct ParticleCollision3D {
    pub enabled: bool,
    pub layer_mask: u32,
    pub restitution: f32,
    pub radius_scale: f32,
}

impl Default for ParticleCollision3D {
    fn default() -> Self { Self { enabled: false, layer_mask: u32::MAX, restitution: 0.5, radius_scale: 1.0 } }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleContact3D {
    pub distance: f32,
    pub normal: Vec3,
}

pub trait ParticleCollisionQuery3D {
    fn sweep(&self, emitter: u64, from: Vec3, direction: Vec3, distance: f32, radius: f32, layers: u32) -> Option<ParticleContact3D>;
}

#[cfg(feature = "physics-3d")]
impl ParticleCollisionQuery3D for PhysicsWorld3D {
    fn sweep(&self, emitter: u64, from: Vec3, direction: Vec3, distance: f32, radius: f32, layers: u32) -> Option<ParticleContact3D> {
        let filter = QueryFilter3D { layer_mask: layers, exclude_entity: Entity::try_from_bits(emitter), ..Default::default() };
        if radius == 0.0 {
            let hit = self.raycast_filtered(from, direction, distance, true, filter)?;
            Some(ParticleContact3D { distance: hit.toi, normal: hit.normal })
        } else {
            let hit = self.shape_cast(ColliderShape3D::Ball { radius }, from, Quat::IDENTITY, direction, distance, filter)?;
            Some(ParticleContact3D { distance: hit.distance, normal: hit.normal })
        }
    }
}

pub(crate) struct CollisionStep3D<'a> {
    pub query: Option<&'a dyn ParticleCollisionQuery3D>,
    pub remaining: usize,
}

impl CollisionStep3D<'_> {
    pub(crate) fn bounce(&mut self, emitter: u64, from: Vec3, delta: Vec3, velocity: Vec3, radius: f32, config: ParticleCollision3D) -> Option<(Vec3, Vec3)> {
        let query = self.query?;
        let distance = delta.length();
        if !config.enabled || config.layer_mask == 0 || self.remaining == 0 || !distance.is_finite() || distance <= 1e-6 { return None; }
        let direction = delta / distance;
        self.remaining -= 1;
        let hit = query.sweep(emitter, from, direction, distance, radius, config.layer_mask)?;
        let normal = hit.normal.try_normalize()?;
        if !(0.0..=distance).contains(&hit.distance) || (hit.distance == 0.0 && direction.dot(normal) >= 0.0) { return None; }
        let center = from + direction * hit.distance + normal * 1e-4;
        let velocity = velocity - normal * velocity.dot(normal).min(0.0) * (1.0 + config.restitution);
        Some((center, velocity))
    }
}
