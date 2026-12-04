//! Frozen Button and Toggle layouts for MSCENE52 and prior archives.

use super::{Archive, Deserialize, Serialize};
use crate::{BoolValueBinding, ButtonClickBinding};

#[derive(Archive, Deserialize, Serialize)]
#[cfg_attr(test, derive(serde::Deserialize), serde(default))]
pub(super) struct ButtonV52 {
    interactable: bool,
    normal_color: [f32; 4],
    hovered_color: [f32; 4],
    focused_color: [f32; 4],
    pressed_color: [f32; 4],
    disabled_color: [f32; 4],
    on_click: ButtonClickBinding,
}

#[cfg(test)]
impl Default for ButtonV52 {
    fn default() -> Self { crate::UiButton::default().into() }
}

impl From<ButtonV52> for crate::UiButton {
    fn from(value: ButtonV52) -> Self {
        let ButtonV52 { interactable, normal_color, hovered_color, focused_color, pressed_color, disabled_color, on_click } = value;
        Self { interactable, normal_color, hovered_color, focused_color, pressed_color, disabled_color, on_click, ..Self::default() }
    }
}

#[cfg(test)]
impl From<crate::UiButton> for ButtonV52 {
    fn from(value: crate::UiButton) -> Self {
        Self {
            interactable: value.interactable,
            normal_color: value.normal_color,
            hovered_color: value.hovered_color,
            focused_color: value.focused_color,
            pressed_color: value.pressed_color,
            disabled_color: value.disabled_color,
            on_click: value.on_click,
        }
    }
}

#[derive(Archive, Deserialize, Serialize)]
#[cfg_attr(test, derive(serde::Deserialize), serde(default))]
pub(super) struct ToggleV52 {
    interactable: bool,
    is_on: bool,
    group: crate::CanvasEntityBinding,
    graphic: crate::CanvasEntityBinding,
    target_graphic: crate::CanvasEntityBinding,
    normal_color: [f32; 4],
    hovered_color: [f32; 4],
    pressed_color: [f32; 4],
    focused_color: [f32; 4],
    disabled_color: [f32; 4],
    on_value_changed: BoolValueBinding,
}

#[cfg(test)]
impl Default for ToggleV52 {
    fn default() -> Self { crate::SerializedUiToggle::default().into() }
}

impl From<ToggleV52> for crate::SerializedUiToggle {
    fn from(value: ToggleV52) -> Self {
        let ToggleV52 { interactable, is_on, group, graphic, target_graphic, normal_color, hovered_color, pressed_color, focused_color, disabled_color, on_value_changed } = value;
        Self { interactable, is_on, group, graphic, target_graphic, normal_color, hovered_color, pressed_color, focused_color, disabled_color, on_value_changed, ..Self::default() }
    }
}

#[cfg(test)]
impl From<crate::SerializedUiToggle> for ToggleV52 {
    fn from(value: crate::SerializedUiToggle) -> Self {
        Self {
            interactable: value.interactable,
            is_on: value.is_on,
            group: value.group,
            graphic: value.graphic,
            target_graphic: value.target_graphic,
            normal_color: value.normal_color,
            hovered_color: value.hovered_color,
            pressed_color: value.pressed_color,
            focused_color: value.focused_color,
            disabled_color: value.disabled_color,
            on_value_changed: value.on_value_changed,
        }
    }
}
