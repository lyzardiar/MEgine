//! Declarative button actions on the play world and their QuickJS callback.

use bevy_ecs::prelude::*;
use me_ecs::{SceneActive, SiblingIndex, SiblingOrdinal, sibling_sort_key};
use me_render::SpriteRenderer;
use me_scene::{ButtonClickBinding, SceneName, UiButton, UiText};
use me_script::ScriptHost;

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

impl ButtonHistory {
    pub(crate) fn dispatch(&mut self, world: &mut World, button: Entity) -> (CanvasClick, bool) {
        self.count = self.count.saturating_add(1);
        let click = CanvasClick { button, count: self.count };
        let binding = world.get::<UiButton>(button).map(|button| button.on_click.clone()).unwrap_or_default();
        let mut hierarchy_changed = false;
        match binding {
            ButtonClickBinding::None => {}
            ButtonClickBinding::SetText { target_name, template } => {
                if let Some(target) = named_target::<UiText>(world, &target_name) && let Some(mut text) = world.get_mut::<UiText>(target) {
                    text.text = template.replace("{clickCount}", &click.count.to_string());
                }
            }
            ButtonClickBinding::ToggleEntityActive { target_name } => {
                if let Some(target) = named_target::<SceneName>(world, &target_name) {
                    let active = world.get::<SceneActive>(target).is_none_or(|active| active.0);
                    world.entity_mut(target).insert(SceneActive(!active));
                    hierarchy_changed = true;
                }
            }
            ButtonClickBinding::DemoCounterAndSwapSpriteOrder { counter_text_name, sprite_entity_name, alt_order } => {
                self.swap_demo_sprite(world, &counter_text_name, &sprite_entity_name, alt_order);
            }
            ButtonClickBinding::ScriptCallback { fn_name } => {
                if let Some(host) = world.get_non_send::<ScriptHost>() && host.enabled
                    && let Err(error) = host.vm.call_canvas_click(&fn_name, button, click.count)
                {
                    tracing::warn!(%error, %fn_name, ?button, "Canvas button script callback failed");
                }
            }
        }
        (click, hierarchy_changed)
    }

    fn swap_demo_sprite(&mut self, world: &mut World, counter_name: &str, sprite_name: &str, alt_order: i32) {
        let Some(counter) = named_target::<UiText>(world, counter_name) else { return };
        let Some(sprite) = named_target::<SpriteRenderer>(world, sprite_name) else { return };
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
        let side = if front { "Front" } else { "Behind" };
        world.get_mut::<UiText>(counter).expect("target query requires UiText").text = format!("Clicks: {} | Crate Order: {order} ({side})", self.count);
    }
}

fn named_target<C: Component>(world: &mut World, name: &str) -> Option<Entity> {
    world.query_filtered::<(Entity, &SceneName, Option<&SiblingIndex>, Option<&SiblingOrdinal>), With<C>>()
        .iter(world)
        .filter(|(_, scene_name, ..)| scene_name.0 == name)
        .min_by_key(|&(entity, _, sibling, ordinal)| sibling_sort_key(entity, sibling, ordinal))
        .map(|(entity, ..)| entity)
}
