//! Authored opacity and input gates for a Canvas subtree.

use crate::RectTransform;
use bevy_ecs::prelude::Component;
use me_base::canvas_group_math::{CanvasGroupSpec, normalize_group_alpha};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default)]
pub struct CanvasGroup {
    pub alpha: f32,
    pub interactable: bool,
    pub blocks_raycasts: bool,
    pub ignore_parent_groups: bool,
}

pub type UiCanvasGroup = CanvasGroup;
pub type SerializedCanvasGroup = CanvasGroup;

impl Default for CanvasGroup {
    fn default() -> Self {
        let CanvasGroupSpec { alpha, interactable, blocks_raycasts, ignore_parent_groups } = CanvasGroupSpec::default();
        Self { alpha, interactable, blocks_raycasts, ignore_parent_groups }
    }
}

impl CanvasGroup {
    pub fn normalized(self) -> Self { Self { alpha: normalize_group_alpha(self.alpha), ..self } }
}

impl From<CanvasGroup> for CanvasGroupSpec {
    fn from(group: CanvasGroup) -> Self {
        let CanvasGroup { alpha, interactable, blocks_raycasts, ignore_parent_groups } = group;
        Self { alpha, interactable, blocks_raycasts, ignore_parent_groups }
    }
}
