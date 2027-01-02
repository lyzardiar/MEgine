//! Canvas Sprite Alpha publication and image-mask shapes for draw, input, and visibility.

use crate::{CanvasFrame, CanvasIssue, CanvasNode, CanvasSprite};
use bevy_ecs::prelude::*;
use me_base::{Mat3, SpriteDrawMode, Vec2, sprite_geometry::{SpriteGeometryIssue, SpriteQuadRegion, warn_sprite_geometry}};
use me_render::{SceneRenderer, sprite_assets::{LoadedSpriteSourceAlpha, SpriteAssets, SpriteReference, SpriteSampling, SpriteSourceAlphaError, sprite_filter}};
use me_scene::{MAX_UI_MASK_DEPTH, UiImage, UiMask};
use me_ui::{UiRect, image_mask::{CpuMaskSampler, MaskAlphaSample, canvas_mask_geometry, effective_alpha_cutoff, mask_alpha_passes}, rect_layout::intersect_rect};
use std::{collections::{BTreeSet, HashMap}, path::Path, sync::{Arc, Mutex, atomic::{AtomicU64, Ordering}}};

#[derive(Default, Resource)]
pub struct CanvasMaskAssets {
    sprites: HashMap<SpriteReference, MaskSprite>,
    image_alpha: HashMap<SpriteReference, Result<CanvasImageAlphaSnapshot, CanvasImageAlphaUnavailable>>,
}

/// Pin this immutable sample when building the input layout. Geometry uses source-relative pixels.
#[derive(Clone, Debug)]
pub struct CanvasImageAlphaSnapshot {
    pub source: me_asset::SpriteRegion,
    pub backing: CanvasSprite,
    pub sampling: SpriteSampling,
    pub version: u64,
    sampler: CpuMaskSampler,
}

#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
pub enum CanvasImageAlphaUnavailable {
    #[error("empty Sprite binding")]
    EmptyBinding,
    #[error("Sprite Alpha has not been published")]
    Unpublished,
    #[error("Sprite asset index: {0}")]
    AssetIndex(String),
    #[error("{0}")]
    Resolve(SpriteSourceAlphaError),
}

impl CanvasImageAlphaSnapshot {
    #[cfg(any(test, feature = "devtools-probes"))]
    pub(crate) fn probe(source: me_asset::SpriteRegion, backing: CanvasSprite, sampling: SpriteSampling, version: u64, alpha: Arc<[u8]>) -> Self {
        let sampler = CpuMaskSampler::new(alpha, backing.texture_size, backing.rect_px, sprite_filter(source.filter_mode))
            .expect("valid probe Sprite Alpha bounds or payload");
        Self { source, backing, sampling, version, sampler }
    }

    fn new(loaded: LoadedSpriteSourceAlpha) -> Result<Self, CanvasImageAlphaUnavailable> {
        // A layout can retain its sample across removal and recreation of the resource.
        static NEXT_VERSION: AtomicU64 = AtomicU64::new(1);
        let LoadedSpriteSourceAlpha { source, binding } = loaded;
        let backing = binding.sprite.texture;
        let sampler = CpuMaskSampler::new(binding.alpha, backing.texture_size, backing.rect_px, sprite_filter(source.filter_mode))
            .ok_or_else(|| CanvasImageAlphaUnavailable::Resolve(SpriteSourceAlphaError::UnreadableAlpha("invalid Sprite Alpha bounds or payload".into())))?;
        Ok(Self { source, backing, sampling: binding.sampling, version: NEXT_VERSION.fetch_add(1, Ordering::Relaxed), sampler })
    }

    fn matches(&self, loaded: &LoadedSpriteSourceAlpha) -> bool {
        self.source == loaded.source && self.backing == loaded.binding.sprite.texture
            && self.sampling == loaded.binding.sampling && self.sampler.shares_alpha(&loaded.binding.alpha)
    }

    /// Report texel coordinates in the original source image, including when reading an atlas page.
    /// Pass Sliced when Tiled has reached its subdivision limit and emitted Sliced quads.
    pub fn observe_quad(&self, point: [f32; 2], quad: &SpriteQuadRegion, mode: SpriteDrawMode) -> Option<MaskAlphaSample> {
        let mut sample = if mode == SpriteDrawMode::Sliced { self.sampler.observe_sliced_quad(point, quad) } else { self.sampler.observe_quad(point, quad) }?;
        let [x, y] = sample.texel;
        let [backing_x, backing_y, _, _] = self.backing.rect_px;
        let [source_x, source_y, _, _] = self.source.rect_px;
        sample.texel = [source_x + (x - backing_x), source_y + (y - backing_y)];
        Some(sample)
    }
}

