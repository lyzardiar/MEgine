//! One image-mask shape for template draws, raycasts, and receiver visibility.

use crate::{CanvasFrame, CanvasIssue, CanvasNode, CanvasSprite};
use bevy_ecs::prelude::*;
use me_base::{Mat3, Vec2, sprite_geometry::{SpriteGeometryIssue, SpriteQuadRegion, warn_sprite_geometry}};
use me_render::{SceneRenderer, sprite_assets::{SpriteAssets, SpriteReference}};
use me_scene::{MAX_UI_MASK_DEPTH, UiImage, UiMask};
use me_ui::{UiRect, image_mask::{CpuMaskSampler, canvas_mask_geometry, effective_alpha_cutoff, mask_alpha_passes}, rect_layout::intersect_rect};
use std::{collections::{BTreeSet, HashMap}, path::Path, sync::{Arc, Mutex}};

#[derive(Default, Resource)]
pub struct CanvasMaskAssets {
    sprites: HashMap<SpriteReference, MaskSprite>,
}

struct MaskSprite {
    sprite: CanvasSprite,
    alpha: Arc<[u8]>,
    max_alpha: f32,
}

impl MaskSprite {
    fn new(sprite: CanvasSprite, alpha: Arc<[u8]>) -> Self {
        let [x, y, w, h] = sprite.rect_px.map(|v| v as usize);
        let stride = sprite.texture_size[0] as usize;
        let max = (y..y + h).filter_map(|row| alpha.get(row * stride + x..row * stride + x + w))
            .flat_map(|row| row.iter().copied()).max().unwrap_or(0);
        Self { sprite, alpha, max_alpha: f32::from(max) / 255.0 }
    }

    fn matches(&self, sprite: CanvasSprite, alpha: &Arc<[u8]>) -> bool { self.sprite == sprite && Arc::ptr_eq(&self.alpha, alpha) }
}

impl CanvasMaskAssets {
    #[cfg(test)]
    pub(crate) fn insert_probe(&mut self, path: &str, sprite: CanvasSprite, alpha: &[u8]) {
        self.sprites.insert(SpriteReference { guid: None, path: path.into(), slice_id: 0 }, MaskSprite::new(sprite, Arc::from(alpha)));
    }

    /// Publish the same binding and resident Alpha atomically before rebuilding Canvas layout.
    pub fn sync(world: &mut World, renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>, project: &Path) -> bool {
        let references: BTreeSet<_> = world.query::<(&UiMask, &UiImage)>().iter(world)
            .filter(|(mask, image)| mask.enabled && (image.sprite_guid.is_some() || !image.sprite_path.is_empty()))
            .map(|(_, image)| reference(image)).collect();
        if references.is_empty() { return world.remove_resource::<Self>().is_some(); }
        let current = world.get_resource::<Self>();
        let mut sprites = HashMap::new();
        if let Ok(assets) = assets.get_or_insert_with(|| SpriteAssets::open(project)) {
            if assets.atlas_pages_changed() { let _ = assets.refresh(); }
            for reference in references {
                if let Ok(loaded) = assets.resolve_with_alpha(renderer, &reference) {
                    let sprite = loaded.sprite.texture;
                    let alpha = loaded.alpha;
                    let data = match current.and_then(|current| current.sprites.get(&reference)).filter(|data| data.matches(sprite, &alpha)) {
                        Some(data) => MaskSprite { sprite, alpha, max_alpha: data.max_alpha },
                        None => MaskSprite::new(sprite, alpha),
                    };
                    sprites.insert(reference, data);
                }
            }
        }
        let changed = current.is_none_or(|current| current.sprites.len() != sprites.len()
            || sprites.iter().any(|(key, data)| current.sprites.get(key).is_none_or(|old| !old.matches(data.sprite, &data.alpha))));
        if changed { world.insert_resource(Self { sprites }); }
        changed
    }
}

fn reference(image: &UiImage) -> SpriteReference {
    SpriteReference { guid: image.sprite_guid, path: image.sprite_path.clone(), slice_id: image.sprite_slice_id }
}

#[derive(Default)]
pub(crate) struct CanvasMasks {
    shapes: Vec<MaskShape>,
    visibility: Mutex<HashMap<Entity, bool>>,
}

