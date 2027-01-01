//! Collect a graphic's ungrouped, locally clipped coverage before ancestor clipping.

use super::{CanvasDrawCommand, append_ancestor_clips, mat4_from_2d, with_alpha, xywh};
use crate::{CanvasFrame, CanvasNode};
use bevy_ecs::prelude::*;
use me_base::{Mat4, Vec2, Vec3};
use me_gpu::{CanvasEffect, CanvasEffectSource, CanvasSoftClip, OrderedPrimitive, OrderedQuad, OrderedQuadSpace, OrientedClip, ProjectedQuad};
use me_scene::{UiImage, UiOutline, UiShadow, UiText};
use std::collections::HashMap;
use std::sync::Arc;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

pub(super) struct EffectHost {
    shadow: Option<UiShadow>,
    outline: Option<UiOutline>,
    source: Vec<CanvasEffectSource>,
    clip_to_text: bool,
}

impl EffectHost {
    pub(super) fn collect(frame: &CanvasFrame, world: &World) -> HashMap<(Entity, bool), Self> {
        let mut hosts = HashMap::new();
        if world.components().component_id::<UiShadow>().is_none() && world.components().component_id::<UiOutline>().is_none() { return hosts; }
        for node in &frame.nodes {
            if (node.clipped_out && super::unmasked_color_node(frame, world, node).is_none())
                || node.local_from_plane.is_none() || node.effective_group.effective_alpha <= 0.0 { continue; }
            let shadow = world.get::<UiShadow>(node.entity).filter(|effect| effect.enabled && effect.is_valid() && effect.color[3] > 0.0).copied();
            let outline = world.get::<UiOutline>(node.entity).filter(|effect| effect.enabled && effect.is_valid() && effect.color[3] > 0.0 && effect.width > 0.0).copied();
            if shadow.is_none() && outline.is_none() { continue; }
            let image = world.get::<UiImage>(node.entity).is_some();
            let ui_text = world.get::<UiText>(node.entity);
            let text = ui_text.is_some();
            let sdf_text = ui_text.is_some_and(|t| t.render_mode == me_scene::UiTextRenderMode::Sdf);
            let mask = frame.masks.source(node);
            // A mask orders its two graphic channels at distinct depths.
            if mask.is_none() && image == text { continue; }
            if image && mask.is_none_or(|shape| shape.show_graphic) && !super::scrollbar::replaces_image(frame, node.entity) {
                hosts.insert((node.entity, true), Self { shadow, outline, source: Vec::new(), clip_to_text: false });
            }
            // SDF text renders outline and soft shadow directly in QuadMaterial::SDF_GLYPH.
            if text && !sdf_text {
                hosts.insert((node.entity, false), Self { shadow, outline, source: Vec::new(), clip_to_text: frame.text_overflow(node.entity).is_some() });
            }
        }
        hosts
    }

    pub(super) fn source(&mut self, command: CanvasDrawCommand<'_>, quad: OrderedQuad) {
        if quad.canvas_coverage_bounds().is_some() {
            self.source.push(CanvasEffectSource { quad, sectors: command.sectors });
        }
    }