struct MaskSprite {
    sprite: CanvasSprite,
    alpha: Arc<[u8]>,
    max_alpha: f32,
    source_fallback: bool,
}

impl MaskSprite {
    fn new(sprite: CanvasSprite, alpha: Arc<[u8]>) -> Self {
        let [x, y, w, h] = sprite.rect_px.map(|v| v as usize);
        let stride = sprite.texture_size[0] as usize;
        let max = (y..y + h).filter_map(|row| alpha.get(row * stride + x..row * stride + x + w))
            .flat_map(|row| row.iter().copied()).max().unwrap_or(0);
        Self { sprite, alpha, max_alpha: f32::from(max) / 255.0, source_fallback: false }
    }

    fn matches(&self, sprite: CanvasSprite, alpha: &Arc<[u8]>) -> bool { self.sprite == sprite && Arc::ptr_eq(&self.alpha, alpha) }
}

impl CanvasMaskAssets {
    #[cfg(test)]
    pub(crate) fn insert_probe(&mut self, path: &str, sprite: CanvasSprite, alpha: &[u8]) {
        self.sprites.insert(SpriteReference { guid: None, path: path.into(), slice_id: 0 }, MaskSprite::new(sprite, Arc::from(alpha)));
    }

    #[cfg(any(test, feature = "devtools-probes"))]
    pub(crate) fn insert_image_alpha_probe(&mut self, path: &str, source: Result<CanvasImageAlphaSnapshot, CanvasImageAlphaUnavailable>) {
        self.image_alpha.insert(SpriteReference { guid: None, path: path.into(), slice_id: 0 }, source);
    }

    /// Publish the same binding and resident Alpha atomically before rebuilding Canvas layout.
    pub fn sync(world: &mut World, renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>, project: &Path) -> bool {
        let references: BTreeSet<_> = world.query::<(&UiMask, &UiImage)>().iter(world)
            .filter(|(mask, image)| mask.enabled && (image.sprite_guid.is_some() || !image.sprite_path.is_empty()))
            .map(|(_, image)| reference(image)).collect();
        let alpha_references: BTreeSet<_> = world.query::<&UiImage>().iter(world)
            .filter(|image| image.raycast_target && image.alpha_hit_threshold.is_some() && image.draw_mode != SpriteDrawMode::Filled
                && (image.sprite_guid.is_some() || !image.sprite_path.is_empty()))
            .map(reference).collect();
        if references.is_empty() && alpha_references.is_empty() { return world.remove_resource::<Self>().is_some(); }
        let current = world.get_resource::<Self>();
        let refresh_alpha = !alpha_references.is_empty() && assets.as_ref().is_some_and(|assets| match assets {
            Err(_) => true,
            Ok(assets) => assets.source_alpha_inputs_changed(&alpha_references)
                || current.is_some_and(|current| current.image_alpha.values().any(|sample| matches!(sample, Err(CanvasImageAlphaUnavailable::AssetIndex(_))))),
        });
        let mut sprites = HashMap::new();
        if refresh_alpha && matches!(assets, Some(Err(_))) { *assets = None; }
        let assets = assets.get_or_insert_with(|| SpriteAssets::open(project));
        let mut refresh_error = None;
        if let Ok(assets) = assets {
            if refresh_alpha || assets.atlas_pages_changed() { refresh_error = assets.refresh().err(); }
            for reference in references {
                if let Ok(loaded) = assets.resolve_with_alpha(renderer, &reference) {
                    let sprite = loaded.sprite.texture;
                    let alpha = loaded.alpha;
                    let source_fallback = matches!(loaded.sampling, SpriteSampling::SourceFallback { .. });
                    let mut data = match current.and_then(|current| current.sprites.get(&reference)).filter(|data| data.matches(sprite, &alpha)) {
                        Some(data) => MaskSprite { sprite, alpha, max_alpha: data.max_alpha, source_fallback },
                        None => MaskSprite::new(sprite, alpha),
                    };
                    data.source_fallback = source_fallback;
                    sprites.insert(reference, data);
                }
            }
        }
        let image_alpha = alpha_references.into_iter().map(|reference| {
            let sample = match (&refresh_error, &mut *assets) {
                (Some(error), _) => Err(CanvasImageAlphaUnavailable::AssetIndex(error.clone())),
                (_, Err(error)) => Err(CanvasImageAlphaUnavailable::AssetIndex(error.clone())),
                (_, Ok(assets)) => assets.resolve_with_source_alpha(renderer, &reference).map_err(CanvasImageAlphaUnavailable::Resolve)
                    .and_then(|loaded| {
                        let old = current.and_then(|current| current.image_alpha.get(&reference)).and_then(|sample| sample.as_ref().ok());
                        match old.filter(|sample| sample.matches(&loaded)) {
                            Some(old) => Ok(old.clone()),
                            None => CanvasImageAlphaSnapshot::new(loaded),
                        }
                    }),
            };
            (reference, sample)
        }).collect::<HashMap<_, _>>();
        let changed = current.is_none_or(|current| current.sprites.len() != sprites.len()
            || sprites.iter().any(|(key, data)| current.sprites.get(key).is_none_or(|old| !old.matches(data.sprite, &data.alpha) || old.source_fallback != data.source_fallback))
            || current.image_alpha.len() != image_alpha.len() || image_alpha.iter().any(|(key, sample)| {
                match (current.image_alpha.get(key), sample) {
                    (Some(Ok(old)), Ok(new)) => old.version != new.version,
                    (Some(Err(old)), Err(new)) => old != new,
                    _ => true,
                }
            }));
        if changed { world.insert_resource(Self { sprites, image_alpha }); }
        changed
    }

