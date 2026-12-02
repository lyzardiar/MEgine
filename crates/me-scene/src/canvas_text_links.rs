//! Authored appearance and click action for Canvas text links.

use crate::UiText;
use bevy_ecs::prelude::Component;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub enum TextLinkClickBinding {
    #[default]
    None,
    /// Supports the template placeholders {linkId}, {spanIndex} and {clickCount}.
    SetText { target_name: String, template: String },
    ToggleEntityActive { target_name: String },
    ScriptCallback { fn_name: String },
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(UiText)]
#[serde(default)]
pub struct UiTextLinks {
    pub interactable: bool,
    pub underline: bool,
    pub underline_thickness: f32,
    pub normal_color: [f32; 4],
    pub hovered_color: [f32; 4],
    pub pressed_color: [f32; 4],
    pub disabled_color: [f32; 4],
    pub on_link_click: TextLinkClickBinding,
}

impl Default for UiTextLinks {
    fn default() -> Self {
        Self {
            interactable: true,
            underline: true,
            underline_thickness: 1.5,
            normal_color: [0.25, 0.72, 1.0, 1.0],
            hovered_color: [0.55, 0.86, 1.0, 1.0],
            pressed_color: [0.16, 0.50, 0.82, 1.0],
            disabled_color: [0.55, 0.58, 0.62, 0.65],
            on_link_click: TextLinkClickBinding::None,
        }
    }
}
