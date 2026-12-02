//! Scene pixel-center classification shared by aperture paint and rejected-domain ghosts.

use me_base::{Mat3, Vec2};
use me_ecs::{Entity, ParentEntity, World};
use crate::state::EditorState;
use me_scene::{CanvasRenderMode, UiCanvas, UiMask};
use me_ui::{UiRect, rect_layout::intersect_rect};
use me_ui_bridge::{CanvasFrame, CanvasMaskSampler, CanvasNode};
use std::collections::HashMap;

pub(super) fn target_bounds(points: impl IntoIterator<Item = Vec2>) -> Option<UiRect> {
    let mut points = points.into_iter();
    let first = points.next()?;
    let (lo, hi) = points.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
    Some(UiRect { x: lo.x, y: lo.y, width: hi.x - lo.x, height: hi.y - lo.y })
}

pub(super) fn rect_points(rect: UiRect) -> [[f32; 2]; 4] {
    let UiRect { x, y, width, height } = rect;
    [[x, y], [x + width, y], [x + width, y + height], [x, y + height]]
}

pub(crate) fn mask_preview_allows(state: &EditorState, world: &me_ecs::World, mut entity: Entity, root: Entity) -> bool {
    if !state.scene_is_2d || state.scene_mask_clip { return false; }
    if world.get::<UiCanvas>(root).is_none_or(|canvas| canvas.render_mode != CanvasRenderMode::ScreenSpaceOverlay) { return true; }
    while entity != root {
        let Some(parent) = world.get::<ParentEntity>(entity) else { break; };
        entity = parent.0;
        if world.get::<me_scene::UiImage>(entity).is_some_and(|image| image.clip_children) { return false; }
    }
    true
}

pub(crate) fn author_mask_pick(state: &EditorState, world: &me_ecs::World, frame: &CanvasFrame, node: &me_ui_bridge::CanvasNode) -> bool {
    state.scene_is_2d && frame.view().is_some_and(|view| view.id == 0) && (world.get::<me_scene::UiMask>(node.entity).is_some()
        || state.selected == Some(node.entity) && frame.clipped_out(node.entity)
            && has_image_mask_parent(world, node.entity, node.canvas))
}

pub(crate) fn has_image_mask_parent(world: &World, mut entity: Entity, root: Entity) -> bool {
    for _ in 0..world.entities().len() {
        if entity == root { break; }
        let Some(parent) = world.get::<ParentEntity>(entity) else { return false; };
        entity = parent.0;
        if world.get::<UiMask>(entity).is_some_and(|mask| mask.enabled) { return true; }
    }
    false
}

pub(crate) fn projected_clip_bounds(frame: &CanvasFrame, node: &CanvasNode, rect: UiRect, paint_to_plane: Mat3) -> Option<(UiRect, Option<UiRect>)> {
    let transform = |rect, matrix: Mat3| target_bounds(rect_points(rect).map(|p| matrix.transform_point2(p.into())));
    let bounds = transform(rect, paint_to_plane)?;
    let visible = frame.clips().chain(node.clip_chain).try_fold(bounds, |rect, clip| {
        let matrix = clip.plane_to_local?.try_inverse()?;
        let [x, y] = clip.rect.min;
        let size = clip.rect.size();
        intersect_rect(rect, transform(UiRect { x, y, width: size.x, height: size.y }, matrix)?)
    });
    Some((bounds, visible))
}

pub(super) fn pixel_rect(frame: &CanvasFrame, bounds: UiRect) -> Option<[u32; 4]> {
    let bounds = intersect_rect(bounds, frame.view()?.viewport.target_rect())?;
    let edges = [bounds.x, bounds.y, bounds.x + bounds.width, bounds.y + bounds.height];
    let [l, t, r, b] = edges.map(|edge| (edge - 0.5).ceil().max(0.0) as u32);
    (r > l && b > t).then_some([l, t, r, b])
}

pub(super) fn target_point(x: u32, y: u32) -> [f32; 2] { [x as f32 + 0.5, y as f32 + 0.5] }

