//! Transactional edits for authored 2D lighting.

use super::{CanvasComponentEdit, InverseOp, SceneOp, TxError};
use crate::prefab_diff::authoring_2d;
use bevy_ecs::prelude::*;
use me_ecs::{LocalTransform, WorldTransform};
use me_render::{Light2D, LightMode2D, ShadowCaster2D, SpriteRenderer};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
enum ComponentKind {
    Light,
    Caster,
    Sprite,
}

impl ComponentKind {
    fn name(self) -> &'static str {
        match self { Self::Light => "Light2D", Self::Caster => "ShadowCaster2D", Self::Sprite => "SpriteRenderer" }
    }

    fn exists(self, entity: EntityRef<'_>) -> bool {
        match self {
            Self::Light => entity.contains::<Light2D>(),
            Self::Caster => entity.contains::<ShadowCaster2D>(),
            Self::Sprite => entity.contains::<SpriteRenderer>(),
        }
    }
}

enum LightingEdit<'a> {
    Light(Option<&'a Light2D>),
    Caster(Option<&'a ShadowCaster2D>),
    Sprite(LightMode2D),
}

impl LightingEdit<'_> {
    fn kind(&self) -> ComponentKind {
        match self { Self::Light(_) => ComponentKind::Light, Self::Caster(_) => ComponentKind::Caster, Self::Sprite(_) => ComponentKind::Sprite }
    }

    fn keeps_component(&self) -> bool {
        match self { Self::Light(value) => value.is_some(), Self::Caster(value) => value.is_some(), Self::Sprite(_) => true }
    }
}

pub(super) struct LightingOp<'a> {
    entity_bits: u64,
    needs_existing: bool,
    edit: LightingEdit<'a>,
}

impl<'a> LightingOp<'a> {
    pub(super) fn from_scene_op(op: &'a SceneOp) -> Self {
        let (entity_bits, needs_existing, edit) = match op {
            SceneOp::AddLight2D { entity_bits, light } => (*entity_bits, false, LightingEdit::Light(Some(light))),
            SceneOp::UpdateLight2D { entity_bits, light } => (*entity_bits, true, LightingEdit::Light(Some(light))),
            SceneOp::RemoveLight2D { entity_bits } => (*entity_bits, true, LightingEdit::Light(None)),
            SceneOp::AddShadowCaster2D { entity_bits, caster } => (*entity_bits, false, LightingEdit::Caster(Some(caster))),
            SceneOp::UpdateShadowCaster2D { entity_bits, caster } => (*entity_bits, true, LightingEdit::Caster(Some(caster))),
            SceneOp::RemoveShadowCaster2D { entity_bits } => (*entity_bits, true, LightingEdit::Caster(None)),
            SceneOp::SetSpriteLightMode { entity_bits, light_mode } => (*entity_bits, true, LightingEdit::Sprite(*light_mode)),
            _ => unreachable!("expected a lighting operation"),
        };
        Self { entity_bits, needs_existing, edit }
    }

    fn entity(&self) -> Result<Entity, TxError> {
        Entity::try_from_bits(self.entity_bits).ok_or(TxError::UnknownEntity(self.entity_bits))
    }

    fn validate_presence(&self, exists: bool) -> Result<(), TxError> {
        let component = self.edit.kind().name();
        match (self.needs_existing, exists) {
            (true, false) => Err(TxError::MissingLightingComponent { entity_bits: self.entity_bits, component }),
            (false, true) => Err(TxError::DuplicateLightingComponent { entity_bits: self.entity_bits, component }),
            _ => Ok(()),
        }
    }

    pub(super) fn apply(self, world: &mut World) -> Result<InverseOp, TxError> {
        let entity = self.entity()?;
        let live = world.get_entity(entity).map_err(|_| TxError::UnknownEntity(self.entity_bits))?;
        self.validate_presence(self.edit.kind().exists(live))?;
        let mut live = world.entity_mut(entity);
        match self.edit {
            LightingEdit::Light(value) => exchange_component(live, &CanvasComponentEdit::Light2D(value.cloned())),
            LightingEdit::Caster(value) => exchange_component(live, &CanvasComponentEdit::ShadowCaster2D(value.cloned())),
            LightingEdit::Sprite(light_mode) => {
                let mut sprite = live.get_mut::<SpriteRenderer>().expect("validated SpriteRenderer");
                let previous = std::mem::replace(&mut sprite.light_mode, light_mode);
                Ok(InverseOp::RestoreSpriteLightMode(entity, previous))
            }
        }
    }
}