pub(crate) struct MaskShape {
    pub entity: Entity,
    pub sprite: CanvasSprite,
    pub regions: Vec<SpriteQuadRegion>,
    pub cutoff: f32,
    pub show_graphic: bool,
    pub parent: Option<usize>,
    /// Legacy quads live in target pixels. Projected quads live in top-down local units.
    plane_to_local: Option<Mat3>,
    sampler: CpuMaskSampler,
    has_alpha: bool,
    window_bounds: UiRect,
}

impl CanvasMasks {
    pub fn clear(&mut self) {
        self.shapes.clear();
        self.visibility.get_mut().unwrap().clear();
    }

    pub fn source(&self, node: &CanvasNode) -> Option<&MaskShape> {
        self.shapes.get(node.hit_mask?).filter(|shape| shape.entity == node.entity)
    }

    fn chain(&self, mut index: Option<usize>) -> impl Iterator<Item = &MaskShape> {
        std::iter::from_fn(move || {
            let shape = self.shapes.get(index?)?;
            index = shape.parent;
            Some(shape)
        })
    }

    pub fn contains(&self, index: Option<usize>, plane: Vec2, target: Vec2) -> bool {
        self.chain(index).all(|shape| {
            if !shape.has_alpha { return false; }
            let sample = shape.plane_to_local.map_or(target, |inv| inv.transform_point2(plane) * Vec2::new(1.0, -1.0));
            // SpriteGeometry emits rows in Y order and each row in X order.
            let row = &shape.regions[shape.regions.partition_point(|quad| quad.target[3] <= sample.y)..];
            let row = &row[..row.partition_point(|quad| quad.target[1] <= sample.y)];
            let col = row.partition_point(|quad| quad.target[2] <= sample.x);
            row.get(col).is_some_and(|quad| shape.sampler.passes(sample.to_array(), std::slice::from_ref(quad), shape.cutoff))
        })
    }
}

impl CanvasFrame {
    pub(crate) fn build_mask(&mut self, world: &World, node: &CanvasNode, image: Option<&UiImage>, mask: UiMask) -> Result<Option<usize>, CanvasIssue> {
        if node.stencil_depth >= MAX_UI_MASK_DEPTH { return Err(CanvasIssue::MaskDepthExceeded); }
        let inverse = node.local_from_plane.filter(|_| node.local_rect.size().cmpgt(Vec2::ZERO).all()).ok_or(CanvasIssue::InvalidMaskGeometry)?;
        let image = image.ok_or(CanvasIssue::MissingMaskImage)?;
        let key = reference(image);
        if key.guid.is_none() && key.path.is_empty() { return Err(CanvasIssue::MissingMaskSprite); }
        let data = world.get_resource::<CanvasMaskAssets>().and_then(|assets| assets.sprites.get(&key)).ok_or(CanvasIssue::MissingMaskSprite)?;
        let sprite = data.sprite;
        let sampler = CpuMaskSampler::new(Arc::clone(&data.alpha), sprite.texture_size, sprite.rect_px, sprite.filter).ok_or(CanvasIssue::MissingMaskSprite)?;
        let root = self.roots[node.root_index];
        let (outer, units) = if !node.legacy { (node.local_rect.top_down(), [1.0; 2]) }
            else if image.draw_mode == me_base::SpriteDrawMode::Simple { (node.target_rect, [1.0; 2]) }
            else { (root.layout.to_target(node.logical_rect, false), root.layout.target_scale()) };
        let scale = units.map(|scale| scale * (100.0 / sprite.pixels_per_unit.max(1.0)));
        let geometry = canvas_mask_geometry(outer, image.draw_mode, sprite.size(), sprite.border, scale, image.preserve_aspect, node.pixel_perfect);
        if geometry.invalid_border { warn_sprite_geometry(key.guid, &key.path, key.slice_id, SpriteGeometryIssue::InvalidBorder); }
        if geometry.tile_limit { warn_sprite_geometry(key.guid, &key.path, key.slice_id, SpriteGeometryIssue::TileLimit); }
        let bounds = geometry.quads.iter().map(|region| region.target).reduce(|[l, t, r, b], [x0, y0, x1, y1]| {
            [l.min(x0), t.min(y0), r.max(x1), b.max(y1)]
        }).ok_or(CanvasIssue::InvalidMaskGeometry)?;
        let [l, t, r, b] = bounds;
        let Some(window_bounds) = self.clipped_paint_rect(node, UiRect { x: l, y: t, width: r - l, height: b - t }) else { return Ok(None); };
        let index = self.masks.shapes.len();
        let cutoff = effective_alpha_cutoff(mask.alpha_cutoff);
        self.masks.shapes.push(MaskShape {
            entity: node.entity, sprite, regions: geometry.quads, cutoff,
            show_graphic: mask.show_mask_graphic, parent: node.hit_mask, plane_to_local: (!node.legacy).then_some(inverse),
            sampler, has_alpha: mask_alpha_passes(data.max_alpha, cutoff), window_bounds,
        });
        Ok(Some(index))
    }