    /// Read the current publication for this Image's binding, including failures for diagnostics.
    pub fn image_alpha<'a>(world: &'a World, image: &UiImage) -> Result<&'a CanvasImageAlphaSnapshot, &'a CanvasImageAlphaUnavailable> {
        static EMPTY_BINDING: CanvasImageAlphaUnavailable = CanvasImageAlphaUnavailable::EmptyBinding;
        static UNPUBLISHED: CanvasImageAlphaUnavailable = CanvasImageAlphaUnavailable::Unpublished;
        if image.sprite_guid.is_none() && image.sprite_path.is_empty() { return Err(&EMPTY_BINDING); }
        world.get_resource::<Self>().and_then(|assets| assets.image_alpha.get(&reference(image))).ok_or(&UNPUBLISHED)?.as_ref()
    }

    pub fn sprite(&self, guid: Option<me_base::AssetGuid>, path: &str, slice_id: u32) -> Option<CanvasSprite> {
        self.sprites.get(&SpriteReference { guid, path: path.into(), slice_id }).map(|data| data.sprite)
    }

    /// Apply the same source and Alpha validation used by stencil geometry.
    /// This also rejects a binding with resident but unreadable Alpha data.
    pub fn valid_mask_source(world: &World, image: &UiImage) -> bool {
        mask_source(world, &reference(image)).is_some()
    }
}

fn reference(image: &UiImage) -> SpriteReference {
    SpriteReference { guid: image.sprite_guid, path: image.sprite_path.clone(), slice_id: image.sprite_slice_id }
}

fn mask_source<'a>(world: &'a World, key: &SpriteReference) -> Option<(&'a MaskSprite, CpuMaskSampler)> {
    if key.guid.is_none() && key.path.is_empty() { return None; }
    let data = world.get_resource::<CanvasMaskAssets>()?.sprites.get(key)?;
    let sprite = data.sprite;
    let sampler = CpuMaskSampler::new(Arc::clone(&data.alpha), sprite.texture_size, sprite.rect_px, sprite.filter)?;
    Some((data, sampler))
}

#[derive(Default)]
pub(crate) struct CanvasMasks {
    shapes: Vec<MaskShape>,
    visibility: Mutex<HashMap<Entity, bool>>,
}

#[derive(Clone)]
pub(crate) struct MaskShape {
    pub entity: Entity,
    pub sprite: CanvasSprite,
    pub regions: Vec<SpriteQuadRegion>,
    pub tile_limit: bool,
    pub cutoff: f32,
    pub show_graphic: bool,
    source_fallback: bool,
    pub parent: Option<usize>,
    /// Legacy quads live in target pixels. Projected quads live in top-down local units.
    plane_to_local: Option<Mat3>,
    sampler: CpuMaskSampler,
    has_alpha: bool,
    window_bounds: UiRect,
}

