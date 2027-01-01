//! Scene-side snapshot reads and deferred mutations for commercial UI script components.

use crate::{RectTransform, UiDropdown, UiImage, UiInputField, UiProgressBar, UiSlider, UiText, UiToggle};
use me_ecs::{Entity, World};
use me_script::{ScriptUiCommand, ScriptUiSnapshot};

pub(super) fn get_ui_snapshot(world: &World, entity: Entity) -> Option<ScriptUiSnapshot> {
    let rect = world.get::<RectTransform>(entity);
    let text = world.get::<UiText>(entity);
    let image = world.get::<UiImage>(entity);
    let slider = world.get::<UiSlider>(entity);
    let toggle = world.get::<UiToggle>(entity);
    let dropdown = world.get::<UiDropdown>(entity);
    let input = world.get::<UiInputField>(entity);
    let progress = world.get::<UiProgressBar>(entity);

    if rect.is_none()
        && text.is_none()
        && image.is_none()
        && slider.is_none()
        && toggle.is_none()
        && dropdown.is_none()
        && input.is_none()
        && progress.is_none()
    {
        return None;
    }

    Some(ScriptUiSnapshot {
        size_delta: rect.map(|r| r.size_delta),
        anchor_min: rect.map(|r| r.anchor_min),
        anchor_max: rect.map(|r| r.anchor_max),
        pivot: rect.map(|r| r.pivot),
        text_font_size: text.map(|t| t.font_size),
        text_rich_text: text.map(|t| t.rich_text),
        text_character_spacing: text.map(|t| t.character_spacing),
        image_flip_x: image.map(|i| i.flip_x),
        image_flip_y: image.map(|i| i.flip_y),
        image_corner_radius: image.map(|i| i.corner_radius),
        image_raycast_target: image.map(|i| i.raycast_target),
        slider_min: slider.map(|s| s.min_value),
        slider_max: slider.map(|s| s.max_value),
        slider_interactable: slider.map(|s| s.interactable),
        toggle_interactable: toggle.map(|t| t.interactable),
        dropdown_interactable: dropdown.map(|d| d.interactable),
        input_text: input.map(|i| i.text.clone()),
        input_read_only: input.map(|i| i.read_only),
        input_interactable: input.map(|i| i.interactable),
        progress_value: progress.map(|p| p.value),
        progress_normalized: progress.map(|p| p.normalized_value()),
        progress_min: progress.map(|p| p.min_value),
        progress_max: progress.map(|p| p.max_value),
    })
}

pub(super) fn apply(world: &mut World, entity: Entity, command: ScriptUiCommand) {
    use ScriptUiCommand::*;
    match command {
        RectSizeDelta(value) => {
            if let Some(mut rect) = world.get_mut::<RectTransform>(entity) && rect.size_delta != value {
                rect.size_delta = value;
            }
        }
        RectAnchorMin(value) => {
            if let Some(mut rect) = world.get_mut::<RectTransform>(entity) && rect.anchor_min != value {
                rect.anchor_min = value;
            }
        }
        RectAnchorMax(value) => {
            if let Some(mut rect) = world.get_mut::<RectTransform>(entity) && rect.anchor_max != value {
                rect.anchor_max = value;
            }
        }
        RectPivot(value) => {
            if let Some(mut rect) = world.get_mut::<RectTransform>(entity) && rect.pivot != value {
                rect.pivot = value;
            }
        }
        TextFontSize(value) => {
            if let Some(mut text) = world.get_mut::<UiText>(entity) && text.font_size != value {
                text.font_size = value;
            }
        }
        TextRichText(value) => {
            if let Some(mut text) = world.get_mut::<UiText>(entity) && text.rich_text != value {
                text.rich_text = value;
            }
        }
        TextCharacterSpacing(value) => {
            if let Some(mut text) = world.get_mut::<UiText>(entity) && text.character_spacing != value {
                text.character_spacing = value;
            }
        }
        ImageFlipX(value) => {
            if let Some(mut image) = world.get_mut::<UiImage>(entity) && image.flip_x != value {
                image.flip_x = value;
            }
        }
        ImageFlipY(value) => {
            if let Some(mut image) = world.get_mut::<UiImage>(entity) && image.flip_y != value {
                image.flip_y = value;
            }
        }
        ImageCornerRadius(value) => {
            if let Some(mut image) = world.get_mut::<UiImage>(entity) && image.corner_radius != value {
                image.corner_radius = value;
            }
        }
        ImageRaycastTarget(value) => {
            if let Some(mut image) = world.get_mut::<UiImage>(entity) && image.raycast_target != value {
                image.raycast_target = value;
            }
        }
        SliderInteractable(value) => {
            if let Some(mut slider) = world.get_mut::<UiSlider>(entity) && slider.interactable != value {
                slider.interactable = value;
            }
        }
        ToggleInteractable(value) => {
            if let Some(mut toggle) = world.get_mut::<UiToggle>(entity) && toggle.interactable != value {
                toggle.interactable = value;
            }
        }
        DropdownInteractable(value) => {
            if let Some(mut dropdown) = world.get_mut::<UiDropdown>(entity) && dropdown.interactable != value {
                dropdown.interactable = value;
            }
        }
        InputFieldText(value) => {
            if let Some(mut input) = world.get_mut::<UiInputField>(entity) {
                let next = if input.character_limit > 0 {
                    value.chars().take(input.character_limit as usize).collect()
                } else {
                    value
                };
                if input.text != next {
                    input.text = next;
                }
            }
        }
        InputFieldReadOnly(value) => {
            if let Some(mut input) = world.get_mut::<UiInputField>(entity) && input.read_only != value {
                input.read_only = value;
            }
        }
        InputFieldInteractable(value) => {
            if let Some(mut input) = world.get_mut::<UiInputField>(entity) && input.interactable != value {
                input.interactable = value;
            }
        }
        ProgressBarValue(value) => {
            if let Some(mut bar) = world.get_mut::<UiProgressBar>(entity) {
                let min = if bar.min_value.is_finite() { bar.min_value } else { 0.0 };
                let max = if bar.max_value.is_finite() { bar.max_value.max(min) } else { min.max(1.0) };
                let clamped = value.clamp(min, max);
                if bar.value != clamped { bar.value = clamped; }
                if bar.smooth_speed <= 0.0 && bar.display_value != clamped { bar.display_value = clamped; }
            }
        }
        ProgressBarMinValue(value) => {
            if let Some(mut bar) = world.get_mut::<UiProgressBar>(entity) && bar.min_value != value {
                bar.min_value = value;
                if !bar.max_value.is_finite() || bar.max_value < value { bar.max_value = value; }
                let clamped = if bar.value.is_finite() { bar.value.clamp(bar.min_value, bar.max_value) } else { bar.min_value };
                bar.value = clamped;
                if bar.smooth_speed <= 0.0 { bar.display_value = clamped; }
            }
        }
        ProgressBarMaxValue(value) => {
            if let Some(mut bar) = world.get_mut::<UiProgressBar>(entity) && bar.max_value != value {
                let min = if bar.min_value.is_finite() { bar.min_value } else { 0.0 };
                bar.max_value = value.max(min);
                let clamped = if bar.value.is_finite() { bar.value.clamp(min, bar.max_value) } else { min };
                bar.value = clamped;
                if bar.smooth_speed <= 0.0 { bar.display_value = clamped; }
            }
        }
    }
}
