//! Authored Canvas event listeners and their scene-local script targets.

use crate::{CanvasEntityBinding, RectTransform, RuntimeCanvasEntityBinding};
use bevy_ecs::prelude::Component;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum CanvasTriggerKind {
    PointerEnter,
    PointerExit,
    PointerClick,
    FocusGained,
    FocusLost,
}

impl CanvasTriggerKind {
    pub const ALL: [Self; 5] = [Self::PointerEnter, Self::PointerExit, Self::PointerClick, Self::FocusGained, Self::FocusLost];
}

pub type UiEventTrigger = UiEventTriggerData<RuntimeCanvasEntityBinding>;
pub type SerializedUiEventTrigger = UiEventTriggerData<CanvasEntityBinding>;
pub type UiEventTriggerBinding = UiEventTriggerBindingData<RuntimeCanvasEntityBinding>;
pub type SerializedUiEventTriggerBinding = UiEventTriggerBindingData<CanvasEntityBinding>;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default, bound(deserialize = "B: Deserialize<'de> + Default"))]
pub struct UiEventTriggerBindingData<B> {
    pub target: B,
    pub slot_id: Option<u32>,
    pub method: String,
}

#[derive(Component, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default, bound(deserialize = "B: Deserialize<'de> + Default"))]
pub struct UiEventTriggerData<B: Send + Sync + 'static> {
    pub click_to_focus: bool,
    pub pointer_enter: Vec<UiEventTriggerBindingData<B>>,
    pub pointer_exit: Vec<UiEventTriggerBindingData<B>>,
    pub pointer_click: Vec<UiEventTriggerBindingData<B>>,
    pub focus_gained: Vec<UiEventTriggerBindingData<B>>,
    pub focus_lost: Vec<UiEventTriggerBindingData<B>>,
}

impl<B: Send + Sync + 'static> UiEventTriggerData<B> {
    pub fn bindings(&self, kind: CanvasTriggerKind) -> &[UiEventTriggerBindingData<B>] {
        match kind {
            CanvasTriggerKind::PointerEnter => &self.pointer_enter,
            CanvasTriggerKind::PointerExit => &self.pointer_exit,
            CanvasTriggerKind::PointerClick => &self.pointer_click,
            CanvasTriggerKind::FocusGained => &self.focus_gained,
            CanvasTriggerKind::FocusLost => &self.focus_lost,
        }
    }

    pub fn bindings_mut(&mut self, kind: CanvasTriggerKind) -> &mut Vec<UiEventTriggerBindingData<B>> {
        match kind {
            CanvasTriggerKind::PointerEnter => &mut self.pointer_enter,
            CanvasTriggerKind::PointerExit => &mut self.pointer_exit,
            CanvasTriggerKind::PointerClick => &mut self.pointer_click,
            CanvasTriggerKind::FocusGained => &mut self.focus_gained,
            CanvasTriggerKind::FocusLost => &mut self.focus_lost,
        }
    }

    pub(crate) fn map_targets<T: Send + Sync + 'static>(self, mut map: impl FnMut(B) -> T) -> UiEventTriggerData<T> {
        let mut rows = |bindings: Vec<UiEventTriggerBindingData<B>>| bindings.into_iter().map(|row| {
            UiEventTriggerBindingData { target: map(row.target), slot_id: row.slot_id, method: row.method }
        }).collect();
        UiEventTriggerData {
            click_to_focus: self.click_to_focus, pointer_enter: rows(self.pointer_enter), pointer_exit: rows(self.pointer_exit),
            pointer_click: rows(self.pointer_click), focus_gained: rows(self.focus_gained), focus_lost: rows(self.focus_lost),
        }
    }
}
