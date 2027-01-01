//! Editor-only paint pass for the portions hidden by a Canvas mask.

use crate::canvas_preview::CanvasResources;
use crate::viewport_tabs::canvas_image_mask_gizmos::raster::{has_image_mask_parent, projected_clip_bounds, rejected};
use me_base::{AssetGuid, Mat3, Mat4, Vec3, Vec4};
use me_ecs::{DetectChangesMut, Entity, World};
use me_gpu::{OrderedPrimitive, OrderedQuad, OrderedQuadSpace, OrientedClip};
use me_scene::{CanvasRenderMode, RectMask2D, UiImage, UiMask};
use me_ui::rect_layout::intersect_rect;
use me_ui::UiRect;
use me_ui_bridge::{CanvasFrame, CanvasMaskAssets, CanvasPrimitive, CanvasRuntime, CanvasSprite};

pub(crate) fn append(clipped: &CanvasFrame, ghost: &mut CanvasRuntime, world: &mut World, resources: &mut CanvasResources<'_>,
    mut resolve: impl FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>, out: &mut Vec<OrderedPrimitive>, image_out: &mut Vec<OrderedPrimitive>) {
    let Some(view) = clipped.view().filter(|view| view.id == 0) else { return; };
    let has_images = world.query::<&UiMask>().iter(world).any(|mask| mask.enabled);
    if !has_images && !clipped.nodes.iter().any(|node| node.clip_chain.is_some()) { return; }
    // Build the second layout from the same world and view, with its clip sources bypassed for this pass.
    let masks: Vec<_> = world.query::<(Entity, &RectMask2D)>().iter(world).filter_map(|(e, m)| m.enabled.then_some(e)).collect();
    let images: Vec<_> = world.query::<(Entity, &UiImage)>().iter(world).filter_map(|(entity, image)| {
        let root = clipped.node(entity).and_then(|node| clipped.root(node.canvas));
        (image.clip_children && root.is_none_or(|root| root.mode != CanvasRenderMode::ScreenSpaceOverlay)).then_some(entity)
    }).collect();
    for &e in &masks { if let Some(mut mask) = world.get_mut::<RectMask2D>(e) { mask.bypass_change_detection().enabled = false; } }
    for &e in &images { if let Some(mut image) = world.get_mut::<UiImage>(e) { image.bypass_change_detection().clip_children = false; } }
    ghost.layout_scene_image_mask_ghost(world, view);
    for e in masks { if let Some(mut mask) = world.get_mut::<RectMask2D>(e) { mask.bypass_change_detection().enabled = true; } }
    for e in images { if let Some(mut image) = world.get_mut::<UiImage>(e) { image.bypass_change_detection().clip_children = true; } }

    let frame = ghost.frame();
    let mut glyphs = Vec::new();
    let mask_assets = world.get_resource::<CanvasMaskAssets>();
    'commands: for mut command in ghost.draw_commands(world, |guid, path, slice| {
        mask_assets.and_then(|assets| assets.sprite(guid, path, slice)).or_else(|| resolve(guid, path, slice))
    }) {
        let Some(original) = clipped.node(command.entity) else { continue; };
        let own = world.get::<UiMask>(command.entity).filter(|mask| mask.enabled);
        let inherited = has_image_mask_parent(world, command.entity, original.canvas);
        let mask_source = command.is_image_source() && own.is_some();
        if mask_source && (!inherited || own.is_some_and(|mask| !mask.show_mask_graphic)) { continue; }
        let image_affected = inherited || own.is_some();
        if !image_affected && original.clip_chain.is_none() { continue; }
        let out = if image_affected { &mut *image_out } else { &mut *out };
        let node = frame.node(command.entity).unwrap();
        let mut project = None;
        let mut view_clips = Vec::new();
        let fragments = if command.projected {
            let Some(local_to_plane) = node.local_from_plane.and_then(|m| m.try_inverse()) else { continue; };
            let Some(plane_to_clip) = frame.plane_to_clip(node.canvas) else { continue; };
            let root = frame.root(node.canvas).unwrap();
            if root.mode == CanvasRenderMode::ScreenSpaceOverlay {
                let [width, height] = root.local_rect.size().to_array();
                view_clips.push(OrientedClip::new([root.local_rect.min[0], root.local_rect.min[1], width, height], Mat4::IDENTITY));
                for clip in frame.clips().chain(node.clip_chain) {
                    let Some(inverse) = clip.plane_to_local else { continue 'commands; };
                    let [width, height] = clip.rect.size().to_array();
                    view_clips.push(OrientedClip::new([clip.rect.min[0], clip.rect.min[1], width, height], mat4(inverse)));
                }
            }
            let pixels_to_plane = local_to_plane * Mat3::from_diagonal(Vec3::new(1.0, -1.0, 1.0));
            project = Some((mat4(pixels_to_plane), plane_to_clip, node.clip.map(xywh)));
            if image_affected { Vec::new() } else {
                let Some((bounds, visible)) = projected_clip_bounds(clipped, original, command.rect, pixels_to_plane) else { continue; };
                outside(bounds, visible)
            }
        } else {
            let Some(bounds) = intersect_rect(command.rect, command.clip) else { continue; };
            outside(bounds, original.clip)
        };
        let fragments = if image_affected {
            rejected(clipped, original, command.rect, command.projected, mask_source)
        } else { fragments };
        if fragments.is_empty() { continue; }
        command.color[3] *= 0.25;
        let rect = xywh(command.rect);
        let mut emit = |bounds, make: &mut dyn FnMut(Option<[f32; 4]>) -> OrderedQuad| {
            for &fragment in &fragments {
                if let Some((local, projection, target)) = project {
                    let target = if image_affected {
                        let Some(clip) = node.clip.and_then(|clip| intersect_rect(clip, fragment)) else { continue; };
                        Some(xywh(clip))
                    } else {
                        view_clips.push(OrientedClip::new(xywh(fragment), Mat4::IDENTITY));
                        target
                    };
                    command.project_quad(make(Some(xywh(command.clip))), local, projection, &view_clips, target, |quad| out.push(OrderedPrimitive::Projected(quad)));
                    if !image_affected { view_clips.pop(); }
                } else if let Some(clip) = intersect_rect(fragment, bounds) {
                    let quad = make(Some(xywh(clip)));
                    if command.sectors.is_some() || matches!(command.primitive, CanvasPrimitive::Text { .. }) {
                        let target = frame.root(node.canvas).unwrap().layout.viewport.target_size;
                        command.project_quad(quad, Mat4::IDENTITY, OrderedQuadSpace::Screen(target).view_proj(), &[], Some(xywh(clip)),
                            |quad| out.push(OrderedPrimitive::Projected(quad)));
                    } else { out.push(OrderedPrimitive::Quad(quad)); }
                }
            }
        };
        match command.primitive {
            CanvasPrimitive::Solid { corner_radius } => emit(command.rect, &mut |clip| OrderedQuad::solid(rect, command.color, corner_radius, clip)),
            CanvasPrimitive::RenderTextureFeedback => emit(command.rect, &mut |clip| OrderedQuad::solid(rect, command.color, 0.0, clip)),
            CanvasPrimitive::Sprite(sprite) => {
                let source = sprite.source_rect();
                emit(command.rect, &mut |clip| sprite.isolate_sampling(OrderedQuad::sprite(rect, sprite.uv_rect(), command.color, sprite.texture, sprite.filter, clip), source, source));
            }
            CanvasPrimitive::SpriteTile { sprite, source, sample } =>
                emit(command.rect, &mut |clip| sprite.isolate_sampling(OrderedQuad::sprite(rect, sprite.uv_for_source(source), command.color, sprite.texture, sprite.filter, clip), source, sample)),
            CanvasPrimitive::RawTexture { texture, uv, filter } => emit(command.rect, &mut |clip| OrderedQuad::sprite(rect, uv, command.color, texture, filter, clip)),
            CanvasPrimitive::MissingSprite => emit(command.rect, &mut |clip| OrderedQuad::solid(rect, [0.85, 0.15, 0.7, 0.25], 0.0, clip)),
            CanvasPrimitive::Text { .. } => {
                frame.emit_command_text_quads(world, resources.gpu, resources.atlas, &command, &mut glyphs, |quad| {
                    if let Some([x, y, right, bottom]) = quad.canvas_coverage_bounds() {
                        emit(UiRect { x, y, width: right - x, height: bottom - y }, &mut |_| quad);
                    }
                });
            }
        }
    }
}

