//! Author data, extraction, and immutable world Sprite Mask samples.

mod draw;
pub(crate) use draw::{MaskDraw, WorldMaskPass, WorldMaskRenderer};

use crate::sprite_assets::{LoadedSpriteAlpha, SpriteReference, SpriteSampling};
use crate::sprite_pass::{PixelGrid2D, SpriteTexture, World2dDrawKind, World2dOrder, sprite_axes, world_sort_key};
use crate::{SORTING_LAYERS_2D, SceneRenderer, SpriteRenderer};
use me_asset::SpriteKey;
use me_base::{AssetGuid, Mat4, SpriteDrawMode, Vec2, Vec3};
use me_ecs::{Component, Entity, HierarchyOrder, LocalTransform, Query, SceneHierarchy, WorldTransform};
use me_ecs::transform::RuntimeDisplayTransforms;
use me_gpu::QuadFilter;
use serde::{Deserialize, Serialize};
use std::{collections::{HashMap, HashSet}, sync::Arc};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum SpriteMaskInteraction { #[default] None, VisibleInside, VisibleOutside }

impl SpriteMaskInteraction {
    pub fn is_none(&self) -> bool { *self == Self::None }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct SpriteMaskBoundary2D { pub sorting_layer: String, pub order_in_layer: i32 }

impl Default for SpriteMaskBoundary2D {
    fn default() -> Self { Self { sorting_layer: "Default".into(), order_in_layer: 0 } }
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct SpriteMask2D {
    pub enabled: bool,
    pub sprite_guid: Option<AssetGuid>,
    pub sprite_path: String,
    pub sprite_slice_id: u32,
    pub alpha_cutoff: f32,
    pub flip_x: bool,
    pub flip_y: bool,
    pub range_enabled: bool,
    pub lower: SpriteMaskBoundary2D,
    pub upper: SpriteMaskBoundary2D,
}

impl Default for SpriteMask2D {
    fn default() -> Self {
        Self { enabled: true, sprite_guid: None, sprite_path: String::new(), sprite_slice_id: 0, alpha_cutoff: 0.05,
            flip_x: false, flip_y: false, range_enabled: false, lower: Default::default(), upper: Default::default() }
    }
}

pub type SpriteMaskSortPair = (i32, i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpriteMaskRange2D { pub lower: SpriteMaskSortPair, pub upper: SpriteMaskSortPair }

impl SpriteMaskRange2D {
    pub fn contains(self, key: SpriteMaskSortPair) -> bool { self.lower <= key && key <= self.upper }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum SpriteMaskIssue { SpriteMaskInvalidRange, SpriteMaskInvalidCutoff, SpriteMaskInvalidTransform, SpriteMaskMissingSlice }

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SpriteMaskDiagnostic { pub entity: Entity, pub issue: SpriteMaskIssue, pub reference: SpriteReference }

impl SpriteMask2D {
    pub fn reference(&self) -> SpriteReference { SpriteReference { guid: self.sprite_guid, path: self.sprite_path.clone(), slice_id: self.sprite_slice_id } }

    pub fn effective_cutoff(&self) -> (f32, Option<SpriteMaskIssue>) {
        if self.alpha_cutoff.is_nan() { (0.05, Some(SpriteMaskIssue::SpriteMaskInvalidCutoff)) }
        else { (self.alpha_cutoff.clamp(0.0, 1.0), (!self.alpha_cutoff.is_finite()).then_some(SpriteMaskIssue::SpriteMaskInvalidCutoff)) }
    }

    pub fn effective_range(&self) -> Result<Option<SpriteMaskRange2D>, SpriteMaskIssue> {
        if !self.range_enabled { return Ok(None); }
        let pair = |bound: &SpriteMaskBoundary2D| SORTING_LAYERS_2D.iter().find(|(name, _)| *name == bound.sorting_layer)
            .map(|(_, rank)| (*rank, bound.order_in_layer));
        match (pair(&self.lower), pair(&self.upper)) {
            (Some(lower), Some(upper)) if lower <= upper => Ok(Some(SpriteMaskRange2D { lower, upper })),
            _ => Err(SpriteMaskIssue::SpriteMaskInvalidRange),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ExtractedSpriteMask2D {
    pub entity: Entity,
    pub order: World2dOrder,
    pub model: Mat4,
    pub authored: SpriteMask2D,
}

pub(crate) type SpriteMaskQuery<'w, 's> = Query<'w, 's, (Entity, &'static SpriteMask2D, &'static WorldTransform, Option<&'static HierarchyOrder>, Option<&'static SpriteRenderer>)>;

pub(crate) fn extract_masks(out: &mut Vec<ExtractedSpriteMask2D>, masks: &SpriteMaskQuery, hierarchy: &SceneHierarchy, display: Option<&RuntimeDisplayTransforms>) {
    out.clear();
    for (entity, mask, transform, order, renderer) in masks {
        if !mask.enabled || !hierarchy.is_active(entity) { continue; }
        let model = crate::display_transform(display, entity, transform).to_mat4();
        let (layer, index) = renderer.map_or(("Default", 0), |sprite| (sprite.sorting_layer.as_str(), sprite.order_in_layer));
        let key = world_sort_key(layer, index, model.w_axis.z, entity, order);
        out.push(ExtractedSpriteMask2D { entity, order: World2dOrder::new(key, entity, World2dDrawKind::Sprite), model, authored: mask.clone() });
    }
    me_base::sort::sort_unstable_by_key(out, |mask| mask.order);
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpriteMaskSampleInfo {
    pub entity_bits: u64,
    pub sprite_guid: AssetGuid,
    pub slice_id: u32,
    pub generation: u64,
    pub sampling: SpriteSampling,
    pub order: crate::World2dSortKey,
    pub range: Option<SpriteMaskRange2D>,
    pub alpha_cutoff: f32,
}

#[derive(Clone)]
pub(crate) struct MaskSample {
    key: SpriteKey,
    texture: SpriteTexture,
    alpha: Arc<[u8]>,
    sampling: SpriteSampling,
    page_generation: u64,
    generation: u64,
}

#[derive(Default)]
pub(crate) struct MaskAssets {
    pub(crate) samples: HashMap<SpriteReference, MaskSample>,
    generation: u64,
    current: HashSet<(Entity, SpriteMaskIssue, SpriteReference)>,
    warnings: Vec<SpriteMaskDiagnostic>,
}

impl SceneRenderer {
    /// Publish the asset resolver's current page or source. Pass None when a reference stops resolving.
    pub fn bind_sprite_mask_sample(&mut self, reference: &SpriteReference, loaded: Option<LoadedSpriteAlpha>) -> Option<u64> {
        let assets = &mut self.frame_2d.mask_assets;
        let Some(LoadedSpriteAlpha { sprite, sampling, alpha }) = loaded.filter(|loaded| loaded.sprite.key.slice_id == reference.slice_id
            && reference.guid.is_none_or(|guid| guid.is_zero() || guid == loaded.sprite.key.guid) && valid_sample(loaded.sprite.texture, &loaded.alpha)) else {
            assets.samples.remove(reference);
            return None;
        };
        let Some(&page_generation) = self.frame_2d.sprite_slot_generations.get(&sprite.texture.texture) else {
            assets.samples.remove(reference);
            return None;
        };
        if let Some(sample) = assets.samples.get(reference) && sample.key == sprite.key && sample.texture == sprite.texture
            && sample.sampling == sampling && sample.page_generation == page_generation {
            return Some(sample.generation);
        }
        assets.generation += 1;
        assets.samples.insert(reference.clone(), MaskSample { key: sprite.key, texture: sprite.texture, alpha, sampling, page_generation, generation: assets.generation });
        Some(assets.generation)
    }

    pub fn sprite_mask_sample_generation(&self, reference: &SpriteReference) -> Option<u64> {
        Some(self.frame_2d.mask_assets.samples.get(reference)?.generation)
    }

    /// Keep the exact native sample available to Scene authoring without exposing renderer state.
    pub fn sprite_mask_preview_sample(&self, reference: &SpriteReference) -> Option<SpriteMaskPreviewSample> {
        self.frame_2d.mask_assets.samples.get(reference).cloned().map(SpriteMaskPreviewSample)
    }

    pub fn take_sprite_mask_diagnostics(&mut self) -> Vec<SpriteMaskDiagnostic> { std::mem::take(&mut self.frame_2d.mask_assets.warnings) }

    /// Resolve overlapping masks at an XY point in an unprojected world plane, for authoring diagnostics.
    pub fn sprite_mask_winner_at_world(&self, scene: &crate::ExtractedScene, key: SpriteMaskSortPair, point: Vec2) -> Option<SpriteMaskSampleInfo> {
        effective_masks(&scene.sprite_masks, &self.frame_2d.mask_assets.samples, None, |_, _| {})
            .into_iter().filter(|mask| mask.contains(key) && mask.covers(point)).max_by_key(|mask| mask.order).map(|mask| mask.info)
    }
}

fn valid_sample(texture: SpriteTexture, alpha: &[u8]) -> bool {
    let [x, y, w, h] = texture.rect_px;
    let [width, height] = texture.texture_size;
    w > 0 && h > 0 && x.checked_add(w).is_some_and(|end| end <= width) && y.checked_add(h).is_some_and(|end| end <= height)
        && width as u64 * height as u64 == alpha.len() as u64 && texture.pixels_per_unit.is_finite() && texture.pivot.iter().all(|p| p.is_finite())
}

pub(crate) struct EffectiveMask<'a> {
    order: World2dOrder,
    info: SpriteMaskSampleInfo,
    sample: &'a MaskSample,
    origin: Vec3,
    axes: [Vec3; 2],
    flip: [bool; 2],
}

#[derive(Clone)]
pub struct SpriteMaskPreviewSample(MaskSample);

impl SpriteMaskPreviewSample {
    pub fn geometry(&self, model: Mat4) -> Result<SpriteMaskGeometry, SpriteMaskIssue> {
        SpriteMaskGeometry::new(model, self.0.texture, None).ok_or(SpriteMaskIssue::SpriteMaskInvalidTransform)
    }

    /// The UV is measured from the unflipped top-left of the mask geometry.
    pub fn covers_uv(&self, uv: [f32; 2], flip: [bool; 2], effective_cutoff: f32) -> bool {
        self.0.covers_uv(uv, flip, effective_cutoff)
    }
}

#[derive(Clone, Copy)]
pub struct SpriteMaskGeometry { origin: Vec3, axes: [Vec3; 2] }

impl SpriteMaskGeometry {
    fn new(model: Mat4, texture: SpriteTexture, grid: Option<PixelGrid2D>) -> Option<Self> {
        if !model.is_finite() { return None; }
        let [min, max] = texture.local_bounds(SpriteDrawMode::Simple, None);
        let origin = model.transform_point3(Vec3::new(min.x, max.y, 0.0));
        let (origin, x, y) = sprite_axes(model, origin, Some(texture), grid);
        let axes = [x * (max.x - min.x), y * (max.y - min.y)];
        let area = axes[0].cross(axes[1]).length_squared();
        (origin.is_finite() && axes.iter().all(|a| a.is_finite()) && area.is_finite() && area > 0.0).then_some(Self { origin, axes })
    }

    /// Top-left corner and the full U/V axes, before authored UV flips.
    pub fn basis(self) -> (Vec3, [Vec3; 2]) { (self.origin, self.axes) }
}

impl EffectiveMask<'_> {
    fn contains(&self, pair: SpriteMaskSortPair) -> bool { self.info.range.is_none_or(|range| range.contains(pair)) }

    fn covers(&self, point: Vec2) -> bool {
        let [x, y] = self.axes.map(Vec3::truncate);
        let p = point - self.origin.truncate();
        let determinant = x.perp_dot(y);
        if determinant == 0.0 { return false; }
        let uv = [p.perp_dot(y) / determinant, x.perp_dot(p) / determinant];
        self.sample.covers_uv(uv, self.flip, self.info.alpha_cutoff)
    }
}

impl MaskSample {
    fn covers_uv(&self, uv: [f32; 2], flip: [bool; 2], cutoff: f32) -> bool {
        if uv.iter().any(|&v| !(0.0..1.0).contains(&v)) { return false; }
        let [sx, sy, w, h] = self.texture.rect_px;
        let uv = std::array::from_fn::<_, 2, _>(|i| if flip[i] { 1.0 - uv[i] } else { uv[i] });
        let coordinate = |t: f32, size: u32| (t * size as f32).clamp(0.5, size as f32 - 0.5);
        let x = coordinate(uv[0], w);
        let y = coordinate(uv[1], h);
        let alpha = |i: u32, j: u32| self.alpha[(sy + j) as usize * self.texture.texture_size[0] as usize + (sx + i) as usize] as f32 / 255.0;
        let value = if self.texture.filter == QuadFilter::Nearest { alpha(x as u32, y as u32) } else {
            let x = x - 0.5; let y = y - 0.5;
            let i = x as u32; let j = y as u32;
            let r = (i + 1).min(w - 1); let b = (j + 1).min(h - 1);
            let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
            mix(mix(alpha(i, j), alpha(r, j), x.fract()), mix(alpha(i, b), alpha(r, b), x.fract()), y.fract())
        };
        value > 0.0 && value >= cutoff
    }
}

fn effective_masks<'a>(masks: &[ExtractedSpriteMask2D], assets: &'a HashMap<SpriteReference, MaskSample>, grid: Option<PixelGrid2D>,
    mut warn: impl FnMut(&ExtractedSpriteMask2D, SpriteMaskIssue),
) -> Vec<EffectiveMask<'a>> {
    masks.iter().filter_map(|mask| {
        if !mask.authored.enabled { return None; }
        let (cutoff, issue) = mask.authored.effective_cutoff();
        if let Some(issue) = issue { warn(mask, issue); }
        let range = mask.authored.effective_range().map_err(|issue| warn(mask, issue)).ok()?;
        if !mask.model.is_finite() { warn(mask, SpriteMaskIssue::SpriteMaskInvalidTransform); return None; }
        let reference = mask.authored.reference();
        let Some(sample) = assets.get(&reference) else {
            if !reference.is_empty() { warn(mask, SpriteMaskIssue::SpriteMaskMissingSlice); }
            return None;
        };
        let Some(SpriteMaskGeometry { origin, axes }) = SpriteMaskGeometry::new(mask.model, sample.texture, grid) else {
            warn(mask, SpriteMaskIssue::SpriteMaskInvalidTransform); return None;
        };
        Some(EffectiveMask { order: mask.order, sample, origin, axes, flip: [mask.authored.flip_x, mask.authored.flip_y], info: SpriteMaskSampleInfo {
            entity_bits: mask.entity.to_bits(), sprite_guid: sample.key.guid, slice_id: sample.key.slice_id, generation: sample.generation,
            sampling: sample.sampling.clone(), order: mask.order.key, range, alpha_cutoff: cutoff,
        } })
    }).collect()
}

impl MaskAssets {
    pub(crate) fn prepare<'a>(&'a mut self, masks: &[ExtractedSpriteMask2D], grid: Option<PixelGrid2D>, report: bool) -> Vec<EffectiveMask<'a>> {
        if !report { return effective_masks(masks, &self.samples, grid, |_, _| {}); }
        let mut current = HashSet::new();
        let effective = effective_masks(masks, &self.samples, grid, |mask, issue| {
            let reference = mask.authored.reference();
            if current.insert((mask.entity, issue, reference.clone())) && !self.current.contains(&(mask.entity, issue, reference.clone())) {
                tracing::warn!(entity = ?mask.entity, ?issue, ?reference, "World Sprite Mask");
                self.warnings.push(SpriteMaskDiagnostic { entity: mask.entity, issue, reference });
            }
        });
        self.current = current;
        effective
    }
}
