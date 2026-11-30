//! Authored scene access shared by the Editor and Player script sessions.

use crate::{SceneName, UiText, record_keys::record_id};
use me_ecs::{Entity, World};
use me_render::SpriteRenderer;
use me_script::ScriptHostAdapter;

pub struct SceneScriptHost;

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
}
