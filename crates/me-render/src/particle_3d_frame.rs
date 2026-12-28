//! World-space CPU particle snapshots shared by Editor and Player.

mod gpu;
pub(crate) use gpu::{ParticlePipelines3D, ParticleSubmission3D};
pub use crate::particle_2d_assets::ParticleSpritePolicy;

use crate::{FrameCamera, SceneRenderer, SpriteTexture, extract::ExtractedCamera, sprite_assets::{SpriteAssets, SpriteReference}};
use me_base::{Mat4, Vec3, Vec4};
use me_ecs::Entity;
use me_gpu::{OrderedQuad, ProjectedQuad};
use me_vfx::{ParticleBlendMode, ParticleSimulation3D};
use std::sync::Arc;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
struct ParticleQuad3D {
    center: Vec3,
    size: f32,
    color: [f32; 4],
    hierarchy_order: u32,
    ordinal: u64,
    sprite: SpriteTexture,
    blend: ParticleBlendMode,
}

/// Camera-independent draw data from a completed simulation step. Clones share the snapshot.
#[derive(Clone, Default)]
pub struct ParticleDrawFrame3D {
    quads: Arc<[ParticleQuad3D]>,
    warnings: Arc<[String]>,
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
        let mut warnings = Vec::new();
        for emitter in simulation.emitters() {
            let config = emitter.config;
            let reference = SpriteReference { guid: config.sprite_guid, path: config.sprite_path.clone(), slice_id: config.sprite_slice_id };
            let sprite = if reference.is_empty() {
                SpriteTexture::default()
            } else {
                match resolve(&reference) {
                    Ok(texture) => texture,
                    Err(reason) => {
                        let error = format!("ParticleSystem3D emitter {:?} Sprite {:?}, path {:?}, slice {}: {reason}",
                            Entity::try_from_bits(emitter.key), reference.guid, reference.path, reference.slice_id);
                        if policy == ParticleSpritePolicy::Player { return Err(error); }
                        warnings.push(error);
                        SpriteTexture::default()
                    }
                }
            };
            quads.extend(emitter.quads().map(|particle| ParticleQuad3D {
                center: particle.center, size: particle.size, color: particle.color, hierarchy_order: particle.hierarchy_order,
                ordinal: particle.ordinal, sprite, blend: particle.blend_mode,
            }));
        }
        Ok(Self { quads: quads.into(), warnings: warnings.into() })
    }

    pub fn is_empty(&self) -> bool { self.quads.is_empty() }

    /// Missing authoring references use the white texture while preserving their diagnostics.
    pub fn warnings(&self) -> &[String] { &self.warnings }

    /// Count drawable quads inside the supplied camera's homogeneous clip volume.
    pub fn submitted_quads(&self, camera: &ExtractedCamera) -> usize {
        self.visible(camera.view, camera.proj * camera.view).count()
    }

    /// Use the effective viewport projection, including target aspect adjustments.
    pub fn submitted_quads_for_frame(&self, camera: &FrameCamera) -> usize {
        self.visible(camera.view, camera.view_proj).count()
    }

    fn visible(&self, view: Mat4, view_proj: Mat4) -> impl Iterator<Item = VisibleQuad<'_>> {
        let projection = (!self.is_empty()).then(|| BillboardProjection::new(view, view_proj)).flatten();
        self.quads.iter().filter_map(move |quad| projection.as_ref()?.project(quad))
    }

    fn sorted(&self, view: Mat4, view_proj: Mat4) -> Vec<VisibleQuad<'_>> {
        let mut quads: Vec<_> = self.visible(view, view_proj).collect();
        me_base::sort::sort_by(&mut quads, |a, b| b.depth.partial_cmp(&a.depth).expect("finite depths")
            .then_with(|| a.quad.hierarchy_order.cmp(&b.quad.hierarchy_order))
            .then_with(|| a.quad.ordinal.cmp(&b.quad.ordinal)));
        quads
    }
}

struct VisibleQuad<'a> {
    quad: &'a ParticleQuad3D,
    depth: f32,
    origin: Vec4,
    right: Vec4,
    down: Vec4,
}

struct BillboardProjection {
    view: Mat4,
    view_proj: Mat4,
    right: Vec4,
    down: Vec4,
}

impl BillboardProjection {
    fn new(view: Mat4, view_proj: Mat4) -> Option<Self> {
        if !view_proj.is_finite() { return None; }
        let pose = view.try_inverse()?;
        let right = pose.x_axis.truncate().try_normalize()?;
        let up = pose.y_axis.truncate();
        let up = (up - right * up.dot(right)).try_normalize()?;
        Some(Self { view, view_proj, right: view_proj * right.extend(0.0), down: view_proj * (-up).extend(0.0) })
    }

    fn project<'a>(&self, quad: &'a ParticleQuad3D) -> Option<VisibleQuad<'a>> {
        let depth = -(self.view * quad.center.extend(1.0)).z;
        let center = self.view_proj * quad.center.extend(1.0);
        let right = self.right * quad.size;
        let down = self.down * quad.size;
        let origin = center - (right + down) * 0.5;
        (depth.is_finite() && intersects_clip(origin, right, down)).then_some(VisibleQuad { quad, depth, origin, right, down })
    }
}

fn intersects_clip(origin: Vec4, right: Vec4, down: Vec4) -> bool {
    let corners = [origin, origin + right, origin + down, origin + down + right];
    if corners.iter().any(|p| !p.is_finite()) { return false; }
    let mut all_inside = true;
    for plane in [Vec4::W + Vec4::X, Vec4::W - Vec4::X, Vec4::W + Vec4::Y, Vec4::W - Vec4::Y, Vec4::Z, Vec4::W - Vec4::Z] {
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
