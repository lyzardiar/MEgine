use super::{CanvasSpawn, InverseOp, SceneOp, TxError, entity_from_bits};
use crate::RectTransform;
use me_ecs::{Entity, LocalTransform, World};
use me_render::SpriteShape2D;
use std::collections::{HashMap, HashSet};

pub(super) fn preflight(ops: &[SceneOp]) -> Result<(), TxError> {
    for op in ops {
        if let SceneOp::UpdateSpriteShape2D { shape, .. } = op { validate(shape)?; }
    }
    Ok(())
}

fn validate(shape: &SpriteShape2D) -> Result<(), TxError> {
    shape.validate_params().map_err(TxError::InvalidSpriteShape2D)
}

pub(super) fn spawn(world: &mut World, local: LocalTransform, sibling_index: u32, spawned: &mut Vec<Entity>) -> InverseOp {
    let record = CanvasSpawn { name: "Sprite Shape".into(), local, sibling_index, ..Default::default() };
    let entity = record.spawn(world, &[]);
    world.entity_mut(entity).insert(SpriteShape2D::default());
    spawned.push(entity);
    InverseOp::DespawnSpawned(entity)
}

pub(super) enum Edit<'a> {
    Add,
    Update(&'a SpriteShape2D),
    Remove,
}

impl Edit<'_> {
    fn next(self, bits: u64, present: bool, has_rect: bool) -> Result<Option<SpriteShape2D>, TxError> {
        match self {
            Self::Add if present => Err(TxError::SpriteShapeAlreadyAttached(bits)),
            Self::Add if has_rect => Err(TxError::SpriteShapeOnRectTransform(bits)),
            Self::Add => Ok(Some(SpriteShape2D::default())),
            Self::Update(_) | Self::Remove if !present => Err(TxError::MissingSpriteShape2D(bits)),
            Self::Update(shape) => {
                validate(shape)?;
                Ok(Some(shape.clone()))
            }
            Self::Remove => Ok(None),
        }
    }

    pub(super) fn apply(self, world: &mut World, bits: u64) -> Result<InverseOp, TxError> {
        let entity = entity_from_bits(bits)?;
        let previous = current(world, entity)?;
        let next = self.next(bits, previous.is_some(), world.get::<RectTransform>(entity).is_some())?;
        if previous == next.as_ref() { return Ok(InverseOp::Noop); }
        let inverse = InverseOp::RestoreSpriteShape2D(entity, previous.cloned().map(Box::new));
        restore(world, entity, next);
        Ok(inverse)
    }
}

fn current(world: &World, entity: Entity) -> Result<Option<&SpriteShape2D>, TxError> {
    if world.get::<LocalTransform>(entity).is_none() { return Err(TxError::UnknownEntity(entity.to_bits())); }
    Ok(world.get::<SpriteShape2D>(entity))
}

pub(super) fn restore(world: &mut World, entity: Entity, value: Option<SpriteShape2D>) {
    if let Ok(mut target) = world.get_entity_mut(entity) {
        if let Some(value) = value { target.insert(value); } else { target.remove::<SpriteShape2D>(); }
    }
}

#[derive(Default)]
pub(super) struct Preview {
    shapes: HashMap<Entity, Option<SpriteShape2D>>,
    rects: HashMap<u64, bool>,
}

impl Preview {
    pub(super) fn set_rect(&mut self, bits: u64, present: bool) { self.rects.insert(bits, present); }

    pub(super) fn edit(&mut self, world: &World, despawned: &HashSet<Entity>, bits: u64, edit: Edit<'_>) -> Result<bool, TxError> {
        let entity = entity_from_bits(bits)?;
        if despawned.contains(&entity) { return Err(TxError::UnknownEntity(bits)); }
        let authored = current(world, entity)?;
        let previous = self.shapes.get(&entity).map_or(authored, Option::as_ref);
        let has_rect = self.rects.get(&bits).copied().unwrap_or_else(|| world.get::<RectTransform>(entity).is_some());
        let next = edit.next(bits, previous.is_some(), has_rect)?;
        let changed = previous != next.as_ref();
        self.shapes.insert(entity, next);
        Ok(changed)
    }
}

#[cfg(test)]
#[path = "sprite_shape_transaction_tests.rs"]
mod tests;