#[derive(Default)]
pub(super) struct LightingDryRun {
    removed: HashSet<Entity>,
    presence: HashMap<(Entity, ComponentKind), bool>,
    lights: HashMap<Entity, Option<Light2D>>,
}

impl LightingDryRun {
    pub(super) fn despawn(&mut self, entity: Entity) { self.removed.insert(entity); }

    pub(super) fn light<'a>(&'a self, world: &'a World, entity: Entity) -> Option<&'a Light2D> {
        self.lights.get(&entity).map(Option::as_ref).unwrap_or_else(|| world.get::<Light2D>(entity))
    }

    pub(super) fn set_light(&mut self, entity: Entity, light: Option<Light2D>) { self.lights.insert(entity, light); }

    pub(super) fn stage_light(&mut self, world: &World, entity: Entity, light: Option<&Light2D>) -> Result<bool, TxError> {
        let previous = self.light(world, entity);
        authoring_2d::validate_light(previous, light)?;
        let changed = !authoring_2d::same_light_value(previous, light);
        self.set_light(entity, light.cloned());
        Ok(changed)
    }

    pub(super) fn canvas_edit(&mut self, entity: Entity, component: &CanvasComponentEdit) {
        let (kind, exists) = match component {
            CanvasComponentEdit::Sprite(value) => (ComponentKind::Sprite, value.is_some()),
            CanvasComponentEdit::ShadowCaster2D(value) => (ComponentKind::Caster, value.is_some()),
            _ => return,
        };
        self.presence.insert((entity, kind), exists);
    }

    pub(super) fn check(&mut self, world: &World, op: LightingOp<'_>) -> Result<bool, TxError> {
        let entity = op.entity()?;
        if self.removed.contains(&entity) { return Err(TxError::UnknownEntity(op.entity_bits)); }
        let live = world.get_entity(entity).map_err(|_| TxError::UnknownEntity(op.entity_bits))?;
        if let LightingEdit::Light(value) = &op.edit {
            op.validate_presence(self.light(world, entity).is_some())?;
            return self.stage_light(world, entity, *value);
        }
        let kind = op.edit.kind();
        let exists = self.presence.get(&(entity, kind)).copied().unwrap_or_else(|| kind.exists(live));
        op.validate_presence(exists)?;
        self.presence.insert((entity, kind), op.edit.keeps_component());
        Ok(true)
    }
}

#[derive(Clone, Debug)]
pub(super) struct LightingComponentBefore {
    component: CanvasComponentEdit,
    remove_local: bool,
    remove_world: bool,
}

pub(super) fn exchange_component(live: EntityWorldMut<'_>, component: &CanvasComponentEdit) -> Result<InverseOp, TxError> {
    if let CanvasComponentEdit::Light2D(value) = component {
        let previous = live.get::<Light2D>();
        authoring_2d::validate_light(previous, value.as_ref())?;
        if authoring_2d::same_light_value(previous, value.as_ref()) { return Ok(InverseOp::Noop); }
    }
    let entity = live.id();
    let remove_local = !live.contains::<LocalTransform>();
    let remove_world = !live.contains::<WorldTransform>();
    let component = component.exchange(live);
    Ok(InverseOp::RestoreLightingComponent(entity, Box::new(LightingComponentBefore { component, remove_local, remove_world })))
}

impl LightingComponentBefore {
    pub(super) fn restore(self, world: &mut World, entity: Entity) {
        if let Ok(live) = world.get_entity_mut(entity) {
            self.component.exchange(live);
            let mut live = world.entity_mut(entity);
            // Insertion can supply Bevy's required transform components.
            if self.remove_world { live.remove::<WorldTransform>(); }
            if self.remove_local { live.remove::<LocalTransform>(); }
        }
    }
}
