//! Generate a scene-owned Polygon / MultiPolygon Collider from a Sprite source's alpha.

use super::{App, Collider2D, ColliderShape2D, Edit, EditorState, Entity, SpriteRenderer, TransactionBatch, World};
use me_asset::{SpriteAssetIndex, SpriteRegion};
use me_base::{SpriteDrawMode, spline_shape_2d::simplify_polyline_rdp_2d};
use me_physics::polygon2d::{MAX_POLYGON_VERTICES, validate_polygon};
use std::path::Path;

mod contours;
#[cfg(test)]
mod tests;

pub(super) const COMMAND: &str = "P2SpriteOutline";

pub(super) fn present(world: &World, entity: Entity) -> bool { world.get::<SpriteRenderer>(entity).is_some() }

pub(super) fn blocked(state: &EditorState, world: &World, entity: Entity, sprite: &SpriteRenderer) -> Option<&'static str> {
    if state.is_playing || state.is_paused { return Some("Sprite outline editing is unavailable in Play"); }
    if state.locked_entities.contains(&entity.to_bits()) { return Some("GameObject is locked"); }
    if world.get::<me_physics::CompositeCollider2D>(entity).is_some() { return Some(super::composite::GROUP_CONFLICT); }
    if matches!(sprite.draw_mode, SpriteDrawMode::Sliced | SpriteDrawMode::Tiled) {
        return Some("Sprite outline generation requires a Simple Sprite");
    }
    if world.get::<me_render::SpriteSkin2D>(entity).is_some_and(|skin| skin.enabled) {
        return Some("Sprite outline generation does not support skinned Sprites");
    }
    if sprite.sprite_guid.is_none_or(|guid| guid.is_zero()) && sprite.sprite_path.is_empty() {
        return Some("Assign a Sprite before generating its collider outline");
    }
    None
}

pub(super) fn generate(state: &mut EditorState, app: &mut App, entity: Entity) {
    let Some(sprite) = app.world.get::<SpriteRenderer>(entity) else { return; };
    if let Some(message) = blocked(state, &app.world, entity, sprite) {
        state.status_message = message.into();
        return;
    }
    state.physics_ui.sprite_outline_error = None;
    let existing = app.world.get::<Collider2D>(entity);
    let mut collider = existing.cloned().unwrap_or_default();
    let paths = match trace_paths(&state.project_root, sprite, collider.offset) {
        Ok(paths) => paths,
        Err(message) => {
            state.status_message = message.clone();
            state.physics_ui.sprite_outline_error = Some((entity, message));
            return;
        }
    };
    let path_count = paths.len();
    collider.shape = ColliderShape2D::from_polygon_paths(paths);
    if existing == Some(&collider) {
        state.status_message = "Collider already matches the Sprite outline".into();
        return;
    }
    let label = if existing.is_some() { "Replace Collider Shape from Sprite" } else { "Add Polygon Collider from Sprite" };
    let op = crate::canvas_ops::edit_op(entity, Edit::Collider2D(Some(collider)));
    if state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![op] }).is_some() {
        state.scene_is_2d = true;
        state.status_message = if path_count > 1 {
            format!("Sprite outline applied to Polygon Collider 2D ({path_count} paths)")
        } else {
            "Sprite outline applied to Polygon Collider 2D".into()
        };
    }
}

fn trace_paths(project: &Path, sprite: &SpriteRenderer, offset: [f32; 2]) -> Result<Vec<Vec<[f32; 2]>>, String> {
    let index = SpriteAssetIndex::scan_for_authoring(project).map_err(|error| error.to_string())?;
    let source = index.resolve_for_authoring(sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id).map_err(|error| error.to_string())?;
    let settings = &source.meta.sprite;
    let bytes = std::fs::read(&source.path).map_err(|error| format!("Could not read Sprite source: {error}"))?;
    let image = me_asset::decode_sprite_texture_at(&source.path, &bytes, settings.srgb).map_err(|error| error.to_string())?;
    let size = [image.width, image.height];
    let region = settings.region(size, sprite.sprite_slice_id).map_err(|error| error.to_string())?;
    local_paths(&image.data, size, region, [sprite.flip_x, sprite.flip_y], offset)
}

fn simplify_valid_contour(raw: Vec<[f32; 2]>, ppu: f32) -> Result<Vec<[f32; 2]>, String> {
    if raw.len() <= MAX_POLYGON_VERTICES && let Ok(polygon) = validate_polygon(&raw) {
        return Ok(polygon.vertices().to_vec());
    }
    let px = if ppu.is_finite() && ppu > 0.0 { 1.0 / ppu } else { 0.01 };
    let mut last_err = None;
    for tol in [0.0, px * 0.25, px * 0.5, px, px * 2.0, px * 4.0] {
        let candidate = simplify_polyline_rdp_2d(&raw, tol, MAX_POLYGON_VERTICES, true);
        match validate_polygon(&candidate) {
            Ok(polygon) => return Ok(polygon.vertices().to_vec()),
            Err(error) => last_err = Some(error),
        }
    }
    let code = last_err.map_or("invalid", |error| error.code());
    Err(format!("Sprite outline is invalid at this scale ({code})"))
}

pub(super) fn local_paths(rgba: &[u8], size: [u32; 2], region: SpriteRegion, flip: [bool; 2], offset: [f32; 2]) -> Result<Vec<Vec<[f32; 2]>>, String> {
    let [_, _, width, height] = region.rect_px;
    let ppu = region.pixels_per_unit;
    let texture = me_render::SpriteTexture { rect_px: region.rect_px, pixels_per_unit: ppu, pivot: region.pivot, ..Default::default() };
    let [min, max] = texture.local_bounds(SpriteDrawMode::Simple, None);
    if !offset.iter().all(|v| v.is_finite()) { return Err("Collider Offset must contain finite values".into()); }
    let contours = contours::boundaries(rgba, size, region.rect_px)?;
    let mut result = Vec::with_capacity(contours.len());
    for points in contours {
        let vertices: Vec<_> = points.into_iter().map(|[x, y]| {
            // Rendering flips UVs inside the same rectangle. The pivot and local bounds stay fixed.
            let x = if flip[0] { width - x } else { x };
            let y = if flip[1] { height - y } else { y };
            [min.x + x as f32 / ppu - offset[0], max.y - y as f32 / ppu - offset[1]]
        }).collect();
        result.push(simplify_valid_contour(vertices, ppu)?);
    }
    Ok(result)
}

#[cfg(test)]
fn local_vertices(rgba: &[u8], size: [u32; 2], region: SpriteRegion, flip: [bool; 2], offset: [f32; 2]) -> Result<Vec<[f32; 2]>, String> {
    local_paths(rgba, size, region, flip, offset)?.into_iter().next().ok_or_else(|| "No Sprite contour found".into())
}
