//! Authored SpriteSwap configuration shared by scenes and prefabs.

use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

pub type CanvasSpriteRef = crate::InlineSpriteRef;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum SelectableTransition {
    #[default]
    ColorTint,
    SpriteSwap,
}

impl SelectableTransition {
    pub fn is_default(&self) -> bool { *self == Self::ColorTint }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct CanvasSpriteSlots {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normal: Option<CanvasSpriteRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hovered: Option<CanvasSpriteRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focused: Option<CanvasSpriteRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pressed: Option<CanvasSpriteRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<CanvasSpriteRef>,
}

impl CanvasSpriteSlots {
    pub fn references(&self) -> impl Iterator<Item = &CanvasSpriteRef> {
        [&self.normal, &self.hovered, &self.focused, &self.pressed, &self.disabled].into_iter().flatten()
    }

    pub fn is_empty(&self) -> bool { self.references().next().is_none() }
}
