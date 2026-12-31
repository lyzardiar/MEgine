//! World-space CPU particle snapshots shared by Editor and Player.

mod gpu;
mod gpu_compute;
pub(crate) use gpu::{ParticlePipelines3D, ParticleSubmission3D};
pub use gpu_compute::{EmitterSyncInput3D, GpuParticleDraw3D, GpuParticleRuntime3D, ParticleGpu3DParams, camera_to_gpu_view_3d, sprite_to_gpu_material_3d, state_world_center};
pub use crate::particle_2d_assets::ParticleSpritePolicy;

use crate::{FrameCamera, SceneRenderer, SpriteTexture, extract::ExtractedCamera, sprite_assets::{SpriteAssets, SpriteReference}};
use me_base::{Mat4, Vec2, Vec3, Vec4};
use me_ecs::Entity;
use me_gpu::{OrderedQuad, ProjectedQuad};
use me_vfx::{ParticleBlendMode, ParticleRenderMesh3D, ParticleSimulation3D};
use std::{collections::HashMap, sync::Arc};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
struct ParticleQuad3D {
    center: Vec3,
    size: f32,
    velocity: Vec3,
    stretch: f32,
    color: [f32; 4],
    hierarchy_order: u32,
    ordinal: u64,
    sprite: SpriteTexture,
    blend: ParticleBlendMode,
    mesh: Option<usize>,
}

/// Camera-independent draw data from a completed simulation step. Clones share the snapshot.
#[derive(Clone, Default)]
pub struct ParticleDrawFrame3D {
    quads: Arc<[ParticleQuad3D]>,
    meshes: Arc<[Arc<ParticleRenderMesh3D>]>,
    warnings: Arc<[String]>,
    gpu_draws: Arc<[GpuParticleDraw3D]>,
    pending_gpu: bool,
}

impl ParticleDrawFrame3D {
    /// Resolve emitter Sprite bindings on the renderer that will submit this snapshot.
    pub fn prepare(
        simulation: &ParticleSimulation3D, renderer: &mut SceneRenderer, assets: &mut SpriteAssets, policy: ParticleSpritePolicy,
    ) -> Result<Self, String> {
        Self::prepare_resolving(simulation, policy, |reference| assets.resolve(renderer, reference).map(|sprite| sprite.texture))
    }

    /// Preserve the Editor white-texture fallback when the project Sprite index cannot open.
    pub fn prepare_editor(simulation: &ParticleSimulation3D, renderer: &mut SceneRenderer, assets: &mut Result<SpriteAssets, String>) -> Self {
        Self::prepare_resolving(simulation, ParticleSpritePolicy::Editor, |reference| {
            assets.as_mut().map_err(|error| error.clone())?.resolve(renderer, reference).map(|sprite| sprite.texture)
        }).expect("Editor particles use the missing Sprite fallback")
    }

    /// Build a snapshot using Sprite bindings from the renderer's asset source.
    pub fn prepare_resolving(
        simulation: &ParticleSimulation3D, policy: ParticleSpritePolicy, mut resolve: impl FnMut(&SpriteReference) -> Result<SpriteTexture, String>,
    ) -> Result<Self, String> {
        let mut quads = Vec::new();
        let mut meshes = Vec::new();
        let mut mesh_ids = HashMap::new();
        let mut warnings = Vec::new();
        for emitter in simulation.emitters() {
            let config = emitter.config;
            let base = SpriteReference { guid: config.sprite_guid, path: config.sprite_path.clone(), slice_id: config.sprite_slice_id };
            let sprite = resolve_sprite(emitter.key, &base, policy, &mut resolve, &mut warnings)?;
            let mut frames = emitter.modules.filter(|modules| modules.flipbook.is_active()).map_or(Vec::new(), |modules| vec![None; modules.flipbook.frames.len()]);
            let stretch = emitter.modules.map_or(0.0, |modules| modules.stretch);
            let mesh = emitter.modules.and_then(|modules| modules.render_mesh.as_ref()).map(|mesh| {
                *mesh_ids.entry(Arc::as_ptr(mesh)).or_insert_with(|| { meshes.push(Arc::clone(mesh)); meshes.len() - 1 })
            });
            for particle in emitter.quads() {
                let mut texture = sprite;
                if let Some(frame) = particle.flipbook_frame.and_then(|index| frames.get_mut(index as usize)) {
                    if frame.is_none() {
                        let reference = SpriteReference { guid: particle.sprite_guid, path: particle.sprite_path.to_owned(), slice_id: particle.sprite_slice_id };
                        *frame = Some(if reference == base { sprite }
                            else { resolve_sprite(emitter.key, &reference, policy, &mut resolve, &mut warnings)? });
                    }
                    texture = frame.unwrap_or(sprite);
                }
                quads.push(ParticleQuad3D { center: particle.center, size: particle.size, velocity: particle.velocity, stretch,
                    color: particle.color, hierarchy_order: particle.hierarchy_order, ordinal: particle.ordinal, sprite: texture, blend: particle.blend_mode, mesh });
            }
        }
        Ok(Self { quads: quads.into(), meshes: meshes.into(), warnings: warnings.into(), gpu_draws: Arc::from([]), pending_gpu: false })
    }

