//! Source-pixel slice hit testing and single-step geometry drag commits.

use super::{HANDLES, border_lines, set_geometry, validation};
use crate::canvas_preview::PreviewTransform;
use crate::state::EditorState;
use me_asset::{SpriteMode, SpriteSlice};
use me_ui::UiRect;
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
enum DragKind { Create, Move, Resize([i8; 2]), Pivot, Border(usize) }

#[derive(Clone, Debug)]
pub(crate) struct SliceDrag {
    revision: Arc<()>,
    slice_id: u32,
    kind: DragKind,
    original: [u32; 4],
    from: [f32; 2],
    transform: PreviewTransform,
}

pub(crate) fn begin_drag(state: &mut EditorState, view: UiRect, pos: [f32; 2], dpi: f32) -> Option<SliceDrag> {
    let draft = state.sprite_import.as_mut()?;
    if draft.slice_preview.is_some() || draft.source_size.contains(&0) || !pos.into_iter().all(f32::is_finite) { return None; }
    let transform = draft.preview_transform(view);
    let [px, py] = transform.to_source(pos);
    let (slice_id, original, kind) = if draft.create_rect {
        let [w, h] = draft.source_size.map(|side| side as f32);
        if px < 0.0 || px >= w || py < 0.0 || py >= h { return None; }
        (0, [0; 4], DragKind::Create)
    } else {
        let contains = |slice: &SpriteSlice| {
            let [x, y, w, h] = slice.rect_px.map(|side| side as f32);
            px >= x && px < x + w && py >= y && py < y + h
        };
        let mut selected_hit = None;
        if let Some(slice) = draft.settings.slices.iter().find(|slice| slice.id == draft.selected_slice) {
            let [x, y, w, h] = transform.rect(slice.rect_px.map(|side| side as f32));
            let handle = HANDLES.into_iter().map(|([hx, hy], axes)| ((pos[0] - x - w * hx).hypot(pos[1] - y - h * hy), axes))
                .filter(|(distance, _)| *distance <= 4.0 * dpi).min_by(|a, b| a.0.total_cmp(&b.0));
            // A zero right/bottom border is drawn on the exclusive edge.
            // Keep ordinary body selection half-open for neighbouring slices.
            let inside = contains(slice);
            let on_bounds = pos[0] >= x && pos[0] <= x + w && pos[1] >= y && pos[1] <= y + h;
            let kind = if let Some((_, axes)) = handle { Some(DragKind::Resize(axes)) }
                else if inside || (draft.show_border && on_bounds) {
                    let [sx, sy] = slice.pivot.unwrap_or(draft.settings.pivot);
                    let pivot_distance = (pos[0] - x - w * sx).hypot(pos[1] - y - h * (1.0 - sy));
                    let [l, b, r, t] = border_lines([x, y, w, h], slice.rect_px, slice.border.unwrap_or(draft.settings.border));
                    let border = [pos[0] - l, pos[1] - b, pos[0] - r, pos[1] - t].into_iter().map(f32::abs).enumerate()
                        .filter(|(_, distance)| draft.show_border && *distance <= 3.0 * dpi).min_by(|a, b| a.1.total_cmp(&b.1));
                    if pivot_distance <= 5.0 * dpi && border.is_none_or(|(_, distance)| pivot_distance <= distance) { Some(DragKind::Pivot) }
                    else if let Some((side, _)) = border { Some(DragKind::Border(side)) }
                    else { inside.then_some(DragKind::Move) }
                } else { None };
            selected_hit = kind.map(|kind| (slice.id, slice.rect_px, kind));
        }
        selected_hit.or_else(|| draft.settings.slices.iter().rev().find(|slice| contains(slice)).map(|slice| (slice.id, slice.rect_px, DragKind::Move)))?
    };
    if slice_id != 0 { draft.selected_slice = slice_id; }
    Some(SliceDrag { revision: draft.slice_revision.clone(), slice_id, kind, original, from: pos, transform })
}

