//! Declarative button actions on the play world and their QuickJS callback.

use bevy_ecs::prelude::*;
use me_ecs::{SceneActive, SiblingIndex, SiblingOrdinal, sibling_sort_key};
use me_render::SpriteRenderer;
use me_scene::{ButtonClickBinding, SceneName, UiButton, UiText};
use me_script::{ScriptComponents, call_canvas_action, dispatch_canvas_click};
use crate::canvas_a11y::replay::{CanvasA11yCallbackPayload, CanvasA11yCallbackTrace};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanvasClick {
    pub button: Entity,
    pub count: u32,
}

#[derive(Default)]
pub(crate) struct ButtonHistory {
    count: u32,
    base_order: Option<(Entity, i32)>,
}

pub(crate) fn sync_demo_counters(world: &mut World) {
    let bindings: Vec<_> = world.query::<&UiButton>().iter(world).flat_map(|button| button.all_click_bindings()).filter_map(|binding| match binding {
        ButtonClickBinding::DemoCounterAndSwapSpriteOrder { counter_text_name, sprite_entity_name, alt_order } => {
            Some((counter_text_name.clone(), sprite_entity_name.clone(), *alt_order))
        }
        _ => None,
    }).collect();
    for (counter_name, sprite_name, alt_order) in bindings {
        let Some((counter, sprite)) = demo_targets(world, &counter_name, &sprite_name) else { continue };
        let order = world.get::<SpriteRenderer>(sprite).expect("target query requires SpriteRenderer").order_in_layer;
        set_demo_counter(world, counter, 0, order, order == alt_order);
    }
}

impl ButtonHistory {
    pub(crate) fn count(&self) -> u32 { self.count }

    pub(crate) fn dispatch(&mut self, world: &mut World, button: Entity, canvas: Option<Entity>) -> (CanvasClick, bool) {
        self.count = self.count.saturating_add(1);
        let click = CanvasClick { button, count: self.count };
        CanvasA11yCallbackTrace::record(world, button, || CanvasA11yCallbackPayload::Click { count: click.count });
        let bindings: Vec<ButtonClickBinding> = world.get::<UiButton>(button)
            .map(|button| button.all_click_bindings().cloned().collect())
            .unwrap_or_default();
        let mut layout_changed = false;
        let mut script_callbacks = Vec::new();
        for binding in &bindings {
            match binding {
                ButtonClickBinding::None => {}
                ButtonClickBinding::SetText { target_name, template } => {
                    if let Some(target) = button_target::<UiText>(world, button, target_name) {
                        let value = template.replace("{clickCount}", &click.count.to_string());
                        layout_changed |= me_scene::localization::set_literal_text(world, target, value);
                    }
                }
                ButtonClickBinding::SetButtonInteractable { target_name, interactable } => {
                    if let Some(target) = button_target::<UiButton>(world, button, target_name) && let Some(mut target) = world.get_mut::<UiButton>(target) {
                        layout_changed |= target.interactable != *interactable;
                        target.interactable = *interactable;
                    }
                }
                ButtonClickBinding::ToggleEntityActive { target_name } => {
                    if let Some(target) = button_target::<SceneName>(world, button, target_name) {
                        let active = world.get::<SceneActive>(target).is_none_or(|active| active.0);
                        world.entity_mut(target).insert(SceneActive(!active));
                        if crate::SCRIPT_CALLBACKS { me_script::sync_play_session(world); }
                        layout_changed = true;
                    }
                }
                ButtonClickBinding::DemoCounterAndSwapSpriteOrder { counter_text_name, sprite_entity_name, alt_order } => {
                    self.swap_demo_sprite(world, counter_text_name, sprite_entity_name, *alt_order);
                }
                ButtonClickBinding::SetCanvasGroupState { target_name, alpha, interactable, blocks_raycasts, ignore_parent_groups } => {
                    layout_changed |= me_scene::apply_canvas_group_overrides(world, target_name, *alpha, *interactable, *blocks_raycasts, *ignore_parent_groups);
                }
                ButtonClickBinding::ScriptCallback { fn_name } => script_callbacks.push(fn_name.as_str()),
            }
        }
        if !crate::SCRIPT_CALLBACKS { return (click, layout_changed); }
        let has_slots = world.get::<ScriptComponents>(button).is_some_and(|scripts| !scripts.slots.is_empty());
        if !script_callbacks.is_empty() {
            let mut dispatched_slot = false;
            for callback in script_callbacks {
                let routed = canvas.is_some_and(|root| call_canvas_action(world, root, callback, button, click.count));
                if !routed || (has_slots && !dispatched_slot) {
                    let _ = dispatch_canvas_click(world, button, click.count, if routed { None } else { Some(callback) });
                    dispatched_slot |= has_slots;
                }
                layout_changed = true;
            }
        } else if has_slots {
            let _ = dispatch_canvas_click(world, button, click.count, None);
            layout_changed = true;
        }
        (click, layout_changed)
    }

    fn swap_demo_sprite(&mut self, world: &mut World, counter_name: &str, sprite_name: &str, alt_order: i32) {
        let Some((counter, sprite)) = demo_targets(world, counter_name, sprite_name) else { return };
        let mut renderer = world.get_mut::<SpriteRenderer>(sprite).expect("target query requires SpriteRenderer");
        let base = match self.base_order {
            Some((target, base)) if target == sprite => base,
            _ => {
                let base = renderer.order_in_layer;
                self.base_order = Some((sprite, base));
                base
            }
        };
        let front = renderer.order_in_layer != alt_order;
        let order = if front { alt_order } else { base };
        renderer.order_in_layer = order;
        set_demo_counter(world, counter, self.count, order, front);
    }
}

fn demo_targets(world: &mut World, counter_name: &str, sprite_name: &str) -> Option<(Entity, Entity)> {
    Some((named_target::<UiText>(world, counter_name)?, named_target::<SpriteRenderer>(world, sprite_name)?))
}

fn set_demo_counter(world: &mut World, counter: Entity, count: u32, order: i32, front: bool) {
    let side = if front { "Front" } else { "Behind" };
    me_scene::localization::set_literal_text(world, counter, format!("Clicks: {count} | Crate Order: {order} ({side})"));
}

fn button_target<C: Component>(world: &mut World, button: Entity, name: &str) -> Option<Entity> {
    if crate::canvas_virtual_list::is_virtual_row_control(world, button) {
        return crate::canvas_virtual_list::find_row_target::<C>(world, button, name)
            .or_else(|| crate::canvas_virtual_list::find_external_row_target::<C>(world, name));
    }
    named_target::<C>(world, name)
}

pub(crate) fn named_target<C: Component>(world: &mut World, name: &str) -> Option<Entity> {
    world.query_filtered::<(Entity, &SceneName, Option<&SiblingIndex>, Option<&SiblingOrdinal>), With<C>>()
        .iter(world)
        .filter(|(entity, scene_name, ..)| scene_name.0 == name && world.get::<me_scene::TransientSceneEntity>(*entity).is_none())
        .min_by_key(|&(entity, _, sibling, ordinal)| sibling_sort_key(entity, sibling, ordinal))
        .map(|(entity, ..)| entity)
}