impl CanvasMasks {
    pub(crate) fn picking_snapshot(&self) -> Self {
        Self { shapes: self.shapes.clone(), ..Self::default() }
    }

    pub fn clear(&mut self) {
        self.shapes.clear();
        self.visibility.get_mut().unwrap_or_else(|e| e.into_inner()).clear();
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
        self.chain(index).all(|shape| shape.has_alpha && shape.observe(plane, target).is_some_and(|sample| mask_alpha_passes(sample.alpha, shape.cutoff)))
    }
}

impl MaskShape {
    fn observe(&self, plane: Vec2, target: Vec2) -> Option<MaskAlphaSample> {
        let sample = self.plane_to_local.map_or(target, |inv| inv.transform_point2(plane) * Vec2::new(1.0, -1.0));
        self.sampler.observe_quad(sample.to_array(), image_quad_at(&self.regions, sample.to_array())?)
    }
}

pub(crate) fn image_quad_at(regions: &[SpriteQuadRegion], [x, y]: [f32; 2]) -> Option<&SpriteQuadRegion> {
    // SpriteGeometry emits rows in Y order and each row in X order.
    let row = &regions[regions.partition_point(|quad| quad.target[3] <= y)..];
    let row = &row[..row.partition_point(|quad| quad.target[1] <= y)];
    row.get(row.partition_point(|quad| quad.target[2] <= x))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasMaskObservation {
    pub cutoff: f32,
    pub sample: Option<MaskAlphaSample>,
    pub passes: bool,
}

/// Read-only access to the mask samples pinned to this layout frame.
#[derive(Clone, Copy)]
pub struct CanvasMaskSampler<'a>(&'a CanvasFrame);

impl CanvasMaskSampler<'_> {
    pub fn observe(self, entity: Entity, point: crate::CanvasLocalPoint) -> Option<CanvasMaskObservation> {
        let shape = self.0.masks.source(self.0.node(entity)?)?;
        let sample = shape.observe(point.plane.into(), point.target.into());
        Some(CanvasMaskObservation { cutoff: shape.cutoff, sample, passes: sample.is_some_and(|data| mask_alpha_passes(data.alpha, shape.cutoff)) })
    }

    pub fn source_fallback(self, entity: Entity) -> bool {
        self.0.node(entity).and_then(|node| self.0.masks.source(node)).is_some_and(|shape| shape.source_fallback)
    }

    pub fn fit_target_quad(self, entity: Entity) -> Option<[[f32; 2]; 4]> {
        let shape = self.0.masks.source(self.0.node(entity)?)?;
        let [region] = shape.regions.as_slice() else { return None; };
        let [l, t, r, b] = region.target;
        let points = [[l, t], [r, t], [r, b], [l, b]];
        if shape.plane_to_local.is_none() { return Some(points); }
        let [a, b, c, d] = points.map(|[x, y]| self.0.project_local(entity, [x, -y]));
        Some([a?, b?, c?, d?])
    }
}

impl CanvasFrame {
    pub fn image_mask_sampler(&self) -> CanvasMaskSampler<'_> { CanvasMaskSampler(self) }

    pub fn clipped_out(&self, entity: Entity) -> bool { self.node(entity).is_none_or(|node| node.clipped_out) }

    pub fn own_rect_clip(&self, entity: Entity) -> Option<&me_ui::canvas_clip::ClipRect> {
        let node = self.node(entity)?;
        if node.children_clip_chain == node.clip_chain { return None; }
        self.clips.chain(node.children_clip_chain).next()
    }

    /// Test coverage before the graphic's own mask for a visible mask-source Image.
    pub fn before_own_image_mask(&self, node: &CanvasNode, point: crate::CanvasLocalPoint) -> bool {
        let Some(shape) = self.masks.source(node) else { return false; };
        let rect = if node.legacy {
            node.clip.is_some_and(|clip| me_ui::rect_layout::contains_pixel(clip, point.target))
        } else { self.clips.contains_at(node.clip_chain, point.plane.into(), point.target) };
        !node.clipped_out && rect && self.masks.contains(shape.parent, point.plane.into(), point.target.into())
    }