    /// Used for receiver lifetime and modal reconciliation. A moved pointer alone does not invalidate a receiver.
    pub(crate) fn mask_visible(&self, node: &CanvasNode, rect: UiRect) -> bool {
        if node.hit_mask.is_none() { return true; }
        if let Some(&visible) = self.masks.visibility.lock().unwrap().get(&node.entity) { return visible; }
        let visible = self.mask_has_pixel(node, rect).unwrap_or(false);
        self.masks.visibility.lock().unwrap().insert(node.entity, visible);
        visible
    }

    fn mask_has_pixel(&self, node: &CanvasNode, rect: UiRect) -> Option<bool> {
        let (_, [left, top, right, bottom]) = self.mask_pixel_region(node, rect)?;
        if left < right && top < bottom && self.mask_pixel_passes(node, left + (right - left) / 2, top + (bottom - top) / 2) { return Some(true); }
        Some((top..bottom).any(|y| (left..right).any(|x| self.mask_pixel_passes(node, x, y))))
    }

    /// Bounds of the effective sampled mask coverage, including nested masks and rect clips.
    pub(crate) fn mask_screen_bounds(&self, node: &CanvasNode, rect: UiRect) -> Option<UiRect> {
        if node.hit_mask.is_none() { return Some(rect); }
        if !self.mask_visible(node, rect) { return None; }
        let (rect, [left, top, right, bottom]) = self.mask_pixel_region(node, rect)?;
        let rows = |y| (left..right).any(|x| self.mask_pixel_passes(node, x, y));
        let first_y = (top..bottom).find(|&y| rows(y))?;
        let last_y = (first_y..bottom).rfind(|&y| rows(y))?;
        let cols = |x| (first_y..=last_y).any(|y| self.mask_pixel_passes(node, x, y));
        let first_x = (left..right).find(|&x| cols(x))?;
        let last_x = (first_x..right).rfind(|&x| cols(x))?;
        let viewport = self.view()?.viewport;
        let [x, y] = viewport.target_to_window([first_x as f32, first_y as f32])?;
        let [right, bottom] = viewport.target_to_window([last_x as f32 + 1.0, last_y as f32 + 1.0])?;
        intersect_rect(rect, UiRect { x, y, width: right - x, height: bottom - y })
    }

    fn mask_pixel_region(&self, node: &CanvasNode, rect: UiRect) -> Option<(UiRect, [u32; 4])> {
        let rect = self.masks.chain(node.hit_mask).try_fold(rect, |rect, mask| {
            mask.has_alpha.then(|| intersect_rect(rect, mask.window_bounds)).flatten()
        })?;
        let viewport = self.view()?.viewport;
        let min = viewport.window_to_target_unbounded([rect.x, rect.y])?;
        let max = viewport.window_to_target_unbounded([rect.x + rect.width, rect.y + rect.height])?;
        let pixel = |v: f32| (v - 0.5).ceil().max(0.0) as u32;
        Some((rect, [pixel(min[0]), pixel(min[1]), pixel(max[0]), pixel(max[1])]))
    }

    fn mask_pixel_passes(&self, node: &CanvasNode, x: u32, y: u32) -> bool {
        let projection = self.roots[node.root_index].projection;
        let pixel = [x as f32 + 0.5, y as f32 + 0.5];
        projection.unproject(pixel.into()).and_then(|sample| self.local_at(node, pixel, Some(pixel), sample))
            .is_some_and(|point| point.in_view && point.in_frustum && point.in_rect && point.in_clip)
    }
}

#[cfg(test)]
mod tests;
