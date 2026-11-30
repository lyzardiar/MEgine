//! Reversible edits and compound creation for authored 2D scene components.

use super::{CommittedTransaction, InverseOp, SceneOp, TransactionLog, TxError, rebind_entity};
use std::collections::HashMap;
use crate::{AnimationPlayer2D, CanvasScaler, RectTransform, RuntimeCanvasCameraBinding, SceneLayer, SceneName, SiblingIndex, UiButton, UiCanvas, UiImage, UiLayoutElement, UiLayoutGroup, UiText};
use bevy_ecs::prelude::*;
use me_ecs::{LocalTransform, ParentEntity, WorldTransform};
use me_physics::{Collider2D, PhysicsSettings2D, RigidBody2D, TilemapCollider2D, set_physics_settings_2d};
use me_render::{Camera3D, Light2D, ShadowCaster2D, SpriteRenderer};

#[derive(Clone, Debug)]
pub enum CanvasComponentEdit {
    Sibling(Option<u32>),
    Camera(Option<Camera3D>),
    Sprite(Option<SpriteRenderer>),
    Light2D(Option<Light2D>),
    ShadowCaster2D(Option<ShadowCaster2D>),
    Rect(Option<RectTransform>),
    Canvas(Option<UiCanvas>),
    Scaler(Option<CanvasScaler>),
    Image(Option<UiImage>),
    Text(Option<UiText>),
    Button(Option<UiButton>),
    Layer(Option<u8>),
    RigidBody2D(Option<RigidBody2D>),
    Collider2D(Option<Collider2D>),
    TilemapCollider2D(Option<TilemapCollider2D>),
    AnimationPlayer2D(Option<AnimationPlayer2D>),
    LayoutGroup(Option<UiLayoutGroup>),
    LayoutElement(Option<UiLayoutElement>),
}

impl CanvasComponentEdit {
    pub(crate) fn exchange(&self, mut entity: EntityWorldMut<'_>) -> Self {
        fn swap<T: Component + Clone>(entity: &mut EntityWorldMut<'_>, value: &Option<T>) -> Option<T> {
            let before = entity.get::<T>().cloned();
            if let Some(value) = value {
                entity.insert(value.clone());
            } else {
                entity.remove::<T>();
            }
            before
        }
        match self {
            Self::Sibling(index) => Self::Sibling(swap(&mut entity, &index.map(SiblingIndex)).map(|i| i.0)),
            Self::Camera(value) => Self::Camera(swap(&mut entity, value)),
            Self::Sprite(value) => Self::Sprite(swap(&mut entity, value)),
            Self::Light2D(value) => Self::Light2D(swap(&mut entity, value)),
            Self::ShadowCaster2D(value) => Self::ShadowCaster2D(swap(&mut entity, value)),
            Self::Rect(value) => Self::Rect(swap(&mut entity, &value.map(RectTransform::normalized))),
            Self::Canvas(value) => Self::Canvas(swap(&mut entity, value)),
            Self::Scaler(value) => Self::Scaler(swap(&mut entity, value)),
            Self::Image(value) => Self::Image(swap(&mut entity, value)),
            Self::Text(value) => Self::Text(swap(&mut entity, value)),
            Self::Button(value) => Self::Button(swap(&mut entity, value)),
            Self::Layer(layer) => Self::Layer(swap(&mut entity, &layer.map(SceneLayer)).map(|layer| layer.0)),
            Self::RigidBody2D(value) => Self::RigidBody2D(swap(&mut entity, value)),
            Self::Collider2D(value) => Self::Collider2D(swap(&mut entity, value)),
            Self::TilemapCollider2D(value) => Self::TilemapCollider2D(swap(&mut entity, value)),
            Self::AnimationPlayer2D(value) => Self::AnimationPlayer2D(swap(&mut entity, value)),
            Self::LayoutGroup(value) => Self::LayoutGroup(swap(&mut entity, value)),
            Self::LayoutElement(value) => Self::LayoutElement(swap(&mut entity, value)),
        }
    }