    pub(crate) fn build_mask(&mut self, world: &World, node: &CanvasNode, image: Option<&UiImage>, mask: UiMask) -> Result<Option<usize>, CanvasIssue> {
        let Some(shape) = self.resolve_mask_shape(world, node, image, mask)? else { return Ok(None); };
        let index = self.masks.shapes.len();
        self.masks.shapes.push(shape);
        Ok(Some(index))
    }

    /// Resolve geometry without mutating the frame's stencil or hit-test chain.
    pub(crate) fn resolve_mask_shape(&self, world: &World, node: &CanvasNode, image: Option<&UiImage>, mask: UiMask) -> Result<Option<MaskShape>, CanvasIssue> {
        if node.stencil_depth >= MAX_UI_MASK_DEPTH { return Err(CanvasIssue::MaskDepthExceeded); }
        let inverse = node.local_from_plane.filter(|_| node.local_rect.size().cmpgt(Vec2::ZERO).all()).ok_or(CanvasIssue::InvalidMaskGeometry)?;
        let image = image.ok_or(CanvasIssue::MissingMaskImage)?;
        let key = reference(image);
        let (data, sampler) = mask_source(world, &key).ok_or(CanvasIssue::MissingMaskSprite)?;
        let sprite = data.sprite;
        let geometry = if matches!(image.draw_mode, SpriteDrawMode::Sliced | SpriteDrawMode::Tiled) {
            let geometry = self.sliced_or_tiled_image_geometry(node, image, sprite);
            // An authored hollow frame may have no drawable border (or none after snapping).
            if !image.fill_center && geometry.quads.is_empty() { return Ok(None); }
            geometry
        } else {
            let outer = if node.legacy { node.target_rect } else { node.local_rect.top_down() };
            canvas_mask_geometry(outer, image.draw_mode, sprite.size(), sprite.border, [1.0; 2], image.preserve_aspect, node.pixel_perfect)
        };
        if geometry.invalid_border { warn_sprite_geometry(key.guid, &key.path, key.slice_id, SpriteGeometryIssue::InvalidBorder); }
        if geometry.tile_limit { warn_sprite_geometry(key.guid, &key.path, key.slice_id, SpriteGeometryIssue::TileLimit); }
        let bounds = geometry.quads.iter().map(|region| region.target).reduce(|[l, t, r, b], [x0, y0, x1, y1]| {
            [l.min(x0), t.min(y0), r.max(x1), b.max(y1)]
        }).ok_or(CanvasIssue::InvalidMaskGeometry)?;
        let [l, t, r, b] = bounds;
        let Some(window_bounds) = self.clipped_paint_rect(node, UiRect { x: l, y: t, width: r - l, height: b - t }) else { return Ok(None); };
        let cutoff = effective_alpha_cutoff(mask.alpha_cutoff);
        Ok(Some(MaskShape {
            entity: node.entity, sprite, regions: geometry.quads, tile_limit: geometry.tile_limit, cutoff,
            show_graphic: mask.show_mask_graphic, source_fallback: data.source_fallback, parent: node.hit_mask, plane_to_local: (!node.legacy).then_some(inverse),
            sampler, has_alpha: mask_alpha_passes(data.max_alpha, cutoff), window_bounds,
        }))
    }

    /// Used for receiver lifetime and modal reconciliation. A moved pointer alone does not invalidate a receiver.
    pub(crate) fn mask_visible(&self, node: &CanvasNode, rect: UiRect) -> bool {
        if node.hit_mask.is_none() { return true; }
        if let Some(&visible) = self.masks.visibility.lock().unwrap_or_else(|e| e.into_inner()).get(&node.entity) { return visible; }
        let visible = self.mask_has_pixel(node, rect).unwrap_or(false);
        self.masks.visibility.lock().unwrap_or_else(|e| e.into_inner()).insert(node.entity, visible);
        visible
    }

    fn mask_has_pixel(&self, node: &CanvasNode, rect: UiRect) -> Option<bool> {
        self.mask_has_pixel_matching(node, rect, |_| true)
    }

    pub(crate) fn mask_has_paint_pixel(&self, node: &CanvasNode, window: UiRect, paint: UiRect) -> bool {
        if node.hit_mask.is_none() { return true; }
        self.mask_has_pixel_matching(node, window, |point| {
            let position = if node.legacy { point.target } else { [point.local[0], -point.local[1]] };
            me_ui::rect_layout::contains_pixel(paint, position)
        }).unwrap_or(false)
    }

