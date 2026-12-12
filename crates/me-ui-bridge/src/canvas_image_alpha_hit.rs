//! Frame-pinned source Alpha for the UiImage pointer contribution.

use crate::{CanvasControlDiagnostic, CanvasControlIssue, CanvasFrame, CanvasLocalPoint, CanvasNode};
use crate::canvas_draw::simple_image_quad;
use crate::canvas_mask::{CanvasImageAlphaSnapshot, CanvasImageAlphaUnavailable, CanvasMaskAssets, image_quad_at};
use bevy_ecs::prelude::*;
use me_asset::SpriteFilterMode;
use me_base::{SpriteDrawMode, sprite_geometry::SpriteQuadRegion};
use me_render::sprite_assets::{SpriteSampling, SpriteSourceAlphaError};
use me_scene::UiImage;
use me_ui::image_mask::{effective_alpha_cutoff, mask_alpha_passes};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CanvasImageAlphaSourceIssue { EmptyBinding, Unpublished, AssetIndex, MissingSource, InvalidSlice, UnreadableAlpha, MissingAnimationFrame }

impl From<&CanvasImageAlphaUnavailable> for CanvasImageAlphaSourceIssue {
    fn from(error: &CanvasImageAlphaUnavailable) -> Self {
        match error {
            CanvasImageAlphaUnavailable::EmptyBinding => Self::EmptyBinding,
            CanvasImageAlphaUnavailable::Unpublished => Self::Unpublished,
            CanvasImageAlphaUnavailable::AssetIndex(_) => Self::AssetIndex,
            CanvasImageAlphaUnavailable::Resolve(SpriteSourceAlphaError::MissingSource(_)) => Self::MissingSource,
            CanvasImageAlphaUnavailable::Resolve(SpriteSourceAlphaError::InvalidSlice(_)) => Self::InvalidSlice,
            CanvasImageAlphaUnavailable::Resolve(SpriteSourceAlphaError::UnreadableAlpha(_)) => Self::UnreadableAlpha,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CanvasImageAlphaHitFailure {
    NoProjection, OutsideView, OutsideFrustum, OutsideRect, Clipped, RaycastBlocked,
    Source(CanvasImageAlphaSourceIssue), OutsideImage, Transparent, BelowThreshold,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasImageAlphaHitProbe<'a> {
    pub entity: Entity,
    pub window: [f32; 2],
    pub point: Option<CanvasLocalPoint>,
    pub sampling: Option<&'a SpriteSampling>,
    pub filter: Option<SpriteFilterMode>,
    pub version: Option<u64>,
    pub alpha: Option<f32>,
    pub threshold: f32,
    pub failure: Option<CanvasImageAlphaHitFailure>,
}

#[derive(Clone)]
pub(crate) struct ImageAlphaHit {
    threshold: f32,
    source: Result<CanvasImageAlphaSnapshot, CanvasImageAlphaSourceIssue>,
    mode: SpriteDrawMode,
    regions: Vec<SpriteQuadRegion>,
}

impl ImageAlphaHit {
    fn observe(&self, node: &CanvasNode, point: CanvasLocalPoint, regions: &[SpriteQuadRegion]) -> Option<f32> {
        let source = self.source.as_ref().ok()?;
        let position = if node.legacy { point.target } else { [point.local[0], -point.local[1]] };
        source.observe_quad(position, image_quad_at(regions, position)?, self.mode).map(|sample| sample.alpha)
    }
}

impl CanvasFrame {
    pub(crate) fn build_image_alpha_hit(&mut self, world: &World, view_id: u64, node: &CanvasNode, image: &UiImage) {
        let Some(threshold) = image.alpha_hit_threshold.filter(|_| image.raycast_target && image.draw_mode != SpriteDrawMode::Filled) else { return; };
        let mut report = |issue| self.control_diagnostics.push(CanvasControlDiagnostic::new(view_id, node.canvas, node.entity, issue));
        if !threshold.is_finite() { report(CanvasControlIssue::InvalidImageAlphaThreshold); }
        let missing_frame = world.get_resource::<me_render::QuadVisualOverrides2D>()
            .is_some_and(|visuals| visuals.missing_frame(node.entity, me_render::QuadChannel2D::Image).is_some());
        let source = if missing_frame { Err(CanvasImageAlphaSourceIssue::MissingAnimationFrame) }
            else { CanvasMaskAssets::image_alpha(world, image).cloned().map_err(CanvasImageAlphaSourceIssue::from) };
        if let Err(issue) = source { report(CanvasControlIssue::ImageAlphaUnavailable(issue)); }
        let mut mode = image.draw_mode;
        let mut regions = Vec::new();
        if let Ok(snapshot) = &source {
            if let Some(mask) = self.masks.source(node) {
                if mask.tile_limit { mode = SpriteDrawMode::Sliced; }
            } else if mode == SpriteDrawMode::Simple {
                regions.push(simple_image_quad(node, image, snapshot.backing));
            } else {
                let geometry = self.sliced_or_tiled_image_geometry(node, image, snapshot.backing);
                if geometry.tile_limit { mode = SpriteDrawMode::Sliced; }
                regions = geometry.quads;
            }
        }
        self.image_alpha_hits.insert(node.entity, ImageAlphaHit { threshold: effective_alpha_cutoff(threshold), source, mode, regions });
    }

    fn image_alpha_regions<'a>(&'a self, node: &CanvasNode, image: &'a ImageAlphaHit) -> &'a [SpriteQuadRegion] {
        self.masks.source(node).map_or(image.regions.as_slice(), |mask| mask.regions.as_slice())
    }

    pub(crate) fn image_alpha_passes(&self, node: &CanvasNode, point: CanvasLocalPoint) -> bool {
        self.image_alpha_hits.get(&node.entity).is_none_or(|image| {
            image.observe(node, point, self.image_alpha_regions(node, image)).is_some_and(|alpha| mask_alpha_passes(alpha, image.threshold))
        })
    }

    /// The source pinned to the current input layout, for the Inspector's availability message.
    pub fn image_alpha_source(&self, entity: Entity) -> Option<Result<&CanvasImageAlphaSnapshot, CanvasImageAlphaSourceIssue>> {
        Some(self.image_alpha_hits.get(&entity)?.source.as_ref().map_err(|issue| *issue))
    }

    /// Evaluate this image candidate even when a different node wins the frame's hit test.
    /// The winning node comes from `hit_test_detail`; the routed receiver comes from `route_pointer`.
    pub fn image_alpha_hit_probe(&self, entity: Entity, window: [f32; 2]) -> Option<CanvasImageAlphaHitProbe<'_>> {
        use CanvasImageAlphaHitFailure::*;
        let image = self.image_alpha_hits.get(&entity)?;
        let node = self.node(entity)?;
        let point = self.window_to_local(entity, window);
        let source = image.source.as_ref().ok();
        let mut probe = CanvasImageAlphaHitProbe {
            entity, window, point, sampling: source.map(|source| &source.sampling), filter: source.map(|source| source.source.filter_mode),
            version: source.map(|source| source.version), alpha: None, threshold: image.threshold, failure: None,
        };
        probe.failure = match point {
            None => Some(NoProjection),
            Some(point) if !point.in_view => Some(OutsideView),
            Some(point) if !point.in_frustum => Some(OutsideFrustum),
            Some(point) if !node.image_contains(point) => {
                probe.alpha = Some(0.0);
                Some(OutsideRect)
            }
            Some(point) if !point.in_clip => Some(Clipped),
            Some(point) if !node.image_raycast_target || !node.effective_group.effective_blocks_raycasts
                || self.scrollbar_ancestor_covers(node, window) || self.outside_scrollbar_hit(node, point) => Some(RaycastBlocked),
            Some(_) if let Err(issue) = image.source => Some(Source(issue)),
            Some(point) => {
                let alpha = image.observe(node, point, self.image_alpha_regions(node, image));
                probe.alpha = Some(alpha.unwrap_or(0.0));
                match alpha {
                    None => Some(OutsideImage),
                    Some(alpha) if alpha <= 0.0 => Some(Transparent),
                    Some(alpha) if !mask_alpha_passes(alpha, image.threshold) => Some(BelowThreshold),
                    Some(_) => None,
                }
            }
        };
        Some(probe)
    }
}

#[cfg(test)]
mod tests;