    /// Reserve the 3D path while the Game camera is being selected. The final camera
    /// determines the projection used to generate indirect instances.
    pub fn with_pending_gpu_draws(mut self) -> Self {
        self.pending_gpu = true;
        self
    }

    pub fn with_gpu_draws(mut self, gpu_draws: Vec<GpuParticleDraw3D>) -> Self {
        self.pending_gpu = false;
        self.gpu_draws = gpu_draws.into();
        self
    }

    pub fn gpu_draws(&self) -> &[GpuParticleDraw3D] { &self.gpu_draws }

    pub fn is_empty(&self) -> bool { !self.pending_gpu && self.quads.is_empty() && self.gpu_draws.is_empty() }

    /// Missing authoring references use the white texture while preserving their diagnostics.
    pub fn warnings(&self) -> &[String] { &self.warnings }

    /// Count drawable particles whose quad or mesh bounds intersect the camera clip volume.
    pub fn submitted_quads(&self, camera: &ExtractedCamera) -> usize {
        self.visible(camera.view, camera.proj * camera.view).count()
    }

    /// Use the effective viewport projection, including target aspect adjustments.
    pub fn submitted_quads_for_frame(&self, camera: &FrameCamera) -> usize {
        self.visible(camera.view, camera.view_proj).count()
    }

    fn visible(&self, view: Mat4, view_proj: Mat4) -> impl Iterator<Item = VisibleQuad<'_>> {
        let projection = (!self.is_empty()).then(|| BillboardProjection::new(view, view_proj)).flatten();
        self.quads.iter().filter_map(move |quad| projection.as_ref()?.project(quad, quad.mesh.map(|mesh| self.meshes[mesh].as_ref())))
    }

    fn sorted(&self, view: Mat4, view_proj: Mat4) -> Vec<VisibleQuad<'_>> {
        let mut quads: Vec<_> = self.visible(view, view_proj).collect();
        me_base::sort::sort_by(&mut quads, |a, b| b.depth.partial_cmp(&a.depth).expect("finite depths")
            .then_with(|| a.quad.hierarchy_order.cmp(&b.quad.hierarchy_order))
            .then_with(|| a.quad.ordinal.cmp(&b.quad.ordinal)));
        quads
    }
}

fn resolve_sprite(key: u64, reference: &SpriteReference, policy: ParticleSpritePolicy,
    resolve: &mut impl FnMut(&SpriteReference) -> Result<SpriteTexture, String>, warnings: &mut Vec<String>) -> Result<SpriteTexture, String> {
    if reference.is_empty() { return Ok(SpriteTexture::default()); }
    match resolve(reference) {
        Ok(texture) => Ok(texture),
        Err(reason) => {
            let error = format!("ParticleSystem3D emitter {:?} Sprite {:?}, path {:?}, slice {}: {reason}",
                Entity::try_from_bits(key), reference.guid, reference.path, reference.slice_id);
            if policy == ParticleSpritePolicy::Player { return Err(error); }
            warnings.push(error);
            Ok(SpriteTexture::default())
        }
    }
}

struct VisibleQuad<'a> {
    quad: &'a ParticleQuad3D,
    depth: f32,
    origin: Vec4,
    right: Vec4,
    down: Vec4,
    forward: Vec4,
}

struct BillboardProjection {
    view: Mat4,
    view_proj: Mat4,
    right: Vec4,
    down: Vec4,
    world_right: Vec3,
    world_down: Vec3,
}