    pub(super) fn finish(self, projection: &PaintProjection<'_>) -> Option<OrderedPrimitive> {
        if self.source.is_empty() {
            return Some(effect_marker(CanvasEffect { origin: [0.0; 2], size: [0; 2], paint_to_grid: Mat4::IDENTITY,
                source: self.source, shadow: None, outline: None }));
        }
        let node = projection.node;
        let grid_to_paint = projection.local_to_paint()?;
        let paint_to_grid = grid_to_paint.inverse();
        let to_grid = |x, y| paint_to_grid.transform_point3(Vec3::new(x, y, 0.0)).truncate();
        let mut min = Vec2::splat(f32::INFINITY);
        let mut max = Vec2::splat(f32::NEG_INFINITY);
        for source in &self.source {
            let [l, t, r, b] = source.quad.canvas_coverage_bounds().unwrap();
            min = min.min(to_grid(l, t));
            max = max.max(to_grid(r, b));
        }
        let offset = self.shadow.map_or(Vec2::ZERO, |shadow| shadow.offset.into());
        let radius = self.outline.map_or(0.0, |outline| outline.width.ceil());
        let halo = offset.abs().max(Vec2::splat(radius)) + Vec2::splat(2.0);
        if !min.is_finite() || !max.is_finite() || !max.cmpgt(min).all() { return None; }
        if node.legacy {
            let clip = node.clip?;
            min = min.max(to_grid(clip.x, clip.y) - halo);
            max = max.min(to_grid(clip.x + clip.width, clip.y + clip.height) + halo);
        } else {
            let top_left = min - halo;
            let span = max + halo - top_left;
            let probe = OrderedQuad::solid([top_left.x, top_left.y, span.x, span.y], [1.0; 4], 0.0, None);
            let [lower, upper] = projection.transformed_quad(probe, grid_to_paint)?.unit_bounds();
            min = min.max(top_left + lower * span - halo);
            max = max.min(top_left + upper * span + halo);
        }
        if !max.cmpgt(min).all() { return None; }
        let radius_pad = Vec2::splat(radius);
        let origin = (min - (-offset).max(radius_pad) - Vec2::splat(2.0)).floor();
        let end = (max + offset.max(radius_pad) + Vec2::splat(2.0)).ceil();
        let dimensions = end - origin;
        let layer = |shift: Vec2, fringe: f32, color| {
            let xy = origin + shift;
            let mut lo = (min + shift - Vec2::splat(fringe)).max(xy);
            let mut hi = (max + shift + Vec2::splat(fringe)).min(end + shift);
            if self.clip_to_text {
                let text = node.local_rect.top_down();
                lo = lo.max(Vec2::new(text.x, text.y));
                hi = hi.min(Vec2::new(text.x + text.width, text.y + text.height));
                if !hi.cmpgt(lo).all() { return None; }
            }
            let rect = [xy.x, xy.y, dimensions.x, dimensions.y];
            let clip = [lo.x, lo.y, hi.x - lo.x, hi.y - lo.y];
            let quad = OrderedQuad::solid(rect, with_alpha(color, node.effective_group.effective_alpha), 0.0, Some(clip));
            projection.transformed_quad(quad, grid_to_paint)
        };
        let shadow = self.shadow.and_then(|shadow| layer(offset, 1.0, shadow.color));
        let outline = self.outline.and_then(|outline| layer(Vec2::ZERO, radius + 1.0, outline.color).map(|quad| (quad, outline.width)));
        if shadow.is_none() && outline.is_none() { return None; }
        Some(effect_marker(CanvasEffect { origin: origin.to_array(), size: [dimensions.x as u32, dimensions.y as u32],
            paint_to_grid, source: self.source, shadow, outline }))
    }
}

fn effect_marker(effect: CanvasEffect) -> OrderedPrimitive { OrderedPrimitive::CanvasEffect(Arc::new(effect)) }

pub(super) struct PaintProjection<'a> {
    node: &'a CanvasNode,
    local_to_plane: Mat4,
    plane_to_clip: Mat4,
    legacy_screen: Option<(Mat4, Mat4)>,
    target_clip: [f32; 4],
    clips: &'a [OrientedClip],
    soft_clips: Option<&'a Arc<[CanvasSoftClip]>>,
    empty: bool,
    cull_transparent_mesh: bool,
}