    fn rebind(&mut self, entities: &HashMap<u64, Entity>) {
        if let Self::AnimationPlayer2D(Some(player)) = self { player.rebind_scene_entities(entities); }
        if let Self::Canvas(Some(canvas)) = self
            && let RuntimeCanvasCameraBinding::Entity { entity, .. } = &mut canvas.camera_binding
        {
            rebind_entity(entities, entity);
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum CanvasSpawnParent {
    Existing(Entity),
    Earlier(usize),
}

#[derive(Clone, Debug, Default)]
pub struct CanvasSpawn {
    pub name: String,
    pub parent: Option<CanvasSpawnParent>,
    pub local: LocalTransform,
    pub layer: u8,
    pub sibling_index: u32,
    pub components: Vec<CanvasComponentEdit>,
}

pub(super) fn validate_canvas_spawn(world: &World, records: &[CanvasSpawn]) -> Result<(), TxError> {
    for (index, record) in records.iter().enumerate() {
        match record.parent {
            Some(CanvasSpawnParent::Earlier(parent)) if parent >= index => return Err(TxError::InvalidSpawnParent),
            Some(CanvasSpawnParent::Existing(parent)) if world.get_entity(parent).is_err() => return Err(TxError::UnknownEntity(parent.to_bits())),
            _ => {}
        }
    }
    Ok(())
}

impl CanvasSpawn {
    pub(crate) fn spawn(&self, world: &mut World, earlier: &[Entity]) -> Entity {
        let entity = world.spawn((SceneName(self.name.clone()), self.local, WorldTransform::IDENTITY, SceneLayer(self.layer), SiblingIndex(self.sibling_index))).id();
        if let Some(parent) = self.parent {
            let parent = match parent { CanvasSpawnParent::Existing(entity) => entity, CanvasSpawnParent::Earlier(index) => earlier[index] };
            world.entity_mut(entity).insert(ParentEntity(parent));
        }
        for component in &self.components {
            component.exchange(world.entity_mut(entity));
        }
        entity
    }
}

pub(super) fn validate_physics_settings_2d(settings: PhysicsSettings2D) -> Result<(), TxError> {
    if settings.gravity.into_iter().all(f32::is_finite) { Ok(()) } else { Err(TxError::InvalidPhysicsGravity) }
}

pub(super) fn apply_physics_settings_2d(world: &mut World, settings: PhysicsSettings2D) -> Result<InverseOp, TxError> {
    validate_physics_settings_2d(settings)?;
    let previous = world.get_resource::<PhysicsSettings2D>().copied().unwrap_or_default();
    set_physics_settings_2d(world, settings);
    Ok(InverseOp::RestorePhysicsSettings2D(previous))
}

impl TransactionLog {
    /// Rebind undo/redo history after a snapshot restore or replayed creation allocates new ECS handles.
    pub fn rebind_scene_entities(&mut self, entities: &HashMap<u64, Entity>) {
        if entities.is_empty() { return; }
        for tx in self.undo_stack.iter_mut().chain(&mut self.redo_stack) {
            tx.rebind(entities);
        }
    }
}

impl CommittedTransaction {
    pub(super) fn rebind(&mut self, entities: &HashMap<u64, Entity>) {
        if entities.is_empty() { return; }
        let rebind_bits = |bits: &mut u64| {
            if let Some(new) = entities.get(bits) { *bits = new.to_bits(); }
        };
        self.spawned_entities.iter_mut().for_each(|entity| rebind_entity(entities, entity));
        for op in &mut self.forward_ops {
            match op {
                SceneOp::Spawn { .. } | SceneOp::SetPhysicsSettings2D(_) => {}
                SceneOp::SpawnCanvas(records) => {
                    for record in records {
                        if let Some(CanvasSpawnParent::Existing(entity)) = &mut record.parent { rebind_entity(entities, entity); }
                        for component in &mut record.components { component.rebind(entities); }
                    }
                }
                SceneOp::PasteSubtree { subtree, parent, .. } => {
                    if let Some(parent) = parent { rebind_entity(entities, parent); }
                    subtree.rebind_scene_entities(entities);
                }
                SceneOp::Despawn { entity_bits } | SceneOp::SetName { entity_bits, .. } | SceneOp::SetTransform { entity_bits, .. }
                | SceneOp::SetMeshColor { entity_bits, .. } | SceneOp::AddLight2D { entity_bits, .. } | SceneOp::UpdateLight2D { entity_bits, .. }
                | SceneOp::RemoveLight2D { entity_bits } | SceneOp::AddShadowCaster2D { entity_bits, .. } | SceneOp::UpdateShadowCaster2D { entity_bits, .. }
                | SceneOp::RemoveShadowCaster2D { entity_bits } | SceneOp::SetSpriteLightMode { entity_bits, .. } => rebind_bits(entity_bits),
                SceneOp::SetCanvasComponent { entity_bits, component } => {
                    rebind_bits(entity_bits);
                    component.rebind(entities);
                }
                SceneOp::SetParent { entity_bits, parent_bits } => {
                    rebind_bits(entity_bits);
                    if let Some(parent) = parent_bits { rebind_bits(parent); }
                }
            }
        }
        for op in &mut self.inverse_ops { op.rebind(entities); }
    }
}

impl InverseOp {
    pub(super) fn rebind(&mut self, entities: &HashMap<u64, Entity>) {
        let rebind = |entity: &mut Entity| rebind_entity(entities, entity);
        match self {
            Self::DespawnSpawned(entity) | Self::RestoreName(entity, _) | Self::RestoreTransform(entity, _)
            | Self::RestoreMesh(entity, _) | Self::RestoreLightingComponent(entity, _) | Self::RestoreSpriteLightMode(entity, _) => rebind(entity),
            Self::RestoreCanvasComponent(entity, component) => {
                rebind(entity);
                component.rebind(entities);
            }
            Self::DespawnCanvas(entities) => entities.iter_mut().for_each(rebind),
            Self::RestoreParent(entity, parent) => {
                rebind(entity);
                if let Some(parent) = parent { rebind(parent); }
            }
            Self::RespawnRemoved(removed) => removed.rebind(entities),
            Self::RestorePhysicsSettings2D(_) => {}
        }
    }
}