pub(crate) fn finish_drag(state: &mut EditorState, drag: SliceDrag, pos: [f32; 2]) {
    let Some(draft) = state.sprite_import.as_mut().filter(|draft| Arc::ptr_eq(&draft.slice_revision, &drag.revision)) else { return };
    if !pos.into_iter().all(f32::is_finite) || draft.slice_preview.is_some() || draft.create_rect != matches!(drag.kind, DragKind::Create) { return; }
    if drag.from == pos || (drag.slice_id != 0 && draft.selected_slice != drag.slice_id) { return; }
    let source = draft.source_size;
    let source_pos = |pos| {
        let point = drag.transform.to_source(pos);
        std::array::from_fn::<_, 2, _>(|axis| point[axis].clamp(0.0, source[axis] as f32))
    };
    let from = source_pos(drag.from);
    let to = source_pos(pos);
    let mut candidate = draft.settings.clone();
    if matches!(drag.kind, DragKind::Create) {
        if from == to { return; }
        let lo = std::array::from_fn::<_, 2, _>(|i| (from[i].min(to[i]).floor() as u32).min(source[i].saturating_sub(1)));
        let hi = std::array::from_fn::<_, 2, _>(|i| (from[i].max(to[i]).ceil() as u32).max(lo[i] + 1));
        let name = format!("Slice {}", draft.settings.next_slice_id);
        match candidate.add_slice(name, [lo[0], lo[1], hi[0] - lo[0], hi[1] - lo[1]]) {
            Ok(id) => {
                candidate.mode = SpriteMode::Multiple;
                if let Err(reason) = validation::geometry(&candidate, id, draft.source_size) { draft.error = Some(reason); return; }
                draft.checkpoint();
                draft.settings = candidate;
                draft.selected_slice = id;
                draft.create_rect = false;
            }
            Err(error) => draft.error = Some(error.to_string()),
        }
        return;
    }
    let border = draft.settings.border;
    let Some(slice) = candidate.slices.iter_mut().find(|slice| slice.id == draft.selected_slice) else { return };
    let [x, y, w, h] = drag.original;
    // Use the actual grab offset even if the handle straddles the image edge.
    // Clamp the resulting geometry, not the position where capture began.
    let start = drag.transform.to_source(drag.from);
    let end = drag.transform.to_source(pos);
    let delta = std::array::from_fn::<_, 2, _>(|i| {
        (end[i] - start[i]).round().clamp(-(source[i] as f32), source[i] as f32) as i64
    });
    match drag.kind {
        DragKind::Move => {
            for (axis, size) in [w, h].into_iter().enumerate() {
                slice.rect_px[axis] = (i64::from(drag.original[axis]) + delta[axis]).clamp(0, i64::from(source[axis].saturating_sub(size))) as u32;
            }
        }
        DragKind::Resize(axes) => {
            for (axis, direction) in axes.into_iter().enumerate() {
                let start = i64::from(drag.original[axis]);
                let end = start + i64::from(drag.original[axis + 2]);
                if direction < 0 {
                    let low = (start + delta[axis]).clamp(0, (end - 1).max(0));
                    slice.rect_px[axis] = low as u32;
                    slice.rect_px[axis + 2] = (end - low) as u32;
                } else if direction > 0 {
                    let high = (end + delta[axis]).clamp(start + 1, i64::from(source[axis]).max(start + 1));
                    slice.rect_px[axis + 2] = (high - start) as u32;
                }
            }
        }
        DragKind::Pivot => slice.pivot = Some([((to[0] - x as f32) / w.max(1) as f32).clamp(0.0, 1.0), (1.0 - (to[1] - y as f32) / h.max(1) as f32).clamp(0.0, 1.0)]),
        DragKind::Border(side) => {
            let current = slice.border.unwrap_or(border);
            let change = [delta[0], -delta[1], -delta[0], delta[1]][side] as f32;
            let span = if side % 2 == 0 { w } else { h };
            let limit = (span as f32 - current[(side + 2) % 4]).max(0.0);
            let value = (current[side] + change).clamp(0.0, limit);
            if value == current[side] { return; }
            slice.border.get_or_insert(border)[side] = value;
        }
        DragKind::Create => unreachable!(),
    }
    set_geometry(draft, candidate);
}