impl<'a> PaintProjection<'a> {
    pub(super) fn new(frame: &CanvasFrame, node: &'a CanvasNode, clips: &'a mut Vec<OrientedClip>, soft_clips: Option<&'a Arc<[CanvasSoftClip]>>, preview: Option<(Mat4, [f32; 4])>, cull_transparent_mesh: bool) -> Self {
        let root = frame.roots[node.root_index];
        if node.legacy {
            let target_to_clip = OrderedQuadSpace::Screen(root.layout.viewport.target_size).view_proj();
            // Legacy paint quads are already in target pixels, including any pixel snapping.
            let (local_to_plane, plane_to_clip, legacy_screen) = if soft_clips.is_some() {
                let plane_to_target = root.projection.screen.unwrap().target_from_plane();
                (plane_to_target.inverse(), target_to_clip * plane_to_target, Some((plane_to_target, target_to_clip)))
            } else { (Mat4::IDENTITY, target_to_clip, None) };
            return Self { node, local_to_plane, plane_to_clip, legacy_screen,
                target_clip: node.clip.map(xywh).unwrap_or([0.0; 4]), clips: &[], soft_clips, empty: node.clip.is_none(), cull_transparent_mesh };
        }
        clips.clear();
        let mut visible = root.projection.visible;
        let empty = !append_ancestor_clips(frame, node, clips, preview.is_none().then_some(&mut visible));
        if root.is_projected_overlay() || preview.is_some() {
            let size = root.local_rect.size();
            clips.push(OrientedClip::new([root.local_rect.min[0], root.local_rect.min[1], size.x, size.y], Mat4::IDENTITY));
        }
        clips.reverse();
        let local_to_plane = mat4_from_2d(node.paint_to_plane) * Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0));
        let (plane_to_clip, target_clip) = preview.unwrap_or((root.projection.plane_to_clip, xywh(visible)));
        Self { node, local_to_plane, plane_to_clip, legacy_screen: None, target_clip, clips, soft_clips, empty, cull_transparent_mesh }
    }

    pub(super) fn culls_transparent(&self, quad: &OrderedQuad) -> bool {
        self.cull_transparent_mesh && quad.canvas_vertices_transparent()
    }

    pub(super) fn draw(&self, command: CanvasDrawCommand<'_>, quad: OrderedQuad, depth: u8, out: &mut Vec<OrderedPrimitive>) {
        if self.empty || self.culls_transparent(&quad) { return; }
        if self.node.legacy && command.sectors.is_none() && self.soft_clips.is_none() {
            out.push(OrderedPrimitive::Quad(quad).with_stencil_depth(depth));
        } else {
            let clip = if self.node.legacy { xywh(command.clip) } else { self.target_clip };
            command.project_quad(quad, self.local_to_plane, self.plane_to_clip, self.clips, Some(clip), |quad| {
                out.push(OrderedPrimitive::Projected(self.with_softness(quad)).with_stencil_depth(depth));
            });
        }
    }

    pub(super) fn mask_quad(&self, quad: OrderedQuad, show_graphic: bool) -> Option<ProjectedQuad> {
        self.project_transformed(quad, Mat4::IDENTITY, show_graphic)
    }

    fn with_softness(&self, quad: ProjectedQuad) -> ProjectedQuad {
        if let Some(clips) = self.soft_clips { quad.with_canvas_soft_clips(Arc::clone(clips)) } else { quad }
    }

    /// Map logical top-down coordinates into the coordinates expected by this paint path.
    pub(super) fn local_to_paint(&self) -> Option<Mat4> {
        if !self.node.legacy { return Some(Mat4::IDENTITY); }
        let local = self.node.local_rect.top_down();
        let paint = self.node.target_rect;
        let scale = Vec2::new(paint.width / local.width, paint.height / local.height);
        let translation = Vec2::new(paint.x, paint.y) - scale * Vec2::new(local.x, local.y);
        if !scale.is_finite() || !scale.cmpgt(Vec2::ZERO).all() || !translation.is_finite() { return None; }
        Some(Mat4::from_translation(translation.extend(0.0)) * Mat4::from_scale(scale.extend(1.0)))
    }

    pub(super) fn transformed_quad(&self, quad: OrderedQuad, grid_to_paint: Mat4) -> Option<ProjectedQuad> {
        self.project_transformed(quad, grid_to_paint, true)
    }

    fn project_transformed(&self, quad: OrderedQuad, grid_to_paint: Mat4, writes_color: bool) -> Option<ProjectedQuad> {
        if self.empty { return None; }
        // Stencil-only Overlay masks keep the original target-space projection.
        let (local_to_plane, plane_to_clip, plane_to_target) = match self.legacy_screen {
            Some((_, target_to_clip)) if !writes_color => (grid_to_paint, target_to_clip, Mat4::IDENTITY),
            mappings => (self.local_to_plane * grid_to_paint, self.plane_to_clip, mappings.map_or(Mat4::IDENTITY, |(plane_to_target, _)| plane_to_target)),
        };
        let target_bounds = [OrientedClip::new(self.target_clip, plane_to_target)];
        let clips = if self.node.legacy { &target_bounds[..] } else { self.clips };
        let projected = ProjectedQuad::new(quad, local_to_plane, plane_to_clip, clips, Some(self.target_clip))?;
        Some(if writes_color { self.with_softness(projected) } else { projected })
    }
}
