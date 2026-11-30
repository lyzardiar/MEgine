//! Editor-only paint pass for the portions hidden by a Canvas mask.

use crate::canvas_preview::CanvasResources;
use me_base::{AssetGuid, Mat3, Mat4, Vec2, Vec3, Vec4};
use me_ecs::{DetectChangesMut, Entity, World};
use me_gpu::{OrderedPrimitive, OrderedQuad, OrderedQuadSpace, OrientedClip, ProjectedQuad};
use me_scene::{CanvasBindingSlot, CanvasRenderMode, RectMask2D, UiCanvas, UiImage, UiInputField};
use me_ui::rect_layout::{clip_bounds, intersect_rect};
use me_ui::{FontKind, TextRun, UiRect};
use me_ui_bridge::{CanvasFrame, CanvasPrimitive, CanvasRuntime, CanvasSprite};

pub(crate) fn append(clipped: &CanvasFrame, ghost: &mut CanvasRuntime, world: &mut World, resources: &mut CanvasResources<'_>,
    resolve: impl FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>, out: &mut Vec<OrderedPrimitive>) {
    let Some(view) = clipped.view() else { return; };
    if !clipped.nodes.iter().any(|node| node.clip_chain.is_some()) { return; }
    // Build the second layout from the same world and view, with its clip sources bypassed for this pass.
    let masks: Vec<_> = world.query::<(Entity, &RectMask2D)>().iter(world).filter_map(|(e, m)| m.enabled.then_some(e)).collect();
    let images: Vec<_> = world.query::<(Entity, &UiImage)>().iter(world).filter_map(|(e, i)| i.clip_children.then_some(e)).collect();
    for &e in &masks { world.get_mut::<RectMask2D>(e).unwrap().bypass_change_detection().enabled = false; }
    for &e in &images { world.get_mut::<UiImage>(e).unwrap().bypass_change_detection().clip_children = false; }
    ghost.layout_frame(world, view);
    for e in masks { world.get_mut::<RectMask2D>(e).unwrap().bypass_change_detection().enabled = true; }
    for e in images { world.get_mut::<UiImage>(e).unwrap().bypass_change_detection().clip_children = true; }

    let frame = ghost.frame();
    let edit_texts: std::collections::HashSet<_> = frame.nodes.iter().filter(|n| world.get::<UiInputField>(n.entity).is_some())
        .filter_map(|n| CanvasBindingSlot::InputText.resolve(world, n.entity).ok()).collect();
    let mut glyphs = Vec::new();
    for mut command in ghost.draw_commands(world, resolve) {
        let Some(original) = clipped.node(command.entity).filter(|n| n.clip_chain.is_some()) else { continue; };
        let node = frame.node(command.entity).unwrap();
        let mut project = None;
        let fragments = if command.projected {
            let Some(local_to_plane) = node.local_from_plane.and_then(|m| m.try_inverse()) else { continue; };
            let Some(plane_to_clip) = projection(frame, world, node.canvas) else { continue; };
            let pixels_to_plane = local_to_plane * Mat3::from_diagonal(Vec3::new(1.0, -1.0, 1.0));
            project = Some((mat4(pixels_to_plane), plane_to_clip, node.clip.map(xywh)));
            let bounds = transformed(command.rect, pixels_to_plane);
            let mut visible = Some(bounds);
            for clip in clipped.clips().chain(original.clip_chain) {
                visible = visible.and_then(|rect| {
                    let matrix = clip.plane_to_local?.try_inverse()?;
                    let [x, y] = clip.rect.min;
                    let size = clip.rect.size();
                    intersect_rect(rect, transformed(UiRect { x, y, width: size.x, height: size.y }, matrix))
                });
            }
            outside(bounds, visible)
        } else {
            let Some(bounds) = intersect_rect(command.rect, command.clip) else { continue; };
            outside(bounds, original.clip)
        };
        if fragments.is_empty() { continue; }
        command.color[3] *= 0.25;
        let rect = xywh(command.rect);
        let mut emit = |bounds, make: &mut dyn FnMut(Option<[f32; 4]>) -> OrderedQuad| {
            for &fragment in &fragments {
                if let Some((local, projection, target)) = project {
                    let clip = OrientedClip::new(xywh(fragment), Mat4::IDENTITY);
                    if let Some(quad) = ProjectedQuad::new(make(Some(xywh(command.clip))), local, projection, &[clip], target) {
                        out.push(OrderedPrimitive::Projected(quad));
                    }
                } else if let Some(clip) = intersect_rect(fragment, bounds) {
                    out.push(OrderedPrimitive::Quad(make(Some(xywh(clip)))));
                }
            }
        };
        match command.primitive {
            CanvasPrimitive::Solid { corner_radius } => emit(command.rect, &mut |clip| OrderedQuad::solid(rect, command.color, corner_radius, clip)),
            CanvasPrimitive::Sprite(sprite) => {
                let source = sprite.source_rect();
                emit(command.rect, &mut |clip| sprite.isolate_sampling(OrderedQuad::sprite(rect, sprite.uv_rect(), command.color, sprite.texture, sprite.filter, clip), source, source));
            }
            CanvasPrimitive::SpriteTile { sprite, source, sample } =>
                emit(command.rect, &mut |clip| sprite.isolate_sampling(OrderedQuad::sprite(rect, sprite.uv_for_source(source), command.color, sprite.texture, sprite.filter, clip), source, sample)),
            CanvasPrimitive::MissingSprite => emit(command.rect, &mut |clip| OrderedQuad::solid(rect, [0.85, 0.15, 0.7, 0.25], 0.0, clip)),
            CanvasPrimitive::Text { text, font_size, horizontal, layout } => {
                let run = TextRun { text, font_size, font: FontKind::Sans, color: command.color, rect: command.rect, clip: clip_bounds(command.clip), align: horizontal, ellipsis: false };
                if edit_texts.contains(&command.entity) { resources.text.emit_canvas_edit_text(resources.gpu, resources.atlas, run, layout, &mut glyphs); }
                else { resources.text.emit_canvas_text(resources.gpu, resources.atlas, run, layout, &mut glyphs); }
                for glyph in glyphs.drain(..) {
                    let [x, y, width, height] = glyph.bounds;
                    emit(UiRect { x, y, width, height }, &mut |clip| OrderedQuad::glyph(glyph.bounds, glyph.uv_rect, glyph.color, clip));
                }
            }
        }
    }
}

