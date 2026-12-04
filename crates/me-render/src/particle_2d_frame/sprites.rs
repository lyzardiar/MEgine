use super::{ParticleSpriteError, ParticleSpritePolicy, ParticleSpriteState};
use crate::particle_2d_assets::particle_sprite_reference;
use crate::sprite_assets::{SpriteAssets, SpriteReference};
use crate::SceneRenderer;
use me_ecs::Entity;
use me_vfx::ParticleSystem2D;
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub(super) enum ParticleSprites {
    Single { reference: SpriteReference, empty_table: bool },
    Flipbook(Vec<SpriteReference>),
}

impl From<&ParticleSystem2D> for ParticleSprites {
    fn from(system: &ParticleSystem2D) -> Self {
        if system.flipbook.is_active() {
            Self::Flipbook(system.flipbook.frames.iter().map(|frame| {
                if frame.is_empty() { SpriteReference { guid: None, path: String::new(), slice_id: 0 } }
                else { SpriteReference { guid: frame.sprite_guid, path: frame.sprite_path.clone(), slice_id: frame.sprite_slice_id } }
            }).collect())
        } else {
            Self::Single { reference: particle_sprite_reference(system), empty_table: system.flipbook.enabled }
        }
    }
}

#[derive(Default)]
pub(crate) struct ParticleSpriteWarnings {
    empty_tables: HashSet<Entity>,
    missing_slots: HashSet<(Entity, SpriteReference, String)>,
    pending: Vec<String>,
}

impl SceneRenderer {
    pub fn take_particle_sprite_warnings(&mut self) -> Vec<String> {
        std::mem::take(&mut self.frame_2d.particle_sprite_warnings.pending)
    }
}

pub(super) struct SpriteFrameResolver<'a> {
    renderer: &'a mut SceneRenderer,
    assets: &'a mut Option<Result<SpriteAssets, String>>,
    project: &'a Path,
    policy: ParticleSpritePolicy,
    resolved: HashMap<(SpriteReference, bool), Result<ParticleSpriteState, String>>,
}

impl<'a> SpriteFrameResolver<'a> {
    pub(super) fn new(renderer: &'a mut SceneRenderer, assets: &'a mut Option<Result<SpriteAssets, String>>,
        project: &'a Path, policy: ParticleSpritePolicy,
    ) -> Self {
        Self { renderer, assets, project, policy, resolved: HashMap::new() }
    }

    pub(super) fn warn_empty_table(&mut self, entity: Entity) {
        let warnings = &mut self.renderer.frame_2d.particle_sprite_warnings;
        if warnings.empty_tables.insert(entity) {
            let message = format!("ParticleSystem2D entity {entity:?} EmptyFlipbookTable: using the single Sprite");
            tracing::warn!("{message}");
            warnings.pending.push(message);
        }
    }

    pub(super) fn resolve(&mut self, entity: Entity, reference: &SpriteReference, frame_index: Option<u8>) -> Result<ParticleSpriteState, ParticleSpriteError> {
        if reference.is_empty() { return Ok(ParticleSpriteState::Solid); }
        let strict = frame_index.is_some();
        let result = self.resolved.entry((reference.clone(), strict)).or_insert_with(|| {
            let assets = self.assets.get_or_insert_with(|| SpriteAssets::open(self.project)).as_mut().map_err(|reason| reason.clone())?;
            let (sprite, sampling) = if strict { assets.resolve_flipbook_sample(self.renderer, reference) }
                else { assets.resolve_with_sampling(self.renderer, reference) }?;
            Ok(ParticleSpriteState::Sampled { key: sprite.key, texture: sprite.texture, sampling })
        });
        match result {
            Ok(sprite) => Ok(sprite.clone()),
            Err(reason) => {
                let error = ParticleSpriteError { entity, frame_index, reference: reference.clone(), reason: reason.clone() };
                if self.policy == ParticleSpritePolicy::Player { return Err(error); }
                let warnings = &mut self.renderer.frame_2d.particle_sprite_warnings;
                if strict && warnings.missing_slots.insert((entity, reference.clone(), reason.clone())) {
                    let message = error.to_string();
                    tracing::warn!("{message}");
                    warnings.pending.push(message);
                }
                Ok(ParticleSpriteState::Missing(error))
            }
        }
    }
}

/// Check all authored references before Player advances the simulation, including unused active slots.
pub fn preflight_particle_sprites<'a>(renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>, project: &Path,
    emitters: impl IntoIterator<Item = (Entity, &'a ParticleSystem2D)>,
) -> Result<(), ParticleSpriteError> {
    warm_particle_sprites(renderer, assets, project, emitters, ParticleSpritePolicy::Player)
}

pub fn warm_particle_sprites<'a>(renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>, project: &Path,
    emitters: impl IntoIterator<Item = (Entity, &'a ParticleSystem2D)>, policy: ParticleSpritePolicy,
) -> Result<(), ParticleSpriteError> {
    let mut resolver = SpriteFrameResolver::new(renderer, assets, project, policy);
    for (entity, emitter) in emitters {
        if emitter.validate().is_err() { continue; }
        match ParticleSprites::from(emitter) {
            ParticleSprites::Single { reference, empty_table } => {
                if empty_table { resolver.warn_empty_table(entity); }
                resolver.resolve(entity, &reference, None)?;
            }
            ParticleSprites::Flipbook(frames) => {
                for (index, reference) in frames.iter().enumerate() {
                    resolver.resolve(entity, reference, Some(index as u8))?;
                }
            }
        }
    }
    Ok(())
}
