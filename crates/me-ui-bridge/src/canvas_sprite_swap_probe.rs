//! Offscreen SpriteSwap evidence from the same draw extraction as normal Canvas painting.

use crate::{CanvasPrimitive, CanvasRuntime, CanvasSprite, canvas_sprite_swap::{CanvasSpriteSwap, CanvasSpriteSwapAssets, SpriteSwapSource}};
use bevy_ecs::world::World;
use me_render::sprite_assets::{SpriteAtlasBinding, SpriteReference};
use me_scene::{SceneName, SelectableTransition, UiButton, UiToggle};
use serde_json::{Value, json};

pub fn observe(world: &World, mut sample: impl FnMut(&SpriteReference) -> Option<(CanvasSprite, Option<SpriteAtlasBinding>)>) -> Vec<Value> {
    let runtime = world.resource::<CanvasRuntime>();
    let commands = runtime.draw_commands(world, |guid, path, slice_id| sample(&SpriteReference { guid, path: path.into(), slice_id }).map(|sample| sample.0));
    let assets = world.get_resource::<CanvasSpriteSwapAssets>();
    let mut result = Vec::new();
    for node in &runtime.frame().nodes {
        let owner = node.entity;
        let Some(name) = world.get::<SceneName>(owner) else { continue; };
        let toggle = world.get::<UiToggle>(owner).filter(|toggle| toggle.transition == SelectableTransition::SpriteSwap);
        let button = world.get::<UiButton>(owner).filter(|button| button.transition == SelectableTransition::SpriteSwap);
        if toggle.is_none() && button.is_none() { continue; }
        let on = toggle.map(|toggle| toggle.is_on);
        let swap = if let Some(toggle) = toggle { CanvasSpriteSwap::for_toggle(world, runtime.frame(), owner, toggle, toggle.is_on) }
            else { button.and_then(|button| CanvasSpriteSwap::for_button(world, owner, button)) };
        let state = runtime.selectable_visual_state(world, owner);
        let mut row = json!({"owner": name.0, "state": format!("{state:?}"), "on": on});
        if let Some(swap) = swap {
            let draw = commands.iter().find(|command| command.entity == swap.target && command.is_image_source());
            let drawn_sprite = draw.and_then(|command| match command.primitive {
                CanvasPrimitive::Sprite(sprite) | CanvasPrimitive::SpriteTile { sprite, .. } => Some(sprite),
                _ => None,
            });
            let resolution = swap.resolve(state, |source, reference| {
                if source == SpriteSwapSource::Authored {
                    let texture = drawn_sprite?;
                    let atlas = sample(reference).filter(|sample| sample.0 == texture).and_then(|sample| sample.1);
                    return Some((reference.guid, texture, atlas));
                }
                let loaded = assets?.sample(reference)?.ok()?;
                Some((Some(loaded.key.guid), loaded.texture, assets?.binding(reference).cloned()))
            });
            row["target"] = json!(world.get::<SceneName>(swap.target).map(|name| &name.0));
            row["drawn"] = json!(draw.is_some());
            row["failures"] = json!(resolution.failed.iter().map(|(source, issue)| format!("{source:?}:{issue:?}")).collect::<Vec<_>>());
            if let Some((source, reference, (guid, texture, atlas))) = resolution.selected {
                let matches_draw = drawn_sprite == Some(texture) && draw.is_some_and(|command| command.debug_source().sprite_slice_id == reference.slice_id);
                row["resolved"] = json!({"source": format!("{source:?}"), "path": reference.path, "slice": reference.slice_id, "guid": guid,
                    "atlas": atlas.map(|atlas| json!({"guid": atlas.guid, "generation": atlas.generation, "page": atlas.page})),
                    "uv": texture.uv_rect(), "matches_draw": matches_draw});
            }
        }
        result.push(row);
    }
    result.sort_by(|a, b| a["owner"].as_str().cmp(&b["owner"].as_str()));
    result
}
