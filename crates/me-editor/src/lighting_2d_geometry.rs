//! Inspector and Scene geometry based on the renderer's bound assets and shared polygon validation.

use crate::{canvas_preview::CanvasPreview, lighting_2d_actions as actions, state::EditorState};
use me_base::{Mat4, Vec2, shadow_2d::{ShadowPolygon2D, ShadowPolygonError}};
use me_ecs::{Entity, World, tilemap::Tilemap};
use me_render::{ShadowCaster2D, ShadowCaster2DIssue, ShadowShape2D, SpriteRenderer, SpriteTexture, sprite_assets::SpriteReference};
use me_scene::tilemap_physics::{SolidCellOutlines2D, solid_cell_outlines};

pub(crate) fn sync_textures(state: &mut EditorState, world: &mut World, assets: &CanvasPreview) {
    state.lighting_sprite_textures.clear();
    let mut query = world.query_filtered::<(Entity, &SpriteRenderer), me_ecs::With<ShadowCaster2D>>();
    for (entity, sprite) in query.iter(world).filter(|(_, sprite)| sprite.enabled) {
        let reference = SpriteReference { guid: sprite.sprite_guid, path: sprite.sprite_path.clone(), slice_id: sprite.sprite_slice_id };
        if let Some(sprite) = assets.resolved_sprite(&reference) {
            state.lighting_sprite_textures.insert(entity, (reference, sprite.texture));
        }
    }
}

pub(crate) fn sprite_bounds(state: &EditorState, world: &World, entity: Entity) -> Option<([f32; 2], [f32; 2])> {
    let sprite = world.get::<SpriteRenderer>(entity).filter(|sprite| sprite.enabled)?;
    let (reference, texture) = state.lighting_sprite_textures.get(&entity)?;
    if (reference.guid, reference.path.as_str(), reference.slice_id) != (sprite.sprite_guid, sprite.sprite_path.as_str(), sprite.sprite_slice_id) { return None; }
    let [min, max] = texture.local_bounds(sprite.draw_mode, sprite.size);
    (min.is_finite() && max.is_finite() && max.cmpgt(min).all())
        .then(|| ((max - min).to_array(), ((min + max) * 0.5).to_array()))
}

pub(crate) type SpriteTextures = std::collections::HashMap<Entity, (SpriteReference, SpriteTexture)>;

pub(crate) fn tilemap_outlines(world: &World, entity: Entity) -> Option<&SolidCellOutlines2D> {
    world.get::<Tilemap>(entity).filter(|tilemap| tilemap.enabled)?;
    solid_cell_outlines(world, entity)
}

pub(crate) fn polygon_world(vertices: &[[f32; 2]], world: Mat4) -> Result<ShadowPolygon2D, ShadowPolygonError> {
    if !(3..=64).contains(&vertices.len()) { return Err(ShadowPolygonError::VertexCount(vertices.len())); }
    ShadowPolygon2D::new(&vertices.iter().copied().map(Vec2::from_array).collect::<Vec<_>>())?.transformed(world)
}

pub(crate) fn caster_issue(state: &EditorState, world: &World, entity: Entity, caster: &ShadowCaster2D) -> Option<String> {
    if let Err(issue) = caster.validate() { return Some(issue.to_string()); }
    let vertices = match &caster.shape {
        ShadowShape2D::Rect { size, offset } => actions::corners(*size, *offset).to_vec(),
        ShadowShape2D::SpriteBounds => match sprite_bounds(state, world, entity) {
            Some((size, offset)) => actions::corners(size, offset).to_vec(),
            None => return Some(ShadowCaster2DIssue::MissingSpriteBounds.to_string()),
        },
        ShadowShape2D::Polygon { vertices } => vertices.clone(),
        ShadowShape2D::TilemapSolidCells => {
            if world.get::<Tilemap>(entity).is_none() { return Some(ShadowCaster2DIssue::MissingTilemap.to_string()); }
            return (!tilemap_outlines(world, entity).is_some_and(|outlines| outlines.chunks().values().any(|chunk| !chunk.rings.is_empty())))
                .then(|| "No enabled Tilemap solid-cell geometry; shadow skipped".into());
        }
    };
    polygon_world(&vertices, actions::transform(world, entity).unwrap_or_default()).err().map(|issue| issue.to_string())
}