fn xywh(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }

fn outside(bounds: UiRect, visible: Option<UiRect>) -> Vec<UiRect> {
    let Some(clip) = visible.and_then(|clip| intersect_rect(bounds, clip)) else { return vec![bounds]; };
    let [x, y, w, h] = xywh(bounds);
    let [cx, cy, cw, ch] = xywh(clip);
    [
        UiRect { x, y, width: w, height: cy - y },
        UiRect { x, y: cy + ch, width: w, height: y + h - cy - ch },
        UiRect { x, y: cy, width: cx - x, height: ch },
        UiRect { x: cx + cw, y: cy, width: x + w - cx - cw, height: ch },
    ].into_iter().filter(|r| r.width > 0.0 && r.height > 0.0).collect()
}

fn mat4(matrix: Mat3) -> Mat4 {
    let col = |v: Vec3| Vec4::new(v.x, v.y, 0.0, v.z);
    Mat4::from_cols(col(matrix.x_axis), col(matrix.y_axis), Vec4::Z, col(matrix.z_axis))
}

#[cfg(test)]
mod tests {
    #[test]
    fn ghost_disjoint_fragments() {
        use super::*;
        let full = UiRect { x: 0.0, y: 0.0, width: 10.0, height: 10.0 };
        let visible = UiRect { x: 2.0, y: 3.0, width: 5.0, height: 4.0 };
        let ghost = outside(full, Some(visible));
        assert_eq!(ghost.len(), 4);
        assert_eq!(ghost.iter().map(|r| r.width * r.height).sum::<f32>(), 80.0);
        assert!(ghost.iter().all(|&r| intersect_rect(r, visible).is_none()));
    }
}
