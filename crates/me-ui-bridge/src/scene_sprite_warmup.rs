use crate::{CanvasInlineSpriteAssets, CanvasMaskAssets, canvas_sprite_swap::CanvasSpriteSwapAssets};
use me_ecs::World;
use me_render::{SceneRenderer, SpriteMask2D, SpriteRenderer, sprite_assets::{SpriteAssets, SpriteReference}, tile_assets::TileAssets};
use me_scene::{UiImage, animation_2d::AnimationAssets2D, sprite_parts_2d::SpritePartRuntime2D};
use std::path::Path;

pub fn prepare(
    world: &mut World, project: &Path, renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>,
) -> Result<(), String> {
    if !world.contains_resource::<SpritePartRuntime2D>() { SpritePartRuntime2D::prepare(world, project); }
    let mut sprites = match me_scene::scene_switch::take_checked_animation_sprites(world, project) {
        Some(frames) => frames,
        None => AnimationAssets2D::load(world, project)?.scene_sprite_references(world),
    };
    let part_sprites = world.resource::<SpritePartRuntime2D>().sprite_references();
    sprites.extend(world.query::<&SpriteRenderer>().iter(world).map(|sprite| SpriteReference {
        guid: sprite.sprite_guid, path: sprite.sprite_path.clone(), slice_id: sprite.sprite_slice_id,
    }));
    let mut images = world.query::<&UiImage>().iter(world).map(|image| SpriteReference {
        guid: image.sprite_guid, path: image.sprite_path.clone(), slice_id: image.sprite_slice_id,
    }).collect::<Vec<_>>();
    images.sort();
    images.dedup();
    let used_tiles = me_render::tilemap::authored_tile_references(world);
    let resolver = assets.get_or_insert_with(|| SpriteAssets::open(project));
    if !used_tiles.is_empty() {
        let mut tiles = TileAssets::default();
        tiles.sync(project, renderer, resolver, &used_tiles);
        tiles.preflight(&used_tiles)?;
    }
    for reference in sprites.into_iter().filter(|reference| !reference.is_empty()) {
        let resolver = resolver.as_mut().map_err(|error| error.clone())?;
        let sprite = resolver.resolve(renderer, &reference)?;
        renderer.bind_sprite_asset(sprite);
        resolver.bind_world_normal(renderer, sprite.key);
    }
    if let Ok(resolver) = resolver {
        for reference in images.iter().filter(|reference| !reference.is_empty()) {
            // Keep the Canvas missing-source fallback. The upload scope still rejects GPU failures.
            if let Ok(sprite) = resolver.resolve(renderer, reference) { renderer.bind_sprite_asset(sprite); }
        }
        for reference in part_sprites.iter().filter(|reference| !reference.is_empty()) {
            if let Ok(sprite) = resolver.resolve(renderer, reference) {
                renderer.bind_sprite_asset(sprite);
                resolver.bind_world_normal(renderer, sprite.key);
            }
        }
    }
    prepare_world_masks(world, renderer, assets);
    CanvasInlineSpriteAssets::sync(world, renderer, assets, project, None);
    CanvasMaskAssets::sync(world, renderer, assets, project);
    CanvasSpriteSwapAssets::sync(world, renderer, assets, project, None);
    me_scene::scene_switch::preflight_particle_textures(world, renderer, assets, project)
}

pub fn prepare_world_masks(world: &mut World, renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>) {
    if let Some(Ok(resolver)) = assets {
        for reference in world.query::<&SpriteMask2D>().iter(world).map(SpriteMask2D::reference).filter(|reference| !reference.is_empty()) {
            let _ = resolver.resolve_mask(renderer, &reference);
        }
    }
}