impl BillboardProjection {
    fn new(view: Mat4, view_proj: Mat4) -> Option<Self> {
        if !view_proj.is_finite() { return None; }
        let pose = view.try_inverse()?;
        let right = pose.x_axis.truncate().try_normalize()?;
        let up = pose.y_axis.truncate();
        let up = (up - right * up.dot(right)).try_normalize()?;
        Some(Self { view, view_proj, right: view_proj * right.extend(0.0), down: view_proj * (-up).extend(0.0), world_right: right, world_down: -up })
    }

    fn project<'a>(&self, quad: &'a ParticleQuad3D, mesh: Option<&ParticleRenderMesh3D>) -> Option<VisibleQuad<'a>> {
        let depth = -(self.view * quad.center.extend(1.0)).z;
        if !depth.is_finite() { return None; }
        let center = self.view_proj * quad.center.extend(1.0);
        if let Some(mesh) = mesh {
            let right = self.view_proj.x_axis * quad.size;
            let down = self.view_proj.y_axis * quad.size;
            let forward = self.view_proj.z_axis * quad.size;
            return intersects_mesh_clip(center, right, down, forward, mesh.bounds())
                .then_some(VisibleQuad { quad, depth, origin: center, right, down, forward });
        }
        let (right, down) = self.axes(quad);
        let origin = center - (right + down) * 0.5;
        intersects_clip(origin, right, down).then_some(VisibleQuad { quad, depth, origin, right, down, forward: Vec4::ZERO })
    }

    fn axes(&self, quad: &ParticleQuad3D) -> (Vec4, Vec4) {
        if quad.stretch > 0.0 {
            let motion = Vec2::new(quad.velocity.dot(self.world_right), quad.velocity.dot(self.world_down));
            if let Some(direction) = motion.try_normalize() {
                let right = (self.right * direction.y - self.down * direction.x) * quad.size;
                let down = self.right * (direction.x * quad.size + motion.x * quad.stretch) + self.down * (direction.y * quad.size + motion.y * quad.stretch);
                return (right, down);
            }
        }
        (self.right * quad.size, self.down * quad.size)
    }
}

const CLIP_PLANES: [Vec4; 6] = [Vec4::new(1.0, 0.0, 0.0, 1.0), Vec4::new(-1.0, 0.0, 0.0, 1.0),
    Vec4::new(0.0, 1.0, 0.0, 1.0), Vec4::new(0.0, -1.0, 0.0, 1.0), Vec4::Z, Vec4::new(0.0, 0.0, -1.0, 1.0)];

fn intersects_mesh_clip(origin: Vec4, x: Vec4, y: Vec4, z: Vec4, bounds: [Vec3; 2]) -> bool {
    let corners: [Vec4; 8] = std::array::from_fn(|i| origin + x * bounds[i & 1].x + y * bounds[(i >> 1) & 1].y + z * bounds[i >> 2].z);
    corners.iter().all(|p| p.is_finite()) && CLIP_PLANES.iter().all(|plane| corners.iter().any(|p| p.dot(*plane) >= 0.0))
}

fn intersects_clip(origin: Vec4, right: Vec4, down: Vec4) -> bool {
    let corners = [origin, origin + right, origin + down, origin + down + right];
    if corners.iter().any(|p| !p.is_finite()) { return false; }
    let mut all_inside = true;
    for plane in CLIP_PLANES {
        let distances = corners.map(|p| p.dot(plane));
        if distances.iter().all(|&distance| distance < 0.0) { return false; }
        all_inside &= distances.iter().all(|&distance| distance >= 0.0);
    }
    if all_inside && corners.iter().all(|p| p.w > 0.0) {
        let ndc = corners.map(|p| p.truncate().truncate() / p.w);
        return (ndc[1] - ndc[0]).perp_dot(ndc[2] - ndc[0]) != 0.0;
    }
    // A quad can cross the frustum with all corners outside. Use the shared homogeneous polygon clipper at its edges.
    let unit = OrderedQuad::world_solid([0.0; 3], [Vec3::X.to_array(), Vec3::Y.to_array()], [1.0; 4]);
    let clip = Mat4::from_cols(right, down, Vec4::ZERO, origin);
    ProjectedQuad::new(unit, Mat4::IDENTITY, clip, &[], None).is_some()
}
