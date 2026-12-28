//! Frozen CanvasGroup and control layouts added by MSCENE18.

use super::super::v5::CameraBindingV5;
use super::super::v16::controls::SliderDirectionV16;
use crate::{BoolValueBinding, ButtonClickBinding, CanvasGroup, FloatValueBinding, SerializedUiSlider, SerializedUiToggle, UiButton};
use rkyv::{Archive, Deserialize};

#[derive(Archive, Deserialize)]
pub(in crate::format::legacy) struct CanvasGroupV18 {
    alpha: f32,
    interactable: bool,
    blocks_raycasts: bool,
    ignore_parent_groups: bool,
}

impl From<CanvasGroupV18> for CanvasGroup {
    fn from(old: CanvasGroupV18) -> Self {
        Self { alpha: old.alpha, interactable: old.interactable, blocks_raycasts: old.blocks_raycasts, ignore_parent_groups: old.ignore_parent_groups }
    }
}

#[derive(Archive, Deserialize)]
enum ClickBindingV18 {
    None,
    SetText { target_name: String, template: String },
    ToggleEntityActive { target_name: String },
    DemoCounterAndSwapSpriteOrder { counter_text_name: String, sprite_entity_name: String, alt_order: i32 },
    ScriptCallback { fn_name: String },
    SetButtonInteractable { target_name: String, interactable: bool },
    SetCanvasGroupState { target_name: String, alpha: Option<f32>, interactable: Option<bool>, blocks_raycasts: Option<bool>, ignore_parent_groups: Option<bool> },
}

#[derive(Archive, Deserialize)]
pub(in crate::format::legacy) struct ButtonV18 {
    interactable: bool,
    normal_color: [f32; 4],
    hovered_color: [f32; 4],
    focused_color: [f32; 4],
    pressed_color: [f32; 4],
    disabled_color: [f32; 4],
    on_click: ClickBindingV18,
}

impl From<ButtonV18> for UiButton {
    fn from(button: ButtonV18) -> Self {
        let on_click = match button.on_click {
            ClickBindingV18::None => ButtonClickBinding::None,
            ClickBindingV18::SetText { target_name, template } => ButtonClickBinding::SetText { target_name, template },
            ClickBindingV18::ToggleEntityActive { target_name } => ButtonClickBinding::ToggleEntityActive { target_name },
            ClickBindingV18::DemoCounterAndSwapSpriteOrder { counter_text_name, sprite_entity_name, alt_order } =>
                ButtonClickBinding::DemoCounterAndSwapSpriteOrder { counter_text_name, sprite_entity_name, alt_order },
            ClickBindingV18::ScriptCallback { fn_name } => ButtonClickBinding::ScriptCallback { fn_name },
            ClickBindingV18::SetButtonInteractable { target_name, interactable } => ButtonClickBinding::SetButtonInteractable { target_name, interactable },
            ClickBindingV18::SetCanvasGroupState { target_name, alpha, interactable, blocks_raycasts, ignore_parent_groups } =>
                ButtonClickBinding::SetCanvasGroupState { target_name, alpha, interactable, blocks_raycasts, ignore_parent_groups },
        };
        Self {
            interactable: button.interactable, normal_color: button.normal_color, hovered_color: button.hovered_color,
            focused_color: button.focused_color, pressed_color: button.pressed_color, disabled_color: button.disabled_color, on_click,
            ..Self::default()
        }
    }
}

#[derive(Archive, Deserialize)]
enum FloatBindingV18 {
    None,
    SyncText { target_name: String, prefix: String, decimals: u8 },
    SetSpriteAlpha { target_name: String },
    ScriptCallback { fn_name: String },
    SetCanvasGroupAlpha { target_name: String },
}

impl From<FloatBindingV18> for FloatValueBinding {
    fn from(old: FloatBindingV18) -> Self {
        match old {
            FloatBindingV18::None => Self::None,
            FloatBindingV18::SyncText { target_name, prefix, decimals } => Self::SyncText { target_name, prefix, decimals },
            FloatBindingV18::SetSpriteAlpha { target_name } => Self::SetSpriteAlpha { target_name },
            FloatBindingV18::SetCanvasGroupAlpha { target_name } => Self::SetCanvasGroupAlpha { target_name },
            FloatBindingV18::ScriptCallback { fn_name } => Self::ScriptCallback { fn_name },
        }
    }
}