    fn mask_has_pixel_matching(&self, node: &CanvasNode, rect: UiRect, accepts: impl Fn(crate::CanvasLocalPoint) -> bool) -> Option<bool> {
        let [left, top, right, bottom] = self.mask_pixel_region(node, rect)?;
        let covered = |x, y| self.mask_sample_point(node, [x as f32 + 0.5, y as f32 + 0.5]).is_some_and(&accepts);
        if left < right && top < bottom && covered(left + (right - left) / 2, top + (bottom - top) / 2) { return Some(true); }
        Some((top..bottom).any(|y| (left..right).any(|x| covered(x, y))))
    }

    /// Bounds of the effective mask coverage on the window's physical pixel grid.
    pub(crate) fn mask_screen_bounds(&self, node: &CanvasNode, rect: UiRect) -> Option<UiRect> {
        if node.hit_mask.is_none() { return Some(rect); }
        if !self.mask_visible(node, rect) { return None; }
        let rect = self.mask_window_rect(node, rect)?;
        let viewport = self.view()?.viewport;
        let region = [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height].map(pixel_index);
        if let Some([left, top, right, bottom]) = sampled_bounds(region, |x, y| {
            viewport.window_to_target_unbounded([x as f32 + 0.5, y as f32 + 0.5])
                .is_some_and(|point| self.mask_sample_passes(node, point))
        }) {
            return intersect_rect(rect, UiRect { x: left, y: top, width: right - left, height: bottom - top });
        }
        // Supersampling can leave a visible subpixel sliver between client pixel centers.
        let [left, top, right, bottom] = sampled_bounds(self.mask_pixel_region(node, rect)?, |x, y| self.mask_pixel_passes(node, x, y))?;
        let [x, y] = viewport.target_to_window([left, top])?;
        let [right, bottom] = viewport.target_to_window([right, bottom])?;
        intersect_rect(rect, UiRect { x, y, width: right - x, height: bottom - y })
    }

    fn mask_window_rect(&self, node: &CanvasNode, rect: UiRect) -> Option<UiRect> {
        self.masks.chain(node.hit_mask).try_fold(rect, |rect, mask| {
            mask.has_alpha.then(|| intersect_rect(rect, mask.window_bounds)).flatten()
        })
    }

    fn mask_pixel_region(&self, node: &CanvasNode, rect: UiRect) -> Option<[i32; 4]> {
        let rect = self.mask_window_rect(node, rect)?;
        let viewport = self.view()?.viewport;
        let min = viewport.window_to_target_unbounded([rect.x, rect.y])?;
        let max = viewport.window_to_target_unbounded([rect.x + rect.width, rect.y + rect.height])?;
        Some([min[0], min[1], max[0], max[1]].map(|value| pixel_index(value).max(0)))
    }

    fn mask_pixel_passes(&self, node: &CanvasNode, x: i32, y: i32) -> bool {
        self.mask_sample_passes(node, [x as f32 + 0.5, y as f32 + 0.5])
    }

    fn mask_sample_passes(&self, node: &CanvasNode, pixel: [f32; 2]) -> bool {
        self.mask_sample_point(node, pixel).is_some()
    }

    fn mask_sample_point(&self, node: &CanvasNode, pixel: [f32; 2]) -> Option<crate::CanvasLocalPoint> {
        let projection = self.roots[node.root_index].projection;
        projection.unproject(pixel.into()).and_then(|sample| self.local_at(node, pixel, Some(pixel), sample))
            .filter(|point| point.in_view && point.in_frustum && point.in_rect && point.in_clip)
    }
}

fn pixel_index(value: f32) -> i32 { (value - 0.5).ceil() as i32 }

fn sampled_bounds([left, top, right, bottom]: [i32; 4], covered: impl Fn(i32, i32) -> bool) -> Option<[f32; 4]> {
    let rows = |y| (left..right).any(|x| covered(x, y));
    let first_y = (top..bottom).find(|&y| rows(y))?;
    let last_y = (first_y..bottom).rfind(|&y| rows(y))?;
    let cols = |x| (first_y..=last_y).any(|y| covered(x, y));
    let first_x = (left..right).find(|&x| cols(x))?;
    let last_x = (first_x..right).rfind(|&x| cols(x))?;
    Some([first_x as f32, first_y as f32, last_x as f32 + 1.0, last_y as f32 + 1.0])
}

#[cfg(test)]
mod tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod alpha_tests;