pub(super) fn paint_pixels(frame: &CanvasFrame, sampler: CanvasMaskSampler<'_>, node: &CanvasNode, aperture: bool, [l, t, r, b]: [u32; 4], pixels: &mut [u8]) {
    let viewport = frame.view().unwrap().viewport;
    let stride = viewport.target_size[0] as usize;
    for y in t..b {
        for x in l..r {
            let Some(point) = viewport.target_to_window(target_point(x, y)).and_then(|window| frame.window_to_local(node.entity, window)) else { continue; };
            if !point.in_view || !point.in_frustum || !point.in_rect { continue; }
            let kind = if aperture {
                if point.in_clip { 1 } else { 2 }
            } else if sampler.observe(node.entity, point).is_some_and(|data| data.sample.is_none()) { 5 } else { 0 };
            if kind != 0 { pixels[y as usize * stride + x as usize] = kind; }
        }
    }
}

pub(super) fn decoration(pixels: &[u8], [w, h]: [u32; 2], x: u32, y: u32) -> u8 {
    let at = |x, y| pixels[y as usize * w as usize + x as usize];
    match at(x, y) {
        // A 45-degree diagonal repeats every eleven columns, about eight pixels normal to the line.
        2 if (x + 11 - y % 11) % 11 == 0 => 3,
        1 if (x > 0 && at(x - 1, y) != 1) || (y > 0 && at(x, y - 1) != 1)
            || (x + 1 < w && at(x + 1, y) != 1) || (y + 1 < h && at(x, y + 1) != 1) => 4,
        kind => kind,
    }
}

/// Merge disjoint pixel runs vertically when their bounds and class agree.
pub(super) fn runs([l, t, r, b]: [u32; 4], class: impl Fn(u32, u32) -> u8) -> Vec<(u8, UiRect)> {
    let mut rects: Vec<(u8, UiRect)> = Vec::new();
    let mut previous = HashMap::new();
    let mut current = HashMap::new();
    for y in t..b {
        let mut x = l;
        while x < r {
            let kind = class(x, y);
            let start = x;
            x += 1;
            while x < r && class(x, y) == kind { x += 1; }
            if kind == 0 { continue; }
            let key = (kind, start, x);
            let index = if let Some(&index) = previous.get(&key) {
                let (_, rect): &mut (u8, UiRect) = &mut rects[index];
                rect.height += 1.0;
                index
            } else {
                rects.push((kind, UiRect { x: start as f32, y: y as f32, width: (x - start) as f32, height: 1.0 }));
                rects.len() - 1
            };
            current.insert(key, index);
        }
        std::mem::swap(&mut previous, &mut current);
        current.clear();
    }
    rects
}

pub(crate) fn rejected(frame: &CanvasFrame, node: &CanvasNode, rect: UiRect, projected: bool, mask_source: bool) -> Vec<UiRect> {
    let Some(view) = frame.view().filter(|view| view.id == 0) else { return Vec::new(); };
    let bounds = if projected {
        target_bounds(rect_points(rect).into_iter().filter_map(|[x, y]| frame.project_local(node.entity, [x, -y]).map(Vec2::from_array)))
    } else { Some(rect) };
    let Some(bounds) = bounds.and_then(|bounds| pixel_rect(frame, bounds)) else { return Vec::new(); };
    if frame.clipped_out(node.entity) {
        let [l, t, r, b] = bounds;
        return vec![UiRect { x: l as f32, y: t as f32, width: (r - l) as f32, height: (b - t) as f32 }];
    }
    runs(bounds, |x, y| {
        let visible = view.viewport.target_to_window(target_point(x, y)).and_then(|window| frame.window_to_local(node.entity, window))
            .is_some_and(|point| point.in_view && point.in_frustum && if mask_source { frame.before_own_image_mask(node, point) } else { point.in_clip });
        u8::from(!visible)
    }).into_iter().map(|(_, rect)| rect).collect()
}