#[derive(Archive, Deserialize)]
enum BoolBindingV18 {
    None,
    SyncText { target_name: String, on_text: String, off_text: String },
    SetEntityActive { target_name: String, invert: bool },
    ScriptCallback { fn_name: String },
    SetCanvasGroupInteractable { target_name: String, invert: bool },
    SetCanvasGroupBlocksRaycasts { target_name: String, invert: bool },
}

impl From<BoolBindingV18> for BoolValueBinding {
    fn from(old: BoolBindingV18) -> Self {
        match old {
            BoolBindingV18::None => Self::None,
            BoolBindingV18::SyncText { target_name, on_text, off_text } => Self::SyncText { target_name, on_text, off_text },
            BoolBindingV18::SetEntityActive { target_name, invert } => Self::SetEntityActive { target_name, invert },
            BoolBindingV18::SetCanvasGroupInteractable { target_name, invert } => Self::SetCanvasGroupInteractable { target_name, invert },
            BoolBindingV18::SetCanvasGroupBlocksRaycasts { target_name, invert } => Self::SetCanvasGroupBlocksRaycasts { target_name, invert },
            BoolBindingV18::ScriptCallback { fn_name } => Self::ScriptCallback { fn_name },
        }
    }
}

#[derive(Archive, Deserialize)]
pub(in crate::format::legacy) struct SliderV18 {
    interactable: bool,
    direction: SliderDirectionV16,
    min_value: f32,
    max_value: f32,
    whole_numbers: bool,
    value: f32,
    step_size: f32,
    fill_rect: CameraBindingV5,
    handle_rect: CameraBindingV5,
    target_graphic: CameraBindingV5,
    normal_color: [f32; 4],
    hovered_color: [f32; 4],
    pressed_color: [f32; 4],
    focused_color: [f32; 4],
    disabled_color: [f32; 4],
    on_value_changed: FloatBindingV18,
}

impl From<SliderV18> for SerializedUiSlider {
    fn from(old: SliderV18) -> Self {
        Self {
            interactable: old.interactable,
            direction: old.direction.into(),
            min_value: old.min_value,
            max_value: old.max_value,
            whole_numbers: old.whole_numbers,
            value: old.value,
            step_size: old.step_size,
            fill_rect: old.fill_rect.into(),
            handle_rect: old.handle_rect.into(),
            target_graphic: old.target_graphic.into(),
            normal_color: old.normal_color,
            hovered_color: old.hovered_color,
            pressed_color: old.pressed_color,
            focused_color: old.focused_color,
            disabled_color: old.disabled_color,
            on_value_changed: old.on_value_changed.into(),
        }
    }
}

#[derive(Archive, Deserialize)]
pub(in crate::format::legacy) struct ToggleV18 {
    interactable: bool,
    is_on: bool,
    group: CameraBindingV5,
    graphic: CameraBindingV5,
    target_graphic: CameraBindingV5,
    normal_color: [f32; 4],
    hovered_color: [f32; 4],
    pressed_color: [f32; 4],
    focused_color: [f32; 4],
    disabled_color: [f32; 4],
    on_value_changed: BoolBindingV18,
}

impl From<ToggleV18> for SerializedUiToggle {
    fn from(old: ToggleV18) -> Self {
        Self {
            interactable: old.interactable,
            is_on: old.is_on,
            group: old.group.into(),
            graphic: old.graphic.into(),
            target_graphic: old.target_graphic.into(),
            normal_color: old.normal_color,
            hovered_color: old.hovered_color,
            pressed_color: old.pressed_color,
            focused_color: old.focused_color,
            disabled_color: old.disabled_color,
            on_value_changed: old.on_value_changed.into(),
            ..Self::default()
        }
    }
}
