//! Authored Canvas controls. Focus, drag, preedit and selection are runtime state.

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

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default)]
pub struct RectMask2D {
    pub enabled: bool,
    /// Left, bottom, right and top in local Y-up units.
    pub padding: [f32; 4],
    pub softness: [u32; 2],
}

impl Default for RectMask2D {
    fn default() -> Self { Self { enabled: true, padding: [0.0; 4], softness: [0; 2] } }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ScrollMovementType {
    #[default]
    Clamped,
    Unrestricted,
}

pub type ScrollRect = ScrollRectData<RuntimeCanvasEntityBinding>;
pub type SerializedScrollRect = ScrollRectData<CanvasEntityBinding>;

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default, bound(deserialize = "B: Deserialize<'de> + Default"))]
pub struct ScrollRectData<B: Send + Sync + 'static> {
    pub enabled: bool,
    pub viewport: B,
    pub content: B,
    pub horizontal: bool,
    pub vertical: bool,
    pub movement_type: ScrollMovementType,
    pub scroll_sensitivity: f32,
    pub drag_threshold_px: f32,
    pub normalized_position: [f32; 2],
}

impl<B: Default + Send + Sync + 'static> Default for ScrollRectData<B> {
    fn default() -> Self {
        Self {
            enabled: true, viewport: B::default(), content: B::default(), horizontal: false, vertical: true,
            movement_type: ScrollMovementType::Clamped, scroll_sensitivity: 24.0, drag_threshold_px: 6.0, normalized_position: [0.0, 1.0],
        }
    }
}

impl<B: Send + Sync + 'static> ScrollRectData<B> {
    pub(crate) fn map_bindings<T: Send + Sync + 'static>(self, mut map: impl FnMut(B) -> T) -> ScrollRectData<T> {
        let Self { enabled, viewport, content, horizontal, vertical, movement_type, scroll_sensitivity, drag_threshold_px, normalized_position } = self;
        ScrollRectData { enabled, viewport: map(viewport), content: map(content), horizontal, vertical, movement_type, scroll_sensitivity, drag_threshold_px, normalized_position }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum InputLineType {
    #[default]
    SingleLine,
    MultiLineSubmit,
    MultiLineNewline,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum InputContentType {
    #[default]
    Standard,
    IntegerNumber,
    DecimalNumber,
    Password,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum InputTextBinding {
    #[default]
    None,
    SyncText { target_name: String, prefix: String },
    ScriptCallback { fn_name: String },
}

pub type UiInputField = UiInputFieldData<RuntimeCanvasEntityBinding>;
pub type SerializedUiInputField = UiInputFieldData<CanvasEntityBinding>;

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default, bound(deserialize = "B: Deserialize<'de> + Default"))]
pub struct UiInputFieldData<B: Send + Sync + 'static> {
    pub interactable: bool,
    pub text: String,
    pub character_limit: u32,
    pub line_type: InputLineType,
    pub content_type: InputContentType,
    pub read_only: bool,
    pub text_entity: B,
    pub placeholder_entity: B,
    pub normal_color: [f32; 4],
    pub focused_color: [f32; 4],
    pub disabled_color: [f32; 4],
    pub on_value_changed: InputTextBinding,
    pub on_submit: InputTextBinding,
}

impl<B: Default + Send + Sync + 'static> Default for UiInputFieldData<B> {
    fn default() -> Self {
        Self {
            interactable: true, text: String::new(), character_limit: 0, line_type: InputLineType::SingleLine,
            content_type: InputContentType::Standard, read_only: false, text_entity: B::default(), placeholder_entity: B::default(),
            normal_color: [0.08, 0.09, 0.11, 0.95], focused_color: [0.12, 0.16, 0.24, 1.0], disabled_color: [0.09, 0.10, 0.12, 0.45],
            on_value_changed: InputTextBinding::None, on_submit: InputTextBinding::None,
        }
    }
}

impl<B: Send + Sync + 'static> UiInputFieldData<B> {
    pub(crate) fn map_bindings<T: Send + Sync + 'static>(self, mut map: impl FnMut(B) -> T) -> UiInputFieldData<T> {
        let Self { interactable, text, character_limit, line_type, content_type, read_only, text_entity, placeholder_entity,
            normal_color, focused_color, disabled_color, on_value_changed, on_submit } = self;
        UiInputFieldData {
            interactable, text, character_limit, line_type, content_type, read_only, text_entity: map(text_entity), placeholder_entity: map(placeholder_entity),
            normal_color, focused_color, disabled_color, on_value_changed, on_submit,
        }
    }
}
