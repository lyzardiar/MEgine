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

/// Report the production geometry and resolved texture for each animated skin binding.
pub fn report_skin(app: &mut App, presentation: &Presentation, gpu: &me_gpu::GpuDevice, path: &std::path::Path, fixed_step: u64) -> Result<(), String> {
    let mut query = app.world.query::<(Entity, &AnimationPlayer2D)>();
    let mut ik_query = app.world.query::<(Entity, &me_render::SpriteIk2D)>();
    let world = &app.world;
    let runtime = world.resource::<AnimationRuntime2D>();
    let mut targets = Vec::new();
    for (owner, player) in query.iter(world) {
        let tick = runtime.frame(owner).and_then(|frame| frame.tick);
        for (slot, target) in std::iter::once((0, owner)).chain(player.bindings().iter().filter_map(|(&slot, binding)| binding.target(world).map(|target| (slot, target)))) {
            let Some(sprite) = world.get::<SpriteRenderer>(target) else { continue };
            let Some(geometry) = presentation.sprite_skin_evaluation(app, target) else { continue };
            let sample = presentation.sprite_sample(sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id);
            let atlas = sample.and_then(|sample| sample.atlas.as_ref()).map(|atlas| serde_json::json!({
                "guid": atlas.guid.to_string(), "generation": atlas.generation, "page": atlas.page,
            }));
            targets.push(serde_json::json!({
                "name": world.get::<SceneName>(target).map(|name| name.0.as_str()), "slot": slot, "tick": tick,
                "vertices": geometry.vertices.iter().map(|vertex| vertex.world_position.to_array()).collect::<Vec<_>>(),
                "rect_px": geometry.texture.rect_px, "atlas": atlas,
            }));
        }
    }
    let ik_hosts: Vec<_> = ik_query.iter(world).filter_map(|(target, ik)| {
        let geometry = presentation.sprite_skin_evaluation(app, target)?;
        let diagnostics: Vec<_> = world.get::<me_render::sprite_ik::SpriteIkReadout2D>(target).into_iter().flat_map(|readout| &readout.diagnostics)
            .map(|entry| format!("{:?}", entry.fault)).collect();
        Some(serde_json::json!({
            "name": world.get::<SceneName>(target).map(|name| &name.0),
            "geometry": me_render::sprite_ik::SpriteIkGeometry2D::sample(ik, &geometry), "diagnostics": diagnostics,
        }))
    }).collect();
    let info = gpu.adapter.get_info();
    let report = serde_json::json!({
        "steps": runtime.steps(), "fixed_step": fixed_step, "targets": targets, "ik_hosts": ik_hosts,
        "adapter": {"name": info.name, "backend": format!("{:?}", info.backend), "vendor": info.vendor, "device": info.device},
    });
    let bytes = serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?;
    std::fs::write(path, bytes).map_err(|error| format!("write {}: {error}", path.display()))
}
