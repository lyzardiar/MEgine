//! Shared Sprite resolution and ordered draw preparation for 2D particles.

use crate::sprite_assets::{SpriteAssets, SpriteReference, SpriteSampling};
use crate::{SceneRenderer, SpriteTexture, World2dDraw, World2dDrawKind, World2dOrder, World2dSortKey};
use me_asset::SpriteKey;
use me_base::Vec3;
use me_ecs::Entity;
use me_gpu::{OrderedQuad, OrderedQuadDraw, QuadBlend};
use me_vfx::{ParticleBlendMode, ParticleQuad2D, ParticleSystem2D};
use std::fmt;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleSpritePolicy { Editor, Player }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParticleSpriteError {
    pub entity: Entity,
    pub frame_index: Option<u8>,
    pub reference: SpriteReference,
    pub reason: String,
}

impl fmt::Display for ParticleSpriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ParticleSystem2D entity {:?}", self.entity)?;
        if let Some(index) = self.frame_index { write!(f, " flipbook.frames[{index}]")?; }
        write!(f, " Sprite {:?}, path {:?}, slice {}: {}", self.reference.guid, self.reference.path, self.reference.slice_id, self.reason)
    }
}

impl std::error::Error for ParticleSpriteError {}

#[derive(Clone, Debug, PartialEq)]
pub enum ParticleSpriteState {
    Solid,
    Sampled { key: SpriteKey, texture: SpriteTexture, sampling: SpriteSampling },
    Missing(ParticleSpriteError),
}

impl ParticleSpriteState {
    pub fn sprite_key(&self) -> Option<SpriteKey> {
        match self {
            Self::Sampled { key, .. } => Some(*key),
            _ => None,
        }
    }

    pub fn texture_slot(&self) -> Option<u16> {
        match self {
            Self::Sampled { texture, .. } => Some(texture.texture),
            _ => None,
        }
    }
}

pub fn particle_sprite_reference(system: &ParticleSystem2D) -> SpriteReference {
    SpriteReference { guid: system.sprite_guid, path: system.sprite_path.clone(), slice_id: system.sprite_slice_id }
}

/// Resolve again after SpriteAssets refreshes. A paused preview can keep the same simulation samples.
pub fn resolve_particle_sprite(assets: &mut SpriteAssets, renderer: &mut SceneRenderer, entity: Entity, system: &ParticleSystem2D, policy: ParticleSpritePolicy)
    -> Result<ParticleSpriteState, ParticleSpriteError>
{
    let reference = particle_sprite_reference(system);
    resolve_particle_sprite_reference(assets, renderer, entity, &reference, policy)
}

pub(crate) fn resolve_particle_sprite_reference(assets: &mut SpriteAssets, renderer: &mut SceneRenderer, entity: Entity, reference: &SpriteReference, policy: ParticleSpritePolicy)
    -> Result<ParticleSpriteState, ParticleSpriteError>
{
    if reference.is_empty() { return Ok(ParticleSpriteState::Solid); }
    match assets.resolve_with_sampling(renderer, reference) {
        Ok((sprite, sampling)) => Ok(ParticleSpriteState::Sampled { key: sprite.key, texture: sprite.texture, sampling }),
        Err(reason) => {
            let error = ParticleSpriteError { entity, frame_index: None, reference: reference.clone(), reason };
            match policy {
                ParticleSpritePolicy::Editor => Ok(ParticleSpriteState::Missing(error)),
                ParticleSpritePolicy::Player => Err(error),
            }
        }
    }
}

pub(super) fn ordered_quad(sample: &ParticleQuad2D, sprite: &ParticleSpriteState) -> Option<OrderedQuad> {
    if sample.edge_x == Vec3::ZERO || sample.edge_y == Vec3::ZERO || sample.color[3] == 0.0 { return None; }
    let origin = (sample.center + sample.edge_y * 0.5 - sample.edge_x * 0.5).to_array();
    let axes = [sample.edge_x.to_array(), (-sample.edge_y).to_array()];
    let tint = || {
        // OrderedQuad decodes its tint to linear in the vertex shader. Alpha is already linear.
        let mut color = sample.color;
        for value in &mut color[..3] {
            *value = if *value <= 0.0031308 { *value * 12.92 } else { 1.055 * value.powf(1.0 / 2.4) - 0.055 };
        }
        color
    };
    Some(match sprite {
        ParticleSpriteState::Solid => OrderedQuad::world_solid(origin, axes, tint()),
        ParticleSpriteState::Sampled { texture, .. } => {
            let quad = OrderedQuad::world_sprite(origin, axes, texture.uv_rect(), tint(), texture.texture, texture.filter);
            let region = texture.source_rect();
            texture.isolate_sampling(quad, region, region)
        }
        ParticleSpriteState::Missing(_) => OrderedQuad::world_missing_sprite(origin, axes),
    })
}

/// One contiguous emitter range with a single blend state and sampled texture binding.
#[derive(Clone, Debug)]
pub struct ParticleDrawBatch<'a> {
    pub quad_range: Range<usize>,
    pub blend: QuadBlend,
    pub sprite: &'a ParticleSpriteState,
}

impl ParticleDrawBatch<'_> {
    pub fn world_draw<'q>(&self, quads: &'q [OrderedQuad], entity: Entity, sort_key: World2dSortKey) -> World2dDraw<'q> {
        World2dDraw::new(World2dOrder::new(sort_key, entity, World2dDrawKind::Particle),
            OrderedQuadDraw::stream(&quads[self.quad_range.clone()], self.blend))
    }
}

/// Append samples in existing paint order. Pass the simulation's ordered slice or map sorted indices to sample references.
/// Omitted draws leave simulation counts untouched.
pub fn append_particle_quads<'s, 'a>(out: &mut Vec<OrderedQuad>, sorted_quads: impl IntoIterator<Item = &'s ParticleQuad2D>,
    blend: ParticleBlendMode, sprite: &'a ParticleSpriteState) -> Option<ParticleDrawBatch<'a>>
{
    let start = out.len();
    out.extend(sorted_quads.into_iter().filter_map(|sample| ordered_quad(sample, sprite)));
    (out.len() != start).then_some(ParticleDrawBatch { quad_range: start..out.len(), blend: particle_quad_blend(blend), sprite })
}

pub(super) fn particle_quad_blend(blend: ParticleBlendMode) -> QuadBlend {
    match blend {
        ParticleBlendMode::Alpha => QuadBlend::Alpha,
        ParticleBlendMode::Additive => QuadBlend::Additive,
    }
}

#[cfg(test)]
mod tests;
