//! Authored scene access shared by the Editor and Player script sessions.

use crate::{DropdownOption, SceneName, UiDropdown, UiSlider, UiText, UiToggle, normalize_dropdown_value, normalize_slider, record_keys::record_id};
use me_ecs::{Entity, World};
use me_render::SpriteRenderer;
use me_script::{CanvasControlCommand, CanvasControlValue, CanvasValueChange, ScriptHostAdapter};

pub struct SceneScriptHost;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CanvasGroup;
    use me_script::{CanvasGroupState, CanvasGroupWrite};

    #[test]
    fn canvas_group_adapter_normalizes_attached_group_and_preserves_noop_change_tick() {
        let mut world = World::new();
        let group = world.spawn(CanvasGroup { alpha: -0.0, ..CanvasGroup::default() }).id();
        let plain = world.spawn_empty().id();
        let host = SceneScriptHost;
        assert_eq!(host.get_canvas_group(&world, group).unwrap().alpha.to_bits(), (-0.0_f32).to_bits());
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::Alpha(-0.0)), Some(true));
        assert_eq!(host.get_canvas_group(&world, group).unwrap().alpha.to_bits(), 0);
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::Alpha(-f64::MAX as f32)), Some(false));
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::Alpha(f64::MAX as f32)), Some(true));
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::Interactable(false)), Some(true));
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::BlocksRaycasts(false)), Some(true));
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::IgnoreParentGroups(true)), Some(true));
        assert_eq!(host.get_canvas_group(&world, group), Some(CanvasGroupState { alpha: 1.0, interactable: false, blocks_raycasts: false, ignore_parent_groups: true }));
        world.clear_trackers();
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::Alpha(2.0)), Some(false));
        assert_eq!(world.query_filtered::<Entity, me_ecs::Changed<CanvasGroup>>().iter(&world).count(), 0);
        assert_eq!(host.apply_canvas_group(&mut world, plain, CanvasGroupWrite::Alpha(0.2)), None);
        assert!(host.get_canvas_group(&world, plain).is_none());
    }
}

impl ScriptHostAdapter for SceneScriptHost {
    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> {
        world.get::<SceneName>(entity).map(|name| name.0.as_str())
    }

    fn entity_stable_id(&self, world: &World, entity: Entity) -> Option<u64> {
        world.get_entity(entity).ok().map(|_| record_id(world, entity))
    }

    fn get_text<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> {
        world.get::<UiText>(entity).map(|text| text.text.as_str())
    }

    fn get_sprite_order(&self, world: &World, entity: Entity) -> Option<i32> {
        world.get::<SpriteRenderer>(entity).map(|sprite| sprite.order_in_layer)
    }

    fn set_text(&self, world: &mut World, entity: Entity, value: String) {
        if let Some(mut text) = world.get_mut::<UiText>(entity) { text.text = value; }
    }

    fn set_sprite_order(&self, world: &mut World, entity: Entity, order: i32) {
        if let Some(mut sprite) = world.get_mut::<SpriteRenderer>(entity) { sprite.order_in_layer = order; }
    }

    fn set_sprite_color(&self, world: &mut World, entity: Entity, rgba: [f32; 4]) {
        if let Some(mut sprite) = world.get_mut::<SpriteRenderer>(entity) { sprite.color = rgba; }
    }

    fn get_canvas_group(&self, world: &World, entity: Entity) -> Option<me_script::CanvasGroupState> {
        let group = world.get::<crate::CanvasGroup>(entity)?;
        Some(me_script::CanvasGroupState { alpha: group.alpha, interactable: group.interactable, blocks_raycasts: group.blocks_raycasts, ignore_parent_groups: group.ignore_parent_groups })
    }

    fn apply_canvas_group(&self, world: &mut World, entity: Entity, write: me_script::CanvasGroupWrite) -> Option<bool> {
        let mut group = world.get_mut::<crate::CanvasGroup>(entity)?;
        let mut next = *group;
        use me_script::CanvasGroupWrite;
        match write {
            CanvasGroupWrite::Alpha(value) => next.alpha = value,
            CanvasGroupWrite::Interactable(value) => next.interactable = value,
            CanvasGroupWrite::BlocksRaycasts(value) => next.blocks_raycasts = value,
            CanvasGroupWrite::IgnoreParentGroups(value) => next.ignore_parent_groups = value,
        }
        let next = next.normalized();
        if next == *group && next.alpha.to_bits() == group.alpha.to_bits() { return Some(false); }
        *group = next;
        Some(true)
    }

    fn get_slider_value(&self, world: &World, entity: Entity) -> Option<f32> { Some(world.get::<UiSlider>(entity)?.effective_values().effective_value) }

    fn get_toggle_on(&self, world: &World, entity: Entity) -> Option<bool> { Some(world.get::<UiToggle>(entity)?.is_on) }

    fn get_dropdown_value(&self, world: &World, entity: Entity) -> Option<i32> { Some(world.get::<UiDropdown>(entity)?.effective_value()) }

    fn apply_canvas_control(&self, world: &mut World, entity: Entity, command: CanvasControlCommand) -> Vec<CanvasValueChange> {
        let value = match command {
            CanvasControlCommand::SetSliderValue(raw) => {
                let Some(mut slider) = world.get_mut::<UiSlider>(entity) else { return Vec::new(); };
                let old = slider.effective_values().effective_value;
                let value = normalize_slider(slider.min_value, slider.max_value, slider.whole_numbers, raw, slider.step_size).effective_value;
                slider.value = value;
                if (value - old).abs() <= 1e-6 { return Vec::new(); }
                CanvasControlValue::Slider(value)
            }
            CanvasControlCommand::SetToggleOn(is_on) => return crate::toggle_group::set_toggle_on(world, entity, is_on, true).into_iter()
                .map(|change| CanvasValueChange { entity: change.entity, value: CanvasControlValue::Toggle(change.is_on) }).collect(),
            CanvasControlCommand::SetDropdownValue(raw) => {
                let Some(mut dropdown) = world.get_mut::<UiDropdown>(entity) else { return Vec::new(); };
                let old = dropdown.effective_value();
                let index = normalize_dropdown_value(raw, dropdown.options.len());
                dropdown.value = index;
                if index == old { return Vec::new(); }
                CanvasControlValue::Dropdown { index, option_text: dropdown.options.get(index as usize).map_or_else(String::new, |option| option.text.clone()) }
            }
            CanvasControlCommand::SetDropdownOptions(options) => {
                if let Some(mut dropdown) = world.get_mut::<UiDropdown>(entity) {
                    dropdown.options = options.into_iter().map(|option| DropdownOption {
                        text: option.text, interactable: option.interactable, sprite_guid: option.sprite_guid,
                        sprite_path: option.sprite_path, sprite_slice_id: option.sprite_slice_id,
                    }).collect();
                    dropdown.value = dropdown.effective_value();
                }
                return Vec::new();
            }
        };
        vec![CanvasValueChange { entity, value }]
    }
}
