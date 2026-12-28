//! Frozen standard control layouts introduced by MSCENE16.

use super::super::v5::CameraBindingV5;
use crate::{BoolValueBinding, DropdownOption, FloatValueBinding, IntValueBinding, SliderDirection, SerializedUiDropdown, SerializedUiSlider, SerializedUiToggle, UiToggleGroup};
use me_base::AssetGuid;
use rkyv::{Archive, Deserialize};

#[derive(Archive, Deserialize)]
pub(in crate::format::legacy) enum SliderDirectionV16 {
    LeftToRight,
    RightToLeft,
    BottomToTop,
    TopToBottom,
}

impl From<SliderDirectionV16> for SliderDirection {
    fn from(old: SliderDirectionV16) -> Self {
        match old {
            SliderDirectionV16::LeftToRight => Self::LeftToRight,
            SliderDirectionV16::RightToLeft => Self::RightToLeft,
            SliderDirectionV16::BottomToTop => Self::BottomToTop,
            SliderDirectionV16::TopToBottom => Self::TopToBottom,
        }
    }
}

#[derive(Archive, Deserialize)]
enum FloatBindingV16 {
    None,
    SyncText { target_name: String, prefix: String, decimals: u8 },
    SetSpriteAlpha { target_name: String },
    ScriptCallback { fn_name: String },
}

impl From<FloatBindingV16> for FloatValueBinding {
    fn from(old: FloatBindingV16) -> Self {
        match old {
            FloatBindingV16::None => Self::None,
            FloatBindingV16::SyncText { target_name, prefix, decimals } => Self::SyncText { target_name, prefix, decimals },
            FloatBindingV16::SetSpriteAlpha { target_name } => Self::SetSpriteAlpha { target_name },
            FloatBindingV16::ScriptCallback { fn_name } => Self::ScriptCallback { fn_name },
        }
    }
}

#[derive(Archive, Deserialize)]
enum BoolBindingV16 {
    None,
    SyncText { target_name: String, on_text: String, off_text: String },
    SetEntityActive { target_name: String, invert: bool },
    ScriptCallback { fn_name: String },
}

impl From<BoolBindingV16> for BoolValueBinding {
    fn from(old: BoolBindingV16) -> Self {
        match old {
            BoolBindingV16::None => Self::None,
            BoolBindingV16::SyncText { target_name, on_text, off_text } => Self::SyncText { target_name, on_text, off_text },
            BoolBindingV16::SetEntityActive { target_name, invert } => Self::SetEntityActive { target_name, invert },
            BoolBindingV16::ScriptCallback { fn_name } => Self::ScriptCallback { fn_name },
        }
    }
}

#[derive(Archive, Deserialize)]
enum IntBindingV16 {
    None,
    SyncText {
        target_name: String,
        prefix: String,
        use_option_text: bool,
    },
    ScriptCallback { fn_name: String },
}

impl From<IntBindingV16> for IntValueBinding {
    fn from(old: IntBindingV16) -> Self {
        match old {
            IntBindingV16::None => Self::None,
            IntBindingV16::SyncText { target_name, prefix, use_option_text } => Self::SyncText { target_name, prefix, use_option_text },
            IntBindingV16::ScriptCallback { fn_name } => Self::ScriptCallback { fn_name },
        }
    }
}

#[derive(Archive, Deserialize)]
pub(in crate::format::legacy) struct ToggleGroupV16 {
    enabled: bool,
    allow_switch_off: bool,
}

impl From<ToggleGroupV16> for UiToggleGroup {
    fn from(old: ToggleGroupV16) -> Self {
        Self {
            enabled: old.enabled,
            allow_switch_off: old.allow_switch_off,
        }
    }
}

#[derive(Archive, Deserialize)]
struct DropdownOptionV16 {
    text: String,
    sprite_guid: Option<AssetGuid>,
    sprite_path: String,
    sprite_slice_id: u32,
    interactable: bool,
}

impl From<DropdownOptionV16> for DropdownOption {
    fn from(old: DropdownOptionV16) -> Self {
        Self {
            text: old.text,
            sprite_guid: old.sprite_guid,
            sprite_path: old.sprite_path,
            sprite_slice_id: old.sprite_slice_id,
            interactable: old.interactable,
            localization_key: String::new(),
        }
    }
}

#[derive(Archive, Deserialize)]
pub(in crate::format::legacy) struct SliderV16 {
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
    on_value_changed: FloatBindingV16,
}

impl From<SliderV16> for SerializedUiSlider {
    fn from(old: SliderV16) -> Self {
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
pub(in crate::format::legacy) struct ToggleV16 {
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
    on_value_changed: BoolBindingV16,
}

impl From<ToggleV16> for SerializedUiToggle {
    fn from(old: ToggleV16) -> Self {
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

#[derive(Archive, Deserialize)]
pub(in crate::format::legacy) struct DropdownV16 {
    interactable: bool,
    options: Vec<DropdownOptionV16>,
    value: i32,
    placeholder_text: String,
    max_visible_items: u32,
    item_height: f32,
    caption_text: CameraBindingV5,
    caption_image: CameraBindingV5,
    target_graphic: CameraBindingV5,
    normal_color: [f32; 4],
    hovered_color: [f32; 4],
    pressed_color: [f32; 4],
    focused_color: [f32; 4],
    disabled_color: [f32; 4],
    on_value_changed: IntBindingV16,
}

impl From<DropdownV16> for SerializedUiDropdown {
    fn from(old: DropdownV16) -> Self {
        Self {
            interactable: old.interactable,
            options: old.options.into_iter().map(Into::into).collect(),
            value: old.value,
            placeholder_text: old.placeholder_text,
            max_visible_items: old.max_visible_items,
            item_height: old.item_height,
            caption_text: old.caption_text.into(),
            caption_image: old.caption_image.into(),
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
