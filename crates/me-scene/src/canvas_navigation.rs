//! Authored focus configuration and scene-local entity references.

use crate::{RectTransform, record_keys::record_id};
use bevy_ecs::prelude::*;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

/// File-local record ID. Explicit missing references never bind an unrelated record.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum CanvasEntityBinding {
    #[default]
    Unassigned,
    Entity(u64),
    Missing(u64),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RuntimeCanvasEntityBinding {
    #[default]
    Unassigned,
    Entity { entity: Entity, stable_id: u64 },
    Missing(u64),
}

impl RuntimeCanvasEntityBinding {
    pub fn bind(entity: Entity) -> Self {
        Self::Entity { entity, stable_id: entity.to_bits() }
    }

    pub fn bind_in_world(world: &World, entity: Entity) -> Self {
        Self::Entity { entity, stable_id: record_id(world, entity) }
    }

    /// The stored handle may be stale. Use `resolve` before accessing an entity.
    pub fn target(self) -> Option<Entity> {
        match self {
            Self::Entity { entity, .. } => Some(entity),
            Self::Unassigned | Self::Missing(_) => None,
        }
    }

    pub fn resolve(self, world: &World) -> Option<Entity> {
        self.target().filter(|&entity| world.get_entity(entity).is_ok())
    }

    pub fn status(self, world: &World) -> CanvasEntityBinding {
        self.serialize_with(|entity| world.get_entity(entity).ok().map(|_| record_id(world, entity)))
    }

    pub(crate) fn serialize_with(self, id_of: impl FnOnce(Entity) -> Option<u64>) -> CanvasEntityBinding {
        match self {
            Self::Unassigned => CanvasEntityBinding::Unassigned,
            Self::Entity { entity, stable_id } => id_of(entity).map_or(CanvasEntityBinding::Missing(stable_id), CanvasEntityBinding::Entity),
            Self::Missing(id) => CanvasEntityBinding::Missing(id),
        }
    }
}

impl CanvasEntityBinding {
    pub(crate) fn resolve_with(self, resolve: impl FnOnce(u64) -> Option<(Entity, u64)>) -> RuntimeCanvasEntityBinding {
        match self {
            Self::Unassigned => RuntimeCanvasEntityBinding::Unassigned,
            Self::Entity(id) => resolve(id).map_or(RuntimeCanvasEntityBinding::Missing(id), |(entity, stable_id)| {
                RuntimeCanvasEntityBinding::Entity { entity, stable_id }
            }),
            Self::Missing(id) => RuntimeCanvasEntityBinding::Missing(id),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum NavigationMode {
    #[default]
    Automatic,
    Horizontal,
    Vertical,
    Explicit,
    None,
}

pub type UiNavigation = UiNavigationData<RuntimeCanvasEntityBinding>;
pub type SerializedUiNavigation = UiNavigationData<CanvasEntityBinding>;

#[derive(Component, Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default, bound(deserialize = "B: Deserialize<'de> + Default"))]
pub struct UiNavigationData<B: Send + Sync + 'static> {
    pub mode: NavigationMode,
    pub select_on_up: B,
    pub select_on_down: B,
    pub select_on_left: B,
    pub select_on_right: B,
    pub wrap_around: bool,
}

impl<B: Copy + Send + Sync + 'static> UiNavigationData<B> {
    pub(crate) fn bindings(self) -> [B; 4] {
        [self.select_on_up, self.select_on_down, self.select_on_left, self.select_on_right]
    }

    pub(crate) fn map_bindings<T: Send + Sync + 'static>(self, mut map: impl FnMut(B) -> T) -> UiNavigationData<T> {
        UiNavigationData {
            mode: self.mode, wrap_around: self.wrap_around,
            select_on_up: map(self.select_on_up), select_on_down: map(self.select_on_down),
            select_on_left: map(self.select_on_left), select_on_right: map(self.select_on_right),
        }
    }
}

pub(crate) fn default_focused_color() -> [f32; 4] { [0.88, 0.94, 1.0, 1.0] }