fn xywh(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }

fn transformed(rect: UiRect, matrix: Mat3) -> UiRect {
    let [x, y, w, h] = xywh(rect);
    let points = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]].map(|p| matrix.transform_point2(p.into()));
    let min = points.into_iter().reduce(Vec2::min).unwrap();
    let max = points.into_iter().reduce(Vec2::max).unwrap();
    UiRect { x: min.x, y: min.y, width: max.x - min.x, height: max.y - min.y }
}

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

fn projection(frame: &CanvasFrame, world: &World, canvas: Entity) -> Option<Mat4> {
    let view = frame.view()?;
    let authored = world.get::<UiCanvas>(canvas)?;
    if authored.render_mode == CanvasRenderMode::WorldSpace {
        let camera = view.world_preview.or(view.camera)?;
        let world_pose = world.get::<me_ecs::WorldTransform>(canvas)?.to_mat4();
        let px = authored.world_pixels_per_unit.recip();
        return Some(camera.target_view_proj() * world_pose * Mat4::from_scale(Vec3::new(px, px, 1.0)));
    }
    let root = frame.root(canvas)?;
    let [w, h] = root.layout.logical_size;
    let origin = Vec2::from_array(frame.project_plane(canvas, [0.0, 0.0])?);
    let x = (Vec2::from_array(frame.project_plane(canvas, [w, 0.0])?) - origin) / w;
    let y = (Vec2::from_array(frame.project_plane(canvas, [0.0, h])?) - origin) / h;
    Some(OrderedQuadSpace::Screen(view.viewport.target_size).view_proj() * mat4(Mat3::from_cols(x.extend(0.0), y.extend(0.0), origin.extend(1.0))))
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
