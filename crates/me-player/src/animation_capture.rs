//! Read back the effective components and the textures used by Player presentation.

use crate::presentation::Presentation;
use me_app::App;
use me_base::AssetGuid;
use me_ecs::{Entity, World};
use me_render::SpriteRenderer;
use me_scene::{RectTransform, SceneName, UiImage, UiText, animation_2d::{AnimationPlayer2D, AnimationRuntime2D}};

pub fn report(app: &mut App, presentation: &Presentation) {
    let world = &mut app.world;
    let mut players = world.query::<(Entity, &AnimationPlayer2D)>();
    let runtime = world.resource::<AnimationRuntime2D>();
    for (entity, player) in players.iter(world) {
        let Some(sample) = runtime.frame(entity) else { continue; };
        let frame = runtime.steps();
        let tick = sample.tick.map_or_else(|| "-".to_owned(), |tick| tick.to_string());
        let clip = sample.clip.map_or_else(|| "-".to_owned(), |guid| guid.to_string());
        let state = sample.state.as_deref().unwrap_or("-");
        let name = world.get::<SceneName>(entity).map_or("", |name| name.0.as_str());
        let context = format!("frame={frame} clip_tick={tick} state={state:?} clip_guid={clip} player={name:?} player_entity={entity:?}");
        report_target(world, presentation, &context, 0, entity);
        for (&slot, &binding) in player.bindings() {
            if let Some(target) = binding.target(world) {
                report_target(world, presentation, &context, slot, target);
            } else {
                println!("Animation2D {context} slot={slot} target=Missing({})", binding.stable_id());
            }
        }
    }
}

fn report_target(world: &World, presentation: &Presentation, context: &str, slot: u32, target: Entity) {
    let sprite = world.get::<SpriteRenderer>(target);
    let image = world.get::<UiImage>(target);
    let text = world.get::<UiText>(target);
    let rect = world.get::<RectTransform>(target);
    if sprite.is_none() && image.is_none() && text.is_none() && rect.is_none() { return; }
    let name = world.get::<SceneName>(target).map_or("", |name| name.0.as_str());
    let context = format!("{context} slot={slot} target={name:?} target_entity={target:?}");
    if let Some(sprite) = sprite {
        println!("Animation2D {context} property=SpriteColor value={:?}", sprite.color);
        report_sprite(presentation, &context, "SpriteFrame", sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id);
    }
    if let Some(image) = image {
        println!("Animation2D {context} property=ImageColor value={:?}", image.color);
        report_sprite(presentation, &context, "ImageFrame", image.sprite_guid, &image.sprite_path, image.sprite_slice_id);
    }
    if let Some(text) = text { println!("Animation2D {context} property=TextColor value={:?}", text.color); }
    if let Some(rect) = rect { println!("Animation2D {context} property=AnchoredPosition value={:?}", rect.anchored_position); }
}

fn report_sprite(presentation: &Presentation, context: &str, property: &str, guid: Option<AssetGuid>, path: &str, slice_id: u32) {
    let sample = presentation.sprite_sample(guid, path, slice_id);
    if let Some(sample) = sample {
        let sprite = sample.sprite;
        let texture = sprite.texture;
        let binding = sample.atlas.as_ref().map_or_else(|| "sampling=source".to_owned(), |atlas| {
            format!("sampling=atlas atlas_guid={} atlas_generation={} atlas_page={}", atlas.guid, atlas.generation, atlas.page)
        });
        println!("Animation2D {context} property={property} sprite_guid={} slice_id={} {binding} rect_px={:?} texture_slot={} texture_size={:?}",
            sprite.key.guid, sprite.key.slice_id, texture.rect_px, texture.texture, texture.texture_size);
    } else if guid.is_some() || !path.is_empty() || slice_id != 0 {
        println!("Animation2D {context} property={property} sprite_guid={guid:?} slice_id={slice_id} sampling=unbound");
    }
}
